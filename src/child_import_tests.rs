//! Live imports use real files, leases and journal faults with scripted child proposals.
use super::*;

async fn finished(
    both: bool,
) -> (
    tempfile::TempDir,
    Engine,
    Session,
    Vec<crate::child_workspace::Receipt>,
) {
    let (root, mut engine, s) = writers(both).await;
    let mut copies = Vec::new();
    for child in if both {
        vec!["correctness", "risks"]
    } else {
        vec!["correctness"]
    } {
        let copy = engine.prepare_child_workspace(&s.id, child).unwrap();
        engine.bind_child_workspace(&s.id, child, &copy.id).unwrap();
        copies.push(copy);
    }
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(proposal);
    engine.resume_saved(&s.id).await.unwrap();
    let s = engine.store.session(&s.id).unwrap();
    assert_eq!(s.status, "completed");
    (root, engine, s, copies)
}
fn files(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|p| p.to_string()).collect()
}

#[tokio::test]
async fn child_import_selected_files_preserve_unrelated_edits_and_require_explicit_competing_choice(
) {
    let (root, engine, s, copies) = finished(true).await;
    fs::write(root.path().join("user.txt"), "unrelated user work").unwrap();
    let text = crate::child_import::conflicts(&engine.store, &s, &copies[0].id).unwrap();
    assert!(text.contains("competing proposals"));
    assert!(text.contains("risks"));
    let before = engine
        .store
        .usage_report(&s, Scope::Session)
        .unwrap()
        .totals
        .requests;
    engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["new-correctness.txt"]),
            false,
            &head(&engine, &s, &copies[0].id),
        )
        .unwrap();
    assert_eq!(
        fs::read_to_string(root.path().join("new-correctness.txt")).unwrap(),
        "new correctness"
    );
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt"]),
            false,
            &head(&engine, &s, &copies[0].id)
        )
        .unwrap_err()
        .to_string()
        .contains("Competing proposals"));
    engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt"]),
            true,
            &head(&engine, &s, &copies[0].id),
        )
        .unwrap();
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "correctness_proposal"
    );
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[1].id,
            &files(&["source.txt"]),
            true,
            &head(&engine, &s, &copies[1].id)
        )
        .unwrap_err()
        .to_string()
        .contains("Live preimage changed"));
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt"]),
            true,
            &head(&engine, &s, &copies[0].id)
        )
        .unwrap_err()
        .to_string()
        .contains("already imported"));
    assert_eq!(engine.store.changes(&s).unwrap().len(), 2);
    assert_eq!(
        fs::read_to_string(root.path().join("user.txt")).unwrap(),
        "unrelated user work"
    );
    assert_eq!(engine.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(
        engine
            .store
            .usage_report(&s, Scope::Session)
            .unwrap()
            .totals
            .requests,
        before
    );
    let status = crate::child_import::status(&engine.store, &s, &copies[0].id).unwrap();
    assert!(status.contains("completed"));
    assert!(status.contains(&copies[0].attempt));
    assert!(status.contains("workspace run"));
    assert!(engine.store.project_status().unwrap().is_none());
}
#[tokio::test]
async fn child_import_prevalidates_entire_selection_and_refuses_live_content_mode_symlink_and_new_file_drift(
) {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let (root, engine, s, copies) = finished(false).await;
    let selection = files(&["new-correctness.txt", "source.txt"]);
    fs::write(root.path().join("source.txt"), "user changed this").unwrap();
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &selection,
            false,
            &head(&engine, &s, &copies[0].id)
        )
        .is_err());
    assert!(!root.path().join("new-correctness.txt").exists());
    fs::write(root.path().join("source.txt"), "frozen source").unwrap();
    fs::set_permissions(
        root.path().join("source.txt"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &selection,
            true,
            &head(&engine, &s, &copies[0].id)
        )
        .is_err());
    fs::set_permissions(
        root.path().join("source.txt"),
        fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("target"), "frozen source").unwrap();
    fs::remove_file(root.path().join("source.txt")).unwrap();
    symlink(
        outside.path().join("target"),
        root.path().join("source.txt"),
    )
    .unwrap();
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &selection,
            true,
            &head(&engine, &s, &copies[0].id)
        )
        .is_err());
    assert_eq!(
        fs::read_to_string(outside.path().join("target")).unwrap(),
        "frozen source"
    );
    fs::remove_file(root.path().join("source.txt")).unwrap();
    fs::write(root.path().join("source.txt"), "frozen source").unwrap();
    fs::write(root.path().join("new-correctness.txt"), "new correctness").unwrap();
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &selection,
            true,
            &head(&engine, &s, &copies[0].id)
        )
        .is_err());
    assert!(engine.store.changes(&s).unwrap().is_empty());
    assert!(!engine
        .store
        .history(&s)
        .unwrap()
        .iter()
        .any(|e| e.2 == "file.write-origin"));
}
#[tokio::test]
async fn child_import_partial_failure_records_completed_and_unattempted_paths_without_replaying() {
    let (root, engine, s, copies) = finished(false).await;
    engine.store.db.execute_batch("CREATE TRIGGER reject_second_import BEFORE INSERT ON events WHEN NEW.kind='file.write-intent' AND NEW.data LIKE '%: source.txt' BEGIN SELECT RAISE(ABORT,'fixture second-file refusal'); END;").unwrap();
    let result = engine.import_child_workspace(
        &s.id,
        &copies[0].id,
        &files(&["new-correctness.txt", "source.txt"]),
        false,
        &head(&engine, &s, &copies[0].id),
    );
    let error = format!("{:#}", result.unwrap_err());
    assert!(error.contains("completed files: [\"new-correctness.txt\"]"));
    assert_eq!(
        fs::read_to_string(root.path().join("new-correctness.txt")).unwrap(),
        "new correctness"
    );
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
    let status = crate::child_import::status(&engine.store, &s, &copies[0].id).unwrap();
    assert!(status.contains("new-correctness.txt\": completed"));
    assert!(status.contains("source.txt\": not attempted"));
    assert_eq!(engine.store.pending_write_count().unwrap(), 0);
    engine
        .store
        .db
        .execute_batch("DROP TRIGGER reject_second_import")
        .unwrap();
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["new-correctness.txt", "source.txt"]),
            false,
            &head(&engine, &s, &copies[0].id)
        )
        .is_err());
    engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt"]),
            false,
            &head(&engine, &s, &copies[0].id),
        )
        .unwrap();
    assert_eq!(engine.store.changes(&s).unwrap().len(), 2);
    assert!(engine.store.project_status().unwrap().is_none());
}
#[tokio::test]
async fn child_import_journal_completion_failure_keeps_origin_through_reconciliation_and_refuses_replay(
) {
    let (root, engine, s, copies) = finished(false).await;
    engine.store.db.execute_batch("CREATE TRIGGER reject_import_completion BEFORE INSERT ON events WHEN NEW.kind='file.changed' BEGIN SELECT RAISE(ABORT,'fixture journal completion failure'); END;").unwrap();
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt", "new-correctness.txt"]),
            false,
            &head(&engine, &s, &copies[0].id)
        )
        .is_err());
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "correctness_proposal"
    );
    assert!(!root.path().join("new-correctness.txt").exists());
    assert_eq!(engine.store.pending_write_count().unwrap(), 1);
    let status = crate::child_import::status(&engine.store, &s, &copies[0].id).unwrap();
    assert!(status.contains("source.txt\": pending"));
    assert!(status.contains("new-correctness.txt\": not attempted"));
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["new-correctness.txt"]),
            false,
            &head(&engine, &s, &copies[0].id)
        )
        .is_err());
    engine
        .store
        .db
        .execute_batch("DROP TRIGGER reject_import_completion")
        .unwrap();
    engine.store.recover_writes(root.path()).unwrap();
    assert!(
        crate::child_import::status(&engine.store, &s, &copies[0].id)
            .unwrap()
            .contains("source.txt\": completed")
    );
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt"]),
            false,
            &head(&engine, &s, &copies[0].id)
        )
        .is_err());
    engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["new-correctness.txt"]),
            false,
            &head(&engine, &s, &copies[0].id),
        )
        .unwrap();
    assert_eq!(engine.store.changes(&s).unwrap().len(), 2);
}
#[tokio::test]
async fn child_import_summary_failure_is_accounted_as_completed_native_writes_not_retried() {
    let (root, engine, s, copies) = finished(false).await;
    engine.store.db.execute_batch("CREATE TRIGGER reject_import_summary BEFORE INSERT ON events WHEN NEW.kind='parallel.child-import-completed' BEGIN SELECT RAISE(ABORT,'fixture summary failure'); END;").unwrap();
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt"]),
            false,
            &head(&engine, &s, &copies[0].id)
        )
        .unwrap_err()
        .to_string()
        .contains("summary failed"));
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "correctness_proposal"
    );
    let status = crate::child_import::status(&engine.store, &s, &copies[0].id).unwrap();
    assert!(status.contains("source.txt\": completed"));
    assert!(status.contains("incomplete or summary unavailable"));
    engine
        .store
        .db
        .execute_batch("DROP TRIGGER reject_import_summary")
        .unwrap();
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt"]),
            false,
            &head(&engine, &s, &copies[0].id)
        )
        .is_err());
    assert_eq!(engine.store.changes(&s).unwrap().len(), 1);
}
#[tokio::test]
async fn child_import_unknown_peer_refuses_even_explicit_choice_until_user_withdraws_that_copy() {
    let (root, engine, s, copies) = finished(true).await;
    let peer = engine
        .store
        .directory
        .join("child-workspaces")
        .join(&copies[1].directory);
    fs::write(peer.join("progress.json"), "{}").unwrap();
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt"]),
            true,
            &head(&engine, &s, &copies[0].id)
        )
        .is_err());
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
    crate::child_workspace::discard(&engine.store, &s, &copies[1].id).unwrap();
    engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt"]),
            false,
            &head(&engine, &s, &copies[0].id),
        )
        .unwrap();
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "correctness_proposal"
    );
}
#[tokio::test]
async fn child_import_cancelled_selection_and_live_owner_leave_all_files_unattempted() {
    let (root, engine, s, copies) = finished(false).await;
    let owner = engine
        .store
        .claim_tool_execution(&s.id, &s.active_branch)
        .unwrap();
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt"]),
            false,
            &head(&engine, &s, &copies[0].id)
        )
        .is_err());
    engine.store.finish_execution(&s.id, &owner, None).unwrap();
    drop(owner);
    engine.tools.stop.store(true, Ordering::SeqCst);
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt"]),
            false,
            &head(&engine, &s, &copies[0].id)
        )
        .unwrap_err()
        .to_string()
        .contains("completed files: []"));
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
    assert!(engine.store.changes(&s).unwrap().is_empty());
    assert!(
        crate::child_import::status(&engine.store, &s, &copies[0].id)
            .unwrap()
            .contains("not attempted")
    );
    assert!(engine.store.project_status().unwrap().is_none());
    engine.tools.stop.store(false, Ordering::SeqCst);
    engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt"]),
            false,
            &head(&engine, &s, &copies[0].id),
        )
        .unwrap();
}

