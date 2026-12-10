//! User-approved source-only workspaces, bound to actual saved executable children.
use super::*;
use crate::child_workspace;
use std::io::Write;

async fn paused() -> (tempfile::TempDir, Engine, Session) {
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), true);
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(|_| Err("fixture transport pause".into()));
    engine.run(&s.id, None, None).await.unwrap();
    let s = engine.store.session(&s.id).unwrap();
    assert_eq!(s.status, "blocked");
    (root, engine, s)
}

#[tokio::test]
async fn child_workspace_preparation_binds_provenance_preserves_siblings_and_survives_reopen() {
    let (root, engine, s) = paused().await;
    let before = engine
        .store
        .usage_report(&s, Scope::Session)
        .unwrap()
        .totals
        .requests;
    let first = engine
        .prepare_child_workspace(&s.id, "correctness")
        .unwrap();
    let second = engine.prepare_child_workspace(&s.id, "risks").unwrap();
    assert_ne!(first.id, second.id);
    assert_ne!(first.owner, second.owner);
    assert_eq!(first.inputs, second.inputs);
    assert_eq!(first.checkpoint, second.checkpoint);
    let checkpoint = engine
        .store
        .pending_continuation(&s, false)
        .unwrap()
        .unwrap();
    assert_eq!(first.attempt, checkpoint.attempt.unwrap());
    assert_eq!(first.fingerprint, checkpoint.fingerprint);
    let source = engine
        .store
        .directory
        .join("child-workspaces")
        .join(&first.directory)
        .join("source");
    let sibling = engine
        .store
        .directory
        .join("child-workspaces")
        .join(&second.directory)
        .join("source");
    assert!(!source.join(".greenlight").exists());
    assert!(!source.join(".greenlight-state").exists());
    assert_eq!(
        fs::read_to_string(source.join("source.txt")).unwrap(),
        "frozen source"
    );
    fs::write(source.join("source.txt"), "manual proposal").unwrap();
    assert_eq!(
        fs::read_to_string(sibling.join("source.txt")).unwrap(),
        "frozen source"
    );
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
    assert!(child_workspace::inspect(&engine.store, &s, &first.id)
        .unwrap()
        .contains("changed since capture"));
    let reopened = Engine::open(root.path()).unwrap();
    let retained = child_workspace::load(&reopened.store, &s, &first.id).unwrap();
    assert_eq!(retained.child, "correctness");
    assert_eq!(retained.attempt, second.attempt);
    assert_eq!(
        reopened
            .store
            .usage_report(&s, Scope::Session)
            .unwrap()
            .totals
            .requests,
        before
    );
    assert_eq!(
        reopened
            .store
            .pending_continuation(&s, false)
            .unwrap()
            .unwrap()
            .id,
        first.checkpoint
    );
    assert!(reopened.store.project_status().unwrap().is_none());
    assert!(!reopened
        .store
        .history(&s)
        .unwrap()
        .iter()
        .any(|e| e.2 == "file.changed"));
}

#[tokio::test]
async fn child_workspace_refuses_drift_cancelled_capture_unknown_jobs_and_receipt_tampering() {
    let (root, engine, s) = paused().await;
    fs::write(root.path().join("source.txt"), "external change").unwrap();
    assert!(engine
        .prepare_child_workspace(&s.id, "correctness")
        .is_err());
    fs::write(root.path().join("source.txt"), "frozen source").unwrap();
    assert!(engine.prepare_child_workspace(&s.id, "unknown").is_err());
    engine.tools.stop.store(true, Ordering::SeqCst);
    assert!(engine
        .prepare_child_workspace(&s.id, "correctness")
        .is_err());
    engine.tools.stop.store(false, Ordering::SeqCst);
    assert!(engine.store.project_status().unwrap().is_none());
    let receipt = engine
        .prepare_child_workspace(&s.id, "correctness")
        .unwrap();
    let other = engine
        .store
        .create("demo", "another session", "review")
        .unwrap();
    assert!(child_workspace::load(&engine.store, &other, &receipt.id).is_err());
    assert!(child_workspace::load(&engine.store, &s, "../escape").is_err());
    let manifest = engine
        .store
        .directory
        .join("child-workspaces")
        .join(&receipt.directory)
        .join("manifest.json");
    let original = fs::read(&manifest).unwrap();
    let mut forged: serde_json::Value = serde_json::from_slice(&original).unwrap();
    forged["child"] = "risks".into();
    fs::write(&manifest, serde_json::to_vec(&forged).unwrap()).unwrap();
    assert!(child_workspace::load(&engine.store, &s, &receipt.id)
        .unwrap_err()
        .to_string()
        .contains("receipt changed"));
    fs::write(&manifest, original).unwrap();
    assert_eq!(
        child_workspace::load(&engine.store, &s, &receipt.id)
            .unwrap()
            .child,
        "correctness"
    );
}

#[tokio::test]
async fn child_workspace_discard_waits_for_confirmed_cleanup_and_preserves_live_source() {
    let (root, engine, s) = paused().await;
    let receipt = engine
        .prepare_child_workspace(&s.id, "correctness")
        .unwrap();
    let path = engine
        .store
        .directory
        .join("child-workspaces")
        .join(&receipt.directory);
    let jobs = engine
        .store
        .directory_fd
        .create_dirs(Path::new("sandbox-jobs"))
        .unwrap();
    let mut pending = jobs.create_new(Path::new("workspace-test.lease")).unwrap();
    pending.write_all(b"pending ").unwrap();
    assert!(child_workspace::discard(&engine.store, &s, &receipt.id).is_err());
    assert!(path.exists());
    assert!(!engine
        .store
        .history(&s)
        .unwrap()
        .iter()
        .any(|e| e.2 == "parallel.child-workspace-discarded"));
    use std::os::unix::fs::FileExt;
    pending.write_all_at(b"complete", 0).unwrap();
    drop(pending);
    child_workspace::discard(&engine.store, &s, &receipt.id).unwrap();
    assert!(!path.exists());
    assert!(child_workspace::load(&engine.store, &s, &receipt.id)
        .unwrap_err()
        .to_string()
        .contains("discarded"));
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
    assert!(engine.store.project_status().unwrap().is_none());
    assert_eq!(engine.store.session(&s.id).unwrap().status, "blocked");
}

#[tokio::test]
async fn child_workspace_capture_failure_drops_only_its_unpublished_copy_and_releases_control() {
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), true);
    let large = fs::File::create(root.path().join("large.bin")).unwrap();
    large.set_len(crate::source_snapshot::MAX_FILE + 1).unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(|_| Err("fixture transport pause".into()));
    engine.run(&s.id, None, None).await.unwrap();
    assert!(engine
        .prepare_child_workspace(&s.id, "correctness")
        .unwrap_err()
        .to_string()
        .contains("4 MiB"));
    let runs = engine
        .store
        .directory_fd
        .open_dir(Path::new("child-workspaces"))
        .unwrap();
    assert_eq!(runs.entries().unwrap().count(), 0);
    assert!(engine.store.project_status().unwrap().is_none());
    assert!(!engine
        .store
        .history(&s)
        .unwrap()
        .iter()
        .any(|e| e.2 == "parallel.child-workspace-prepared"));
    assert_eq!(
        large.metadata().unwrap().len(),
        crate::source_snapshot::MAX_FILE + 1
    );
}
