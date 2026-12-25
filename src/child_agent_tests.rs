//! Executable-child acceptance using real native reads and synthetic model replies.
use super::*;

fn declare_agents(root: &Path, both: bool) {
    let path = root.join("workflows/demo/review.md");
    let source = fs::read_to_string(&path).unwrap();
    let (header, body) = crate::config::frontmatter(&source).unwrap();
    let mut header: Value = serde_yaml::from_str(header).unwrap();
    header["review"]["files"] = json!([]); // The marker must arrive through a real read.
    for (i, task) in header["review"]["tasks"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        if i == 0 || both {
            task["agent"] = json!({"tools":["read"]});
        }
    }
    fs::write(
        path,
        format!(
            "---\n{}---\n{body}",
            serde_yaml::to_string(&header).unwrap()
        ),
    )
    .unwrap();
}
fn respond(messages: &[Value]) -> std::result::Result<String, String> {
    if messages[0]["content"] == SYSTEM {
        return Ok("SIBLING_REPORT".into());
    }
    if messages[0]["content"] != crate::child_agent::SYSTEM {
        let context = messages[1]["content"].as_str().unwrap();
        assert!(context.contains("CHILD_REPORT"));
        assert!(context.contains("SIBLING_REPORT"));
        return Ok("action: finish\nsummary: Parent consumed both reports".into());
    }
    let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
    match messages.len() {
        2 => Ok("action: tool\ntool: read\npath: source.txt".into()),
        4 => {
            let result = messages[3]["content"].as_str().unwrap();
            assert!(result.contains("frozen source") || result.contains("read failed:"));
            Ok(format!(
                "action: artifact\nname: {}\ncontent: |\n  CHILD_REPORT: {result:?}",
                packet["output"].as_str().unwrap()
            ))
        }
        6 => Ok("action: finish\nsummary: Report returned".into()),
        _ => panic!("Unexpected child conversation: {messages:?}"),
    }
}
#[tokio::test]
async fn child_reads_actual_project_returns_report_and_parent_consumes_it() {
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), false);
    fs::write(
        root.path().join("workflows/demo/workflow.yaml"),
        "id: demo\ntitle: Child acceptance\nstart: review\nsteps: [review, consume]\n",
    )
    .unwrap();
    let review = root.path().join("workflows/demo/review.md");
    fs::write(
        &review,
        fs::read_to_string(&review)
            .unwrap()
            .replace("tools: []", "tools: []\ntransitions:\n  success: consume"),
    )
    .unwrap();
    fs::write(root.path().join("workflows/demo/consume.md"), "---\nid: consume\nkind: agent\ntools: []\ninputs:\n  required: [correctness.md, risks.md]\n  from:\n    - source: previous\nverification:\n  type: none\n---\nConsume the returned reports.\n").unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(respond);
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(done.current_step, "consume");
    let reports = engine.store.artifacts(&done, "review").unwrap();
    assert_eq!(reports.len(), 2);
    assert!(reports
        .iter()
        .any(|a| a.name == "correctness.md" && a.content.contains("frozen source")));
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
    assert_eq!(calls.lock().unwrap().requests.len(), 5);
    assert_eq!(
        engine
            .store
            .usage_report(&done, Scope::Session)
            .unwrap()
            .totals
            .requests,
        5
    );
    let history = engine.store.history(&done).unwrap();
    assert_eq!(
        history
            .iter()
            .filter(|e| e.2 == "parallel.child-tool-requested")
            .count(),
        1
    );
    assert!(!history.iter().any(|e| e.2 == "file.changed"));
}
#[tokio::test]
async fn reopening_child_retains_read_result_and_sibling_without_repeating_either() {
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), false);
    fn fail_after_read(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] == SYSTEM || messages.len() == 2 {
            respond(messages)
        } else {
            Err("fixture transport failure".into())
        }
    }
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(fail_after_read);
    engine.run(&s.id, None, None).await.unwrap();
    let blocked = engine.store.session(&s.id).unwrap();
    assert_eq!(blocked.status, "blocked");
    let cp = engine
        .store
        .pending_continuation(&blocked, false)
        .unwrap()
        .unwrap();
    assert_eq!(cp.schema_version, 5);
    let Frame::ParallelReview { jobs, .. } = &cp.frame else {
        panic!("missing children")
    };
    assert!(jobs[0].messages[3]["content"]
        .as_str()
        .unwrap()
        .contains("frozen source"));
    assert!(jobs[0].agent.as_ref().unwrap().pending.is_none());
    assert_eq!(jobs[1].report.as_deref(), Some("SIBLING_REPORT"));
    let mut reopened = Engine::open(root.path()).unwrap();
    let calls = script(&mut reopened, vec![]);
    calls.lock().unwrap().responder = Some(respond);
    fs::write(root.path().join("source.txt"), "drift").unwrap();
    assert!(reopened.resume_saved(&s.id).await.is_err());
    assert!(calls.lock().unwrap().requests.is_empty());
    fs::write(root.path().join("source.txt"), "frozen source").unwrap();
    reopened.resume_saved(&s.id).await.unwrap();
    let done = reopened.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
    assert_eq!(
        reopened
            .store
            .history(&done)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "parallel.child-tool-requested")
            .count(),
        1
    );
}
#[tokio::test]
async fn two_child_permission_waits_route_reverse_decisions_without_leaking_grants() {
    use std::{sync::mpsc, time::Duration};
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), true);
    engine.tools.policies.read = "ask".into();
    let (requests, prompts) = mpsc::channel();
    let (answers, replies) = mpsc::channel();
    engine.tools.use_tui(requests, replies);
    let frontend = std::thread::spawn(move || {
        let first = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        let second = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_ne!(first.request_id, second.request_id);
        assert_ne!(
            first.origin.as_ref().unwrap().scope_id,
            second.origin.as_ref().unwrap().scope_id
        );
        assert_ne!(
            first.origin.as_ref().unwrap().child,
            second.origin.as_ref().unwrap().child
        );
        answers.send(second.reply("n")).unwrap();
        answers.send(first.reply("a")).unwrap();
        first.origin.unwrap().child.unwrap()
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(respond);
    engine.run(&s.id, None, None).await.unwrap();
    let approved = frontend.join().unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    let reports = engine.store.artifacts(&done, "review").unwrap();
    for report in reports {
        let success = report.content.contains("frozen source");
        assert_eq!(success, report.name == format!("{approved}.md"));
        assert_eq!(report.content.contains("denied"), !success);
    }
    assert_eq!(calls.lock().unwrap().requests.len(), 6);
}
#[tokio::test]
async fn stopping_one_child_expires_its_prompt_and_retains_sibling_report() {
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), true);
    engine.tools.policies.read = "ask".into();
    let (requests, prompts) = mpsc::channel();
    let (answers, replies) = mpsc::channel();
    engine.tools.use_tui(requests, replies);
    let path = root.path().to_owned();
    let session = s.id.clone();
    let frontend = std::thread::spawn(move || {
        let first = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        let second = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        let (cancelled, sibling) =
            if first.origin.as_ref().unwrap().child.as_deref() == Some("correctness") {
                (first, second)
            } else {
                (second, first)
            };
        let store = crate::store::Store::open(&path).unwrap();
        let s = store.session(&session).unwrap();
        let cp = store.pending_continuation(&s, false).unwrap().unwrap();
        store
            .request_reviewer_stop(&s, &cp.id, "correctness")
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while cancelled.live.is_pending() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(sibling.live.is_pending());
        answers.send(cancelled.reply("y")).unwrap(); // stale answer grants nothing
        answers.send(sibling.reply("y")).unwrap();
        (cancelled.request_id, cancelled.origin.unwrap().scope_id)
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(respond);
    engine.run(&s.id, None, None).await.unwrap();
    let old = frontend.join().unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    let cp = engine
        .store
        .pending_continuation(&paused, false)
        .unwrap()
        .unwrap();
    let Frame::ParallelReview { jobs, .. } = cp.frame else {
        panic!("missing children")
    };
    assert!(jobs[0].report.is_none());
    assert!(jobs[0].agent.as_ref().unwrap().pending.is_some());
    assert!(jobs[1].report.as_ref().unwrap().contains("frozen source"));
    assert!(engine
        .store
        .artifacts(&paused, "review")
        .unwrap()
        .is_empty());
    assert_eq!(calls.lock().unwrap().requests.len(), 4);
    let mut reopened = Engine::open(root.path()).unwrap();
    reopened.tools.policies.read = "ask".into();
    let (requests, prompts) = mpsc::channel();
    let (answers, replies) = mpsc::channel();
    reopened.tools.use_tui(requests, replies);
    let frontend = std::thread::spawn(move || {
        let prompt = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_ne!(prompt.request_id, old.0);
        assert_ne!(prompt.origin.as_ref().unwrap().scope_id, old.1);
        assert_eq!(
            prompt.origin.as_ref().unwrap().child.as_deref(),
            Some("correctness")
        );
        answers.send(prompt.reply("y")).unwrap();
    });
    let calls = script(&mut reopened, vec![]);
    calls.lock().unwrap().responder = Some(respond);
    reopened
        .resume_saved_reviewer(&s.id, &cp.id, "correctness")
        .await
        .unwrap();
    frontend.join().unwrap();
    assert_eq!(reopened.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 2); // saved read action, then report + finish
}
#[test]
fn child_profiles_reject_unsupported_authority_and_review_only_imports() {
    let (root, _, _) = fixture();
    declare_agents(root.path(), false);
    let path = root.path().join("workflows/demo/review.md");
    let valid = fs::read_to_string(&path).unwrap();
    let (header, body) = crate::config::frontmatter(&valid).unwrap();
    let header: Value = serde_yaml::from_str(header).unwrap();
    for tools in [
        json!(["write"]),
        json!(["shell"]),
        json!(["read", "read"]),
        json!([]),
    ] {
        let mut changed = header.clone();
        changed["review"]["tasks"][0]["agent"]["tools"] = tools;
        fs::write(
            &path,
            format!(
                "---\n{}---\n{body}",
                serde_yaml::to_string(&changed).unwrap()
            ),
        )
        .unwrap();
        let error = crate::config::load_workflow(root.path(), "demo")
            .err()
            .unwrap();
        assert!(format!("{error:#}")
            .contains("Inline child agents require tools: [read] or [read, write]"));
    }
    fs::write(&path, valid).unwrap();
    component(
        root.path(),
        "parent",
        &[],
        &[("demo", "child")],
        false,
        "Review only",
    );
    let error = crate::config::load_workflow(root.path(), "parent")
        .err()
        .unwrap();
    assert!(format!("{error:#}").contains("Review-only workflow imports"));
}

#[tokio::test]
async fn child_reads_cannot_escape_or_access_private_state() {
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), false);
    fn restricted_reads(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] == SYSTEM {
            return respond(messages);
        }
        Ok(match messages.len() {
            2 => "action: tool\ntool: read\npath: ../secret.txt",
            4 => "action: tool\ntool: read\npath: .greenlight/state/history.db",
            6 => "action: tool\ntool: read\npath: /etc/passwd",
            8 => "action: artifact\nname: correctness.md\ncontent: Read restrictions recorded",
            10 => "action: finish",
            _ => panic!("Unexpected read conversation"),
        }
        .into())
    }
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(restricted_reads);
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    let calls = calls.lock().unwrap();
    assert_eq!(calls.requests.len(), 6);
    let last = serde_json::to_string(
        calls
            .requests
            .iter()
            .find(|messages| {
                messages[0]["content"] == crate::child_agent::SYSTEM && messages.len() == 10
            })
            .unwrap(),
    )
    .unwrap();
    assert_eq!(last.matches("read failed:").count(), 3);
    assert!(!last.contains("root:x:"));
}
#[tokio::test]
async fn rejected_child_actions_never_dispatch_tools_or_publish_another_output() {
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), false);
    fn invalid_actions(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] == SYSTEM {
            return respond(messages);
        }
        Ok(match messages.len() {
            2 => "action: tool\ntool: write\npath: source.txt\ncontent: corrupted",
            4 => "action: tool\ntool: shell\ninput: touch corrupted",
            6 => "action: artifact\nname: sibling.md\ncontent: counterfeit",
            _ => panic!("Unexpected rejected action conversation"),
        }
        .into())
    }
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(invalid_actions);
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "blocked");
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
    assert!(!root.path().join("corrupted").exists());
    assert!(engine.store.artifacts(&done, "review").unwrap().is_empty());
    assert!(!engine
        .store
        .history(&done)
        .unwrap()
        .iter()
        .any(|e| e.2 == "parallel.child-tool-requested" || e.2 == "file.changed"));
}

