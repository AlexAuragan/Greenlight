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
        assert!(format!("{error:#}").contains("exactly tools: [read]"));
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
