//! Declared executable children: independent agent steps and one mapped final report.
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
        if self.tools != ["read"] && self.tools != ["read", "write"] {
            bail!("Inline child agents require tools: [read] or [read, write]; writers require an explicitly bound private workspace; shell, checks and delegation are unsupported");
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Stage>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StageKind {
    #[default]
    Agent,
    ToolFreeAgent,
    Command,
    Review,
    Human,
}
impl StageKind {
    fn is_agent(&self) -> bool {
        *self == Self::Agent
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub workflow: String,
    pub step: String,
    pub output: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    #[serde(default, skip_serializing_if = "StageKind::is_agent")]
    pub kind: StageKind,
    pub id: String,
    pub prompt: String,
    pub output: String,
    pub model: Option<String>,
    pub inputs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<Definition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<crate::parallel_review::Review>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Completed {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub human_approval: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<crate::child_command::Run>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<crate::child_review::Group>,
    pub step: String,
    pub output: String,
    pub content: String,
    pub model: String,
    pub messages: Vec<Value>,
}
pub(crate) use crate::child_workflow::resolve;
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub id: String,
    pub text: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskUser {
    action: String,
    input: String,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub writer: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<crate::child_editor::Binding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<Question>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<crate::child_command::Run>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<crate::child_review::Group>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub completed: Vec<Completed>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guidance: Vec<String>,
    pub pending: Option<String>,
    pub draft: Option<String>,
}
impl State {
    pub(crate) fn kind(&self) -> StageKind {
        self.source
            .as_ref()
            .and_then(|source| source.steps.get(self.completed.len()))
            .map_or(StageKind::Agent, |stage| stage.kind)
    }
    pub(crate) fn system(&self) -> &'static str {
        if self.writer {
            return WRITER_SYSTEM;
        }
        match self.kind() {
            StageKind::ToolFreeAgent => TOOL_FREE_SYSTEM,
            StageKind::Command => crate::child_command::CONTEXT,
            StageKind::Review => crate::child_review::CONTEXT,
            _ => SYSTEM,
        }
    }
    pub(crate) fn gate(&self) -> Option<&Stage> {
        self.source
            .as_ref()?
            .steps
            .get(self.completed.len())
            .filter(|stage| stage.kind == StageKind::Human)
    }
}
pub(crate) const SYSTEM: &str = include_str!("../docs/prompts/read-child-v1.md");
pub(crate) const WRITER_SYSTEM: &str = include_str!("../docs/prompts/writer-child-v1.md");
pub(crate) const TOOL_FREE_SYSTEM: &str = include_str!("../docs/prompts/tool-free-child-v1.md");

pub(crate) enum Action {
    Tool(crate::tools::AgentAction),
    AskUser(String),
    Artifact(String),
    Finish,
}
pub(crate) fn parse(raw: &str, output: &str, state: &State) -> Result<Action> {
    let envelope = crate::action_envelope::yaml(raw)?;
    let value: serde_yaml::Value = serde_yaml::from_str(envelope)?;
    if value.get("action").and_then(|action| action.as_str()) == Some("ask_user") {
        let ask: AskUser = serde_yaml::from_value(value)?;
        if ask.action != "ask_user" || ask.input.trim().is_empty() || ask.input.len() > 8192 {
            bail!("ask_user requires a question of 1..8192 bytes");
        }
        return Ok(Action::AskUser(ask.input));
    }
    let output = state
        .source
        .as_ref()
        .filter(|source| !source.steps.is_empty() && state.completed.len() + 1 < source.steps.len())
        .map_or(output, |source| source.output.as_str());
    // TODO(GL-022): the shared unknown-tool diagnostic lists the global tool
    // catalog. Keep the original error in evidence, but scope model-facing repair
    // feedback to this child's actual profile (see docs/68-local-model-protocol-review.md).
    let action = crate::tools::parse_action(raw)?;
    match action.action.as_str() {
        "tool" if state.kind() == StageKind::Agent && (action.tool.as_deref() == Some("read") || (state.writer && action.tool.as_deref() == Some("write"))) => Ok(Action::Tool(action)),
        "artifact" if action.name.as_deref() == Some(output)
            || state.source.as_ref().is_some_and(|source| action.name.as_deref() == Some(&source.output)
                || source.steps.get(state.completed.len()).and_then(|stage|stage.definition.as_ref()).is_some_and(|definition|action.name.as_deref()==Some(&definition.output))) => {
            Ok(Action::Artifact(action.content.context("Missing report content")?))
        }
        "finish" if state.draft.is_some() => Ok(Action::Finish),
        "finish" => bail!("Register the declared report {output} before finishing"),
        _ => bail!("Child permits {}, ask_user with input: QUESTION, artifact named {output}, and finish; this rejected action was not executed", if state.writer { "private workspace tool: read or write" } else if state.kind() == StageKind::ToolFreeAgent { "no tools" } else { "only tool: read" }),
    }
}
/// Prepare a new independent conversation, retaining confirmed earlier steps.
/// The caller commits this job and its transition event in one checkpoint transaction.
pub(crate) fn advance(job: &mut Job, fallback_model: &str, approval: Option<i64>) -> Result<bool> {
    let state = job.agent.as_mut().context("Missing child state")?;
    let Some(source) = &mut state.source else {
        return Ok(false);
    };
    let Some(next) = source.steps.get(state.completed.len() + 1) else {
        return Ok(false);
    };
    let human = source
        .steps
        .get(state.completed.len())
        .is_some_and(|stage| stage.kind == StageKind::Human);
    if human != approval.is_some() {
        bail!("A human child step requires a recorded human decision");
    }
    let mut messages = job.messages.clone();
    let content = if human {
        "Human gate approved".to_owned()
    } else if source
        .steps
        .get(state.completed.len())
        .is_some_and(|stage| stage.kind == StageKind::Command)
    {
        state
            .command
            .as_ref()
            .and_then(|run| run.result.as_ref())
            .context("Missing confirmed child command result")?
            .output
            .clone()
    } else if source
        .steps
        .get(state.completed.len())
        .is_some_and(|stage| stage.kind == StageKind::Review)
    {
        state
            .review
            .as_ref()
            .and_then(|group| group.bundle.clone())
            .context("Missing completed child review bundle")?
    } else {
        messages.push(serde_json::json!({"role":"assistant","content":state.pending.as_deref().context("Missing finish response")?}));
        state
            .draft
            .as_ref()
            .context("Missing completed child report")?
            .clone()
    };
    state.completed.push(Completed {
        human_approval: approval,
        command: state.command.clone(),
        review: state.review.clone(),
        step: source.step.clone(),
        output: source.output.clone(),
        content,
        model: if human || state.command.is_some() || state.review.is_some() {
            String::new()
        } else {
            job.model.clone()
        },
        messages,
    });
    let mut packet: Value = serde_json::from_str(
        job.messages
            .get(1)
            .and_then(|message| message["content"].as_str())
            .context("Missing child context packet")?,
    )?;
    let artifacts = packet["artifacts"]
        .as_array_mut()
        .context("Missing child input artifacts")?;
    artifacts.retain(|artifact| artifact.get("child_step").is_none());
    for report in &state.completed {
        if next.inputs.contains(&report.output) {
            let mut artifact = serde_json::json!({"name":report.output,"child_step":report.step,"content":report.content});
            if let Some(definition) = source
                .steps
                .iter()
                .find(|stage| stage.id == report.step)
                .and_then(|stage| stage.definition.as_ref())
            {
                artifact["definition"] = serde_json::to_value(definition)?;
            }
            if let Some(run) = &report.command {
                artifact["command"] = serde_json::json!({"request":run.request,"command":run.command,"exit_code":run.result.as_ref().map(|result|result.exit_code)});
            }
            let approvals: Vec<_> = state
                .completed
                .iter()
                .filter(|gate| {
                    source
                        .steps
                        .iter()
                        .any(|stage| stage.id == gate.step && stage.inputs.contains(&report.output))
                })
                .filter_map(|gate| gate.human_approval)
                .collect();
            if !approvals.is_empty() {
                artifact["human_approvals"] = serde_json::json!(approvals);
            }
            artifacts.push(artifact);
        }
    }
    source.step = next.id.clone();
    source.output = next.output.clone();
    packet["task"] = next.prompt.clone().into();
    packet["output"] = next.output.clone().into();
    packet["child_workflow"] =
        serde_json::json!({"workflow":source.workflow,"step":source.step,"output":source.output});
    if let Some(definition) = &next.definition {
        packet["child_workflow"]["definition"] = serde_json::to_value(definition)?;
    }
    let system = match next.kind {
        StageKind::ToolFreeAgent => TOOL_FREE_SYSTEM,
        StageKind::Command => crate::child_command::CONTEXT,
        StageKind::Review => crate::child_review::CONTEXT,
        _ => SYSTEM,
    };
    job.messages = vec![
        serde_json::json!({"role":"system","content":system}),
        serde_json::json!({"role":"user","content":packet.to_string()}),
    ];
    for note in &state.guidance {
        job.messages
            .push(serde_json::json!({"role":"user","content":note}));
    }
    job.model = match next.kind {
        StageKind::Human => "(human)".into(),
        StageKind::Command => "(command)".into(),
        StageKind::Review => "(review group)".into(),
        _ => next
            .model
            .clone()
            .unwrap_or_else(|| fallback_model.to_owned()),
    };
    state.draft = None;
    state.pending = None;
    state.command = None;
    state.review = None;
    Ok(true)
}
/// Bound retained conversations and report history across the whole child chain.
pub(crate) fn check_limit(job: &Job, limit: usize) -> Result<()> {
    let chain = job
        .agent
        .as_ref()
        .and_then(|state| state.source.as_ref())
        .is_some_and(|source| !source.steps.is_empty());
    let bytes = if chain {
        serde_json::to_vec(job)?.len()
    } else {
        serde_json::to_vec(&job.messages)?.len()
    };
    if bytes > limit {
        bail!(
            "Child {} retained conversation exceeds the configured byte limit",
            job.id
        );
    }
    Ok(())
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
        check_limit(job, self.cfg.session.max_conversation_bytes)?;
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
