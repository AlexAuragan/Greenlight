//! Sequential review composition; execution remains in the ordinary parent engine.
use crate::config::{self, Step, Workflow};
use anyhow::{bail, Context, Result};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::Path,
};

pub(crate) fn expand(
    root: &Path,
    folder: &Path,
    ancestry: &[String],
    definition: &mut Workflow,
    steps: &mut HashMap<String, Step>,
) -> Result<()> {
    if !steps.values().any(|step| step.kind == "review_workflow") {
        return Ok(());
    }
    if steps.len() > 16 {
        bail!("Workflows using sequential review imports support at most sixteen expanded steps");
    }
    // Entry aliases are control targets; exit aliases identify exported reports.
    let mut aliases = BTreeMap::new();
    let mut order = Vec::new();
    for id in &definition.steps {
        let wrapper = steps
            .get(id)
            .context("Missing review workflow wrapper")?
            .clone();
        if wrapper.kind != "review_workflow" {
            order.push(id.clone());
            continue;
        }
        if id.is_empty()
            || matches!(id.as_str(), "previous" | "session")
            || id.len() > 16
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            || wrapper.command.is_some()
            || wrapper.review.is_some()
            || !wrapper.tools.as_deref().unwrap_or(&[]).is_empty()
            || !matches!(wrapper.verification, Some(config::Verify::None))
            || !wrapper.deviations.is_empty()
            || !wrapper.outputs.required.is_empty()
        {
            bail!("review_workflow requires a nonreserved 1..16 byte namespace, no tools/command/review/deviations/output overrides, and verification: type: none");
        }
        let child_id = wrapper
            .workflow
            .as_deref()
            .context("review_workflow requires workflow: ID")?;
        let child =
            config::load_workflow_inner(root, child_id, ancestry, config::WorkflowUse::Root)?;
        if child.steps.len() > 16 {
            bail!("Sequential review imports support at most sixteen expanded steps");
        }
        let mut chain = Vec::new();
        let mut visited = BTreeSet::new();
        let mut reports = BTreeSet::new();
        let mut next = Some(child.definition.start.clone());
        while let Some(current) = next {
            let step = child
                .steps
                .get(&current)
                .context("Missing review child step")?;
            if !visited.insert(current.clone())
                || !matches!(step.kind.as_str(), "parallel_review" | "human")
                || step
                    .review
                    .as_ref()
                    .is_some_and(|review| review.tasks.iter().any(|task| task.agent.is_some()))
                || step.command.is_some()
                || !step.deviations.is_empty()
                || (step.kind == "human" && !step.outputs.required.is_empty())
                || !step.tools.as_deref().unwrap_or(&[]).is_empty()
                || !matches!(step.verification, Some(config::Verify::None))
            {
                bail!("Sequential review children must be an acyclic chain of tool-free parallel_review/human steps; human gates cannot declare outputs");
            }
            for input in &step.inputs.from {
                if chain.is_empty()
                    || input.source == "session"
                    || (input.source != "previous" && !chain.contains(&input.source))
                {
                    bail!("Review child inputs may select only earlier steps in their chain");
                }
            }
            if step
                .inputs
                .required
                .iter()
                .any(|name| !reports.contains(name))
            {
                bail!("Review child required inputs must be reports from earlier steps in their chain");
            }
            reports.extend(step.outputs.required.iter().cloned());
            chain.push(current);
            next = step.transitions.success.clone();
        }
        if chain.len() != child.steps.len() {
            bail!("Sequential review children cannot contain unreachable steps");
        }
        if chain
            .last()
            .is_none_or(|last| child.steps[last].kind != "parallel_review")
        {
            bail!("Sequential review children must end with a parallel_review report group");
        }
        let policy = config::render_includes(&wrapper.prompt, root, folder)?;
        let mut names = BTreeMap::new();
        for name in &chain {
            let expanded = format!("{id}--{name}");
            if expanded.len() > 64
                || !expanded
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            {
                bail!("Expanded review step IDs must fit 64 ASCII alphanumeric/-/_ bytes");
            }
            if steps.contains_key(&expanded) {
                bail!("Expanded review step ID collision: {expanded}");
            }
            names.insert(name.clone(), expanded);
        }
        let entry = names[&chain[0]].clone();
        let exit = names[chain.last().context("Empty review workflow")?].clone();
        for (index, name) in chain.iter().enumerate() {
            let mut step = child.steps[name].clone();
            step.id = names[name].clone();
            let child_policy = config::render_includes(&step.prompt, root, &child.folder)?;
            step.prompt = config::render_includes(
                &format!("Sequential review workflow: {child_id}\nParent instructions:\n{policy}\nChild instructions:\n{child_policy}"), root, &child.folder)?;
            step.model = step.model.or_else(|| wrapper.model.clone());
            if let Some(review) = step.review.as_mut() {
                for task in &mut review.tasks {
                    task.output = format!("{id}/{}", task.output);
                }
                review.validate()?;
            }
            for output in &mut step.outputs.required {
                *output = format!("{id}/{output}");
            }
            for input in &mut step.inputs.required {
                *input = format!("{id}/{input}");
            }
            for input in &mut step.inputs.from {
                if input.source != "previous" {
                    input.source = names[&input.source].clone();
                }
            }
            if index == 0 {
                step.inputs = wrapper.inputs.clone();
            }
            step.transitions.success = match &step.transitions.success {
                Some(target) => Some(
                    names
                        .get(target)
                        .context("Missing child transition target")?
                        .clone(),
                ),
                None => wrapper.transitions.success.clone(),
            };
            order.push(step.id.clone());
            steps.insert(step.id.clone(), step);
        }
        steps.remove(id);
        aliases.insert(id.clone(), (entry, exit));
        if steps.len() > 16 {
            bail!(
                "Workflows using sequential review imports support at most sixteen expanded steps"
            );
        }
    }
    if let Some((entry, _)) = aliases.get(&definition.start) {
        definition.start = entry.clone();
    }
    for step in steps.values_mut() {
        if let Some(target) = &mut step.transitions.success {
            if let Some((entry, _)) = aliases.get(target) {
                *target = entry.clone();
            }
        }
        for deviation in &mut step.deviations {
            if let Some(target) = &mut deviation.target {
                if let Some((entry, _)) = aliases.get(target) {
                    *target = entry.clone();
                }
            }
        }
        for input in &mut step.inputs.from {
            if let Some((_, exit)) = aliases.get(&input.source) {
                input.source = exit.clone();
            }
        }
    }
    definition.steps = order;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine::Engine, provider::Script};
    use serde_json::{json, Value};
    use std::{
        fs,
        sync::{Arc, Mutex},
    };

    fn group(id: &str) -> Value {
        json!({"id":id,"kind":"parallel_review","tools":[],"verification":{"type":"none"},
        "review":{"tasks":[
            {"id":"a","prompt":"Review supplied evidence","output":format!("{id}-a.md")},
            {"id":"b","prompt":"Review supplied evidence","output":format!("{id}-b.md")}
        ]}})
    }
    fn wrapper(id: &str, child: &str) -> Value {
        json!({"id":id,"kind":"review_workflow","workflow":child,"tools":[],"verification":{"type":"none"}})
    }
    fn workflow(root: &Path, id: &str, steps: &[(&str, Value, &str)]) {
        let folder = root.join("workflows").join(id);
        fs::create_dir_all(&folder).unwrap();
        let names: Vec<_> = steps.iter().map(|(name, _, _)| *name).collect();
        fs::write(
            folder.join("workflow.yaml"),
            serde_yaml::to_string(
                &json!({"id":id,"title":"Review fixture","start":names[0],"steps":names}),
            )
            .unwrap(),
        )
        .unwrap();
        for (name, header, prompt) in steps {
            fs::write(
                folder.join(format!("{name}.md")),
                format!(
                    "---\n{}---\n{prompt}",
                    serde_yaml::to_string(header).unwrap()
                ),
            )
            .unwrap();
        }
    }
    fn fixture() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::write(
            root.path().join("greenlight.yaml"),
            "provider:\n  model: fixture\n  pricing_discovery: false\n",
        )
        .unwrap();
        fs::write(root.path().join("source.txt"), "source evidence").unwrap();
        let mut scan = group("scan");
        scan["transitions"] = json!({"success":"assess"});
        scan["review"]["files"] = json!(["source.txt"]);
        let mut assess = group("assess");
        assess["inputs"] =
            json!({"from":[{"source":"scan","select":"required"}],"required":["scan-a.md"]});
        workflow(
            root.path(),
            "child",
            &[
                ("scan", scan, "{{ include \"policy.md\" }}"),
                ("assess", assess, "Assess the earlier reports"),
            ],
        );
        fs::write(
            root.path().join("workflows/child/policy.md"),
            "CHILD_POLICY",
        )
        .unwrap();
        workflow(
            root.path(),
            "demo",
            &[(
                "audit",
                wrapper("audit", "child"),
                "Parent review instructions",
            )],
        );
        root
    }
    fn script(engine: &mut Engine, responses: Vec<Result<&str, &str>>) -> Arc<Mutex<Script>> {
        let script = Arc::new(Mutex::new(Script {
            responses: responses
                .into_iter()
                .map(|r| r.map(str::to_owned).map_err(str::to_owned))
                .collect(),
            ..Default::default()
        }));
        engine.provider.script = Some(script.clone());
        script
    }

    fn gated_fixture() -> tempfile::TempDir {
        let root = fixture();
        let mut scan = group("scan");
        scan["transitions"] = json!({"success":"approve"});
        let gate = json!({"id":"approve","kind":"human","tools":[],"verification":{"type":"none"},
            "inputs":{"from":[{"source":"scan","select":"required"}],"required":["scan-a.md"]},
            "transitions":{"success":"assess"}});
        let mut assess = group("assess");
        assess["inputs"] =
            json!({"from":[{"source":"scan","select":"required"}],"required":["scan-a.md"]});
        workflow(
            root.path(),
            "child",
            &[
                ("scan", scan, "Scan"),
                ("approve", gate, "{{ include \"approval.md\" }}"),
                ("assess", assess, "Assess the approved reports"),
            ],
        );
        fs::write(
            root.path().join("workflows/child/approval.md"),
            "CHILD_APPROVAL_POLICY",
        )
        .unwrap();
        root
    }

    fn human_run(mut engine: Engine, session: &str) -> crate::tui_actions::Runner {
        let (sent, prompts) = std::sync::mpsc::channel();
        let (answers, received) = std::sync::mpsc::channel();
        let (finished_tx, finished) = std::sync::mpsc::channel();
        let cancel_retry = engine.provider.retry_cancel.clone();
        engine.tools.stop = cancel_retry.clone();
        engine.tools.use_tui(sent, received);
        let session_id = session.to_owned();
        let worker_session = session.to_owned();
        std::thread::spawn(move || {
            let result = tokio::runtime::Runtime::new().unwrap().block_on(engine.run(
                &worker_session,
                None,
                None,
            ));
            let _ = finished_tx.send(result.map_err(crate::tui_actions::RunnerError::from));
        });
        crate::tui_actions::Runner {
            workspace_outcome: None,
            tool_rerun: false,
            live: None,
            cancel_retry: Some(cancel_retry),
            session_id: Some(session_id),
            prompts,
            finished,
            answers,
        }
    }

    #[test]
    fn imported_human_gate_declines_then_reviews_again_without_replaying_scan() {
        use std::time::Duration;
        let root = gated_fixture();
        let wf = config::load_workflow(root.path(), "demo").unwrap();
        assert_eq!(
            wf.definition.steps,
            ["audit--scan", "audit--approve", "audit--assess"]
        );
        let mut engine = Engine::open(root.path()).unwrap();
        let s = engine
            .store
            .create("demo", "supervised review", &wf.definition.start)
            .unwrap();
        let calls = script(&mut engine, vec![Ok("scan-a"), Ok("scan-b")]);
        let store = crate::store::Store::open(root.path()).unwrap();
        let runner = human_run(engine, &s.id);
        let prompt = runner.prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        let origin = prompt.origin.as_ref().unwrap();
        assert_eq!(origin.session, s.id);
        assert_eq!(origin.branch, s.active_branch);
        assert_eq!(origin.step, "audit--approve");
        assert_eq!(origin.attempt, prompt.review.as_ref().unwrap().attempt);
        assert!(matches!(
            prompt.mode,
            crate::approval_prompt::ApprovalMode::Human
        ));
        let review = prompt.review.as_ref().unwrap();
        assert_eq!(review.step, "audit--approve");
        assert!(review.question.contains("CHILD_APPROVAL_POLICY"));
        assert_eq!(review.documents[0].name, "audit/scan-a.md");
        assert_eq!(review.documents[0].content, "scan-a");
        assert_eq!(calls.lock().unwrap().requests.len(), 2);
        runner.answers.send(prompt.reply("n")).unwrap();
        runner
            .finished
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        let state = store.session(&s.id).unwrap();
        assert_eq!(state.status, "blocked");
        assert_eq!(state.current_step, "audit--approve");
        assert!(!store
            .history(&s)
            .unwrap()
            .iter()
            .any(|e| e.2 == "human.approved"));
        assert_eq!(store.artifacts(&s, "session").unwrap().len(), 2);
        let mut engine = Engine::open(root.path()).unwrap();
        let retried = script(&mut engine, vec![Ok("assessment-a"), Ok("assessment-b")]);
        let runner = human_run(engine, &s.id);
        let prompt = runner.prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(prompt.review.as_ref().unwrap().step, "audit--approve");
        assert!(retried.lock().unwrap().requests.is_empty());
        runner.answers.send(prompt.reply("y")).unwrap();
        runner
            .finished
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(store.session(&s.id).unwrap().status, "completed");
        assert_eq!(retried.lock().unwrap().requests.len(), 2);
        let history = store.history(&s).unwrap();
        assert_eq!(
            history
                .iter()
                .filter(|e| e.1 == "audit--scan" && e.2 == "step.completed")
                .count(),
            1
        );
        let manifest = history
            .iter()
            .find(|e| e.1 == "audit--assess" && e.2 == "context.inputs")
            .unwrap();
        let manifest: crate::input_pins::InputManifest = serde_json::from_str(&manifest.3).unwrap();
        assert_eq!(manifest.approval_events.len(), 1);
        assert!(history.iter().any(|e| e.0 == manifest.approval_events[0]
            && e.1 == "audit--approve"
            && e.2 == "human.approved"));
    }

    #[test]
    fn imported_human_gate_refuses_stale_report_versions_before_followup_dispatch() {
        use std::time::Duration;
        let root = gated_fixture();
        let wf = config::load_workflow(root.path(), "demo").unwrap();
        let mut engine = Engine::open(root.path()).unwrap();
        let s = engine
            .store
            .create("demo", "review versions", &wf.definition.start)
            .unwrap();
        let calls = script(&mut engine, vec![Ok("original-a"), Ok("original-b")]);
        let store = crate::store::Store::open(root.path()).unwrap();
        let runner = human_run(engine, &s.id);
        let shown = runner.prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            shown.review.as_ref().unwrap().documents[0].content,
            "original-a"
        );
        store
            .add_artifact(&s, "audit--scan", "audit/scan-a.md", "REVISED_REPORT")
            .unwrap();
        runner.answers.send(shown.reply("y")).unwrap();
        runner
            .finished
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(store.session(&s.id).unwrap().current_step, "audit--approve");
        assert_eq!(calls.lock().unwrap().requests.len(), 2);
        assert!(!store
            .history(&s)
            .unwrap()
            .iter()
            .any(|e| e.2 == "human.approved"));
        let mut engine = Engine::open(root.path()).unwrap();
        let calls = script(&mut engine, vec![Ok("a"), Ok("b")]);
        let runner = human_run(engine, &s.id);
        let shown = runner.prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            shown.review.as_ref().unwrap().documents[0].content,
            "REVISED_REPORT"
        );
        runner.answers.send(shown.reply("y")).unwrap();
        runner
            .finished
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(store.session(&s.id).unwrap().status, "completed");
        let calls = calls.lock().unwrap();
        assert_eq!(calls.requests.len(), 2);
        let packet: Value =
            serde_json::from_str(calls.requests[0][1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(packet["artifacts"][0]["content"], "REVISED_REPORT");
    }

    #[test]
    fn imported_human_gate_holds_parent_ownership_and_stop_requires_a_fresh_decision() {
        use std::{sync::atomic::Ordering, time::Duration};
        let root = gated_fixture();
        let wf = config::load_workflow(root.path(), "demo").unwrap();
        let mut engine = Engine::open(root.path()).unwrap();
        let s = engine
            .store
            .create("demo", "stop at gate", &wf.definition.start)
            .unwrap();
        let calls = script(&mut engine, vec![Ok("a"), Ok("b")]);
        let store = crate::store::Store::open(root.path()).unwrap();
        let runner = human_run(engine, &s.id);
        let prompt = runner.prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        let other = store
            .create("demo", "other execution", &wf.definition.start)
            .unwrap();
        assert!(store
            .claim_tool_execution(&other.id, &other.active_branch)
            .is_err());
        runner
            .cancel_retry
            .as_ref()
            .unwrap()
            .store(true, Ordering::SeqCst);
        runner
            .finished
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(calls.lock().unwrap().requests.len(), 2);
        assert_eq!(store.session(&s.id).unwrap().current_step, "audit--approve");
        assert!(store.pending_continuation(&s, false).unwrap().is_none());
        assert!(!store
            .history(&s)
            .unwrap()
            .iter()
            .any(|e| matches!(e.2.as_str(), "human.approved" | "human.declined")));
        // A late answer from the stopped foreground cannot become a new decision.
        let _ = runner.answers.send(prompt.reply("y"));
        let mut engine = Engine::open(root.path()).unwrap();
        let calls = script(&mut engine, vec![Ok("c"), Ok("d")]);
        let fresh = human_run(engine, &s.id);
        let prompt = fresh.prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(calls.lock().unwrap().requests.is_empty());
        fresh.answers.send(prompt.reply("y")).unwrap();
        fresh
            .finished
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(store.session(&s.id).unwrap().status, "completed");
    }

    #[test]
    fn imported_human_gates_cannot_produce_reports_or_replace_the_final_report_group() {
        let root = gated_fixture();
        let path = root.path().join("workflows/child/approve.md");
        let original = fs::read_to_string(&path).unwrap();
        for (old, new) in [
            ("tools: []", "tools: [write]"),
            ("kind: human", "kind: human\ncommand: echo forbidden"),
            (
                "kind: human",
                "kind: human\noutputs:\n  required: [extra.md]",
            ),
        ] {
            fs::write(&path, original.replace(old, new)).unwrap();
            assert!(config::load_workflow(root.path(), "demo").is_err(), "{new}");
        }
        fs::write(&path, &original).unwrap();
        let gate = json!({"id":"only","kind":"human","tools":[],"verification":{"type":"none"}});
        workflow(root.path(), "child", &[("only", gate, "No final reports")]);
        assert!(config::load_workflow(root.path(), "demo")
            .err()
            .unwrap()
            .to_string()
            .contains("end with"));
    }

    #[tokio::test]
    async fn sequential_reviews_pass_scoped_reports_and_return_to_the_parent() {
        let root = fixture();
        let mut prepare = group("prepare");
        prepare["transitions"] = json!({"success":"audit"});
        let mut audit = wrapper("audit", "child");
        audit["inputs"] = json!({"from":[{"source":"prepare","select":"required"}]});
        audit["transitions"] = json!({"success":"summarize"});
        let mut summarize = group("summarize");
        summarize["inputs"] = json!({"from":[{"source":"audit","select":"required"}]});
        workflow(
            root.path(),
            "demo",
            &[
                ("prepare", prepare, "Prepare evidence"),
                ("audit", audit, "{{ include \"policy.md\" }}"),
                ("summarize", summarize, "Summarize final reports"),
            ],
        );
        fs::write(
            root.path().join("workflows/demo/policy.md"),
            "PARENT_POLICY",
        )
        .unwrap();
        let wf = config::load_workflow(root.path(), "demo").unwrap();
        assert_eq!(
            wf.definition.steps,
            ["prepare", "audit--scan", "audit--assess", "summarize"]
        );
        assert_eq!(wf.steps["summarize"].inputs.from[0].source, "audit--assess");
        let mut engine = Engine::open(root.path()).unwrap();
        let s = engine
            .store
            .create("demo", "review source", &wf.definition.start)
            .unwrap();
        let calls = script(
            &mut engine,
            vec![
                Ok("evidence-a"),
                Ok("evidence-b"),
                Ok("scan-a"),
                Ok("scan-b"),
                Ok("assessment-a"),
                Ok("assessment-b"),
                Ok("summary-a"),
                Ok("summary-b"),
            ],
        );
        engine.run(&s.id, None, None).await.unwrap();
        assert_eq!(engine.store.session(&s.id).unwrap().status, "completed");
        let calls = calls.lock().unwrap();
        assert_eq!(calls.requests.len(), 8);
        let scan = &calls.requests[2];
        let packet: Value = serde_json::from_str(scan[1]["content"].as_str().unwrap()).unwrap();
        assert!(packet["group_prompt"]
            .as_str()
            .unwrap()
            .contains("PARENT_POLICY"));
        assert!(packet["group_prompt"]
            .as_str()
            .unwrap()
            .contains("CHILD_POLICY"));
        assert_eq!(packet["artifacts"][0]["content"], "evidence-a");
        assert_eq!(packet["files"][0]["content"], "source evidence");
        let packet: Value =
            serde_json::from_str(calls.requests[4][1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(packet["artifacts"][0]["name"], "audit/scan-a.md");
        assert!(packet["files"].as_array().unwrap().is_empty());
        let packet: Value =
            serde_json::from_str(calls.requests[6][1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(packet["artifacts"][0]["name"], "audit/assess-a.md");
        assert_eq!(engine.store.artifacts(&s, "session").unwrap().len(), 8);
        let completed: Vec<_> = engine
            .store
            .history(&s)
            .unwrap()
            .into_iter()
            .filter(|e| e.2 == "step.completed")
            .map(|e| e.1)
            .collect();
        assert_eq!(completed, wf.definition.steps);
        let sessions: i64 = engine
            .store
            .db
            .query_row("SELECT count(*) FROM sessions", [], |r| r.get(0))
            .unwrap();
        assert_eq!(sessions, 1);
        assert_eq!(
            engine
                .store
                .usage_report(&s, crate::usage::Scope::Session)
                .unwrap()
                .totals
                .requests,
            8
        );
        assert_eq!(
            fs::read_to_string(root.path().join("source.txt")).unwrap(),
            "source evidence"
        );
    }

    #[tokio::test]
    async fn sequential_resume_retains_prior_groups_and_refuses_changed_child_policy() {
        let root = fixture();
        let wf = config::load_workflow(root.path(), "demo").unwrap();
        let mut engine = Engine::open(root.path()).unwrap();
        let s = engine
            .store
            .create("demo", "review source", &wf.definition.start)
            .unwrap();
        let calls = script(
            &mut engine,
            vec![
                Ok("scan-a"),
                Ok("scan-b"),
                Ok("saved assessment"),
                Err("provider unavailable"),
            ],
        );
        engine.run(&s.id, None, None).await.unwrap();
        assert_eq!(engine.store.session(&s.id).unwrap().status, "blocked");
        assert_eq!(calls.lock().unwrap().requests.len(), 4);
        let cp = engine
            .store
            .pending_continuation(&s, false)
            .unwrap()
            .unwrap();
        assert_eq!(cp.step, "audit--assess");
        assert_eq!(engine.store.artifacts(&s, "session").unwrap().len(), 2);
        let mut engine = Engine::open(root.path()).unwrap();
        let retried = script(&mut engine, vec![Ok("retried assessment")]);
        let policy = root.path().join("workflows/child/policy.md");
        fs::write(&policy, "CHANGED_POLICY").unwrap();
        assert!(engine.resume_saved(&s.id).await.is_err());
        assert!(retried.lock().unwrap().requests.is_empty());
        fs::write(policy, "CHILD_POLICY").unwrap();
        engine.resume_saved(&s.id).await.unwrap();
        assert_eq!(retried.lock().unwrap().requests.len(), 1);
        assert_eq!(engine.store.session(&s.id).unwrap().status, "completed");
        assert_eq!(engine.store.artifacts(&s, "session").unwrap().len(), 4);
        assert_eq!(
            engine
                .store
                .history(&s)
                .unwrap()
                .iter()
                .filter(|e| e.2 == "step.completed" && e.1 == "audit--scan")
                .count(),
            1
        );
    }

    #[tokio::test]
    async fn nested_sequential_reviews_preserve_chain_inputs_and_namespaces() {
        let root = fixture();
        workflow(
            root.path(),
            "middle",
            &[("inner", wrapper("inner", "child"), "Middle instructions")],
        );
        workflow(
            root.path(),
            "demo",
            &[("outer", wrapper("outer", "middle"), "Outer instructions")],
        );
        let wf = config::load_workflow(root.path(), "demo").unwrap();
        assert_eq!(wf.definition.start, "outer--inner--scan");
        assert_eq!(
            wf.steps["outer--inner--assess"].inputs.from[0].source,
            "outer--inner--scan"
        );
        assert_eq!(
            wf.steps["outer--inner--assess"].inputs.required,
            ["outer/inner/scan-a.md"]
        );
        let mut engine = Engine::open(root.path()).unwrap();
        let s = engine
            .store
            .create("demo", "nested review", &wf.definition.start)
            .unwrap();
        let calls = script(&mut engine, vec![Ok("a"), Ok("b"), Ok("c"), Ok("d")]);
        engine.run(&s.id, None, None).await.unwrap();
        assert_eq!(engine.store.session(&s.id).unwrap().status, "completed");
        let requests = calls.lock().unwrap();
        assert_eq!(requests.requests.len(), 4);
        let packet: Value =
            serde_json::from_str(requests.requests[2][1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(packet["artifacts"][0]["name"], "outer/inner/scan-a.md");
        let prompt = packet["group_prompt"].as_str().unwrap();
        assert!(prompt.contains("Outer instructions") && prompt.contains("Middle instructions"));
    }

    #[tokio::test]
    async fn sequential_wrappers_compose_parallel_imports_and_export_to_the_next_wrapper() {
        let root = fixture();
        let mut leaf = group("leaf");
        leaf["review"]["files"] = json!(["source.txt"]);
        workflow(root.path(), "leaf", &[("leaf", leaf, "Leaf policy")]);
        let mut scan = group("scan");
        scan["review"] = json!({"children":[{"workflow":"leaf","namespace":"checks"}]});
        scan["transitions"] = json!({"success":"assess"});
        let mut assess = group("assess");
        assess["inputs"] = json!({"from":[{"source":"previous","select":"required"}],"required":["checks/leaf-a.md"]});
        workflow(
            root.path(),
            "child",
            &[("scan", scan, "Scan"), ("assess", assess, "Assess")],
        );
        let mut first = wrapper("first", "child");
        first["transitions"] = json!({"success":"second"});
        let mut second = wrapper("second", "child");
        second["inputs"] = json!({"from":[{"source":"first","select":"required"}]});
        workflow(
            root.path(),
            "demo",
            &[("first", first, "First"), ("second", second, "Second")],
        );
        let wf = config::load_workflow(root.path(), "demo").unwrap();
        let mut engine = Engine::open(root.path()).unwrap();
        let s = engine
            .store
            .create("demo", "composed reviews", &wf.definition.start)
            .unwrap();
        let calls = script(
            &mut engine,
            vec![
                Ok("a"),
                Ok("b"),
                Ok("c"),
                Ok("d"),
                Ok("e"),
                Ok("f"),
                Ok("g"),
                Ok("h"),
            ],
        );
        engine.run(&s.id, None, None).await.unwrap();
        assert_eq!(engine.store.session(&s.id).unwrap().status, "completed");
        let calls = calls.lock().unwrap();
        assert_eq!(calls.requests.len(), 8);
        for (request, artifact) in [
            (2, "first/checks/leaf-a.md"),
            (4, "first/assess-a.md"),
            (6, "second/checks/leaf-a.md"),
        ] {
            let packet: Value =
                serde_json::from_str(calls.requests[request][1]["content"].as_str().unwrap())
                    .unwrap();
            assert_eq!(packet["artifacts"][0]["name"], artifact);
        }
        let packet: Value =
            serde_json::from_str(calls.requests[4][1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(packet["files"][0]["content"], "source evidence");
    }

    #[tokio::test]
    async fn sequential_review_entry_preserves_human_input_version_gates() {
        let root = fixture();
        let gate = json!({"id":"approve","kind":"human","inputs":{"required":["plan.md"]},"verification":{"type":"none"},"transitions":{"success":"audit"}});
        let mut audit = wrapper("audit", "child");
        audit["inputs"] = json!({"required":["plan.md"]});
        workflow(
            root.path(),
            "demo",
            &[
                ("approve", gate, "Review plan"),
                ("audit", audit, "Review the approved plan"),
            ],
        );
        let wf = config::load_workflow(root.path(), "demo").unwrap();
        assert_eq!(
            wf.steps["approve"].transitions.success.as_deref(),
            Some("audit--scan")
        );
        let mut engine = Engine::open(root.path()).unwrap();
        // Starting downstream cannot bypass the upstream approval requirement.
        let s = engine
            .store
            .create("demo", "approved evidence", "audit--scan")
            .unwrap();
        engine
            .store
            .add_artifact(&s, "plan", "plan.md", "original")
            .unwrap();
        let calls = script(&mut engine, vec![Ok("a"), Ok("b"), Ok("c"), Ok("d")]);
        engine.run(&s.id, None, None).await.unwrap();
        assert!(calls.lock().unwrap().requests.is_empty());
        for revision in 0..2 {
            let inputs = engine.store.artifacts(&s, "plan").unwrap();
            engine
                .store
                .begin_attempt(&s, "approve", "fixture", "fixture")
                .unwrap();
            let manifest = engine
                .store
                .record_input_manifest(&s, "approve", &inputs)
                .unwrap();
            engine
                .store
                .approve_inputs(&s, "approve", manifest, &inputs, || {
                    engine.store.artifacts(&s, "plan")
                })
                .unwrap();
            engine
                .store
                .event(&s, Some("approve"), "step.completed", "")
                .unwrap();
            if revision == 0 {
                engine
                    .store
                    .add_artifact(&s, "plan", "plan.md", "changed")
                    .unwrap();
                engine.run(&s.id, None, None).await.unwrap();
                assert!(calls.lock().unwrap().requests.is_empty());
                assert_eq!(engine.store.session(&s.id).unwrap().status, "blocked");
            }
        }
        engine.run(&s.id, None, None).await.unwrap();
        assert_eq!(engine.store.session(&s.id).unwrap().status, "completed");
        assert_eq!(calls.lock().unwrap().requests.len(), 4);
        let packet: Value = serde_json::from_str(
            calls.lock().unwrap().requests[0][1]["content"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(packet["artifacts"][0]["content"], "changed");
    }

    #[test]
    fn sequential_review_rejects_ambiguous_authority_and_graphs() {
        let root = fixture();
        let original = fs::read_to_string(root.path().join("workflows/child/scan.md")).unwrap();
        for (old, new) in [
            ("kind: parallel_review", "kind: agent"),
            (
                "kind: parallel_review",
                "kind: parallel_review\ncommand: echo forbidden",
            ),
            ("tools: []", "tools: [write]"),
            ("success: assess", "success: scan"),
        ] {
            fs::write(
                root.path().join("workflows/child/scan.md"),
                original.replace(old, new),
            )
            .unwrap();
            assert!(config::load_workflow(root.path(), "demo").is_err(), "{new}");
        }
        fs::write(root.path().join("workflows/child/scan.md"), &original).unwrap();
        let mut scan = group("scan");
        scan["transitions"] = json!({"success":"assess"});
        for inputs in [
            json!({"from":[{"source":"session"}]}),
            json!({"from":[{"source":"assess"}]}),
            json!({"required":["hidden.md"]}),
        ] {
            let mut assess = group("assess");
            assess["inputs"] = inputs;
            workflow(
                root.path(),
                "child",
                &[("scan", scan.clone(), "Scan"), ("assess", assess, "Assess")],
            );
            assert!(config::load_workflow(root.path(), "demo").is_err());
        }
        workflow(
            root.path(),
            "child",
            &[
                ("scan", group("scan"), "Scan"),
                ("assess", group("assess"), "Unreachable"),
            ],
        );
        assert!(config::load_workflow(root.path(), "demo")
            .err()
            .unwrap()
            .to_string()
            .contains("unreachable"));
    }

    #[test]
    fn sequential_review_rejects_invalid_wrappers_cycles_collisions_and_growth() {
        let root = fixture();
        for (field, value) in [
            ("command", json!("echo forbidden")),
            ("tools", json!(["write"])),
            ("verification", json!({"type":"human"})),
            ("outputs", json!({"required":["extra.md"]})),
            ("deviations", json!([{"id":"skip","action":"pause"}])),
            ("review", json!({"tasks":[]})),
            ("workflow", Value::Null),
        ] {
            let mut header = wrapper("audit", "child");
            header[field] = value;
            workflow(root.path(), "demo", &[("audit", header, "Parent")]);
            assert!(
                config::load_workflow(root.path(), "demo").is_err(),
                "{field}"
            );
        }
        for id in ["previous", "session", "this-name-is-too-long", "é"] {
            workflow(
                root.path(),
                "demo",
                &[(id, wrapper(id, "child"), "Invalid namespace")],
            );
            assert!(config::load_workflow(root.path(), "demo").is_err(), "{id}");
        }
        workflow(
            root.path(),
            "demo",
            &[("audit", wrapper("audit", "demo"), "Cycle")],
        );
        assert!(config::load_workflow(root.path(), "demo")
            .err()
            .unwrap()
            .to_string()
            .contains("cycle"));
        workflow(
            root.path(),
            "demo",
            &[
                ("audit", wrapper("audit", "child"), "Parent"),
                ("audit--scan", group("audit--scan"), "Collision"),
            ],
        );
        assert!(config::load_workflow(root.path(), "demo")
            .err()
            .unwrap()
            .to_string()
            .contains("collision"));
        for (id, child) in [
            ("demo", "one"),
            ("one", "two"),
            ("two", "three"),
            ("three", "child"),
        ] {
            workflow(
                root.path(),
                id,
                &[("nested", wrapper("nested", child), "Nested")],
            );
        }
        assert!(config::load_workflow(root.path(), "demo")
            .err()
            .unwrap()
            .to_string()
            .contains("nesting"));
        let headers: Vec<_> = (0..9)
            .map(|i| {
                let id = format!("step{i}");
                let mut g = group(&id);
                if i < 8 {
                    g["transitions"] = json!({"success":format!("step{}",i+1)});
                }
                (id, g)
            })
            .collect();
        let steps: Vec<_> = headers
            .iter()
            .map(|(id, g)| (id.as_str(), g.clone(), "Review"))
            .collect();
        workflow(root.path(), "child", &steps);
        let mut first = wrapper("first", "child");
        first["transitions"] = json!({"success":"second"});
        workflow(
            root.path(),
            "demo",
            &[
                ("first", first, "First"),
                ("second", wrapper("second", "child"), "Second"),
            ],
        );
        assert!(config::load_workflow(root.path(), "demo")
            .err()
            .unwrap()
            .to_string()
            .contains("sixteen"));
    }
}