#[tokio::test]
async fn parent_stop_expires_both_child_permission_waits_before_releasing_ownership() {
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), true);
    engine.tools.policies.read = "ask".into();
    let (requests, prompts) = mpsc::channel();
    let (answers, replies) = mpsc::channel();
    engine.tools.use_tui(requests, replies);
    let stop = engine.provider.retry_cancel.clone();
    let frontend = std::thread::spawn(move || {
        let first = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        let second = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        stop.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(5);
        while first.live.is_pending() || second.live.is_pending() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        answers.send(first.reply("y")).unwrap();
        answers.send(second.reply("y")).unwrap();
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(respond);
    engine.run(&s.id, None, None).await.unwrap();
    frontend.join().unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    assert!(engine
        .store
        .artifacts(&paused, "review")
        .unwrap()
        .is_empty());
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
    assert!(engine.store.steering(&paused).unwrap().is_none());
}
#[tokio::test]
async fn child_turns_consume_shared_budget_and_continue_after_increasing_it() {
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), false);
    engine.cfg.budgets.session.requests = Some(2);
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(respond);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
    assert!(engine
        .store
        .artifacts(&paused, "review")
        .unwrap()
        .is_empty());
    engine.cfg.budgets.session.requests = Some(4);
    engine.resume_saved(&s.id).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 4);
    assert_eq!(
        engine
            .store
            .usage_report(&done, Scope::Session)
            .unwrap()
            .totals
            .requests,
        4
    );
}
#[tokio::test]
async fn guidance_at_child_finish_requires_new_inference_instead_of_replaying_finish() {
    use std::{path::PathBuf, sync::OnceLock};
    static TARGET: OnceLock<Mutex<Option<(PathBuf, String)>>> = OnceLock::new();
    fn guided(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] == crate::child_agent::SYSTEM && messages.len() == 6 {
            let (root, id) = TARGET.get().unwrap().lock().unwrap().take().unwrap();
            let store = crate::store::Store::open(&root).unwrap();
            let s = store.session(&id).unwrap();
            let cp = store.pending_continuation(&s, false).unwrap().unwrap();
            store
                .queue_reviewer_guidance(
                    &root,
                    &s,
                    &cp.id,
                    "correctness",
                    "Revise with GUIDED_DETAIL",
                )
                .unwrap();
        }
        respond(messages)
    }
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), false);
    *TARGET.get_or_init(|| Mutex::new(None)).lock().unwrap() =
        Some((root.path().to_owned(), s.id.clone()));
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(guided);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let cp = engine
        .store
        .pending_continuation(&paused, false)
        .unwrap()
        .unwrap();
    assert_eq!(cp.schema_version, 5);
    let Frame::ParallelReview { jobs, .. } = &cp.frame else {
        panic!("missing children")
    };
    assert!(jobs[0].report.is_none());
    assert!(jobs[0].agent.as_ref().unwrap().pending.is_none());
    assert!(jobs[0].messages.last().unwrap()["content"]
        .as_str()
        .unwrap()
        .contains("GUIDED_DETAIL"));
    let mut reopened = Engine::open(root.path()).unwrap();
    let calls = script(
        &mut reopened,
        vec![
            Ok("action: artifact\nname: correctness.md\ncontent: Revised GUIDED_DETAIL"),
            Ok("action: finish"),
        ],
    );
    reopened.resume_saved(&s.id).await.unwrap();
    let done = reopened.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
    assert!(reopened
        .store
        .artifacts(&done, "review")
        .unwrap()
        .iter()
        .any(|a| a.content == "Revised GUIDED_DETAIL"));
}

fn reusable_child(root: &Path, both: bool) -> std::path::PathBuf {
    declare_agents(root, both);
    let path = root.join("workflows/demo/review.md");
    let text = fs::read_to_string(&path).unwrap();
    let (header, body) = crate::config::frontmatter(&text).unwrap();
    let mut header: Value = serde_yaml::from_str(header).unwrap();
    for (i, task) in header["review"]["tasks"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        if i == 0 || both {
            task["agent"] = json!({"workflow":"inspect"});
        }
    }
    fs::write(
        path,
        format!(
            "---\n{}---\n{body}",
            serde_yaml::to_string(&header).unwrap()
        ),
    )
    .unwrap();
    let child = root.join("workflows/inspect");
    fs::create_dir_all(&child).unwrap();
    fs::write(child.join("workflow.yaml"), "id: inspect\ntitle: Reusable reader\nstart: gather\nsteps: [gather]\ndefaults:\n  tools: [read]\n  model: child-model\n  verification:\n    type: none\n").unwrap();
    fs::write(child.join("gather.md"), "---\nid: gather\nkind: agent\noutputs:\n  required: [report.md]\n---\n{{ include \"policy.md\" }}\nRead evidence, return report.md.\n").unwrap();
    fs::write(child.join("policy.md"), "CHILD_INCLUDE_POLICY").unwrap();
    fs::write(root.join("workflows/demo/policy.md"), "WRONG_PARENT_POLICY").unwrap();
    child
}
fn reference_response(messages: &[Value]) -> std::result::Result<String, String> {
    if messages[0]["content"] == SYSTEM {
        return respond(messages);
    }
    let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
    assert_eq!(packet["child_workflow"]["workflow"], "inspect");
    assert_eq!(packet["child_workflow"]["step"], "gather");
    assert!(packet["task"]
        .as_str()
        .unwrap()
        .contains("CHILD_INCLUDE_POLICY"));
    assert!(!packet["task"]
        .as_str()
        .unwrap()
        .contains("WRONG_PARENT_POLICY"));
    if messages.len() == 4 {
        assert!(messages[3]["content"]
            .as_str()
            .unwrap()
            .contains("frozen source"));
        Ok(format!(
            "action: artifact\nname: report.md\ncontent: Child {} inspected frozen source",
            packet["review_job"].as_str().unwrap()
        ))
    } else {
        respond(messages)
    }
}
#[tokio::test]
async fn reusable_child_definitions_execute_independently_and_map_local_exports() {
    let (root, mut engine, s) = fixture();
    reusable_child(root.path(), true);
    let path = root.path().join("workflows/demo/review.md");
    fs::write(
        &path,
        fs::read_to_string(&path)
            .unwrap()
            .replace("id: risks", "id: risks\n    model: task-model"),
    )
    .unwrap();
    let wf = crate::config::load_workflow(root.path(), "demo").unwrap();
    assert_eq!(wf.steps.len(), 1); // No expansion into parent steps.
    let tasks = &wf.steps["review"].review.as_ref().unwrap().tasks;
    assert_eq!(tasks[0].model.as_deref(), Some("child-model"));
    assert_eq!(tasks[1].model.as_deref(), Some("task-model"));
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(reference_response);
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    let artifacts = engine.store.artifacts(&done, "session").unwrap();
    assert_eq!(artifacts.len(), 2);
    for artifact in artifacts {
        assert_ne!(artifact.name, "report.md");
        assert!(artifact
            .content
            .contains(artifact.name.trim_end_matches(".md")));
    }
    assert_eq!(calls.lock().unwrap().requests.len(), 6);
    assert_eq!(
        engine
            .store
            .usage_report(&done, Scope::Session)
            .unwrap()
            .totals
            .requests,
        6
    );
    let snapshot = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
    assert_eq!(snapshot.checkpoint.schema_version, 6);
    assert!(snapshot
        .display(0, true)
        .contains("inspect · step gather · report.md → correctness.md"));
}
#[tokio::test]
async fn reusable_child_reopening_retains_provenance_and_refuses_changed_include() {
    fn fail_after_read(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] == SYSTEM || messages.len() == 2 {
            reference_response(messages)
        } else {
            Err("fixture transport failure".into())
        }
    }
    let (root, mut engine, s) = fixture();
    let child = reusable_child(root.path(), false);
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(fail_after_read);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let cp = engine
        .store
        .pending_continuation(&paused, false)
        .unwrap()
        .unwrap();
    assert_eq!(cp.schema_version, 6);
    let Frame::ParallelReview { jobs, .. } = &cp.frame else {
        panic!("missing children")
    };
    assert_eq!(
        jobs[0]
            .agent
            .as_ref()
            .unwrap()
            .source
            .as_ref()
            .unwrap()
            .step,
        "gather"
    );
    assert!(jobs[1].report.is_some());
    engine
        .store
        .queue_reviewer_guidance(
            root.path(),
            &paused,
            &cp.id,
            "correctness",
            "Cite inspected evidence",
        )
        .unwrap();
    assert_eq!(
        engine
            .store
            .pending_continuation(&paused, false)
            .unwrap()
            .unwrap()
            .schema_version,
        6
    );
    // Withdrawal is not needed: the next inference legitimately receives this guidance.
    let mut reopened = Engine::open(root.path()).unwrap();
    let calls = script(
        &mut reopened,
        vec![
            Ok("action: artifact\nname: report.md\ncontent: Retained read evidence"),
            Ok("action: finish"),
        ],
    );
    fs::write(child.join("policy.md"), "CHANGED_POLICY").unwrap();
    assert!(reopened.resume_saved(&s.id).await.is_err());
    assert!(calls.lock().unwrap().requests.is_empty());
    fs::write(child.join("policy.md"), "CHILD_INCLUDE_POLICY").unwrap();
    reopened.resume_saved(&s.id).await.unwrap();
    let done = reopened.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
    assert_eq!(
        reopened
            .store
            .history(&done)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "parallel.child-tool-requested")
            .count(),
        1
    );
    assert!(reopened
        .store
        .artifacts(&done, "review")
        .unwrap()
        .iter()
        .any(|a| a.name == "correctness.md" && a.content == "Retained read evidence"));
}
#[test]
fn reusable_child_rejects_broader_profiles_graphs_and_ambiguous_overrides() {
    let (root, _, _) = fixture();
    let child = reusable_child(root.path(), false);
    let path = child.join("gather.md");
    let valid = fs::read_to_string(&path).unwrap();
    for mutation in [
        "tools: [write]",
        "tools: [read, shell]",
        "command: echo forbidden",
        "inputs:\n  required: [external.md]",
        "verification:\n  type: human",
        "outputs:\n  required: [one.md, two.md]",
        "transitions:\n  success: gather",
        "kind: human",
    ] {
        // Explicit fields override defaults; duplicate the required header only for fields absent there.
        let source = if mutation.starts_with("outputs:") {
            valid.replace("outputs:\n  required: [report.md]", mutation)
        } else if mutation.starts_with("kind:") {
            valid.replace("kind: agent", mutation)
        } else {
            valid.replacen("id: gather", &format!("id: gather\n{mutation}"), 1)
        };
        fs::write(&path, source).unwrap();
        assert!(
            crate::config::load_workflow(root.path(), "demo").is_err(),
            "accepted {mutation}"
        );
    }
    fs::write(&path, valid).unwrap();
    let parent = root.path().join("workflows/demo/review.md");
    let source = fs::read_to_string(&parent).unwrap();
    fs::write(
        &parent,
        source.replace(
            "workflow: inspect",
            "workflow: inspect\n      tools: [read]",
        ),
    )
    .unwrap();
    assert!(crate::config::load_workflow(root.path(), "demo")
        .err()
        .unwrap()
        .to_string()
        .contains("cannot override tools"));
    fs::write(
        &parent,
        source.replace("workflow: inspect", "workflow: demo"),
    )
    .unwrap();
    assert!(format!(
        "{:#}",
        crate::config::load_workflow(root.path(), "demo")
            .err()
            .unwrap()
    )
    .contains("cycle or nesting"));
}

