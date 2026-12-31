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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_profile: Option<String>,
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
    pub projection: Option<String>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projection: Option<String>,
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
    /// The local definition name is the model contract; mapped exports stay host metadata.
    pub(crate) fn output<'a>(&'a self, fallback: &'a str) -> &'a str {
        self.source.as_ref().map_or(fallback, |source| {
            source
                .steps
                .get(self.completed.len())
                .and_then(|stage| stage.definition.as_ref())
                .map_or(source.output.as_str(), |definition| {
                    definition.output.as_str()
                })
        })
    }
    pub(crate) fn describe_stage(&self, packet: &mut Value, export: &str) {
        let output = self.output(export);
        packet["output"] = output.into();
        packet["current_stage"] = serde_json::json!({
            "step": self.source.as_ref().map(|source| source.step.as_str()),
            "kind": self.kind(),
            "output": output,
        });
        packet["host_mapping"] = serde_json::json!({
            "stage_export": self.source.as_ref().map_or(export, |source| source.output.as_str()),
            "parent_export": export,
        });
    }
    /// Transport-only guidance: retain original conversation evidence verbatim.
    /// Derived from the saved draft, so a retry/reopen does not advance the phase.
    pub(crate) fn prepare_messages(&self, messages: &[Value], export: &str) -> Vec<Value> {
        prepare_phase(messages, self.output(export), self.draft.is_some())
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
    Tool(Box<crate::tools::AgentAction>),
    AskUser(String),
    Artifact(String),
    Finish,
}

