//! First executable-child profile: one read-only agent, one declared report.
//! Scheduling/ownership stays with the parent supervisor; this state owns no Engine.
use crate::{continuation::Frame, engine::Engine, parallel_review::Job, store::Session};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<String>,
    #[serde(skip)]
    pub resolved: Option<Source>,
}
impl Spec {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.workflow.is_some() {
            if self.resolved.is_none() || !self.tools.is_empty() {
                bail!(
                    "Executable child workflow reference must be resolved without tool overrides"
                );
            }
            return Ok(());
        }
        if self.tools != ["read"] {
            bail!("Executable child agents currently require exactly tools: [read]; shell, writes, checks and delegation are unsupported");
        }
        Ok(())
    }
}
/// Configuration-time definition provenance, retained with this child's runtime state.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub workflow: String,
    pub step: String,
    pub output: String,
}
/// Resolve a reusable definition without expanding it into parent steps or
/// granting it independent project ownership. Multi-step graphs fail closed.
pub(crate) fn resolve(
    root: &std::path::Path,
    ancestors: &[String],
    task: &mut crate::parallel_review::Task,
) -> Result<()> {
    let Some(spec) = &mut task.agent else {
        return Ok(());
    };
    let Some(id) = &spec.workflow else {
        return Ok(());
    };
    if !spec.tools.is_empty() {
        bail!("Child workflow references cannot override tools; declare the read profile in the child step");
    }
    let child = crate::config::load_workflow_inner(root, id, ancestors, false)?;
    let step = child
        .steps
        .get(&child.definition.start)
        .context("Missing executable child entry")?;
    if child.steps.len() != 1
        || step.kind != "agent"
        || step.tools.as_deref() != Some(&["read".to_owned()])
        || !matches!(step.verification, Some(crate::config::Verify::None))
        || step.command.is_some()
        || step.workflow.is_some()
        || step.review.is_some()
        || !step.inputs.required.is_empty()
        || !step.inputs.from.is_empty()
        || step.outputs.required.len() != 1
        || !step.deviations.is_empty()
        || step.transitions.success.is_some()
    {
        bail!("Executable child workflow {id} must contain exactly one agent step with tools: [read], verification: type: none, one declared output, and no commands, independent inputs, deviations or transitions");
    }
    // Use the ordinary report-name validation for the local export as well.
    let local = &step.outputs.required[0];
    if !crate::parallel_review::safe_path(local) {
        bail!("Executable child output must be a safe artifact name");
    }
    let prompt = crate::config::render_includes(&step.prompt, root, &child.folder)?;
    task.prompt = format!("Child workflow: {id} · step: {} · local output: {local}\nChild instructions:\n{prompt}\nParent task instructions:\n{}", step.id, task.prompt);
    task.model = task.model.clone().or_else(|| step.model.clone());
    spec.resolved = Some(Source {
        workflow: id.clone(),
        step: step.id.clone(),
        output: local.clone(),
    });
    Ok(())
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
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
        "artifact" if action.name.as_deref() == Some(output)
            || state.source.as_ref().is_some_and(|source| action.name.as_deref() == Some(&source.output)) => {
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