fn sequential_child(root: &Path) -> std::path::PathBuf {
    let folder = reusable_child(root, false);
    let definition = folder.join("workflow.yaml");
    fs::write(
        &definition,
        fs::read_to_string(&definition)
            .unwrap()
            .replace("steps: [gather]", "steps: [gather, analyze]"),
    )
    .unwrap();
    let first = folder.join("gather.md");
    fs::write(
        &first,
        fs::read_to_string(&first).unwrap().replace(
            "kind: agent",
            "kind: agent\ntransitions:\n  success: analyze",
        ),
    )
    .unwrap();
    fs::write(folder.join("analyze.md"), "---\nid: analyze\nkind: agent\nmodel: analysis-model\ninputs:\n  required: [report.md]\n  from:\n    - source: previous\noutputs:\n  required: [evaluation.md]\n---\nANALYZE_ONLY_MARKER. Evaluate the gathered report.\n").unwrap();
    folder
}
fn sequential_response(messages: &[Value]) -> std::result::Result<String, String> {
    if messages[0]["content"] == SYSTEM {
        return respond(messages);
    }
    let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
    let step = packet["child_workflow"]["step"].as_str().unwrap();
    let actions: Vec<_> = messages
        .iter()
        .filter(|m| m["role"] == "assistant")
        .filter_map(|m| crate::tools::parse_action(m["content"].as_str().unwrap()).ok())
        .collect();
    if step == "gather" {
        assert!(!packet.to_string().contains("ANALYZE_ONLY_MARKER"));
        assert_eq!(packet["output"], "report.md");
        if !actions.iter().any(|a| a.action == "tool") {
            return Ok("action: tool\ntool: read\npath: source.txt".into());
        }
        if !actions.iter().any(|a| a.action == "artifact") {
            assert!(messages.iter().any(|m| m["content"]
                .as_str()
                .is_some_and(|s| s.contains("read returned:\nfrozen source"))));
            return Ok(
                "action: artifact\nname: report.md\ncontent: GATHERED_MARKER from frozen source"
                    .into(),
            );
        }
    } else {
        assert_eq!(step, "analyze");
        assert_eq!(packet["output"], "evaluation.md");
        let local: Vec<_> = packet["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|a| a.get("child_step").is_some())
            .collect();
        assert_eq!(local.len(), 1);
        assert_eq!(local[0]["child_step"], "gather");
        assert_eq!(local[0]["content"], "GATHERED_MARKER from frozen source");
        if !actions.iter().any(|a| a.action == "artifact") {
            return Ok("action: artifact\nname: evaluation.md\ncontent: CHAIN_FINAL based on GATHERED_MARKER".into());
        }
    }
    Ok("action: finish\nsummary: Child step returned".into())
}
#[tokio::test]
async fn sequential_child_passes_local_report_without_expanding_parent_or_publishing_intermediate()
{
    let (root, mut engine, s) = fixture();
    sequential_child(root.path());
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    let snapshot = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
    assert_eq!(snapshot.checkpoint.schema_version, 7);
    let job = &snapshot.jobs()[0];
    let state = job.agent.as_ref().unwrap();
    assert_eq!(state.completed.len(), 1);
    assert_eq!(state.completed[0].step, "gather");
    assert_eq!(state.completed[0].model, "child-model");
    assert_eq!(job.model, "analysis-model");
    assert_eq!(state.source.as_ref().unwrap().step, "analyze");
    assert!(snapshot.display(0, true).contains("2 of 2 steps completed"));
    let reports = engine.store.artifacts(&done, "session").unwrap();
    assert_eq!(reports.len(), 2);
    assert!(reports
        .iter()
        .any(|a| a.name == "correctness.md" && a.content.contains("CHAIN_FINAL")));
    assert!(!reports
        .iter()
        .any(|a| a.name == "report.md" || a.name == "evaluation.md"));
    assert_eq!(calls.lock().unwrap().requests.len(), 6);
    assert_eq!(
        engine
            .store
            .usage_report(&done, Scope::Session)
            .unwrap()
            .totals
            .requests,
        6
    );
    assert_eq!(
        engine
            .store
            .history(&done)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "step.started")
            .count(),
        1
    );
}
#[tokio::test]
async fn sequential_child_reopens_second_step_without_repeating_first_and_refuses_future_plan_drift(
) {
    fn fail_second(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] != SYSTEM {
            let packet: Value =
                serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
            if packet["child_workflow"]["step"] == "analyze" {
                return Err("second step fixture failure".into());
            }
        }
        sequential_response(messages)
    }
    let (root, mut engine, s) = fixture();
    let child = sequential_child(root.path());
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(fail_second);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let cp = engine
        .store
        .pending_continuation(&paused, false)
        .unwrap()
        .unwrap();
    let Frame::ParallelReview { jobs, .. } = &cp.frame else {
        panic!("missing chain")
    };
    assert_eq!(jobs[0].agent.as_ref().unwrap().completed.len(), 1);
    assert_eq!(jobs[0].messages.len(), 2);
    assert!(jobs[1].report.is_some());
    let second = child.join("analyze.md");
    let original = fs::read_to_string(&second).unwrap();
    fs::write(
        &second,
        original.replace("ANALYZE_ONLY_MARKER", "CHANGED_FUTURE_INSTRUCTION"),
    )
    .unwrap();
    let mut reopened = Engine::open(root.path()).unwrap();
    let calls = script(&mut reopened, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    assert!(reopened.resume_saved(&s.id).await.is_err());
    assert!(calls.lock().unwrap().requests.is_empty());
    fs::write(&second, original).unwrap();
    reopened.resume_saved(&s.id).await.unwrap();
    let done = reopened.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
    assert_eq!(
        reopened
            .store
            .history(&done)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "parallel.child-tool-requested")
            .count(),
        1
    );
}
#[tokio::test]
async fn sequential_child_transition_failure_rolls_back_and_reuses_saved_finish() {
    let (root, mut engine, s) = fixture();
    sequential_child(root.path());
    engine.store.db.execute_batch("CREATE TRIGGER reject_child_transition BEFORE INSERT ON events WHEN NEW.kind='parallel.child-step-completed' BEGIN SELECT RAISE(ABORT,'fixture transition failure'); END;").unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    let cp = engine
        .store
        .pending_continuation(&paused, false)
        .unwrap()
        .unwrap();
    let Frame::ParallelReview { jobs, .. } = &cp.frame else {
        panic!("missing chain")
    };
    let state = jobs[0].agent.as_ref().unwrap();
    assert!(state.completed.is_empty());
    assert!(state.pending.as_ref().unwrap().contains("action: finish"));
    assert_eq!(state.source.as_ref().unwrap().step, "gather");
    assert!(engine
        .store
        .artifacts(&paused, "session")
        .unwrap()
        .is_empty());
    engine
        .store
        .db
        .execute_batch("DROP TRIGGER reject_child_transition;")
        .unwrap();
    let mut reopened = Engine::open(root.path()).unwrap();
    let calls = script(&mut reopened, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    reopened.resume_saved(&s.id).await.unwrap();
    let done = reopened.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
    assert_eq!(
        reopened
            .store
            .history(&done)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "parallel.child-step-completed")
            .count(),
        1
    );
}

