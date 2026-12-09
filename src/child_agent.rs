//! First executable-child profile: one read-only agent, one declared report.
//! Scheduling/ownership stays with the parent supervisor; this state owns no Engine.
use crate::{continuation::Frame, engine::Engine, parallel_review::Job, store::Session};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub tools: Vec<String>,
}
impl Spec {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.tools != ["read"] {
            bail!("Executable child agents currently require exactly tools: [read]; shell, writes, checks and delegation are unsupported");
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub pending: Option<String>,
    pub draft: Option<String>,
}
pub(crate) const SYSTEM: &str = include_str!("../docs/prompts/read-child-v1.md");

pub(crate) enum Action {
    Read(crate::tools::AgentAction),
    Artifact(String),
    Finish,
}
pub(crate) fn parse(raw: &str, output: &str, state: &State) -> Result<Action> {
    let action = crate::tools::parse_action(raw)?;
    match action.action.as_str() {
        "tool" if action.tool.as_deref() == Some("read") => Ok(Action::Read(action)),
        "artifact" if action.name.as_deref() == Some(output) => {
            Ok(Action::Artifact(action.content.context("Missing report content")?))
        }
        "finish" if state.draft.is_some() => Ok(Action::Finish),
        "finish" => bail!("Register the declared report {output} before finishing"),
        _ => bail!("Child permits only tool: read, artifact named {output}, and finish; this rejected action was not executed"),
    }
}
impl Engine {
    /// Replace only this child: sibling progress may have advanced during inference.
    /// The tool result and its next conversation boundary commit together.
    pub(crate) fn save_child_turn(
        &self,
        s: &Session,
        step: &str,
        model: &str,
        job: &Job,
        event: &str,
        data: Value,
    ) -> Result<()> {
        if serde_json::to_vec(&job.messages)?.len() > self.cfg.session.max_conversation_bytes {
            bail!(
                "Child {} conversation exceeds the configured byte limit",
                job.id
            );
        }
        let tx = rusqlite::Transaction::new_unchecked(
            &self.store.db,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        let mut frame = self.frame.borrow().clone();
        let Frame::ParallelReview { jobs, .. } = &mut frame else {
            bail!("Missing child supervisor frame");
        };
        let target = jobs
            .iter_mut()
            .find(|saved| saved.id == job.id && saved.report.is_none())
            .context("Child changed before its saved boundary")?;
        *target = job.clone();
        let original = self.frame.replace(frame);
        let saved = (|| -> Result<()> {
            self.store.event(s, Some(step), event, &data.to_string())?;
            self.checkpoint(s, step, crate::parallel_review::PURPOSE, model, &[], None)?
                .context("Missing executable child checkpoint")?;
            tx.commit()?;
            Ok(())
        })();
        if saved.is_err() {
            self.frame.replace(original);
        }
        saved
    }
}
