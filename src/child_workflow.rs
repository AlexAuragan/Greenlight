//! Bounded compilation of reusable executable definitions; runtime ownership stays in the supervisor.
use crate::{
    child_agent::{Definition, Source, Stage, StageKind},
    config::{self, WorkflowUse},
    parallel_review::Task,
};
use anyhow::{bail, Context, Result};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(crate) fn resolve(root: &Path, ancestors: &[String], task: &mut Task) -> Result<()> {
    let Some(spec) = &mut task.agent else {
        return Ok(());
    };
    let Some(id) = &spec.workflow else {
        return Ok(());
    };
    if !spec.tools.is_empty() {
        bail!("Child workflow references cannot override tools; declare the profile in the child step");
    }
    let child = config::load_workflow_inner(root, id, ancestors, WorkflowUse::ExecutableChild)?;
    if child.steps.len() > 16 {
        bail!("Executable child chains support at most sixteen expanded steps");
    }
    let mut ancestry = ancestors.to_vec();
    ancestry.push(id.clone());
    let mut stages: Vec<Stage> = Vec::new();
    let mut visited = BTreeSet::new();
    let mut stage_ids = BTreeSet::new();
    let mut outputs = BTreeSet::new();
    let mut exports: BTreeMap<String, String> = BTreeMap::new();
    let mut previous: Option<String> = None;
    let mut next = Some(child.definition.start.clone());
    while let Some(current) = next {
        let step = child
            .steps
            .get(&current)
            .context("Missing executable child entry")?;
        let wrapper = step.kind == "child_workflow";
        if !visited.insert(current.clone())
            || step.id.is_empty()
            || step.id.len() > 64
            || !step
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            || !matches!(
                step.kind.as_str(),
                "agent" | "human" | "command" | "child_workflow" | "review"
            )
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
            || (wrapper
                && (step.id.len() > 16
                    || step.workflow.is_none()
                    || !step.tools.as_deref().unwrap_or(&[]).is_empty()
                    || step.outputs.required.len() != 1))
            || (step.kind == "review"
                && (!step.tools.as_deref().unwrap_or(&[]).is_empty()
                    || step.outputs.required.len() != 1
                    || step.review.is_none()))
            || !matches!(step.verification, Some(config::Verify::None))
            || (step.kind != "command" && step.command.is_some())
            || (!wrapper && step.workflow.is_some())
            || (step.kind != "review" && step.review.is_some())
            || !step.deviations.is_empty()
        {
            bail!("Executable child workflow {id} requires an acyclic chain: agents with tools: [read] or tools: [], tool-free/output-free human gates, commands with tools: [shell], or tool-free child_workflow references with a 1..16 byte namespace. Supplied-evidence-only review groups, agents, commands and references require one safe output; all require verification: type: none and no deviations");
        }
        let local = step.outputs.required.first().cloned().unwrap_or_default();
        if step.kind != "human"
            && (!crate::parallel_review::safe_path(&local) || !outputs.insert(local.clone()))
        {
            bail!("Executable child outputs must be unique safe artifact names");
        }
        let mut inputs = BTreeSet::new();
        for selector in &step.inputs.from {
            if selector.source == "session" {
                bail!("Child inputs cannot select session artifacts");
            }
            let selected=if selector.source=="previous" {previous.as_ref()} else {exports.get(&selector.source)}
                .context("Child inputs must select an earlier child step; no session, external or forward inputs")?;
            if selected.is_empty() {
                bail!("Human gates do not export reports; select an earlier output-producing child step");
            }
            inputs.insert(selected.clone());
        }
        if step
            .inputs
            .required
            .iter()
            .any(|name| !inputs.contains(name))
        {
            bail!("Required child inputs must be selected from earlier steps");
        }
        let prompt = config::render_includes(&step.prompt, root, &child.folder)?;
        let prompt=format!("Child workflow: {id} · step: {} · local output: {local}\nChild instructions:\n{prompt}\nParent task instructions:\n{}",step.id,task.prompt);
        if prompt.len() > 8192 {
            bail!("Each child step prompt supports at most 8192 bytes");
        }
        if wrapper {
            let mut nested = Task {
                provider_profile: step
                    .provider_profile
                    .clone()
                    .or_else(|| task.provider_profile.clone()),
                id: step.id.clone(),
                prompt,
                output: local.clone(),
                model: task.model.clone().or_else(|| step.model.clone()),
                files: Vec::new(),
                agent: Some(crate::child_agent::Spec {
                    tools: Vec::new(),
                    workflow: step.workflow.clone(),
                    resolved: None,
                }),
            };
            resolve(root, &ancestry, &mut nested)?;
            let source = nested
                .agent
                .as_mut()
                .unwrap()
                .resolved
                .take()
                .context("Missing nested child definition")?;
            let nested_stages = if source.steps.is_empty() {
                vec![Stage {
                    provider_profile: nested.provider_profile.clone(),
                    kind: StageKind::Agent,
                    id: source.step,
                    prompt: nested.prompt,
                    output: source.output,
                    model: nested.model,
                    inputs: Vec::new(),
                    command: None,
                    definition: None,
                    review: None,
                }]
            } else {
                source.steps
            };
            if stages.len() + nested_stages.len() > 16 {
                bail!("Executable child chains support at most sixteen expanded steps");
            }
            let last = nested_stages.len() - 1;
            let mapped: BTreeMap<_, _> = nested_stages
                .iter()
                .enumerate()
                .filter(|(_, stage)| !stage.output.is_empty())
                .map(|(index, stage)| {
                    (
                        stage.output.clone(),
                        if index == last {
                            local.clone()
                        } else {
                            format!("{}/{}", step.id, stage.output)
                        },
                    )
                })
                .collect();
            for mut stage in nested_stages {
                if stage.definition.is_some() {
                    // Rebase the host mapping header instead of retaining an obsolete export alias.
                    stage.prompt = stage
                        .prompt
                        .split_once('\n')
                        .context("Missing nested instruction header")?
                        .1
                        .to_owned();
                }
                if stage.definition.is_none() {
                    stage.definition = Some(Definition {
                        workflow: source.workflow.clone(),
                        step: stage.id.clone(),
                        output: stage.output.clone(),
                    });
                }
                stage.id = format!("{}--{}", step.id, stage.id);
                if stage.id.len() > 64 || !stage_ids.insert(stage.id.clone()) {
                    bail!(
                        "Expanded child step ID collision or 64-byte limit exceeded: {}",
                        stage.id
                    );
                }
                if !stage.output.is_empty() {
                    stage.output = mapped
                        .get(&stage.output)
                        .context("Missing nested output mapping")?
                        .clone();
                    if !crate::parallel_review::safe_path(&stage.output)
                        || (stage.output != local && !outputs.insert(stage.output.clone()))
                    {
                        bail!(
                            "Expanded child output collision or unsafe path: {}",
                            stage.output
                        );
                    }
                }
                stage.inputs = stage
                    .inputs
                    .iter()
                    .map(|name| {
                        mapped
                            .get(name)
                            .cloned()
                            .context("Missing nested input mapping")
                    })
                    .collect::<Result<Vec<_>>>()?;
                stage.inputs.extend(inputs.iter().cloned());
                stage.inputs.sort();
                stage.inputs.dedup();
                let definition = stage.definition.as_ref().unwrap();
                stage.prompt = format!(
                    "Nested invocation: {} · definition {} / {} · declared output {}\n{}",
                    stage.id, definition.workflow, definition.step, definition.output, stage.prompt
                );
                if stage.prompt.len() > 8192 {
                    bail!("Expanded child step prompt exceeds 8192 bytes");
                }
                stages.push(stage);
            }
        } else {
            if !stage_ids.insert(step.id.clone()) {
                bail!("Expanded child step ID collision: {}", step.id);
            }
            stages.push(Stage {
                provider_profile: step
                    .provider_profile
                    .clone()
                    .or_else(|| task.provider_profile.clone()),
                kind: match step.kind.as_str() {
                    "human" => StageKind::Human,
                    "command" => StageKind::Command,
                    "review" => StageKind::Review,
                    _ if step.tools.as_deref() == Some(&[]) => StageKind::ToolFreeAgent,
                    _ => StageKind::Agent,
                },
                id: step.id.clone(),
                prompt,
                output: local.clone(),
                model: task.model.clone().or_else(|| step.model.clone()),
                inputs: inputs.into_iter().collect(),
                command: step.command.clone(),
                definition: None,
                review: step.review.clone().map(|mut review| {
                    for reviewer in &mut review.tasks {
                        reviewer.model = task
                            .model
                            .clone()
                            .or_else(|| reviewer.model.clone())
                            .or_else(|| step.model.clone());
                    }
                    review
                }),
            });
        }
        if stages.len() > 16 {
            bail!("Executable child chains support at most sixteen expanded steps");
        }
        exports.insert(step.id.clone(), local.clone());
        previous = Some(local);
        next = step.transitions.success.clone();
    }
    if visited.len() != child.steps.len() {
        bail!("Executable child workflow contains unreachable steps");
    }
    if stages.last().is_some_and(|stage| {
        matches!(
            stage.kind,
            StageKind::Human | StageKind::Command | StageKind::Review
        )
    }) {
        bail!(
            "Executable child chains must finish with an agent report, not a human gate, command or review group"
        );
    }
    let first = stages.first().context("Empty child chain")?;
    task.prompt = first.prompt.clone();
    task.model = first.model.clone();
    spec.resolved = Some(Source {
        workflow: id.clone(),
        step: first.id.clone(),
        output: first.output.clone(),
        steps: if stages.len() > 1
            || first.kind == StageKind::ToolFreeAgent
            || first.definition.is_some()
            || first.provider_profile.is_some()
        {
            stages
        } else {
            Vec::new()
        },
    });
    Ok(())
}
