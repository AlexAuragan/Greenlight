//! Explicit root/child opt-in. The model never chooses whether context is rewritten.
use crate::{
    continuation::{Checkpoint, Frame},
    engine::Engine,
    store::Session,
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// User-selected serialized-byte threshold; no automatic/default window policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_trigger_bytes: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_trigger_bytes: Option<usize>,
}
impl Config {
    pub fn validate(&self) -> Result<()> {
        if self.root_trigger_bytes.is_none() && self.child_trigger_bytes.is_none() {
            bail!("context_compaction requires an explicit root or child byte threshold");
        }
        if self.root_trigger_bytes == Some(0) || self.child_trigger_bytes == Some(0) {
            bail!("context_compaction byte thresholds must be positive");
        }
        Ok(())
    }
}
pub(crate) enum Outcome {
    Original,
    RefreshGuidance,
    Applied {
        messages: Vec<Value>,
        projection: String,
    },
}
impl Engine {
    /// Called only at a new root request boundary, before any coding dispatch.
    pub(crate) async fn compact_root_boundary(
        &self,
        s: &Session,
        step: &str,
        model: &str,
        input: &crate::prepared_input::PreparedInput<'_>,
        plan_event: i64,
    ) -> Result<Outcome> {
        let messages = input.values();
        let Some(threshold) = self
            .cfg
            .context_compaction
            .as_ref()
            .and_then(|cfg| cfg.root_trigger_bytes)
        else {
            return Ok(Outcome::Original);
        };
        if input.json().len() < threshold
            || self.continuation.borrow().is_some()
            || matches!(
                &*self.frame.borrow(),
                Frame::Coding {
                    projection: Some(_),
                    ..
                }
            )
        {
            return Ok(Outcome::Original);
        }
        let plan = self.store.context_plan(s, Some(plan_event))?;
        if plan.boundary != crate::context_plan::Boundary::NewRequest || plan.candidates.is_empty()
        {
            return Ok(Outcome::Original);
        }
        let (attempt, _) = self.store.active_attempt(s, step)?;
        for entry in self
            .store
            .history(s)?
            .iter()
            .filter(|e| e.2 == "context.compaction-attempted")
        {
            let value: Value = serde_json::from_str(&entry.3)?;
            if value["attempt"] == attempt {
                return Ok(Outcome::Original);
            }
        }
        self.store.event(
            s,
            Some(step),
            "context.compaction-attempted",
            &json!({"schema_version":1,"attempt":attempt,"plan_event":plan_event}).to_string(),
        )?;
        *self.frame.borrow_mut() = Frame::Coding {
            messages: messages.to_vec(),
            response: None,
            projection: None,
        };
        let source = self
            .checkpoint(s, step, "coding", model, messages, None)?
            .context("Missing compaction source checkpoint")?;
        if let Some(preview) = &self.provider.live {
            let mut preview = preview.lock().unwrap();
            preview.start(model);
            preview.state = "Condensing earlier context…".into();
        }
        self.store.event(
            s,
            Some(step),
            "context.compaction-started",
            "Preparing a bounded memory; original context retained until publication",
        )?;
        let result = self.generate_context_memory(&s.id, plan_event).await;
        if self.provider.retry_cancel.load(Ordering::SeqCst) {
            if let Some(preview) = &self.provider.live {
                preview.lock().unwrap().state =
                    "Context preparation stopped; original input saved".into();
            }
            return Err(crate::provider_failure::Failure::local(
                crate::provider_failure::Kind::Cancelled,
            )
            .into());
        }
        // Never rebase a source which changed while the independent model request ran.
        if let Err(error) = self.validate_continuation(s, &source) {
            if let Some(preview) = &self.provider.live {
                preview.lock().unwrap().state =
                    "Context preparation paused; inspect the saved input diagnostic".into();
            }
            return Err(error);
        }
        if self
            .store
            .manager_routes(s)?
            .iter()
            .any(|route| route.step == step && route.state == "queued")
        {
            self.store.event(
                s,
                Some(step),
                "context.compaction-skipped",
                "New guidance arrived; original context will be refreshed before coding",
            )?;
            if let Some(preview) = &self.provider.live {
                preview.lock().unwrap().state =
                    "New guidance received; refreshing original context…".into();
            }
            return Ok(Outcome::RefreshGuidance);
        }
        let id = match result {
            Ok(id) => id,
            Err(_) => {
                self.store.event(
                    s,
                    Some(step),
                    "context.compaction-skipped",
                    "Memory preparation failed; continuing with the original context",
                )?;
                if let Some(preview) = &self.provider.live {
                    preview.lock().unwrap().state =
                        "Using original context; preparing the next request…".into();
                }
                return Ok(Outcome::Original);
            }
        };
        let candidate = self.store.context_memory(s, &id)?;
        let prepared =
            crate::context_memory::load_messages(&self.store, &candidate.prepared_messages)?;
        if serde_json::to_vec(&prepared)?.len() > self.cfg.session.max_conversation_bytes {
            self.store.event(
                s,
                Some(step),
                "context.compaction-skipped",
                "Condensed input still exceeds the byte guard; original context retained",
            )?;
            if let Some(preview) = &self.provider.live {
                preview.lock().unwrap().state =
                    "Context still exceeds the byte guard; original input saved".into();
            }
            return Ok(Outcome::Original);
        }
        // A Stop arriving during candidate verification still keeps the original boundary.
        if self.provider.retry_cancel.load(Ordering::SeqCst) {
            if let Some(preview) = &self.provider.live {
                preview.lock().unwrap().state =
                    "Context preparation stopped; original input saved".into();
            }
            return Err(crate::provider_failure::Failure::local(
                crate::provider_failure::Kind::Cancelled,
            )
            .into());
        }
        // Publication errors stop the worker. They never silently dispatch a mismatched frame.
        *self.frame.borrow_mut() = Frame::Coding {
            messages: prepared.clone(),
            response: None,
            projection: Some(id.clone()),
        };
        let published: Result<Option<Checkpoint>> =
            self.checkpoint(s, step, "coding", model, &prepared, None);
        if let Err(error) = published {
            *self.frame.borrow_mut() = source.frame;
            if let Some(preview) = &self.provider.live {
                preview.lock().unwrap().state =
                    "Context publication paused; inspect saved continuation".into();
            }
            return Err(error.context(
                "Cannot publish condensed context; inspect saved continuation before resuming",
            ));
        }
        if let Err(error) = self.store.event(s,Some(step),"context.compaction-used",&json!({"projection":id,"before_bytes":serde_json::to_vec(messages)?.len(),"after_bytes":serde_json::to_vec(&prepared)?.len(),"note":"Original evidence retained; model-authored memory is not verification"}).to_string()) {
            if let Some(preview) = &self.provider.live { preview.lock().unwrap().state = "Context publication paused; inspect saved continuation".into(); }
            return Err(error);
        }
        if let Some(preview) = &self.provider.live {
            preview.lock().unwrap().state = "Context condensed; preparing the next request…".into();
        }
        Ok(Outcome::Applied {
            messages: prepared,
            projection: id,
        })
    }
}

#[cfg(test)]
#[path = "context_controller_tests.rs"]
mod tests;
