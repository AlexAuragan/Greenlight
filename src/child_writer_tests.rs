//! Real private filesystem proposals with scripted model output; never live writes.
use super::*;

async fn writers(both: bool) -> (tempfile::TempDir, Engine, Session) {
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), both);
    use std::os::unix::fs::PermissionsExt;
    fs::write(root.path().join("script.sh"), "#!/bin/sh\n").unwrap();
    fs::set_permissions(
        root.path().join("script.sh"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    fs::write(root.path().join("binary.dat"), [0xff]).unwrap();

    let path = root.path().join("workflows/demo/review.md");
    let text = fs::read_to_string(&path).unwrap();
    let (header, body) = crate::config::frontmatter(&text).unwrap();
    let mut header: Value = serde_yaml::from_str(header).unwrap();
    for task in header["review"]["tasks"].as_array_mut().unwrap() {
        if task["agent"].is_object() {
            task["agent"]["tools"] = json!(["read", "write"]);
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
    engine.tools.policies.write = "allow".into();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(|_| Ok("SIBLING_REPORT".into()));
    engine.run(&s.id, None, None).await.unwrap();
    let s = engine.store.session(&s.id).unwrap();
    assert_eq!(s.status, "blocked");
    assert_eq!(calls.lock().unwrap().requests.len(), usize::from(!both));
    assert_eq!(
        engine
            .store
            .pending_continuation(&s, false)
            .unwrap()
            .unwrap()
            .schema_version,
        14
    );
    (root, engine, s)
}
fn proposal(messages: &[Value]) -> std::result::Result<String, String> {
    assert_eq!(messages[0]["content"], crate::child_agent::WRITER_SYSTEM);
    let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
    let child = packet["review_job"].as_str().unwrap();
    match messages.len() {
        2 => Ok(format!(
            "action: tool\ntool: write\npath: source.txt\ncontent: {child}_proposal"
        )),
        4 => {
            assert!(messages.last().unwrap()["content"]
                .as_str()
                .unwrap()
                .contains("Private proposal saved"));
            Ok(format!(
                "action: tool\ntool: write\npath: new-{child}.txt\ncontent: new {child}"
            ))
        }
        6 => Ok("action: tool\ntool: read\npath: source.txt".into()),
        8 => {
            assert!(messages.last().unwrap()["content"]
                .as_str()
                .unwrap()
                .contains(&format!("{child}_proposal")));
            Ok(format!(
                "action: artifact\nname: {}\ncontent: Proposed {child}; no tests run",
                packet["output"].as_str().unwrap()
            ))
        }
        10 => Ok("action: finish\nsummary: Private proposals only".into()),
        _ => panic!("Unexpected writer messages: {messages:?}"),
    }
}
#[tokio::test]
async fn inline_writers_edit_independent_bound_copies_and_retain_reviewable_diffs_without_live_edits(
) {
    let (root, mut engine, s) = writers(true).await;
    let first = engine
        .prepare_child_workspace(&s.id, "correctness")
        .unwrap();
    engine
        .bind_child_workspace(&s.id, "correctness", &first.id)
        .unwrap();
    let second = engine.prepare_child_workspace(&s.id, "risks").unwrap();
    engine
        .bind_child_workspace(&s.id, "risks", &second.id)
        .unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(proposal);
    engine.resume_saved(&s.id).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 10);
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
    for (receipt, child) in [(&first, "correctness"), (&second, "risks")] {
        let source = engine
            .store
            .directory
            .join("child-workspaces")
            .join(&receipt.directory)
            .join("source");
        assert_eq!(
            fs::read_to_string(source.join("source.txt")).unwrap(),
            format!("{child}_proposal")
        );
        let diff = crate::child_editor::diff(&engine.store, &done, &receipt.id).unwrap();
        assert!(diff.contains("frozen source"));
        assert!(diff.contains(&format!("+{child}_proposal")));
        assert!(diff.contains(&format!("new-{child}.txt")));
        assert!(!root.path().join(format!("new-{child}.txt")).exists());
        fs::write(source.join(format!("new-{child}.txt")), "manual \u{1b}[2J").unwrap();
        let display = crate::child_editor::diff(&engine.store, &done, &receipt.id).unwrap();
        assert!(!display.contains('\u{1b}'));
        assert!(display.contains("\\u{1b}"));
    }
    assert!(!engine
        .store
        .history(&done)
        .unwrap()
        .iter()
        .any(|e| e.2 == "file.changed"));
    let snapshot = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
    assert!(snapshot
        .jobs()
        .iter()
        .all(|job| job.agent.as_ref().unwrap().workspace.is_some()));
}
#[tokio::test]
async fn writer_reopen_reuses_confirmed_write_and_refuses_external_copy_or_progress_drift_before_inference(
) {
    let (root, mut engine, s) = writers(false).await;
    let receipt = engine
        .prepare_child_workspace(&s.id, "correctness")
        .unwrap();
    engine
        .bind_child_workspace(&s.id, "correctness", &receipt.id)
        .unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(|messages| {
        if messages.len() == 2 {
            proposal(messages)
        } else {
            Err("pause after confirmed write".into())
        }
    });
    engine.resume_saved(&s.id).await.unwrap();
    let cp = engine
        .store
        .pending_continuation(&s, false)
        .unwrap()
        .unwrap();
    let Frame::ParallelReview { jobs, .. } = cp.frame else {
        panic!("missing group")
    };
    assert_eq!(jobs[0].messages.len(), 4);
    assert!(jobs[1].report.is_some());
    let holder = engine
        .store
        .directory
        .join("child-workspaces")
        .join(&receipt.directory);
    let progress = fs::read(holder.join("progress.json")).unwrap();
    let mut reopened = Engine::open(root.path()).unwrap();
    reopened.tools.policies.write = "allow".into();
    let calls = script(&mut reopened, vec![]);
    calls.lock().unwrap().responder = Some(proposal);
    fs::write(holder.join("source/source.txt"), "outside edit").unwrap();
    reopened.resume_saved(&s.id).await.unwrap();
    assert!(calls.lock().unwrap().requests.is_empty());
    fs::write(holder.join("source/source.txt"), "correctness_proposal").unwrap();
    fs::write(holder.join("progress.json"), b"{}").unwrap();
    reopened.resume_saved(&s.id).await.unwrap();
    assert!(calls.lock().unwrap().requests.is_empty());
    fs::write(holder.join("progress.json"), progress).unwrap();
    reopened.resume_saved(&s.id).await.unwrap();
    assert_eq!(reopened.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 4); // First write and completed sibling were retained.
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
}
#[tokio::test]
async fn writer_binding_refuses_foreign_changed_or_reused_copies_and_existing_read_only_profiles() {
    let (root, engine, s) = writers(true).await;
    let first = engine
        .prepare_child_workspace(&s.id, "correctness")
        .unwrap();
    assert!(engine
        .bind_child_workspace(&s.id, "risks", &first.id)
        .is_err());
    let source = engine
        .store
        .directory
        .join("child-workspaces")
        .join(&first.directory)
        .join("source/source.txt");
    fs::write(&source, "manual drift").unwrap();
    assert!(engine
        .bind_child_workspace(&s.id, "correctness", &first.id)
        .is_err());
    let fresh = engine
        .prepare_child_workspace(&s.id, "correctness")
        .unwrap();
    engine
        .bind_child_workspace(&s.id, "correctness", &fresh.id)
        .unwrap();
    assert!(engine
        .bind_child_workspace(&s.id, "correctness", &fresh.id)
        .is_err());
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
    let (root, mut reader, s) = fixture();
    declare_agents(root.path(), false);
    script(&mut reader, vec![Err("pause"), Ok("SIBLING_REPORT")]);
    reader.run(&s.id, None, None).await.unwrap();
    let copy = reader
        .prepare_child_workspace(&s.id, "correctness")
        .unwrap();
    assert!(reader
        .bind_child_workspace(&s.id, "correctness", &copy.id)
        .is_err());
}

#[tokio::test]
async fn writer_unknown_postwrite_checkpoint_outcome_never_replays_or_dispatches_again() {
    let (root, mut engine, s) = writers(false).await;
    let receipt = engine
        .prepare_child_workspace(&s.id, "correctness")
        .unwrap();
    engine
        .bind_child_workspace(&s.id, "correctness", &receipt.id)
        .unwrap();
    engine.store.db.execute_batch("CREATE TRIGGER reject_private_write_boundary BEFORE INSERT ON events WHEN NEW.kind='parallel.child-turn' AND json_extract(NEW.data,'$.result') LIKE 'write returned:%' BEGIN SELECT RAISE(ABORT,'fixture private publication failure'); END;").unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(proposal);
    engine.resume_saved(&s.id).await.unwrap();
    assert_eq!(calls.lock().unwrap().requests.len(), 1);
    let private = engine
        .store
        .directory
        .join("child-workspaces")
        .join(&receipt.directory)
        .join("source/source.txt");
    assert_eq!(
        fs::read_to_string(&private).unwrap(),
        "correctness_proposal"
    );
    engine
        .store
        .db
        .execute_batch("DROP TRIGGER reject_private_write_boundary")
        .unwrap();
    let mut reopened = Engine::open(root.path()).unwrap();
    let calls = script(&mut reopened, vec![]);
    calls.lock().unwrap().responder = Some(proposal);
    reopened.resume_saved(&s.id).await.unwrap();
    assert!(calls.lock().unwrap().requests.is_empty());
    assert_eq!(reopened.store.session(&s.id).unwrap().status, "blocked");
    assert_eq!(
        fs::read_to_string(&private).unwrap(),
        "correctness_proposal"
    );
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
}

#[tokio::test]
async fn writer_denied_permission_remains_scoped_and_leaves_both_private_and_live_preimages() {
    let (root, mut engine, s) = writers(false).await;
    let receipt = engine
        .prepare_child_workspace(&s.id, "correctness")
        .unwrap();
    engine
        .bind_child_workspace(&s.id, "correctness", &receipt.id)
        .unwrap();
    engine.tools.policies.write = "ask".into();
    let (prompts, answers) = attach_frontend(&mut engine);
    let frontend = std::thread::spawn(move || {
        let prompt = prompts
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert_eq!(
            prompt.origin.as_ref().unwrap().child.as_deref(),
            Some("correctness")
        );
        assert!(prompt.content.contains("proposal only"));
        answers.send(prompt.reply("n")).unwrap();
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(|messages| match messages.len() {
        2 => proposal(messages),
        4 => {
            assert!(messages.last().unwrap()["content"]
                .as_str()
                .unwrap()
                .contains("user denied write"));
            Ok("action: artifact\nname: correctness.md\ncontent: User denied the proposal; nothing applied".into())
        }
        6 => Ok("action: finish".into()),
        _ => panic!("Unexpected messages"),
    });
    engine.resume_saved(&s.id).await.unwrap();
    frontend.join().unwrap();
    let private = engine
        .store
        .directory
        .join("child-workspaces")
        .join(&receipt.directory)
        .join("source/source.txt");
    assert_eq!(fs::read_to_string(private).unwrap(), "frozen source");
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
    assert!(engine
        .store
        .history(&s)
        .unwrap()
        .iter()
        .any(|e| e.2 == "permission.decision" && e.3.contains("denied by user")));
}

#[tokio::test]
async fn writer_rejects_outside_private_executable_binary_and_oversized_changes() {
    let (root, mut engine, s) = writers(false).await;
    let receipt = engine
        .prepare_child_workspace(&s.id, "correctness")
        .unwrap();
    engine
        .bind_child_workspace(&s.id, "correctness", &receipt.id)
        .unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(|messages| {
        let turn = (messages.len() - 2) / 2;
        let action = match turn {
            0 => "action: tool\ntool: write\npath: ../outside.txt\ncontent: rejected".into(),
            1 => "action: tool\ntool: write\npath: .env\ncontent: rejected".into(),
            2 => "action: tool\ntool: write\npath: script.sh\ncontent: rejected".into(),
            3 => "action: tool\ntool: write\npath: binary.dat\ncontent: rejected".into(),
            5 => format!("action: tool\ntool: write\npath: source.txt\ncontent: {}", "x".repeat(100_001)),
            4 => "action: tool\ntool: shell\ninput: touch outside.txt".into(),
            6 => "action: artifact\nname: correctness.md\ncontent: Unsupported operations were refused".into(),
            7 => "action: finish".into(),
            _ => panic!("Unexpected turn"),
        };
        Ok(action)
    });
    engine.resume_saved(&s.id).await.unwrap();
    assert_eq!(engine.store.session(&s.id).unwrap().status, "blocked");
    let source = engine
        .store
        .directory
        .join("child-workspaces")
        .join(&receipt.directory)
        .join("source");
    assert_eq!(
        fs::read_to_string(source.join("source.txt")).unwrap(),
        "frozen source"
    );
    assert_eq!(
        fs::read_to_string(source.join("script.sh")).unwrap(),
        "#!/bin/sh\n"
    );
    assert_eq!(fs::read(source.join("binary.dat")).unwrap(), [0xff]);
    assert!(!source.join(".env").exists());
    assert!(!source.parent().unwrap().join("outside.txt").exists());
    assert!(!root.path().join("outside.txt").exists());
}

#[tokio::test]
async fn stopping_writer_during_permission_expires_the_reply_and_joins_without_a_private_write() {
    let (root, mut engine, s) = writers(false).await;
    let receipt = engine
        .prepare_child_workspace(&s.id, "correctness")
        .unwrap();
    engine
        .bind_child_workspace(&s.id, "correctness", &receipt.id)
        .unwrap();
    engine.tools.policies.write = "ask".into();
    let (prompts, answers) = attach_frontend(&mut engine);
    let path = root.path().to_owned();
    let id = s.id.clone();
    let frontend = std::thread::spawn(move || {
        let prompt = prompts
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let store = crate::store::Store::open(&path).unwrap();
        let s = store.session(&id).unwrap();
        let cp = store.pending_continuation(&s, false).unwrap().unwrap();
        store
            .request_reviewer_stop(&s, &cp.id, "correctness")
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while prompt.live.is_pending() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        answers.send(prompt.reply("y")).unwrap(); // Expired permission is not a write grant.
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(proposal);
    engine.resume_saved(&s.id).await.unwrap();
    frontend.join().unwrap();
    let private = engine
        .store
        .directory
        .join("child-workspaces")
        .join(&receipt.directory)
        .join("source/source.txt");
    assert_eq!(fs::read_to_string(private).unwrap(), "frozen source");
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
    assert_eq!(engine.store.session(&s.id).unwrap().status, "blocked");
    assert!(engine.store.project_status().unwrap().is_none());
}

#[path = "child_import_tests.rs"]
mod imports;

#[tokio::test]
async fn child_writer_example_runs_real_copies_and_guarded_imports_from_documented_files() {
    let (root, mut engine, _) = fixture();
    let folder = root.path().join("workflows/gl021-propose");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("workflow.yaml"),
        include_str!("../examples/gl021/workflows/gl021-propose/workflow.yaml"),
    )
    .unwrap();
    fs::write(
        folder.join("review.md"),
        include_str!("../examples/gl021/workflows/gl021-propose/review.md"),
    )
    .unwrap();
    engine.tools.policies.write = "allow".into();
    let s = engine
        .store
        .create(
            "gl021-propose",
            "Propose small source improvements",
            "review",
        )
        .unwrap();
    let calls = script(&mut engine, vec![]);
    engine.run(&s.id, None, None).await.unwrap();
    assert!(calls.lock().unwrap().requests.is_empty());
    let mut copies = Vec::new();
    for child in ["correctness", "risks"] {
        let copy = engine.prepare_child_workspace(&s.id, child).unwrap();
        engine.bind_child_workspace(&s.id, child, &copy.id).unwrap();
        copies.push(copy);
    }
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(proposal);
    engine.resume_saved(&s.id).await.unwrap();
    let s = engine.store.session(&s.id).unwrap();
    assert_eq!(s.status, "completed");
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
    let review = crate::child_import::review(&engine.store, &s, &copies[0].id).unwrap();
    let source = review
        .files
        .iter()
        .find(|f| f.path == "source.txt")
        .unwrap();
    assert_eq!(source.peers[0].child, "risks");
    let paths = vec!["source.txt".into()];
    assert!(engine
        .import_child_workspace(&s.id, &copies[0].id, &paths, false, &review.head)
        .is_err());
    engine
        .import_child_workspace(&s.id, &copies[0].id, &paths, true, &review.head)
        .unwrap();
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "correctness_proposal"
    );
    assert!(
        crate::child_import::status(&engine.store, &s, &copies[0].id)
            .unwrap()
            .contains("completed")
    );
    assert_eq!(calls.lock().unwrap().requests.len(), 10);
}