#[tokio::test]
async fn sequential_child_approval_scopes_expire_per_step_and_stopped_read_reopens_in_place() {
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };
    fn read_each(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] != SYSTEM {
            let packet: Value =
                serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
            if packet["child_workflow"]["step"] == "analyze"
                && !messages.iter().any(|m| {
                    m["role"] == "assistant"
                        && m["content"].as_str().unwrap().contains("tool: read")
                })
            {
                return Ok("action: tool\ntool: read\npath: source.txt".into());
            }
        }
        sequential_response(messages)
    }
    let (root, mut engine, s) = fixture();
    sequential_child(root.path());
    engine.tools.policies.read = "ask".into();
    let (requests, prompts) = mpsc::channel();
    let (answers, replies) = mpsc::channel();
    engine.tools.use_tui(requests, replies);
    let path = root.path().to_owned();
    let id = s.id.clone();
    let frontend = std::thread::spawn(move || {
        let first = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            first.origin.as_ref().unwrap().child.as_deref(),
            Some("correctness/gather")
        );
        answers.send(first.reply("a")).unwrap();
        let second = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(!first.live.is_pending());
        assert_eq!(
            second.origin.as_ref().unwrap().child.as_deref(),
            Some("correctness/analyze")
        );
        assert_ne!(
            first.origin.unwrap().scope_id,
            second.origin.as_ref().unwrap().scope_id
        );
        let store = crate::store::Store::open(&path).unwrap();
        let s = store.session(&id).unwrap();
        let cp = store.pending_continuation(&s, false).unwrap().unwrap();
        store
            .request_reviewer_stop(&s, &cp.id, "correctness")
            .unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while second.live.is_pending() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
        answers.send(second.reply("y")).unwrap(); // Already expired.
        second.request_id
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(read_each);
    engine.run(&s.id, None, None).await.unwrap();
    let old = frontend.join().unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    let cp = engine
        .store
        .pending_continuation(&paused, false)
        .unwrap()
        .unwrap();
    let Frame::ParallelReview { jobs, .. } = &cp.frame else {
        panic!("missing chain")
    };
    assert_eq!(jobs[0].agent.as_ref().unwrap().completed.len(), 1);
    assert!(jobs[0].agent.as_ref().unwrap().pending.is_some());
    assert!(jobs[1].report.is_some());
    let mut reopened = Engine::open(root.path()).unwrap();
    reopened.tools.policies.read = "ask".into();
    let (requests, prompts) = mpsc::channel();
    let (answers, replies) = mpsc::channel();
    reopened.tools.use_tui(requests, replies);
    let frontend = std::thread::spawn(move || {
        let prompt = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_ne!(prompt.request_id, old);
        assert_eq!(
            prompt.origin.as_ref().unwrap().child.as_deref(),
            Some("correctness/analyze")
        );
        answers.send(prompt.reply("y")).unwrap();
    });
    let calls = script(&mut reopened, vec![]);
    calls.lock().unwrap().responder = Some(read_each);
    reopened
        .resume_saved_reviewer(&s.id, &cp.id, "correctness")
        .await
        .unwrap();
    frontend.join().unwrap();
    assert_eq!(reopened.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
}
#[tokio::test]
async fn sequential_child_guidance_at_finish_pauses_current_step_then_follows_to_next_step() {
    use std::{path::PathBuf, sync::OnceLock};
    static TARGET: OnceLock<Mutex<Option<(PathBuf, String)>>> = OnceLock::new();
    fn guided(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] != SYSTEM && messages.len() == 6 {
            let packet: Value =
                serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
            if packet["child_workflow"]["step"] == "gather" {
                if let Some((root, id)) = TARGET.get().unwrap().lock().unwrap().take() {
                    let store = crate::store::Store::open(&root).unwrap();
                    let s = store.session(&id).unwrap();
                    let cp = store.pending_continuation(&s, false).unwrap().unwrap();
                    store
                        .queue_reviewer_guidance(
                            &root,
                            &s,
                            &cp.id,
                            "correctness",
                            "GUIDANCE_CHAIN: cite read evidence throughout",
                        )
                        .unwrap();
                }
            }
        }
        sequential_response(messages)
    }
    fn continued(messages: &[Value]) -> std::result::Result<String, String> {
        assert!(messages
            .iter()
            .any(|m| m["role"] == "user"
                && m["content"].as_str().unwrap().contains("GUIDANCE_CHAIN")));
        sequential_response(messages)
    }
    let (root, mut engine, s) = fixture();
    sequential_child(root.path());
    *TARGET.get_or_init(|| Mutex::new(None)).lock().unwrap() =
        Some((root.path().to_owned(), s.id.clone()));
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(guided);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    let cp = engine
        .store
        .pending_continuation(&paused, false)
        .unwrap()
        .unwrap();
    assert_eq!(cp.schema_version, 7);
    let Frame::ParallelReview { jobs, .. } = &cp.frame else {
        panic!("missing chain")
    };
    let state = jobs[0].agent.as_ref().unwrap();
    assert!(state.completed.is_empty());
    assert!(state.pending.is_none());
    assert_eq!(state.guidance.len(), 1);
    let mut reopened = Engine::open(root.path()).unwrap();
    let calls = script(&mut reopened, vec![]);
    calls.lock().unwrap().responder = Some(continued);
    reopened.resume_saved(&s.id).await.unwrap();
    assert_eq!(reopened.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 3); // Revisit finish, then second artifact/finish.
}
#[tokio::test]
async fn sequential_child_keeps_first_step_when_shared_budget_blocks_second() {
    let (root, mut engine, s) = fixture();
    sequential_child(root.path());
    engine.cfg.budgets.session.requests = Some(4);
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let cp = engine
        .store
        .pending_continuation(&paused, false)
        .unwrap()
        .unwrap();
    let Frame::ParallelReview { jobs, .. } = &cp.frame else {
        panic!("missing chain")
    };
    assert_eq!(jobs[0].agent.as_ref().unwrap().completed.len(), 1);
    assert!(jobs[0].report.is_none());
    assert_eq!(calls.lock().unwrap().requests.len(), 4);
    engine.cfg.budgets.session.requests = Some(6);
    engine.resume_saved(&s.id).await.unwrap();
    assert_eq!(engine.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 6);
}
#[test]
fn sequential_child_graphs_reject_external_forward_undeclared_and_unreachable_inputs() {
    let (root, _, _) = fixture();
    let folder = sequential_child(root.path());
    let second = folder.join("analyze.md");
    let valid = fs::read_to_string(&second).unwrap();
    for (from, to) in [
        ("source: previous", "source: session"),
        ("source: previous", "source: analyze"),
        ("required: [report.md]", "required: [unknown.md]"),
        ("required: [evaluation.md]", "required: [report.md]"),
        ("kind: agent", "kind: human"),
    ] {
        fs::write(&second, valid.replace(from, to)).unwrap();
        assert!(
            crate::config::load_workflow(root.path(), "demo").is_err(),
            "accepted {to}"
        );
    }
    fs::write(&second, &valid).unwrap();
    let definition = folder.join("workflow.yaml");
    let original = fs::read_to_string(&definition).unwrap();
    fs::write(
        folder.join("hidden.md"),
        valid.replace("id: analyze", "id: hidden"),
    )
    .unwrap();
    fs::write(
        &definition,
        original.replace("[gather, analyze]", "[gather, analyze, hidden]"),
    )
    .unwrap();
    assert!(crate::config::load_workflow(root.path(), "demo")
        .err()
        .unwrap()
        .to_string()
        .contains("unreachable"));
    let ids: Vec<_> = (0..17).map(|i| format!("stage{i}")).collect();
    fs::write(
        &definition,
        format!(
            "id: inspect\ntitle: Too long\nstart: stage0\nsteps: [{}]\n",
            ids.join(", ")
        ),
    )
    .unwrap();
    for (i, id) in ids.iter().enumerate() {
        let transition = if i < 16 {
            format!("transitions:\n  success: stage{}\n", i + 1)
        } else {
            String::new()
        };
        fs::write(folder.join(format!("{id}.md")), format!("---\nid: {id}\nkind: agent\ntools: [read]\nverification:\n  type: none\noutputs:\n  required: [{id}.md]\n{transition}---\nRead only\n")).unwrap();
    }
    assert!(crate::config::load_workflow(root.path(), "demo")
        .err()
        .unwrap()
        .to_string()
        .contains("sixteen"));
}

#[tokio::test]
async fn sequential_child_three_steps_receive_only_their_selected_local_inputs() {
    fn respond_three(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] != SYSTEM {
            let packet: Value =
                serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
            if packet["child_workflow"]["step"] == "summarize" {
                let local: Vec<_> = packet["artifacts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|a| a.get("child_step").is_some())
                    .collect();
                assert_eq!(local.len(), 1);
                assert_eq!(local[0]["name"], "evaluation.md");
                assert_eq!(local[0]["child_step"], "analyze");
                assert!(!messages.iter().any(|m| m["role"] == "assistant"
                    && m["content"].as_str().unwrap().contains("tool: read")));
                if !messages.iter().any(|m| m["role"] == "assistant") {
                    return Ok(
                        "action: artifact\nname: summary.md\ncontent: Final child summary".into(),
                    );
                }
                return Ok("action: finish".into());
            }
        }
        sequential_response(messages)
    }
    let (root, mut engine, s) = fixture();
    let folder = sequential_child(root.path());
    let definition = folder.join("workflow.yaml");
    fs::write(
        &definition,
        fs::read_to_string(&definition)
            .unwrap()
            .replace("[gather, analyze]", "[gather, analyze, summarize]"),
    )
    .unwrap();
    let second = folder.join("analyze.md");
    fs::write(
        &second,
        fs::read_to_string(&second).unwrap().replace(
            "kind: agent",
            "kind: agent\ntransitions:\n  success: summarize",
        ),
    )
    .unwrap();
    fs::write(folder.join("summarize.md"), "---\nid: summarize\nkind: agent\ninputs:\n  required: [evaluation.md]\n  from:\n    - source: analyze\noutputs:\n  required: [summary.md]\n---\nSummarize only the selected evaluation.\n").unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(respond_three);
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    let snapshot = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
    let state = snapshot.jobs()[0].agent.as_ref().unwrap();
    assert_eq!(state.completed.len(), 2);
    assert_eq!(state.source.as_ref().unwrap().step, "summarize");
    assert_eq!(
        snapshot.jobs()[0].report.as_deref(),
        Some("Final child summary")
    );
    assert_eq!(calls.lock().unwrap().requests.len(), 8);
}