/// Only model-facing guidance is scoped here. Callers record the original error
/// separately, and `parse` remains the execution/acceptance boundary.
pub(crate) fn repair_feedback(error: &anyhow::Error, state: &State, output: &str) -> String {
    let enabled: &[&str] = match (state.kind(), state.writer) {
        (StageKind::Agent, true) => &["read", "write"],
        (StageKind::Agent, false) => &["read"],
        _ => &[],
    };
    let tools = if enabled.is_empty() {
        "none".into()
    } else {
        enabled.join(", ")
    };
    let actions = if enabled.is_empty() {
        "artifact, ask_user, finish"
    } else {
        "tool, artifact, ask_user, finish"
    };
    let detail = match error.downcast_ref::<crate::tools::ActionNameError>() {
        Some(crate::tools::ActionNameError::Tool(name)) => Some(format!("unknown tool {name}; child-enabled tool names: {tools}")),
        Some(crate::tools::ActionNameError::Action(name)) if enabled.contains(&name.as_str()) => Some(format!("unknown action {name}: use action: tool and a separate tool: {name} field. Syntax example (not a permission grant):\n{}",crate::agent_protocol::tool_example(name).unwrap_or_default())),
        Some(crate::tools::ActionNameError::Action(name)) => Some(format!("unknown action {name}; valid child action names: {actions}; child-enabled tool names: {tools}")),
        None => None,
    };
    let feedback = match detail {
        Some(detail) => crate::agent_protocol::format_error(&anyhow::anyhow!(detail)),
        None => crate::agent_protocol::format_error(error),
    };
    let output = state.output(output).to_owned();
    let registered = if state.draft.is_some() {
        vec![output.clone()]
    } else {
        vec![]
    };
    let status = crate::agent_protocol::artifact_status(&[output], &registered);
    format!("{feedback}\n{status}\nActive child tools: {tools}. Host permissions and path/workspace restrictions still apply; repair feedback grants no additional capabilities.")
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
    let canonical_output = state.output(output);
    let action = crate::tools::parse_action(raw)?;
    match action.action.as_str() {
        "tool" if state.kind() == StageKind::Agent && (action.tool.as_deref() == Some("read") || (state.writer && action.tool.as_deref() == Some("write"))) => Ok(Action::Tool(Box::new(action))),
        "artifact" if action.name.as_deref() == Some(output)
            || state.source.as_ref().is_some_and(|source| action.name.as_deref() == Some(&source.output)
                || source.steps.get(state.completed.len()).and_then(|stage|stage.definition.as_ref()).is_some_and(|definition|action.name.as_deref()==Some(&definition.output))) => {
            Ok(Action::Artifact(action.content.context("Missing report content")?))
        }
        "finish" if state.draft.is_some() => Ok(Action::Finish),
        "finish" => bail!("Register the declared report {canonical_output} before finishing"),
        _ => bail!("Child permits {}, ask_user with input: QUESTION, artifact named {canonical_output}, and finish; this rejected action was not executed", if state.writer { "private workspace tool: read or write" } else if state.kind() == StageKind::ToolFreeAgent { "no tools" } else { "only tool: read" }),
    }
}
/// Prepare a new independent conversation, retaining confirmed earlier steps.
/// The caller commits this job and its transition event in one checkpoint transaction.
/// Shared by live dispatch and forensic child-plan reconstruction.
pub(crate) fn prepare_phase(messages: &[Value], output: &str, registered: bool) -> Vec<Value> {
    let phase = if registered {
        format!("Host execution phase: report {output} registered. Acknowledge completion with only action: finish in this response; do not combine actions or repeat the report. Existing tools, path restrictions and permissions are unchanged.")
    } else {
        format!("Host execution phase: carry out the current task within your existing profile, then register {output} using action: artifact. Each response must contain one action. Finish is a later phase after the host acknowledges registration. No new tools or permissions are granted.")
    };
    let mut prepared = messages.to_vec();
    // Refresh host context only. Human replies and tool results stay verbatim,
    // including their message positions, in both history and provider input.
    if let Some(mut packet) = prepared
        .get(1)
        .and_then(|message| message["content"].as_str())
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .filter(Value::is_object)
    {
        packet["host_execution_phase"] = phase.into();
        prepared[1]["content"] = packet.to_string().into();
    } else {
        prepared.push(serde_json::json!({"role":"user","content":phase}));
    }
    prepared
}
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
        projection: state.projection.take(),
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
    job.provider_profile = next.provider_profile.clone();
    job.model = match next.kind {
        StageKind::Human => "(human)".into(),
        StageKind::Command => "(command)".into(),
        StageKind::Review => "(review group)".into(),
        _ => next
            .model
            .clone()
            .unwrap_or_else(|| fallback_model.to_owned()),
    };
    state.describe_stage(&mut packet, &job.output);
    job.messages = vec![
        serde_json::json!({"role":"system","content":system}),
        serde_json::json!({"role":"user","content":packet.to_string()}),
    ];
    for note in &state.guidance {
        job.messages
            .push(serde_json::json!({"role":"user","content":note}));
    }
    state.draft = None;
    state.pending = None;
    state.command = None;
    state.review = None;
    Ok(true)
}
/// Bound retained conversations and report history across the whole child chain.
pub(crate) fn check_limit(job: &Job, limit: usize) -> Result<()> {
    let retained = serde_json::to_vec(&job.messages)?.len();
    let prepared = if let Some(state) = job
        .agent
        .as_ref()
        .filter(|state| matches!(state.kind(), StageKind::Agent | StageKind::ToolFreeAgent))
    {
        serde_json::to_vec(&state.prepare_messages(&job.messages, &job.output))?.len()
    } else {
        retained
    };
    check_prepared_limit(job, retained, prepared, limit)
}
/// Shared policy: an encoded current request never replaces the full chain bound.
pub(crate) fn check_prepared_limit(
    job: &Job,
    retained: usize,
    prepared: usize,
    limit: usize,
) -> Result<()> {
    let chain = job
        .agent
        .as_ref()
        .and_then(|state| state.source.as_ref())
        .is_some_and(|source| !source.steps.is_empty());
    let bytes = if chain {
        serde_json::to_vec(job)?.len()
    } else {
        retained
    };
    let extra =
        if job.agent.as_ref().is_some_and(|state| {
            matches!(state.kind(), StageKind::Agent | StageKind::ToolFreeAgent)
        }) {
            prepared.saturating_sub(retained)
        } else {
            0
        };
    if bytes.saturating_add(extra) > limit {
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

#[cfg(test)]
mod repair_tests {
    use super::*;

    fn profile(kind: StageKind, writer: bool) -> State {
        State {
            writer,
            source: Some(Source {
                workflow: "child".into(),
                step: "work".into(),
                output: "report.md".into(),
                steps: vec![Stage {
                    provider_profile: None,
                    kind,
                    id: "work".into(),
                    prompt: "Work".into(),
                    output: "report.md".into(),
                    model: None,
                    inputs: vec![],
                    command: None,
                    definition: None,
                    review: None,
                }],
            }),
            ..Default::default()
        }
    }

    #[test]
    fn phase_projection_preserves_literal_replies_and_derives_only_from_saved_draft() {
        let messages = vec![
            serde_json::json!({"role":"system","content":SYSTEM}),
            serde_json::json!({"role":"user","content":"{\"output\":\"report.md\"}"}),
            serde_json::json!({"role":"assistant","content":"action: ask_user\ninput: Evidence?"}),
            serde_json::json!({"role":"user","content":"  literal reply\n/restart\n"}),
        ];
        for (kind, writer) in [
            (StageKind::Agent, false),
            (StageKind::Agent, true),
            (StageKind::ToolFreeAgent, false),
        ] {
            let mut state = profile(kind, writer);
            state.pending = Some("rejected or unprocessed artifact".into());
            let prepared = state.prepare_messages(&messages, "parent.md");
            assert_eq!(prepared.len(), messages.len());
            assert_eq!(prepared[3], messages[3]);
            assert_eq!(messages[1]["content"], "{\"output\":\"report.md\"}");
            let packet: Value =
                serde_json::from_str(prepared[1]["content"].as_str().unwrap()).unwrap();
            assert!(packet["host_execution_phase"]
                .as_str()
                .unwrap()
                .contains("register report.md"));
            assert!(!packet["host_execution_phase"]
                .as_str()
                .unwrap()
                .contains("report report.md registered"));
            state.draft = Some("Accepted report".into());
            let finished = state.prepare_messages(&messages, "parent.md");
            let packet: Value =
                serde_json::from_str(finished[1]["content"].as_str().unwrap()).unwrap();
            assert!(packet["host_execution_phase"]
                .as_str()
                .unwrap()
                .contains("only action: finish"));
            assert_eq!(finished, state.prepare_messages(&messages, "parent.md"));
            assert_eq!(finished[3], messages[3]);
        }
    }

    #[test]
    fn name_diagnostics_follow_the_active_child_profile_without_changing_raw_errors() {
        let raw = "action: tool\ntool: listdir\npath: .";
        let original = crate::tools::parse_action(raw).err().unwrap().to_string();
        assert_eq!(
            original,
            "unknown tool; supported tool names are read, write, shell, web, check, prepare_check"
        );
        for (kind, writer, expected) in [
            (StageKind::Agent, false, "Active child tools: read."),
            (StageKind::Agent, true, "Active child tools: read, write."),
            (StageKind::ToolFreeAgent, false, "Active child tools: none."),
            (StageKind::ToolFreeAgent, true, "Active child tools: none."),
        ] {
            let state = profile(kind, writer);
            let error = parse(raw, "report.md", &state).err().unwrap();
            let feedback = repair_feedback(&error, &state, "report.md");
            assert_eq!(error.to_string(), original);
            assert!(feedback.contains(expected), "{feedback}");
            assert!(feedback.contains("unknown tool listdir"));
            assert!(!feedback.contains("supported tool names are read, write, shell"));
            assert!(!feedback.contains("tool: shell"));
            assert!(!feedback.contains("tool: check"));
            assert!(!feedback.contains(SYSTEM));
            // Includes authoritative registration state, without copying the system prompt.
            assert!(feedback.len() < 1400, "{feedback}");
        }
    }

    #[test]
    fn syntax_examples_only_offer_tools_that_the_child_can_use() {
        for (kind, writer, tool, example) in [
            (StageKind::Agent, false, "read", true),
            (StageKind::Agent, false, "write", false),
            (StageKind::Agent, true, "write", true),
            (StageKind::ToolFreeAgent, false, "read", false),
            (StageKind::Agent, false, "shell", false),
        ] {
            let state = profile(kind, writer);
            let raw = format!("action: {tool}\npath: test.txt\ninput: pwd\ncontent: value");
            let error = parse(&raw, "report.md", &state)
                .err()
                .unwrap()
                .context("Child parse failed");
            let feedback = repair_feedback(&error, &state, "report.md");
            assert_eq!(
                feedback.contains(&format!("tool: {tool}")),
                example,
                "{feedback}"
            );
            assert!(!feedback.contains("Valid action names: tool, artifact, deviation, finish"));
            assert!(!feedback.contains("unknown action read. Valid action"));
        }
        let state = profile(StageKind::Agent, false);
        assert!(parse("action: tool\ntool: shell\ninput: pwd", "report.md", &state).is_err());
        assert!(parse(
            "action: tool\ntool: write\npath: test.txt\ncontent: value",
            "report.md",
            &state
        )
        .is_err());
    }
}
