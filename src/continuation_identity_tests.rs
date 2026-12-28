//! Saved-input identity across actual file edits and cold engine restarts.
use super::*;
use crate::provider::Script;
use serde_json::json;
use std::{
    fs,
    sync::{Arc, Mutex},
};

fn fixture(config_path: &str) -> (tempfile::TempDir, Engine, Session, String) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join(config_path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let config = "provider:\n  model: fixture\n  auth: none\n  base_url: http://127.0.0.1:9/v1\nbudgets:\n  session:\n    requests: 1\n".to_owned();
    fs::write(&path, &config).unwrap();
    fs::create_dir_all(root.path().join("workflows/demo")).unwrap();
    fs::write(
        root.path().join("workflows/demo/workflow.yaml"),
        "id: demo\ntitle: Identity\nstart: work\nsteps: [work]\n",
    )
    .unwrap();
    fs::write(root.path().join("workflows/demo/work.md"), "---\nid: work\ntools: [read]\noutputs:\n  required: [report.md]\nverification: {type: none}\n---\nRead evidence, register report.md, then finish.\n").unwrap();
    fs::write(root.path().join("evidence.txt"), "literal evidence").unwrap();
    let engine = Engine::open(root.path()).unwrap();
    let session = engine
        .store
        .create("demo", "Do not replay tools", "work")
        .unwrap();
    (root, engine, session, config)
}
fn checkpoint(engine: &Engine, session: &Session, manager: bool) -> Checkpoint {
    let messages = vec![json!({"role":"user","content":"frozen literal instructions"})];
    *engine.frame.borrow_mut() = if manager {
        Frame::Manager
    } else {
        Frame::Coding {
            projection: None,
            messages: messages.clone(),
            response: None,
        }
    };
    engine
        .checkpoint(
            session,
            "work",
            if manager { "manager" } else { "coding" },
            "fixture",
            &messages,
            manager.then_some(("message", "snapshot")),
        )
        .unwrap()
        .unwrap()
}
#[tokio::test]
async fn disk_budget_increase_reopens_exact_request_and_attempt_without_replaying_tools() {
    for config_path in [
        ".greenlight/config.yaml",
        "greenlight.yaml",
        "stepwright.yaml",
    ] {
        let (root, mut engine, session, config) = fixture(config_path);
        let first = Arc::new(Mutex::new(Script {
            responses: vec![Ok("action: tool\ntool: read\npath: evidence.txt".into())].into(),
            ..Default::default()
        }));
        engine.provider.script = Some(first.clone());
        let _ = engine.run(&session.id, None, None).await;
        let paused = engine.store.session(&session.id).unwrap();
        assert_eq!(paused.status, "blocked");
        let saved = engine
            .store
            .pending_continuation(&paused, false)
            .unwrap()
            .unwrap();
        assert!(saved.fingerprint.starts_with("v2:"));
        assert_eq!(first.lock().unwrap().requests.len(), 1);
        let attempt = saved.attempt.clone();
        let old_requests = engine.cfg.budgets.session.requests;
        fs::write(
            root.path().join(config_path),
            config.replace("requests: 1", "requests: 5"),
        )
        .unwrap();
        // Validation observes disk without mutating an existing worker's capacity.
        engine.validate_continuation(&paused, &saved).unwrap();
        assert_eq!(engine.cfg.budgets.session.requests, old_requests);
        drop(engine);
        let mut reopened = Engine::open(root.path()).unwrap();
        let calls = Arc::new(Mutex::new(Script { responses: vec![Ok("action: artifact\nname: report.md\ncontent: Literal evidence recorded; no tests run".into()), Ok("action: finish\nsummary: done".into())].into(), ..Default::default() }));
        reopened.provider.script = Some(calls.clone());
        reopened.resume_saved(&session.id).await.unwrap();
        let done = reopened.store.session(&session.id).unwrap();
        assert_eq!(done.status, "completed");
        assert_eq!(calls.lock().unwrap().requests[0], saved.messages);
        assert_eq!(
            Some(reopened.store.latest_attempt(&done, "work").unwrap().0),
            attempt
        );
        assert_eq!(reopened.store.attempts(&done).unwrap().len(), 1);
        assert_eq!(
            reopened
                .store
                .history(&done)
                .unwrap()
                .iter()
                .filter(|event| event.2 == "tool.request")
                .count(),
            1
        );
    }
}
#[test]
fn new_identity_normalizes_only_budget_and_formatting_and_rechecks_live_disk_config() {
    for manager in [false, true] {
        let (root, engine, session, config) = fixture(".greenlight/config.yaml");
        let saved = checkpoint(&engine, &session, manager);
        let path = root.path().join(".greenlight/config.yaml");
        fs::write(
            &path,
            format!(
                "{}\n# formatting only\n",
                config.replace("requests: 1", "requests: 50")
            ),
        )
        .unwrap();
        engine.validate_continuation(&session, &saved).unwrap();
        Engine::open(root.path())
            .unwrap()
            .validate_continuation(&session, &saved)
            .unwrap();
        for changed in [
            config.replace("model: fixture", "model: other"),
            config.replace("requests: 1", "requests: 50") + "permissions:\n  read: ask\n",
            config.clone() + "provider_roles:\n  coding: default\n",
            config.clone() + "session:\n  max_conversation_bytes: 4096\n",
        ] {
            fs::write(&path, &changed).unwrap();
            // Live workers must not normalize away edits just because self.cfg is old.
            assert!(engine.validate_continuation(&session, &saved).is_err());
            assert!(Engine::open(root.path())
                .unwrap()
                .validate_continuation(&session, &saved)
                .is_err());
        }
        fs::write(&path, &config).unwrap();
        fs::write(root.path().join("evidence.txt"), "changed source").unwrap();
        assert!(engine.validate_continuation(&session, &saved).is_err());
        fs::write(root.path().join("evidence.txt"), "literal evidence").unwrap();
        fs::write(
            root.path().join("workflows/demo/work.md"),
            "---\nid: work\nverification: {type: none}\n---\nchanged instructions",
        )
        .unwrap();
        assert!(engine.validate_continuation(&session, &saved).is_err());
    }
}
#[test]
fn legacy_identity_remains_readable_and_does_not_guess_at_budget_edits_or_new_versions() {
    let (root, engine, session, config) = fixture("greenlight.yaml");
    let mut saved = checkpoint(&engine, &session, false);
    saved.fingerprint = engine
        .fingerprint_from_scan(
            &session,
            &crate::config::load_workflow(root.path(), "demo").unwrap(),
            crate::workspace::scan(root.path()).unwrap(),
            FingerprintVersion::Legacy,
        )
        .unwrap();
    assert_eq!(saved.fingerprint.len(), 64);
    engine.store.save_continuation(&session, &saved).unwrap();
    Engine::open(root.path())
        .unwrap()
        .validate_continuation(&session, &saved)
        .unwrap();
    fs::write(
        root.path().join("greenlight.yaml"),
        config.replace("requests: 1", "requests: 50"),
    )
    .unwrap();
    assert!(Engine::open(root.path())
        .unwrap()
        .validate_continuation(&session, &saved)
        .unwrap_err()
        .to_string()
        .contains("legacy checkpoint"));
    fs::write(root.path().join("greenlight.yaml"), &config).unwrap();
    saved.fingerprint = format!("v3:{}", "0".repeat(64));
    engine.store.save_continuation(&session, &saved).unwrap();
    assert!(engine
        .validate_continuation(&session, &saved)
        .unwrap_err()
        .to_string()
        .contains("Unsupported saved input fingerprint"));
}
#[test]
fn changing_config_selection_or_inactive_config_is_not_a_budget_exception() {
    let (root, engine, session, config) = fixture("greenlight.yaml");
    let saved = checkpoint(&engine, &session, false);
    fs::write(root.path().join(".greenlight/config.yaml"), &config).unwrap();
    assert!(engine.validate_continuation(&session, &saved).is_err());
    assert!(Engine::open(root.path())
        .unwrap()
        .validate_continuation(&session, &saved)
        .is_err());
    fs::remove_file(root.path().join(".greenlight/config.yaml")).unwrap();
    fs::write(root.path().join("stepwright.yaml"), &config).unwrap();
    assert!(engine.validate_continuation(&session, &saved).is_err());
}