fn gated_child(root: &Path) -> std::path::PathBuf {
    let folder = sequential_child(root);
    let definition = folder.join("workflow.yaml");
    fs::write(
        &definition,
        fs::read_to_string(&definition)
            .unwrap()
            .replace("[gather, analyze]", "[gather, review, analyze]"),
    )
    .unwrap();
    let first = folder.join("gather.md");
    fs::write(
        &first,
        fs::read_to_string(&first)
            .unwrap()
            .replace("success: analyze", "success: review"),
    )
    .unwrap();
    let last = folder.join("analyze.md");
    fs::write(
        &last,
        fs::read_to_string(&last)
            .unwrap()
            .replace("source: previous", "source: gather"),
    )
    .unwrap();
    fs::write(folder.join("review.md"), "---\nid: review\nkind: human\ntools: []\ninputs:\n  required: [report.md]\n  from:\n    - source: gather\ntransitions:\n  success: analyze\n---\nReview the gathered evidence before analysis.\n").unwrap();
    folder
}
fn attach_frontend(
    engine: &mut Engine,
) -> (
    std::sync::mpsc::Receiver<crate::approval_prompt::ApprovalPrompt>,
    std::sync::mpsc::Sender<crate::approval_prompt::ApprovalReply>,
) {
    let (requests, prompts) = std::sync::mpsc::channel();
    let (answers, replies) = std::sync::mpsc::channel();
    engine.tools.use_tui(requests, replies);
    (prompts, answers)
}
#[tokio::test]
async fn child_human_gate_decline_then_fresh_approval_reuses_reports_and_records_exact_decision() {
    use crate::approval_prompt::{ApprovalMode, HumanReviewKind};
    use std::time::Duration;
    let (root, mut engine, s) = fixture();
    gated_child(root.path());
    let (prompts, answers) = attach_frontend(&mut engine);
    let path = root.path().to_owned();
    let id = s.id.clone();
    let frontend = std::thread::spawn(move || {
        let prompt = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(prompt.mode, ApprovalMode::Human);
        assert_eq!(
            prompt.origin.as_ref().unwrap().child.as_deref(),
            Some("correctness/review")
        );
        let review = prompt.review.as_ref().unwrap();
        assert_eq!(review.kind, HumanReviewKind::ChildCheckpoint);
        assert_eq!(review.documents.len(), 1);
        assert_eq!(
            review.documents[0].content,
            "GATHERED_MARKER from frozen source"
        );
        let store = crate::store::Store::open(&path).unwrap();
        let s = store.session(&id).unwrap();
        store.check_child_review(&s, review).unwrap();
        let snapshot = store.reviewer_snapshot(&s).unwrap().unwrap();
        assert_eq!(snapshot.states[0].to_string(), "Waiting for human decision");
        assert!(snapshot.stoppable[0]);
        answers.send(prompt.reply("n")).unwrap();
        prompt
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    engine.run(&s.id, None, None).await.unwrap();
    let old = frontend.join().unwrap();
    assert!(!old.live.is_pending());
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let cp = engine
        .store
        .pending_continuation(&paused, false)
        .unwrap()
        .unwrap();
    assert_eq!(cp.schema_version, 8);
    let Frame::ParallelReview { jobs, .. } = &cp.frame else {
        panic!("missing children")
    };
    assert_eq!(jobs[0].agent.as_ref().unwrap().completed.len(), 1);
    assert!(jobs[1].report.is_some());
    assert_eq!(calls.lock().unwrap().requests.len(), 4);
    assert!(engine
        .store
        .artifacts(&paused, "session")
        .unwrap()
        .is_empty());
    let mut resumed = Engine::open(root.path()).unwrap();
    let (prompts, answers) = attach_frontend(&mut resumed);
    let path = root.path().to_owned();
    let id = s.id.clone();
    let frontend = std::thread::spawn(move || {
        let prompt = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_ne!(prompt.request_id, old.request_id);
        assert_ne!(
            prompt.origin.as_ref().unwrap().scope_id,
            old.origin.as_ref().unwrap().scope_id
        );
        let store = crate::store::Store::open(&path).unwrap();
        let s = store.session(&id).unwrap();
        assert!(store
            .check_child_review(&s, old.review.as_ref().unwrap())
            .is_err());
        store
            .check_child_review(&s, prompt.review.as_ref().unwrap())
            .unwrap();
        answers.send(old.reply("y")).unwrap();
        answers.send(prompt.reply("y")).unwrap();
        prompt.review.unwrap().manifest.unwrap()
    });
    let calls = script(&mut resumed, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    resumed.resume_saved(&s.id).await.unwrap();
    let manifest = frontend.join().unwrap();
    let done = resumed.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
    let snapshot = resumed.store.reviewer_snapshot(&done).unwrap().unwrap();
    let completed = &snapshot.jobs()[0].agent.as_ref().unwrap().completed;
    assert_eq!(completed.len(), 2);
    assert_eq!(completed[1].step, "review");
    assert!(completed[1].model.is_empty());
    let approval = completed[1].human_approval.unwrap();
    let history = resumed.store.history(&done).unwrap();
    let event = history
        .iter()
        .find(|e| e.0 == approval && e.2 == "parallel.child-gate-approved")
        .unwrap();
    let data: Value = serde_json::from_str(&event.3).unwrap();
    assert_eq!(data["manifest"], manifest);
    assert_eq!(
        history
            .iter()
            .filter(|e| e.2 == "parallel.child-gate-approved")
            .count(),
        1
    );
    let packet: Value = serde_json::from_str(
        calls.lock().unwrap().requests[0][1]["content"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(packet["artifacts"][0]["human_approvals"], json!([approval]));
}
#[tokio::test]
async fn child_human_gate_parent_stop_expires_wait_and_reopens_without_agent_replay() {
    use std::time::{Duration, Instant};
    let (root, mut engine, s) = fixture();
    gated_child(root.path());
    let (prompts, _answers) = attach_frontend(&mut engine);
    let stop = engine.provider.retry_cancel.clone();
    let frontend = std::thread::spawn(move || {
        let prompt = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        stop.store(true, Ordering::SeqCst);
        let until = Instant::now() + Duration::from_secs(5);
        while prompt.live.is_pending() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    engine.run(&s.id, None, None).await.unwrap();
    frontend.join().unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    assert!(engine.store.steering(&paused).unwrap().is_none());
    assert!(!engine
        .store
        .history(&paused)
        .unwrap()
        .iter()
        .any(|e| e.2 == "parallel.child-gate-approved"));
    let snapshot = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    let sibling_retained = snapshot.jobs()[1].report.is_some();
    assert_eq!(
        snapshot.jobs()[0].agent.as_ref().unwrap().completed.len(),
        1
    );
    let mut resumed = Engine::open(root.path()).unwrap();
    let (prompts, answers) = attach_frontend(&mut resumed);
    let frontend = std::thread::spawn(move || {
        answers
            .send(
                prompts
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap()
                    .reply("y"),
            )
            .unwrap()
    });
    let calls = script(&mut resumed, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    resumed.resume_saved(&s.id).await.unwrap();
    frontend.join().unwrap();
    assert_eq!(resumed.store.session(&s.id).unwrap().status, "completed");
    let calls = calls.lock().unwrap();
    // Parent Stop may also interrupt the sibling before its response is retained.
    assert_eq!(calls.requests.len(), 2 + usize::from(!sibling_retained));
    for request in &calls.requests {
        if request[0]["content"] == crate::child_agent::SYSTEM {
            let packet: Value =
                serde_json::from_str(request[1]["content"].as_str().unwrap()).unwrap();
            assert_eq!(packet["child_workflow"]["step"], "analyze");
        }
    }
}
#[tokio::test]
async fn child_human_gate_rejects_counterfeit_display_and_refuses_source_drift_after_answer() {
    use std::time::Duration;
    let (root, mut engine, s) = fixture();
    gated_child(root.path());
    let (prompts, answers) = attach_frontend(&mut engine);
    let path = root.path().to_owned();
    let id = s.id.clone();
    let frontend = std::thread::spawn(move || {
        let prompt = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        let store = crate::store::Store::open(&path).unwrap();
        let s = store.session(&id).unwrap();
        let mut counterfeit = prompt.review.clone().unwrap();
        counterfeit.documents[0].content = "COUNTERFEIT".into();
        assert!(store.check_child_review(&s, &counterfeit).is_err());
        fs::write(path.join("source.txt"), "external drift during review").unwrap();
        answers.send(prompt.reply("y")).unwrap();
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    engine.run(&s.id, None, None).await.unwrap();
    frontend.join().unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    assert_eq!(calls.lock().unwrap().requests.len(), 4);
    assert!(!engine
        .store
        .history(&paused)
        .unwrap()
        .iter()
        .any(|e| e.2 == "parallel.child-gate-approved"));
    assert!(engine
        .store
        .artifacts(&paused, "session")
        .unwrap()
        .is_empty());
}
#[tokio::test]
async fn child_human_gate_approval_and_transition_roll_back_together_on_persistence_failure() {
    use std::time::Duration;
    let (root, mut engine, s) = fixture();
    gated_child(root.path());
    engine.store.db.execute_batch("CREATE TRIGGER reject_human_transition BEFORE INSERT ON events WHEN NEW.kind='parallel.child-step-completed' AND json_extract(NEW.data,'$.completed.human_approval') IS NOT NULL BEGIN SELECT RAISE(ABORT,'fixture gate transition failure'); END;").unwrap();
    let (prompts, answers) = attach_frontend(&mut engine);
    let frontend = std::thread::spawn(move || {
        answers
            .send(
                prompts
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap()
                    .reply("y"),
            )
            .unwrap()
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    engine.run(&s.id, None, None).await.unwrap();
    frontend.join().unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    assert!(!engine
        .store
        .history(&paused)
        .unwrap()
        .iter()
        .any(|e| e.2 == "parallel.child-gate-approved"));
    let cp = engine
        .store
        .pending_continuation(&paused, false)
        .unwrap()
        .unwrap();
    let Frame::ParallelReview { jobs, .. } = &cp.frame else {
        panic!("missing children")
    };
    assert_eq!(jobs[0].agent.as_ref().unwrap().completed.len(), 1);
    assert!(jobs[0].agent.as_ref().unwrap().gate().is_some());
    engine
        .store
        .db
        .execute_batch("DROP TRIGGER reject_human_transition;")
        .unwrap();
    let mut resumed = Engine::open(root.path()).unwrap();
    let (prompts, answers) = attach_frontend(&mut resumed);
    let frontend = std::thread::spawn(move || {
        answers
            .send(
                prompts
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap()
                    .reply("y"),
            )
            .unwrap()
    });
    let calls = script(&mut resumed, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    resumed.resume_saved(&s.id).await.unwrap();
    frontend.join().unwrap();
    assert_eq!(resumed.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
}
#[tokio::test]
async fn child_human_gate_guidance_during_wait_requires_fresh_review_before_advancing() {
    use std::time::Duration;
    let (root, mut engine, s) = fixture();
    gated_child(root.path());
    let (prompts, answers) = attach_frontend(&mut engine);
    let path = root.path().to_owned();
    let id = s.id.clone();
    let frontend = std::thread::spawn(move || {
        let prompt = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        let store = crate::store::Store::open(&path).unwrap();
        let s = store.session(&id).unwrap();
        // A sibling finishing replaces the checkpoint ID. Wait for that expected
        // write before choosing the live target; retain the old approval prompt
        // so the test still proves that guidance requires a fresh review.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let cp = loop {
            let cp = store.pending_continuation(&s, false).unwrap().unwrap();
            if matches!(&cp.frame, Frame::ParallelReview { jobs, .. } if jobs.iter().filter(|job| job.id != "correctness").all(|job| job.report.is_some()))
            {
                break cp;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "Sibling report was not retained"
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        store
            .queue_reviewer_guidance(
                &path,
                &s,
                &cp.id,
                "correctness",
                "GATE_GUIDANCE: inspect evidence carefully",
            )
            .unwrap();
        answers.send(prompt.reply("y")).unwrap();
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    engine.run(&s.id, None, None).await.unwrap();
    frontend.join().unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    assert!(!engine
        .store
        .history(&paused)
        .unwrap()
        .iter()
        .any(|e| e.2 == "parallel.child-gate-approved"));
    let mut resumed = Engine::open(root.path()).unwrap();
    let (prompts, answers) = attach_frontend(&mut resumed);
    let frontend = std::thread::spawn(move || {
        let prompt = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(prompt
            .review
            .as_ref()
            .unwrap()
            .question
            .contains("GATE_GUIDANCE"));
        answers.send(prompt.reply("y")).unwrap();
    });
    let calls = script(&mut resumed, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    resumed.resume_saved(&s.id).await.unwrap();
    frontend.join().unwrap();
    assert_eq!(resumed.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
}

#[tokio::test]
async fn child_human_gates_can_wait_together_and_decisions_do_not_cross_children() {
    use std::time::Duration;
    let (root, mut engine, s) = fixture();
    gated_child(root.path());
    let path = root.path().join("workflows/demo/review.md");
    let original = fs::read_to_string(&path).unwrap();
    let (header, body) = crate::config::frontmatter(&original).unwrap();
    let mut header: Value = serde_yaml::from_str(header).unwrap();
    header["review"]["tasks"][1]["agent"] = json!({"workflow":"inspect"});
    fs::write(
        &path,
        format!(
            "---\n{}---\n{body}",
            serde_yaml::to_string(&header).unwrap()
        ),
    )
    .unwrap();
    let (prompts, answers) = attach_frontend(&mut engine);
    let path = root.path().to_owned();
    let id = s.id.clone();
    let frontend = std::thread::spawn(move || {
        let first = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        let second = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        let store = crate::store::Store::open(&path).unwrap();
        let s = store.session(&id).unwrap();
        store
            .check_child_review(&s, first.review.as_ref().unwrap())
            .unwrap();
        store
            .check_child_review(&s, second.review.as_ref().unwrap())
            .unwrap();
        assert_ne!(
            first.review.as_ref().unwrap().manifest,
            second.review.as_ref().unwrap().manifest
        );
        assert_ne!(
            first.review.as_ref().unwrap().documents[0].step,
            second.review.as_ref().unwrap().documents[0].step
        );
        answers.send(second.reply("y")).unwrap();
        answers.send(first.reply("n")).unwrap();
        second
            .origin
            .unwrap()
            .child
            .unwrap()
            .split('/')
            .next()
            .unwrap()
            .to_owned()
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    engine.run(&s.id, None, None).await.unwrap();
    let approved = frontend.join().unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let snapshot = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    for job in snapshot.jobs() {
        assert_eq!(job.report.is_some(), job.id == approved);
        assert_eq!(
            job.agent.as_ref().unwrap().completed.len(),
            if job.id == approved { 2 } else { 1 }
        );
    }
    assert_eq!(calls.lock().unwrap().requests.len(), 8);
    assert!(engine
        .store
        .artifacts(&paused, "session")
        .unwrap()
        .is_empty());
}
#[tokio::test]
async fn child_human_gate_profiles_reject_unsafe_configuration_and_cli_refuses_before_inference() {
    let (root, mut engine, s) = fixture();
    let folder = gated_child(root.path());
    let gate = folder.join("review.md");
    let valid = fs::read_to_string(&gate).unwrap();
    for (from, to) in [
        ("tools: []", "tools: [read]"),
        (
            "kind: human",
            "kind: human\noutputs:\n  required: [gate.md]",
        ),
        ("kind: human", "kind: human\ncommand: echo forbidden"),
        ("kind: human", "kind: human\nverification:\n  type: human"),
    ] {
        fs::write(&gate, valid.replace(from, to)).unwrap();
        assert!(
            crate::config::load_workflow(root.path(), "demo").is_err(),
            "accepted {to}"
        );
    }
    fs::write(&gate, &valid).unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    engine.run(&s.id, None, None).await.unwrap();
    assert!(calls.lock().unwrap().requests.is_empty());
    assert_eq!(engine.store.session(&s.id).unwrap().status, "blocked");
    let definition = folder.join("workflow.yaml");
    let original = fs::read_to_string(&definition).unwrap();
    fs::write(
        &definition,
        original.replace("[gather, review, analyze]", "[gather, review]"),
    )
    .unwrap();
    fs::write(
        &gate,
        valid.replace("transitions:\n  success: analyze\n", ""),
    )
    .unwrap();
    assert!(crate::config::load_workflow(root.path(), "demo")
        .err()
        .unwrap()
        .to_string()
        .contains("must finish with an agent report"));
}
#[tokio::test]
async fn child_human_gate_can_be_first_without_inventing_a_model_response_or_document() {
    use std::time::Duration;
    fn read_after_gate(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] == SYSTEM {
            return respond(messages);
        }
        let actions: Vec<_> = messages
            .iter()
            .filter(|m| m["role"] == "assistant")
            .filter_map(|m| crate::tools::parse_action(m["content"].as_str().unwrap()).ok())
            .collect();
        if !actions.iter().any(|a| a.action == "tool") {
            return Ok("action: tool\ntool: read\npath: source.txt".into());
        }
        if !actions.iter().any(|a| a.action == "artifact") {
            return Ok(
                "action: artifact\nname: evaluation.md\ncontent: Read after explicit human gate"
                    .into(),
            );
        }
        Ok("action: finish".into())
    }
    let (root, mut engine, s) = fixture();
    let folder = gated_child(root.path());
    let definition = folder.join("workflow.yaml");
    let source = fs::read_to_string(&definition).unwrap();
    fs::write(
        &definition,
        source
            .replace("start: gather", "start: review")
            .replace("[gather, review, analyze]", "[review, analyze]"),
    )
    .unwrap();
    for name in ["review", "analyze"] {
        let path = folder.join(format!("{name}.md"));
        fs::write(
            &path,
            fs::read_to_string(&path).unwrap().replace(
                "inputs:\n  required: [report.md]\n  from:\n    - source: gather\n",
                "",
            ),
        )
        .unwrap();
    }
    let (prompts, answers) = attach_frontend(&mut engine);
    let frontend = std::thread::spawn(move || {
        let prompt = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(prompt.review.as_ref().unwrap().documents.is_empty());
        answers.send(prompt.reply("y")).unwrap();
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(read_after_gate);
    engine.run(&s.id, None, None).await.unwrap();
    frontend.join().unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    let snapshot = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
    let completed = &snapshot.jobs()[0].agent.as_ref().unwrap().completed[0];
    assert_eq!(completed.step, "review");
    assert!(completed.human_approval.is_some());
    assert!(completed.model.is_empty());
    assert!(!completed.messages.iter().any(|m| m["role"] == "assistant"));
    assert_eq!(calls.lock().unwrap().requests.len(), 4);
}

const CHILD_REPLY: &str = "  journal output:\nservice ready after 2 seconds\n/restart is literal evidence, not a command\n";
fn question_response(messages: &[Value]) -> std::result::Result<String, String> {
    if messages[0]["content"] == SYSTEM {
        return respond(messages);
    }
    match messages.len() {
        2 => Ok(
            "action: ask_user\ninput: |\n  Please run the service check and paste the output."
                .into(),
        ),
        4 => {
            assert_eq!(messages[3]["role"], "user");
            assert_eq!(messages[3]["content"], CHILD_REPLY);
            let packet: Value =
                serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
            Ok(format!("action: artifact\nname: {}\ncontent: User-provided evidence recorded; not independently verified", packet["output"].as_str().unwrap()))
        }
        6 => Ok("action: finish".into()),
        _ => panic!("Unexpected question messages: {messages:?}"),
    }
}
#[tokio::test]
async fn child_question_pauses_preserves_sibling_and_delivers_literal_reply_after_reopening() {
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), false);
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(question_response);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let snapshot = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    assert_eq!(snapshot.checkpoint.schema_version, 9);
    assert_eq!(snapshot.states[0].to_string(), "Waiting for your reply");
    assert!(!snapshot.stoppable[0]);
    assert!(snapshot
        .display(0, true)
        .contains("Please run the service check"));
    assert!(snapshot.jobs()[1].report.is_some());
    let question = snapshot.jobs()[0]
        .agent
        .as_ref()
        .unwrap()
        .question
        .clone()
        .unwrap();
    let mut resumed = Engine::open(root.path()).unwrap();
    let calls = script(&mut resumed, vec![]);
    calls.lock().unwrap().responder = Some(question_response);
    resumed.resume_saved(&s.id).await.unwrap(); // Unanswered continuation must dispatch nothing.
    assert!(calls.lock().unwrap().requests.is_empty());
    let paused = resumed.store.session(&s.id).unwrap();
    let cp = resumed
        .store
        .pending_continuation(&paused, false)
        .unwrap()
        .unwrap();
    resumed
        .store
        .answer_child_question(
            root.path(),
            &paused,
            cp.attempt.as_deref().unwrap(),
            "correctness",
            &question.id,
            CHILD_REPLY,
        )
        .unwrap();
    assert!(resumed
        .store
        .answer_child_question(
            root.path(),
            &paused,
            cp.attempt.as_deref().unwrap(),
            "correctness",
            &question.id,
            "duplicate"
        )
        .is_err());
    resumed.resume_saved(&s.id).await.unwrap();
    let done = resumed.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
    let snapshot = resumed.store.reviewer_snapshot(&done).unwrap().unwrap();
    let state = snapshot.jobs()[0].agent.as_ref().unwrap();
    assert!(state.question.is_none());
    assert_eq!(state.answers.len(), 1);
    assert_eq!(snapshot.checkpoint.schema_version, 9);
    let history = resumed.store.history(&done).unwrap();
    assert_eq!(
        history
            .iter()
            .filter(|e| e.2 == "parallel.child-answer-applied")
            .count(),
        1
    );
    assert!(!history
        .iter()
        .any(|e| e.2 == "user.instruction" || e.2 == "file.changed"));
}
#[tokio::test]
async fn child_question_reply_application_rolls_back_without_losing_or_duplicating_answer() {
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), false);
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(question_response);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    let snapshot = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    let question = snapshot.jobs()[0]
        .agent
        .as_ref()
        .unwrap()
        .question
        .as_ref()
        .unwrap();
    engine
        .store
        .answer_child_question(
            root.path(),
            &paused,
            snapshot.checkpoint.attempt.as_deref().unwrap(),
            "correctness",
            &question.id,
            CHILD_REPLY,
        )
        .unwrap();
    engine.store.db.execute_batch("CREATE TRIGGER reject_reply_apply BEFORE INSERT ON events WHEN NEW.kind='parallel.child-answer-applied' BEGIN SELECT RAISE(ABORT,'fixture reply failure'); END;").unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(question_response);
    engine.resume_saved(&s.id).await.unwrap();
    assert!(calls.lock().unwrap().requests.is_empty());
    let paused = engine.store.session(&s.id).unwrap();
    let snapshot = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    assert!(snapshot.jobs()[0]
        .agent
        .as_ref()
        .unwrap()
        .question
        .is_some());
    assert!(snapshot.jobs()[0]
        .agent
        .as_ref()
        .unwrap()
        .answers
        .is_empty());
    engine
        .store
        .db
        .execute_batch("DROP TRIGGER reject_reply_apply;")
        .unwrap();
    let mut resumed = Engine::open(root.path()).unwrap();
    let calls = script(&mut resumed, vec![]);
    calls.lock().unwrap().responder = Some(question_response);
    resumed.resume_saved(&s.id).await.unwrap();
    assert_eq!(resumed.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
}
#[tokio::test]
async fn child_question_two_children_receive_their_own_replies_and_wrong_scopes_are_refused() {
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), true);
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(question_response);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    let snapshot = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    let first = snapshot.jobs()[0]
        .agent
        .as_ref()
        .unwrap()
        .question
        .as_ref()
        .unwrap();
    let second = snapshot.jobs()[1]
        .agent
        .as_ref()
        .unwrap()
        .question
        .as_ref()
        .unwrap();
    assert_ne!(first.id, second.id);
    let attempt = snapshot.checkpoint.attempt.as_deref().unwrap();
    assert!(engine
        .store
        .answer_child_question(
            root.path(),
            &paused,
            attempt,
            "correctness",
            &second.id,
            CHILD_REPLY
        )
        .is_err());
    assert!(engine
        .store
        .answer_child_question(
            root.path(),
            &paused,
            "stale-attempt",
            "correctness",
            &first.id,
            CHILD_REPLY
        )
        .is_err());
    for message in ["", "   ", &"x".repeat(32_769)] {
        assert!(engine
            .store
            .answer_child_question(
                root.path(),
                &paused,
                attempt,
                "correctness",
                &first.id,
                message
            )
            .is_err());
    }
    engine
        .store
        .answer_child_question(
            root.path(),
            &paused,
            attempt,
            "risks",
            &second.id,
            CHILD_REPLY,
        )
        .unwrap();
    engine
        .resume_saved_reviewer(&s.id, &snapshot.checkpoint.id, "risks")
        .await
        .unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    let snapshot = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    assert_eq!(paused.status, "blocked");
    assert!(snapshot.jobs()[1].report.is_some());
    assert!(snapshot.jobs()[0]
        .agent
        .as_ref()
        .unwrap()
        .question
        .is_some());
    engine
        .store
        .answer_child_question(
            root.path(),
            &paused,
            attempt,
            "correctness",
            &first.id,
            CHILD_REPLY,
        )
        .unwrap();
    engine.resume_saved(&s.id).await.unwrap();
    assert_eq!(engine.store.session(&s.id).unwrap().status, "completed");
}
#[tokio::test]
async fn child_question_followup_has_new_identity_and_old_answer_cannot_settle_it() {
    fn followup(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] == SYSTEM {
            return respond(messages);
        }
        match messages.len() {
            2 => Ok("action: ask_user\ninput: First question".into()),
            4 => Ok("action: ask_user\ninput: Second question".into()),
            6 => {
                Ok("action: artifact\nname: correctness.md\ncontent: Both answers received".into())
            }
            8 => Ok("action: finish".into()),
            _ => panic!("unexpected followup"),
        }
    }
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), false);
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(followup);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    let snapshot = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    let first = snapshot.jobs()[0]
        .agent
        .as_ref()
        .unwrap()
        .question
        .clone()
        .unwrap();
    engine
        .store
        .answer_child_question(
            root.path(),
            &paused,
            snapshot.checkpoint.attempt.as_deref().unwrap(),
            "correctness",
            &first.id,
            "First reply",
        )
        .unwrap();
    engine.resume_saved(&s.id).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    let snapshot = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    let second = snapshot.jobs()[0]
        .agent
        .as_ref()
        .unwrap()
        .question
        .clone()
        .unwrap();
    assert_ne!(first.id, second.id);
    let attempt = snapshot.checkpoint.attempt.as_deref().unwrap();
    assert!(engine
        .store
        .answer_child_question(
            root.path(),
            &paused,
            attempt,
            "correctness",
            &first.id,
            "Late first reply"
        )
        .is_err());
    engine
        .store
        .answer_child_question(
            root.path(),
            &paused,
            attempt,
            "correctness",
            &second.id,
            "Second reply",
        )
        .unwrap();
    engine.resume_saved(&s.id).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(
        engine
            .store
            .reviewer_snapshot(&done)
            .unwrap()
            .unwrap()
            .jobs()[0]
            .agent
            .as_ref()
            .unwrap()
            .answers
            .len(),
        2
    );
}
#[tokio::test]
async fn child_question_source_drift_keeps_answer_queued_without_dispatch() {
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), false);
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(question_response);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    let snapshot = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    let question = snapshot.jobs()[0]
        .agent
        .as_ref()
        .unwrap()
        .question
        .as_ref()
        .unwrap();
    engine
        .store
        .answer_child_question(
            root.path(),
            &paused,
            snapshot.checkpoint.attempt.as_deref().unwrap(),
            "correctness",
            &question.id,
            CHILD_REPLY,
        )
        .unwrap();
    fs::write(root.path().join("source.txt"), "source drift").unwrap();
    let mut resumed = Engine::open(root.path()).unwrap();
    let calls = script(&mut resumed, vec![]);
    calls.lock().unwrap().responder = Some(question_response);
    assert!(resumed.resume_saved(&s.id).await.is_err());
    assert!(calls.lock().unwrap().requests.is_empty());
    fs::write(root.path().join("source.txt"), "frozen source").unwrap();
    resumed.resume_saved(&s.id).await.unwrap();
    assert_eq!(resumed.store.session(&s.id).unwrap().status, "completed");
}

#[tokio::test]
async fn child_question_can_accept_reply_while_parent_runs_other_children_without_mutating_owner_frame(
) {
    use std::{path::PathBuf, sync::OnceLock};
    static TARGET: OnceLock<Mutex<Option<(PathBuf, String)>>> = OnceLock::new();
    fn reply_live(messages: &[Value]) -> std::result::Result<String, String> {
        let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        if packet["review_job"] == "third" {
            let (root, id) = TARGET.get().unwrap().lock().unwrap().take().unwrap();
            let store = crate::store::Store::open(&root).unwrap();
            let s = store.session(&id).unwrap();
            assert_eq!(
                store.execution_state(&id).unwrap(),
                crate::session_execution::ExecutionState::Live
            );
            let snapshot = store.reviewer_snapshot(&s).unwrap().unwrap();
            let question = snapshot.jobs()[0]
                .agent
                .as_ref()
                .unwrap()
                .question
                .as_ref()
                .unwrap();
            store
                .answer_child_question(
                    &root,
                    &s,
                    snapshot.checkpoint.attempt.as_deref().unwrap(),
                    "correctness",
                    &question.id,
                    CHILD_REPLY,
                )
                .unwrap();
            return Ok("Third report".into());
        }
        question_response(messages)
    }
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), false);
    let path = root.path().join("workflows/demo/review.md");
    let source = fs::read_to_string(&path).unwrap();
    let (header, body) = crate::config::frontmatter(&source).unwrap();
    let mut header: Value = serde_yaml::from_str(header).unwrap();
    for id in ["third", "fourth"] {
        header["review"]["tasks"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":id,"prompt":"Review supplied evidence","output":format!("{id}.md")}));
    }
    fs::write(
        &path,
        format!(
            "---\n{}---\n{body}",
            serde_yaml::to_string(&header).unwrap()
        ),
    )
    .unwrap();
    *TARGET.get_or_init(|| Mutex::new(None)).lock().unwrap() =
        Some((root.path().to_owned(), s.id.clone()));
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(reply_live);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let snapshot = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    assert!(snapshot.jobs()[0]
        .agent
        .as_ref()
        .unwrap()
        .question
        .is_some());
    assert_eq!(
        snapshot
            .jobs()
            .iter()
            .filter(|job| job.report.is_some())
            .count(),
        3
    );
    engine.resume_saved(&s.id).await.unwrap();
    assert_eq!(engine.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 6);
}

#[path = "child_conversation_tests.rs"]
mod conversation;

#[path = "child_recovery_tests.rs"]
mod recovery;

#[path = "tool_free_child_tests.rs"]
mod tool_free;

#[path = "child_command_tests.rs"]
mod commands;

#[path = "nested_child_tests.rs"]
mod nested;

#[path = "child_review_tests.rs"]
mod reviews;

#[path = "child_contract_tests.rs"]
mod contract;

#[path = "child_workspace_tests.rs"]
mod workspaces;

#[path = "child_writer_tests.rs"]
mod writers;

#[tokio::test]
async fn child_format_repair_keeps_failed_output_and_exact_error_without_repeating_system_prompt() {
    const FAILED: &str =
        "```yaml\naction: artifact\nname: correctness.md\ncontent: rejected draft\n";
    fn repair(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] == SYSTEM {
            return Ok("SIBLING_REPORT".into());
        }
        match messages.len() {
            2 => Ok(FAILED.into()),
            4 => {
                assert_eq!(messages[2]["content"], FAILED);
                let feedback = messages[3]["content"].as_str().unwrap();
                assert!(feedback.contains("missing closing YAML fence"));
                assert!(feedback.contains("exactly one valid YAML action"));
                assert!(!feedback.contains(crate::child_agent::SYSTEM));
                assert!(feedback.contains("no artifact was stored by it"));
                assert!(feedback.contains("pending required outputs = [\"correctness.md\"]"));
                assert!(feedback.len() < 1400, "{feedback}");
                Ok("action: artifact\nname: correctness.md\ncontent: Repaired report".into())
            }
            6 => Ok("action: finish".into()),
            _ => panic!("Unexpected messages"),
        }
    }
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), false);
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(repair);
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    let history = engine.store.history(&done).unwrap();
    assert!(history.iter().any(|e| e.2 == "parallel.child-response"
        && serde_json::from_str::<Value>(&e.3).unwrap()["response"] == FAILED));
    assert!(history
        .iter()
        .any(|e| e.2 == "parallel.child-turn" && e.3.contains("missing closing YAML fence")));
    assert!(history.iter().any(|e| e.2 == "parallel.child-turn"
        && serde_json::from_str::<Value>(&e.3).unwrap()["validation_error"]
            == "missing closing YAML fence"));
    assert!(!history
        .iter()
        .any(|e| e.2 == "parallel.child-tool-requested"));
    assert_eq!(calls.lock().unwrap().requests.len(), 4);
}

#[tokio::test]
async fn child_unknown_tool_repair_is_profile_scoped_and_retains_original_diagnostic() {
    const FAILED: &str = "action: tool\ntool: listdir\npath: .";
    fn response(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] == SYSTEM {
            return Ok("SIBLING_REPORT".into());
        }
        match messages.len() {
            2 => Ok(FAILED.into()),
            4 => {
                assert_eq!(messages[2]["content"], FAILED);
                let feedback = messages[3]["content"].as_str().unwrap();
                assert!(feedback.contains("child-enabled tool names: read"));
                assert!(feedback.contains("Active child tools: read."));
                assert!(!feedback.contains("write, shell, web, check"));
                Ok("action: tool\ntool: read\npath: probe.txt".into())
            }
            6 => {
                assert!(messages[5]["content"]
                    .as_str()
                    .unwrap()
                    .contains("NATIVE_READ_EVIDENCE"));
                Ok(
                    "action: artifact\nname: correctness.md\ncontent: Report from native read"
                        .into(),
                )
            }
            8 => Ok("action: finish".into()),
            _ => panic!("Unexpected prepared child conversation"),
        }
    }
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), false);
    fs::write(root.path().join("probe.txt"), "NATIVE_READ_EVIDENCE").unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(response);
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    let history = engine.store.history(&done).unwrap();
    let original = crate::tools::parse_action(FAILED)
        .err()
        .unwrap()
        .to_string();
    assert!(history.iter().any(|e| e.2 == "parallel.child-response"
        && serde_json::from_str::<Value>(&e.3).unwrap()["response"] == FAILED));
    let rejected = history
        .iter()
        .filter(|e| e.2 == "parallel.child-turn")
        .filter_map(|e| serde_json::from_str::<Value>(&e.3).ok())
        .find(|v| v["validation_error"].is_string())
        .unwrap();
    assert_eq!(rejected["validation_error"], original);
    assert!(rejected["result"]
        .as_str()
        .unwrap()
        .contains("Active child tools: read."));
    assert!(!rejected["result"]
        .as_str()
        .unwrap()
        .contains("write, shell, web, check"));
    let requests = history
        .iter()
        .filter(|e| e.2 == "parallel.child-tool-requested")
        .collect::<Vec<_>>();
    assert_eq!(requests.len(), 1, "rejected listdir must not dispatch");
    assert_eq!(
        serde_json::from_str::<Value>(&requests[0].3).unwrap()["action"]["tool"],
        "read"
    );
    assert_eq!(calls.lock().unwrap().requests.len(), 5);
}

#[tokio::test]
async fn phased_child_rejects_combined_report_and_reopens_with_identical_completion_request() {
    const COMBINED: &str = "```yaml\naction: artifact\nname: correctness.md\ncontent: rejected\n```\n```yaml\naction: finish\n```";
    fn response(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] == SYSTEM {
            return Ok("SIBLING_REPORT".into());
        }
        let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        let phase = packet["host_execution_phase"].as_str().unwrap();
        match messages.len() {
            2 => {
                assert!(phase.contains("register correctness.md"));
                Ok(COMBINED.into())
            }
            4 => {
                assert_eq!(messages[2]["content"], COMBINED);
                assert!(messages[3]["content"]
                    .as_str()
                    .unwrap()
                    .contains("multiple fenced blocks"));
                assert!(phase.contains("Finish is a later phase"));
                Ok("action: artifact\nname: correctness.md\ncontent: |\n  # Findings\n  ```rust\n  let value = 1;\n  ```\n  Report retained without running code.".into())
            }
            6 => {
                assert!(phase.contains("only action: finish"));
                Err("fixture transport failure after registration".into())
            }
            _ => panic!("Unexpected prepared child input"),
        }
    }
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), false);
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(response);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let snapshot = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    let child = &snapshot.jobs()[0];
    let raw_bytes = serde_json::to_vec(&child.messages).unwrap().len();
    assert!(crate::child_agent::check_limit(child, raw_bytes).is_err());
    let prepared_bytes = serde_json::to_vec(
        &child
            .agent
            .as_ref()
            .unwrap()
            .prepare_messages(&child.messages, &child.output),
    )
    .unwrap()
    .len();
    crate::child_agent::check_limit(child, prepared_bytes).unwrap();
    assert!(child
        .agent
        .as_ref()
        .unwrap()
        .draft
        .as_ref()
        .unwrap()
        .contains("```rust"));
    assert!(!child.messages[1]["content"]
        .as_str()
        .unwrap()
        .contains("host_execution_phase"));
    let failed = calls
        .lock()
        .unwrap()
        .requests
        .iter()
        .find(|messages| messages.len() == 6)
        .unwrap()
        .clone();
    let mut reopened = Engine::open(root.path()).unwrap();
    let resumed = script(&mut reopened, vec![Ok("action: finish")]);
    reopened.resume_saved(&s.id).await.unwrap();
    assert_eq!(resumed.lock().unwrap().requests[0], failed);
    let done = reopened.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    let artifacts = reopened.store.artifacts(&done, "session").unwrap();
    assert!(artifacts
        .iter()
        .any(|artifact| artifact.name == "correctness.md" && artifact.content.contains("```rust")));
    let history = reopened.store.history(&done).unwrap();
    assert!(history.iter().any(
        |event| event.2 == "parallel.child-turn" && event.3.contains("multiple fenced blocks")
    ));
    assert!(!history
        .iter()
        .any(|event| event.2 == "parallel.child-tool-requested"));
}

#[tokio::test]
async fn changing_selected_provider_profile_blocks_saved_children_before_dispatch() {
    fn pause(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] == SYSTEM {
            Ok("SIBLING_REPORT".into())
        } else {
            Err("fixture pause before child report".into())
        }
    }
    let (root, engine, s) = fixture();
    declare_agents(root.path(), false);
    let path = root.path().join("greenlight.yaml");
    let original = fs::read_to_string(&path).unwrap();
    let profiles = "\nprovider_profiles:\n  local-a:\n    model: fixture\n    auth: none\n    base_url: http://127.0.0.1:11434/v1\n  local-b:\n    model: fixture\n    auth: none\n    base_url: http://127.0.0.1:11434/v1\nprovider_profile: local-a\n";
    let configured = format!("{original}{profiles}");
    fs::write(&path, &configured).unwrap();
    drop(engine);
    let mut engine = Engine::open(root.path()).unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(pause);
    engine.run(&s.id, None, None).await.unwrap();
    assert_eq!(engine.store.session(&s.id).unwrap().status, "blocked");
    for changed in [
        configured.replace("provider_profile: local-a", "provider_profile: local-b"),
        configured.replace("11434", "11435"),
        configured.replace("provider_profile: local-a", "provider_profile: default"),
    ] {
        fs::write(&path, changed).unwrap();
        let mut reopened = Engine::open(root.path()).unwrap();
        let calls = script(&mut reopened, vec![]);
        assert!(reopened.resume_saved(&s.id).await.is_err());
        assert!(calls.lock().unwrap().requests.is_empty());
    }
    fs::write(&path, &configured).unwrap();
    let mut reopened = Engine::open(root.path()).unwrap();
    script(
        &mut reopened,
        vec![
            Ok("action: artifact\nname: correctness.md\ncontent: Report"),
            Ok("action: finish"),
        ],
    );
    reopened.resume_saved(&s.id).await.unwrap();
    assert_eq!(reopened.store.session(&s.id).unwrap().status, "completed");
}

#[tokio::test]
async fn queued_guidance_does_not_hide_unanswered_question_from_application_readers() {
    use crate::application::{
        Application, ConversationTarget, LiveApplication, Query, Target, Value as ApplicationValue,
    };
    let (root, mut engine, session) = fixture();
    declare_agents(root.path(), false);
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(question_response);
    engine.run(&session.id, None, None).await.unwrap();
    let session = engine.store.session(&session.id).unwrap();
    let snapshot = engine.store.reviewer_snapshot(&session).unwrap().unwrap();
    engine
        .store
        .queue_reviewer_guidance(
            root.path(),
            &session,
            &snapshot.checkpoint.id,
            "correctness",
            "Keep the exact identifiers",
        )
        .unwrap();
    let count = calls.lock().unwrap().requests.len();
    let snapshot = engine.store.reviewer_snapshot(&session).unwrap().unwrap();
    assert!(snapshot.states[0].waiting_reply());
    assert_eq!(snapshot.states[0].queued_guidance, 1);
    assert_eq!(
        snapshot.states[0].to_string(),
        "Waiting for your reply · 1 guidance queued"
    );
    let application = LiveApplication::new(&engine.store);
    let target = Target::from(&session);
    let (_, value) = application
        .query(&target, Query::Reviewers)
        .unwrap()
        .unpack(&target)
        .unwrap();
    let ApplicationValue::Reviewers(Some(reviewers)) = value else {
        panic!("Missing reviewers")
    };
    let child = &reviewers.jobs[0].target;
    let question = child
        .question
        .as_ref()
        .expect("Queued guidance must not hide a question");
    for query in [
        Query::ChildConversation(ConversationTarget::from(child)),
        Query::InboxChild {
            job: child.job.clone(),
            attempt: child.attempt.clone(),
            question: Some(question.id.clone()),
        },
    ] {
        application
            .query(&target, query)
            .unwrap()
            .unpack(&target)
            .unwrap();
    }
    assert_eq!(
        calls.lock().unwrap().requests.len(),
        count,
        "Read-only inspection must not dispatch"
    );
}
