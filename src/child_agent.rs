//! Read-only executable children: independent agent steps and one mapped final report.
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
    Human,
}
impl StageKind {
    fn is_agent(&self) -> bool {
        *self == Self::Agent
    }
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
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Completed {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub human_approval: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<crate::child_command::Run>,
    pub step: String,
    pub output: String,
    pub content: String,
    pub model: String,
    pub messages: Vec<Value>,
}
/// Resolve a reusable definition without expanding it into parent steps or
/// granting it independent project ownership. Only bounded acyclic read-agent chains run.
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
    if child.steps.len() > 16 {
        bail!("Executable child chains support at most sixteen steps");
    }
    let mut stages: Vec<Stage> = Vec::new();
    let mut visited = std::collections::BTreeSet::new();
    let mut outputs = std::collections::BTreeSet::new();
    let mut next = Some(child.definition.start.clone());
    while let Some(current) = next {
        let step = child
            .steps
            .get(&current)
            .context("Missing executable child entry")?;
        if !visited.insert(current.clone())
            || step.id.is_empty()
            || step.id.len() > 64
            || !step
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            || !matches!(step.kind.as_str(), "agent" | "human" | "command")
            || (step.kind == "agent"
                && (step
                    .tools
                    .as_ref()
                    .is_none_or(|tools| !tools.is_empty() && tools != &["read"])
                    || step.outputs.required.len() != 1))
            || (step.kind == "human"
                && (!step.tools.as_deref().unwrap_or(&[]).is_empty()
                    || !step.outputs.required.is_empty()))
            || (step.kind == "command"
                && (step.tools.as_deref() != Some(&["shell".to_owned()])
                    || step.outputs.required.len() != 1
                    || step
                        .command
                        .as_ref()
                        .is_none_or(|command| command.trim().is_empty() || command.len() > 8192)))
            || !matches!(step.verification, Some(crate::config::Verify::None))
            || (step.kind != "command" && step.command.is_some())
            || step.workflow.is_some()
            || step.review.is_some()
            || !step.deviations.is_empty()
        {
            bail!("Executable child workflow {id} requires an acyclic chain of named agent steps with tools: [read] or tools: [], verification: type: none, one declared output per agent step, output-free/tool-free human gates, command steps with tools: [shell], one output and a bounded command, and no deviations");
        }
        let local = step.outputs.required.first().cloned().unwrap_or_default();
        if step.kind != "human"
            && (!crate::parallel_review::safe_path(&local) || !outputs.insert(local.clone()))
        {
            bail!("Executable child outputs must be unique safe artifact names");
        }
        let mut inputs = std::collections::BTreeSet::new();
        for selector in &step.inputs.from {
            if selector.source == "session" {
                bail!("Child inputs cannot select session artifacts");
            }
            let selected = if selector.source == "previous" { stages.last() }
                else { stages.iter().find(|earlier| earlier.id == selector.source) }
                .context("Child inputs must select an earlier child step; no session, external or forward inputs")?;
            if selected.output.is_empty() {
                bail!("Human gates do not export reports; select an earlier agent step");
            }
            inputs.insert(selected.output.clone());
        }
        if step
            .inputs
            .required
            .iter()
            .any(|name| !inputs.contains(name))
        {
            bail!("Required child inputs must be selected from earlier steps");
        }
        let prompt = crate::config::render_includes(&step.prompt, root, &child.folder)?;
        let prompt = format!("Child workflow: {id} · step: {} · local output: {local}\nChild instructions:\n{prompt}\nParent task instructions:\n{}", step.id, task.prompt);
        if prompt.len() > 8192 {
            bail!("Each child step prompt supports at most 8192 bytes");
        }
        stages.push(Stage {
            kind: if step.kind == "human" {
                StageKind::Human
            } else if step.kind == "command" {
                StageKind::Command
            } else if step.tools.as_deref() == Some(&[]) {
                StageKind::ToolFreeAgent
            } else {
                StageKind::Agent
            },
            id: step.id.clone(),
            prompt,
            output: local.clone(),
            model: task.model.clone().or_else(|| step.model.clone()),
            inputs: inputs.into_iter().collect(),
            command: step.command.clone(),
        });
        next = step.transitions.success.clone();
    }
    if stages.len() != child.steps.len() {
        bail!("Executable child workflow contains unreachable steps");
    }
    if stages
        .last()
        .is_some_and(|stage| matches!(stage.kind, StageKind::Human | StageKind::Command))
    {
        bail!(
            "Executable child chains must finish with an agent report, not a human gate or command"
        );
    }
    let first = stages.first().context("Empty child chain")?;
    task.prompt = first.prompt.clone();
    task.model = first.model.clone();
    spec.resolved = Some(Source {
        workflow: id.clone(),
        step: first.id.clone(),
        output: first.output.clone(),
        steps: if stages.len() > 1 || first.kind == StageKind::ToolFreeAgent {
            stages
        } else {
            Vec::new()
        },
    });
    Ok(())
}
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
    pub question: Option<Question>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<crate::child_command::Run>,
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
        match self.kind() {
            StageKind::ToolFreeAgent => TOOL_FREE_SYSTEM,
            StageKind::Command => crate::child_command::CONTEXT,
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
pub(crate) const TOOL_FREE_SYSTEM: &str = include_str!("../docs/prompts/tool-free-child-v1.md");

pub(crate) enum Action {
    Read(crate::tools::AgentAction),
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
    let action = crate::tools::parse_action(raw)?;
    match action.action.as_str() {
        "tool" if state.kind() == StageKind::Agent && action.tool.as_deref() == Some("read") => Ok(Action::Read(action)),
        "artifact" if action.name.as_deref() == Some(output)
            || state.source.as_ref().is_some_and(|source| action.name.as_deref() == Some(&source.output)) => {
            Ok(Action::Artifact(action.content.context("Missing report content")?))
        }
        "finish" if state.draft.is_some() => Ok(Action::Finish),
        "finish" => bail!("Register the declared report {output} before finishing"),
        _ => bail!("Child permits {}, ask_user with input: QUESTION, artifact named {output}, and finish; this rejected action was not executed", if state.kind() == StageKind::ToolFreeAgent { "no tools" } else { "only tool: read" }),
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
        step: source.step.clone(),
        output: source.output.clone(),
        content,
        model: if human || state.command.is_some() {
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
    let system = match next.kind {
        StageKind::ToolFreeAgent => TOOL_FREE_SYSTEM,
        StageKind::Command => crate::child_command::CONTEXT,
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
    job.model = if matches!(next.kind, StageKind::Human | StageKind::Command) {
        format!(
            "({})",
            if next.kind == StageKind::Human {
                "human"
            } else {
                "command"
            }
        )
    } else {
        next.model
            .clone()
            .unwrap_or_else(|| fallback_model.to_owned())
    };
    state.draft = None;
    state.pending = None;
    state.command = None;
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