#[test]
fn normalized_identity_still_binds_default_and_unused_named_provider_settings() {
    let (root, engine, session, config) = fixture(".greenlight/config.yaml");
    drop(engine);
    let path = root.path().join(".greenlight/config.yaml");
    let profiles = "provider_profile: selected\nprovider_profiles:\n  selected:\n    auth: none\n    base_url: http://127.0.0.1:9/v1\n    model: selected-model\n  unused:\n    auth: none\n    base_url: http://127.0.0.1:9/v1\n    model: unused-model\n";
    let configured = format!("{config}{profiles}");
    fs::write(&path, &configured).unwrap();
    let engine = Engine::open(root.path()).unwrap();
    let saved = checkpoint(&engine, &session, false);
    fs::write(&path, configured.replace("requests: 1", "requests: 50")).unwrap();
    engine.validate_continuation(&session, &saved).unwrap();
    Engine::open(root.path())
        .unwrap()
        .validate_continuation(&session, &saved)
        .unwrap();
    for changed in [
        configured.replace("model: fixture", "model: changed-default"),
        configured.replace("model: unused-model", "model: changed-unused"),
        configured.replace("model: selected-model", "model: changed-selected"),
    ] {
        fs::write(&path, &changed).unwrap();
        assert!(engine.validate_continuation(&session, &saved).is_err());
        assert!(Engine::open(root.path())
            .unwrap()
            .validate_continuation(&session, &saved)
            .is_err());
    }
}