fn head(engine: &Engine, s: &Session, id: &str) -> String {
    engine
        .store
        .reviewer_snapshot(s)
        .unwrap()
        .unwrap()
        .jobs()
        .iter()
        .filter_map(|job| job.agent.as_ref()?.workspace.as_ref())
        .find(|binding| binding.id == id)
        .unwrap()
        .head
        .clone()
}

#[tokio::test]
async fn child_import_stale_head_unsafe_selection_foreign_scope_and_unknown_cleanup_refuse_before_writes(
) {
    use std::{io::Write, os::unix::fs::FileExt};
    let (root, engine, s, copies) = finished(false).await;
    let expected = head(&engine, &s, &copies[0].id);
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt"]),
            false,
            "stale-head"
        )
        .unwrap_err()
        .to_string()
        .contains("Proposal head changed"));
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["../outside"]),
            true,
            &expected
        )
        .is_err());
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt", "source.txt"]),
            true,
            &expected
        )
        .is_err());
    let other = engine
        .store
        .create("demo", "other session", "review")
        .unwrap();
    assert!(engine
        .import_child_workspace(
            &other.id,
            &copies[0].id,
            &files(&["source.txt"]),
            true,
            &expected
        )
        .is_err());
    let unknown = uuid::Uuid::new_v4().to_string();
    assert!(engine
        .import_child_workspace(&s.id, &unknown, &files(&["source.txt"]), true, &expected)
        .is_err());
    let leases = engine
        .store
        .directory_fd
        .create_dirs(Path::new("sandbox-jobs"))
        .unwrap();
    let mut pending = leases.create_new(Path::new("import-test.lease")).unwrap();
    pending.write_all(b"pending ").unwrap();
    assert!(engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt"]),
            true,
            &expected
        )
        .is_err());
    pending.write_all_at(b"complete", 0).unwrap();
    drop(pending);
    assert!(engine.store.changes(&s).unwrap().is_empty());
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
    assert!(engine.store.project_status().unwrap().is_none());
}
#[tokio::test]
async fn child_import_identical_confirmed_proposals_are_not_a_conflict() {
    let (root, mut engine, s) = writers(true).await;
    let mut copies = Vec::new();
    for child in ["correctness", "risks"] {
        let copy = engine.prepare_child_workspace(&s.id, child).unwrap();
        engine.bind_child_workspace(&s.id, child, &copy.id).unwrap();
        copies.push(copy);
    }
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(|messages| {
        let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        Ok(match messages.len() {
            2 => "action: tool\ntool: write\npath: source.txt\ncontent: common proposal".into(),
            4 => format!(
                "action: artifact\nname: {}\ncontent: Same proposal; no checks ran",
                packet["output"].as_str().unwrap()
            ),
            6 => "action: finish".into(),
            _ => panic!("Unexpected messages"),
        })
    });
    engine.resume_saved(&s.id).await.unwrap();
    let s = engine.store.session(&s.id).unwrap();
    let conflicts = crate::child_import::conflicts(&engine.store, &s, &copies[0].id).unwrap();
    assert!(conflicts.contains("uncontested"));
    assert!(!conflicts.contains("source.txt\": competing proposals"));
    engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt"]),
            false,
            &head(&engine, &s, &copies[0].id),
        )
        .unwrap();
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "common proposal"
    );
    assert_eq!(engine.store.changes(&s).unwrap().len(), 1);
}

