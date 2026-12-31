//! Opt-in read-agent controller; existing supervisor/dispatcher retain authority.
use crate::{
    context_child::{CapturedInput, Kind},
    continuation::Frame,
    engine::Engine,
    parallel_review::{ChildRun, Job},
    store::Session,
};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

pub(crate) enum Outcome {
    Original,
    RefreshGuidance,
    Applied,
}
impl Engine {
    pub(crate) async fn compact_child_boundary(
        &self,
        s: &Session,
        step: &str,
        parent_model: &str,
        job: &mut Job,
        run: &ChildRun<'_>,
        captured: &CapturedInput,
    ) -> Result<Outcome> {
        let actor = captured.actor();
        let Some(threshold) = self
            .cfg
            .context_compaction
            .as_ref()
            .and_then(|cfg| cfg.child_trigger_bytes)
        else {
            return Ok(Outcome::Original);
        };
        if actor.kind != Kind::ReadAgent
            || job
                .agent
                .as_ref()
                .is_none_or(|state| state.projection.is_some())
            || captured.input().json().len() < threshold
        {
            return Ok(Outcome::Original);
        }
        let history = self.store.history(s)?;
        let actor_value = serde_json::to_value(actor)?;
        let event = history
            .iter()
            .rev()
            .filter(|e| e.2 == "context.child-plan")
            .find(|e| {
                serde_json::from_str::<Value>(&e.3)
                    .ok()
                    .is_some_and(|v| v["actor"] == actor_value)
            })
            .context("Missing current child context plan")?
            .0;
        let plan = self.store.context_plan(s, Some(event))?;
        if crate::context_child_projection::eligible(&plan).is_err() {
            return Ok(Outcome::Original);
        }
        for entry in history
            .iter()
            .filter(|e| e.2 == "context.child-compaction-attempted")
        {
            let value: Value = serde_json::from_str(&entry.3)?;
            if value["attempt"] == plan.attempt
                && value["job"] == actor.job
                && value["stage_index"] == actor.stage_index
            {
                return Ok(Outcome::Original);
            }
        }
        let check_scope = || -> Result<()> {
            let requested: bool = self.store.db.query_row("SELECT EXISTS(SELECT 1 FROM events WHERE session=?1 AND branch=?2 AND kind='parallel.review-cancel-requested' AND json_extract(data,'$.owner')=?3 AND json_extract(data,'$.run')=?4 AND id>?5)",rusqlite::params![s.id,s.active_branch,run.owner,run.run,run.started],|r|r.get(0))?;
            if requested
                || run.stop.load(Ordering::SeqCst)
                || self.provider.retry_cancel.load(Ordering::SeqCst)
                || !run.context.is_live()
                || actor.owner != run.owner
                || actor.run != run.run
                || actor.scope != run.context.origin().scope_id.to_string()
            {
                bail!(crate::provider_failure::Failure::local(
                    crate::provider_failure::Kind::Cancelled
                ));
            }
            Ok(())
        };
        check_scope()?;
        self.validate_pending_retry(s, crate::parallel_review::PURPOSE)?;
        let original = job.clone();
        self.store.event(s, Some(step), "context.child-compaction-attempted", &json!({"schema_version":1,"attempt":plan.attempt,"job":actor.job,"stage_index":actor.stage_index,"run":actor.run,"plan_event":event}).to_string())?;
        let generation = self.generate_scoped_context_memory(&s.id, event, Some(run.stop.clone()));
        tokio::pin!(generation);
        let result = tokio::select! {
            biased;
            signal = self.review_stopped(s, run.owner, run.run, run.started, &run.context) => {
                run.stop.store(true, Ordering::SeqCst);
                let result = generation.await; // Drain accounting and exact trace before leaving the scope.
                signal?;
                result
            },
            result = &mut generation => result,
        };
        check_scope()?;
        self.validate_pending_retry(s, crate::parallel_review::PURPOSE)?;
        let current = match &*self.frame.borrow() {
            Frame::ParallelReview { jobs, .. } => jobs
                .iter()
                .find(|saved| saved.id == job.id)
                .cloned()
                .context("Child disappeared during context preparation")?,
            _ => bail!("Child supervisor changed during context preparation"),
        };
        if serde_json::to_value(&current)? != serde_json::to_value(&original)? {
            bail!("Child source changed during context preparation; inspect the saved supervisor");
        }
        let child_guidance = !self
            .store
            .reviewer_guidance(s, step, &plan.attempt, &job.id)?
            .is_empty();
        let parent_guidance = self
            .store
            .manager_routes(s)?
            .iter()
            .any(|route| route.step == step && route.state == "queued");
        if child_guidance || parent_guidance {
            self.store.event(
                s,
                Some(step),
                "context.child-compaction-skipped",
                &json!({"job":job.id,"reason":"New guidance arrived; original context retained"})
                    .to_string(),
            )?;
            return Ok(if child_guidance {
                Outcome::RefreshGuidance
            } else {
                Outcome::Original
            });
        }
        let id = match result {
            Ok(id) => id,
            Err(_) => {
                self.store.event(s, Some(step), "context.child-compaction-skipped", &json!({"job":job.id,"reason":"Memory preparation failed; original input retained"}).to_string())?;
                return Ok(Outcome::Original);
            }
        };
        let candidate = self.store.context_memory(s, &id)?;
        if candidate.actor.as_ref() != Some(actor) {
            bail!("Child memory actor changed");
        }
        let mut projected = original;
        projected.messages = crate::context_memory::load_messages(
            &self.store,
            candidate
                .retained_projection
                .as_ref()
                .context("Missing child retained projection")?,
        )?;
        projected.agent.as_mut().unwrap().projection = Some(id.clone());
        if crate::child_agent::check_limit(&projected, self.cfg.session.max_conversation_bytes)
            .is_err()
        {
            self.store.event(s, Some(step), "context.child-compaction-skipped", &json!({"job":job.id,"reason":"Condensed child still exceeds the byte guard; original input retained"}).to_string())?;
            return Ok(Outcome::Original);
        }
        check_scope()?;
        self.save_child_turn(s, step, parent_model, &projected, "context.child-compaction-used", json!({"job":job.id,"stage_index":actor.stage_index,"projection":id,"before_bytes":serde_json::to_vec(&job.messages)?.len(),"after_bytes":serde_json::to_vec(&projected.messages)?.len(),"note":"Original evidence retained; model-authored memory is not verification"}))?;
        *job = projected;
        Ok(Outcome::Applied)
    }
}

#[cfg(test)]
#[path = "context_child_controller_tests.rs"]
mod tests;
