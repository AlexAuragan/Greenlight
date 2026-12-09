//! The runnable example is the acceptance fixture: no independently maintained YAML copy.
use super::*;
const FILES: &[(&str, &str)] = &[
    (
        "gl021-audit/workflow.yaml",
        include_str!("../examples/gl021/workflows/gl021-audit/workflow.yaml"),
    ),
    (
        "gl021-audit/review.md",
        include_str!("../examples/gl021/workflows/gl021-audit/review.md"),
    ),
    (
        "gl021-audit/conclude.md",
        include_str!("../examples/gl021/workflows/gl021-audit/conclude.md"),
    ),
    (
        "gl021-worker/workflow.yaml",
        include_str!("../examples/gl021/workflows/gl021-worker/workflow.yaml"),
    ),
    (
        "gl021-worker/collect.md",
        include_str!("../examples/gl021/workflows/gl021-worker/collect.md"),
    ),
    (
        "gl021-worker/critique.md",
        include_str!("../examples/gl021/workflows/gl021-worker/critique.md"),
    ),
    (
        "gl021-worker/confirm.md",
        include_str!("../examples/gl021/workflows/gl021-worker/confirm.md"),
    ),
    (
        "gl021-worker/summarize.md",
        include_str!("../examples/gl021/workflows/gl021-worker/summarize.md"),
    ),
    (
        "gl021-collect/workflow.yaml",
        include_str!("../examples/gl021/workflows/gl021-collect/workflow.yaml"),
    ),
    (
        "gl021-collect/gather.md",
        include_str!("../examples/gl021/workflows/gl021-collect/gather.md"),
    ),
];
fn sample() -> (tempfile::TempDir, Engine, Session) {
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("greenlight.yaml"),
        "provider:\n  model: fixture\n  pricing_discovery: false\npermissions:\n  read: ask\n",
    )
    .unwrap();
    for (name, body) in FILES {
        let path = root.path().join("workflows").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    fs::write(
        root.path().join("README.md"),
        "# Example project\nGL021_NATIVE_EVIDENCE\n",
    )
    .unwrap();
    let engine = Engine::open(root.path()).unwrap();
    let s = engine
        .store
        .create("gl021-audit", "Audit the example project", "review")
        .unwrap();
    (root, engine, s)
}
fn response(messages: &[Value]) -> std::result::Result<String, String> {
    let has_artifact = messages.iter().any(|m| {
        m["role"] == "assistant"
            && m["content"]
                .as_str()
                .is_some_and(|s| s.starts_with("action: artifact"))
    });
    if messages[0]["content"] == crate::agent_protocol::SYSTEM {
        let context = messages[1]["content"].as_str().unwrap();
        assert!(context.contains("CORRECTNESS_WITH_USER_EVIDENCE"));
        assert!(context.contains("SAFETY_REPORT"));
        return Ok(if has_artifact {"action: finish\nsummary: Child reports consumed; user checks remain unverified"}else{"action: artifact\nname: audit-summary.md\ncontent: AUDIT_FINAL; user checks are not independently verified"}.into());
    }
    let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
    let job = packet["review_job"].as_str().unwrap();
    if messages[0]["content"] == SYSTEM {
        let task = packet["review_task"].as_str().unwrap();
        assert_eq!(packet["child_workflow"]["step"], "critique");
        assert_eq!(packet["artifacts"][0]["name"], "collection.md");
        assert!(packet["artifacts"][0]["content"]
            .as_str()
            .unwrap()
            .contains("NATIVE_EVIDENCE"));
        assert!(!packet.to_string().contains("OBSERVED_REVIEW_"));
        return Ok(format!("OBSERVED_REVIEW_{job}_{task}; advice only"));
    }
    match packet["child_workflow"]["step"].as_str().unwrap() {
        "collect--gather" => {
            assert_eq!(
                packet["child_workflow"]["definition"]["workflow"],
                "gl021-collect"
            );
            if has_artifact {
                return Ok("action: finish".into());
            }
            if messages.len() == 2 {
                return Ok("action: tool\ntool: read\npath: README.md".into());
            }
            assert!(messages.last().unwrap()["content"]
                .as_str()
                .unwrap()
                .contains("GL021_NATIVE_EVIDENCE"));
            Ok(format!("action: artifact\nname: evidence.md\ncontent: NATIVE_EVIDENCE_{job}; README.md cited"))
        }
        "summarize" => {
            let artifact = &packet["artifacts"][0];
            assert_eq!(artifact["name"], "critiques.md");
            assert_eq!(artifact["human_approvals"].as_array().unwrap().len(), 1);
            let bundle = artifact["content"].as_str().unwrap();
            assert!(bundle.contains(&format!("OBSERVED_REVIEW_{job}_evidence")));
            assert!(!bundle.contains(if job == "correctness" {
                "OBSERVED_REVIEW_safety_"
            } else {
                "OBSERVED_REVIEW_correctness_"
            }));
            if has_artifact {
                return Ok("action: finish".into());
            }
            if job == "correctness" {
                if messages.len() == 2 {
                    return Ok("action: ask_user\ninput: Which checks did you run?".into());
                }
                let text = serde_json::to_string(messages).unwrap();
                assert!(text.contains("MANUAL_CHECK_REPLY"));
                assert!(text.contains("PRESERVE_UNCERTAINTY"));
                Ok("action: artifact\nname: report.md\ncontent: CORRECTNESS_WITH_USER_EVIDENCE; checks not independently verified".into())
            } else {
                Ok("action: artifact\nname: report.md\ncontent: SAFETY_REPORT; supplied evidence only".into())
            }
        }
        step => panic!("Unexpected sample step {step}"),
    }
}
#[tokio::test]
async fn child_contract_example_routes_reverse_approvals_then_reopens_question_without_replaying_work(
) {
    let (root, mut engine, s) = sample();
    let (prompts, answers) = attach_frontend(&mut engine);
    let path = root.path().to_owned();
    let id = s.id.clone();
    let frontend = std::thread::spawn(move || {
        let store = crate::store::Store::open(&path).unwrap();
        for human in [false, true] {
            let first = prompts
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
            let second = prompts
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap();
            assert_ne!(
                first.origin.as_ref().unwrap().scope_id,
                second.origin.as_ref().unwrap().scope_id
            );
            for prompt in [&second, &first] {
                let origin = prompt.origin.as_ref().unwrap();
                assert_eq!(origin.workflow, "gl021-audit");
                assert_eq!(origin.step, "review");
                assert_eq!(
                    prompt.mode == crate::approval_prompt::ApprovalMode::Human,
                    human
                );
                assert!(origin.child.as_deref().unwrap().ends_with(if human {
                    "/confirm"
                } else {
                    "/collect--gather"
                }));
                if human {
                    let review = prompt.review.as_ref().unwrap();
                    assert_eq!(review.documents.len(), 1);
                    assert_eq!(review.documents[0].name, "critiques.md");
                    store
                        .check_child_review(&store.session(&id).unwrap(), review)
                        .unwrap();
                }
                answers.send(prompt.reply("y")).unwrap();
            }
        }
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(response);
    engine.run(&s.id, None, None).await.unwrap();
    frontend.join().unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let snap = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    assert_eq!(snap.checkpoint.schema_version, 13);
    assert!(snap.jobs()[1].report.is_some());
    let question = snap.jobs()[0]
        .agent
        .as_ref()
        .unwrap()
        .question
        .as_ref()
        .unwrap();
    assert!(engine
        .store
        .artifacts(&paused, "session")
        .unwrap()
        .is_empty());
    assert!(engine.store.steering(&paused).unwrap().is_none());
    assert_eq!(calls.lock().unwrap().requests.len(), 13);
    engine
        .store
        .queue_reviewer_guidance(
            root.path(),
            &paused,
            &snap.checkpoint.id,
            "correctness",
            "PRESERVE_UNCERTAINTY",
        )
        .unwrap();
    engine
        .store
        .answer_child_question(
            root.path(),
            &paused,
            snap.checkpoint.attempt.as_deref().unwrap(),
            "correctness",
            &question.id,
            "MANUAL_CHECK_REPLY: /restart is literal user text; manual timing 42ms",
        )
        .unwrap();
    drop(engine);
    let mut resumed = Engine::open(root.path()).unwrap();
    let (prompts, _answers) = attach_frontend(&mut resumed);
    let calls = script(&mut resumed, vec![]);
    calls.lock().unwrap().responder = Some(response);
    let readme = root.path().join("README.md");
    let original = fs::read_to_string(&readme).unwrap();
    fs::write(&readme, "external source change").unwrap();
    assert!(resumed.resume_saved(&s.id).await.is_err());
    assert!(calls.lock().unwrap().requests.is_empty());
    fs::write(&readme, &original).unwrap();
    tokio::time::timeout(
        std::time::Duration::from_secs(10),
        resumed.resume_saved_reviewer(&s.id, &snap.checkpoint.id, "correctness"),
    )
    .await
    .expect("Continuation unexpectedly waited for a replayed approval")
    .unwrap();
    let done = resumed.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(done.current_step, "conclude");
    assert_eq!(calls.lock().unwrap().requests.len(), 4);
    assert!(prompts.try_recv().is_err());
    assert_eq!(fs::read_to_string(readme).unwrap(), original);
    assert_eq!(
        resumed
            .store
            .usage_report(&done, Scope::Session)
            .unwrap()
            .totals
            .requests,
        17
    );
    let reports = resumed.store.artifacts(&done, "session").unwrap();
    assert_eq!(reports.len(), 3);
    assert!(reports
        .iter()
        .any(|a| a.name == "audit-summary.md" && a.content.contains("AUDIT_FINAL")));
    let history = resumed.store.history(&done).unwrap();
    for (kind, count) in [
        ("parallel.child-tool-requested", 2),
        ("parallel.child-review-returned", 4),
        ("parallel.child-gate-approved", 2),
        ("parallel.child-answer-applied", 1),
        ("parallel.review-guidance-applied", 1),
    ] {
        assert_eq!(
            history.iter().filter(|e| e.2 == kind).count(),
            count,
            "{kind}"
        );
    }
    assert!(!history
        .iter()
        .any(|e| e.2 == "file.changed" || e.2 == "manager.restart-authorized"));
}
#[tokio::test]
async fn child_contract_noninteractive_cli_refuses_human_gates_before_dispatch() {
    let name = concat!(
        module_path!(),
        "::child_contract_noninteractive_cli_refuses_human_gates_before_dispatch"
    );
    if crate::approval_prompt::run_noninteractive_process(name.split_once("::").unwrap().1) {
        return;
    }
    let (_root, mut engine, s) = sample();
    let calls = script(&mut engine, vec![]);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    assert!(calls.lock().unwrap().requests.is_empty());
    assert!(engine
        .store
        .history(&paused)
        .unwrap()
        .iter()
        .any(|e| e.2 == "step.error"
            && e.3
                .contains("human gates require an interactive terminal or TUI")));
}

#[tokio::test]
async fn child_contract_cli_terminal_routes_reads_and_human_gates_to_literal_question_pause() {
    let name = concat!(
        module_path!(),
        "::child_contract_cli_terminal_routes_reads_and_human_gates_to_literal_question_pause"
    );
    let name = name.split_once("::").unwrap().1;
    if let Some(transcript) = crate::approval_prompt::run_pty_process(name) {
        assert_eq!(transcript.matches("[Decision ").count(), 4);
        for child in [
            "correctness/collect--gather",
            "safety/collect--gather",
            "correctness/confirm",
            "safety/confirm",
        ] {
            assert!(transcript.contains(child), "{transcript}");
        }
        assert!(transcript.contains("Saved document: critiques.md"));
        assert!(transcript.contains("OBSERVED_REVIEW_"));
        return;
    }
    let (_root, mut engine, s) = sample();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(response);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let snapshot = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    assert!(snapshot.jobs()[1].report.is_some());
    assert!(snapshot.jobs()[0]
        .agent
        .as_ref()
        .unwrap()
        .question
        .is_some());
    let history = engine.store.history(&paused).unwrap();
    assert_eq!(
        history
            .iter()
            .filter(|e| e.2 == "parallel.child-gate-approved")
            .count(),
        2
    );
    assert_eq!(
        history
            .iter()
            .filter(|e| e.2 == "parallel.child-tool-requested")
            .count(),
        2
    );
    assert!(!calls.lock().unwrap().requests.is_empty());
}