#[tokio::test]
async fn child_import_uses_original_retained_group_when_a_newer_attempt_has_a_different_snapshot() {
    let (root, engine, s, copies) = finished(false).await;
    let expected = head(&engine, &s, &copies[0].id);
    let mut later = engine
        .store
        .reviewer_snapshot(&s)
        .unwrap()
        .unwrap()
        .checkpoint;
    let owner = engine
        .store
        .claim_tool_execution(&s.id, &s.active_branch)
        .unwrap();
    let current = engine.store.session(&s.id).unwrap();
    let attempt = engine
        .store
        .begin_attempt(&current, "review", "later definition", "later model")
        .unwrap();
    later.id = uuid::Uuid::new_v4().to_string();
    later.attempt = Some(attempt);
    if let Frame::ParallelReview { jobs, .. } = &mut later.frame {
        for job in jobs {
            job.agent = None;
            job.report = None;
        }
    }
    engine.store.save_continuation(&current, &later).unwrap();
    engine.store.finish_execution(&s.id, &owner, None).unwrap();
    drop(owner);
    engine
        .import_child_workspace(
            &s.id,
            &copies[0].id,
            &files(&["source.txt"]),
            false,
            &expected,
        )
        .unwrap();
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "correctness_proposal"
    );
    assert!(
        crate::child_import::status(&engine.store, &s, &copies[0].id)
            .unwrap()
            .contains(&copies[0].attempt)
    );
}
