//! Configured routing only; all completions are scripted, never paid inference.
use super::*;
use crate::{provider::Script, usage::Scope};
use std::{
    fs,
    sync::{Arc, Mutex},
};

fn fixture(extra: &str, step: &str) -> (tempfile::TempDir, Engine, Session) {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("greenlight.yaml"), format!("provider:\n  model: default-model\n  auth: none\n  base_url: http://127.0.0.1:9/v1\nprovider_profile: local\nprovider_profiles:\n  local:\n    model: local-model\n    auth: none\n    base_url: http://127.0.0.1:11434/v1\n  remote:\n    model: remote-model\n    auth: none\n    base_url: http://127.0.0.1:11435/v1\n{extra}")).unwrap();
    let folder = root.path().join("workflows/demo");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("workflow.yaml"),
        "id: demo\ntitle: Routed\nstart: work\nsteps: [work]\n",
    )
    .unwrap();
    fs::write(folder.join("work.md"), step).unwrap();
    fs::write(folder.join("review.md"), "Review").unwrap();
    let mut engine = Engine::open(root.path()).unwrap();
    script(&mut engine.provider, vec![]);
    for provider in engine.provider_transports.values_mut() {
        script(provider, vec![]);
    }
    let session = engine
        .store
        .create("demo", "Route fixture", "work")
        .unwrap();
    (root, engine, session)
}
fn script(provider: &mut Provider, responses: Vec<Result<&str, &str>>) -> Arc<Mutex<Script>> {
    let script = Arc::new(Mutex::new(Script {
        responses: responses
            .into_iter()
            .map(|value| value.map(str::to_owned).map_err(str::to_owned))
            .collect(),
        ..Default::default()
    }));
    provider.script = Some(script.clone());
    script
}
const FINISH: &str = "action: finish\nsummary: done";
const WORK: &str = "---\nid: work\nverification: {type: agent, prompt: review.md}\n---\nWork";

#[tokio::test]
async fn role_routes_use_profile_defaults_and_workflow_override_without_project_fallback() {
    for selected in [None, Some("local")] {
        let step = selected.map_or(WORK.to_owned(), |name| {
            WORK.replace("id: work", &format!("id: work\nprovider_profile: {name}"))
        });
        let (_root, mut engine, s) = fixture(
            "provider_roles:\n  coding: remote\n  verification: default\n",
            &step,
        );
        let fallback = script(&mut engine.provider, vec![Ok("must remain unused")]);
        script(
            engine.provider_transports.get_mut("remote").unwrap(),
            vec![Ok(FINISH)],
        );
        script(
            engine.provider_transports.get_mut("default").unwrap(),
            vec![Ok("passed: true\nreason: fixture")],
        );
        script(
            engine.provider_transports.get_mut("local").unwrap(),
            vec![Ok(FINISH), Ok("passed: true\nreason: fixture")],
        );
        engine.run(&s.id, None, None).await.unwrap();
        let done = engine.store.session(&s.id).unwrap();
        assert_eq!(done.status, "completed");
        assert!(fallback.lock().unwrap().requests.is_empty());
        let calls = engine
            .store
            .usage_report(&done, Scope::Session)
            .unwrap()
            .calls;
        assert_eq!(calls.len(), 2);
        assert_eq!(
            calls[0].provider_profile.as_deref(),
            Some(selected.unwrap_or("remote"))
        );
        assert_eq!(
            calls[0].model,
            if selected.is_some() {
                "local-model"
            } else {
                "remote-model"
            }
        );
        assert_eq!(
            calls[1].provider_profile.as_deref(),
            Some(selected.unwrap_or("default"))
        );
        assert_eq!(
            calls[1].model,
            if selected.is_some() {
                "local-model"
            } else {
                "default-model"
            }
        );
    }
}

#[tokio::test]
async fn manager_summary_and_failed_requests_keep_their_role_transport_and_trace_identity() {
    let (_root, mut engine, s) = fixture(
        "provider_roles:\n  coding: remote\n  manager: remote\n  summarizer: default\n",
        WORK,
    );
    let fallback = script(&mut engine.provider, vec![Ok("must remain unused")]);
    let routed = script(
        engine.provider_transports.get_mut("remote").unwrap(),
        vec![Err("fixture offline"), Ok("manager response")],
    );
    let summary = script(
        engine.provider_transports.get_mut("default").unwrap(),
        vec![Ok("summary response")],
    );
    engine
        .store
        .begin_attempt(&s, "work", "fixture", "remote-model")
        .unwrap();
    assert!(engine
        .model_call(&s, "work", "coding", "remote-model", &[])
        .await
        .is_err());
    assert_eq!(
        engine
            .dispatch_model_call(&s, "work", "manager", "remote-model", &[], None)
            .await
            .unwrap(),
        "manager response"
    );
    assert_eq!(
        engine
            .dispatch_model_call(&s, "work", "summarizer", "default-model", &[], None)
            .await
            .unwrap(),
        "summary response"
    );
    assert!(fallback.lock().unwrap().requests.is_empty());
    assert_eq!(routed.lock().unwrap().requests.len(), 2);
    assert_eq!(summary.lock().unwrap().requests.len(), 1);
    let report = engine.store.usage_report(&s, Scope::Session).unwrap();
    assert_eq!(
        report
            .calls
            .iter()
            .map(|call| call.provider_profile.as_deref())
            .collect::<Vec<_>>(),
        [Some("remote"), Some("remote"), Some("default")]
    );
    assert!(report.calls[0].status.contains("failed"));
    assert_eq!(engine.cfg.provider.profile_name.as_deref(), Some("local"));
    assert_eq!(
        engine.cfg.provider_config(Some("default")).unwrap().model,
        "default-model"
    );
}

#[tokio::test]
async fn routed_resume_retains_exact_messages_and_refuses_changed_default_identity() {
    let (root, mut engine, s) = fixture("provider_roles:\n  coding: default\n", WORK);
    let first = script(
        engine.provider_transports.get_mut("default").unwrap(),
        vec![Err("fixture offline")],
    );
    engine.run(&s.id, None, None).await.unwrap();
    let input = first.lock().unwrap().requests[0].clone();
    let path = root.path().join("greenlight.yaml");
    let original = fs::read_to_string(&path).unwrap();
    fs::write(
        &path,
        original.replace("default-model", "changed-default-model"),
    )
    .unwrap();
    let mut changed = Engine::open(root.path()).unwrap();
    let unused = script(
        changed.provider_transports.get_mut("default").unwrap(),
        vec![],
    );
    assert!(changed.resume_saved(&s.id).await.is_err());
    assert!(unused.lock().unwrap().requests.is_empty());
    fs::write(&path, original).unwrap();
    let mut restored = Engine::open(root.path()).unwrap();
    let resumed = script(
        restored.provider_transports.get_mut("default").unwrap(),
        vec![Ok(FINISH), Ok("passed: true\nreason: fixture")],
    );
    // Verification has no role override and therefore uses the project local profile.
    script(
        &mut restored.provider,
        vec![Ok("passed: true\nreason: fixture")],
    );
    let current = restored.store.session(&s.id).unwrap();
    let captured = restored
        .store
        .saved_request(&current, false)
        .unwrap()
        .unwrap();
    let mut stale = captured.clone();
    stale.attempt = Some("replacement".into());
    assert!(restored.resume_saved_captured(&s.id, &stale).await.is_err());
    assert!(resumed.lock().unwrap().requests.is_empty());
    assert!(restored.store.claim_saved_execution(&s.id, &stale).is_err());
    restored
        .resume_saved_captured(&s.id, &captured)
        .await
        .unwrap();
    assert_eq!(resumed.lock().unwrap().requests[0], input);
    assert_eq!(restored.store.session(&s.id).unwrap().status, "completed");
    let calls = restored
        .store
        .usage_report(&s, Scope::Session)
        .unwrap()
        .calls;
    assert_eq!(
        calls[0].context.as_ref().unwrap().messages_sha256,
        calls[1].context.as_ref().unwrap().messages_sha256
    );
    assert_ne!(calls[0].id, calls[1].id);
}

#[test]
fn unknown_role_step_and_task_profiles_fail_before_dispatch_and_defaults_inherit() {
    let (root, _engine, _s) = fixture("", WORK);
    let cfg = root.path().join("greenlight.yaml");
    let original = fs::read_to_string(&cfg).unwrap();
    fs::write(
        &cfg,
        format!("{original}\nprovider_roles:\n  manager: missing\n"),
    )
    .unwrap();
    assert!(Engine::open(root.path()).is_err());
    fs::write(&cfg, original).unwrap();
    let folder = root.path().join("workflows/demo");
    fs::write(folder.join("workflow.yaml"), "id: demo\ntitle: Routed\nstart: work\nsteps: [work]\ndefaults:\n  provider_profile: remote\n").unwrap();
    assert_eq!(
        config::load_workflow(root.path(), "demo").unwrap().steps["work"]
            .provider_profile
            .as_deref(),
        Some("remote")
    );
    fs::write(
        folder.join("work.md"),
        WORK.replace("id: work", "id: work\nprovider_profile: missing"),
    )
    .unwrap();
    assert!(config::load_workflow(root.path(), "demo").is_err());
    fs::write(folder.join("work.md"), "---\nid: work\nkind: parallel_review\ntools: []\nverification: {type: none}\nreview:\n  tasks:\n    - id: reviewer\n      prompt: Review\n      output: report.md\n      provider_profile: missing\n---\nReview").unwrap();
    assert!(config::load_workflow(root.path(), "demo").is_err());
}

#[tokio::test]
async fn manager_and_summary_capture_their_role_profile_models_and_evidence() {
    fn manager(messages: &[serde_json::Value]) -> Result<String, String> {
        let input: serde_json::Value =
            serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        let snapshot = &input["evidence"];
        assert_eq!(snapshot["model"], "remote-model");
        assert_eq!(snapshot["provider"], "http://127.0.0.1:11435");
        Ok(serde_json::json!({"schema_version":1,"message_id":snapshot["message_id"],"snapshot_id":snapshot["snapshot_id"],"action":"answer","content":"Read-only fixture answer","citations":[snapshot["sources"][0]["source_id"]]}).to_string())
    }
    fn summary(messages: &[serde_json::Value]) -> Result<String, String> {
        let snapshot: serde_json::Value =
            serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(snapshot["model"], "default-model");
        assert_eq!(snapshot["provider"], "http://127.0.0.1:9");
        Ok(serde_json::json!({"text":"Read-only fixture summary","citations":[snapshot["sources"][0]["source_id"]]}).to_string())
    }
    let (_root, mut engine, s) = fixture(
        "manager:\n  enabled: true\nprovider_roles:\n  manager: remote\n  summarizer: default\n",
        WORK,
    );
    let unused = script(&mut engine.provider, vec![]);
    let manager_calls = script(
        engine.provider_transports.get_mut("remote").unwrap(),
        vec![],
    );
    manager_calls.lock().unwrap().responder = Some(manager);
    let summary_calls = script(
        engine.provider_transports.get_mut("default").unwrap(),
        vec![],
    );
    summary_calls.lock().unwrap().responder = Some(summary);
    engine
        .ask_manager(&s.id, "What is the status?", &[])
        .await
        .unwrap();
    let saved = engine.summarize(&s.id, None).await.unwrap();
    assert_eq!(saved.snapshot.model, "default-model");
    assert!(unused.lock().unwrap().requests.is_empty());
    assert_eq!(manager_calls.lock().unwrap().requests.len(), 1);
    assert_eq!(summary_calls.lock().unwrap().requests.len(), 1);
}

#[tokio::test]
async fn reviewers_use_verification_project_defaults_and_explicit_task_routes_not_coding_defaults()
{
    for task_profile in [None, Some("remote")] {
        let selector = task_profile.map_or(String::new(), |name| {
            format!("      provider_profile: {name}\n")
        });
        let step = format!("---\nid: work\nkind: parallel_review\ntools: []\nverification: {{type: none}}\nreview:\n  tasks:\n    - id: reviewer\n      prompt: Review supplied evidence\n      output: report.md\n{selector}    - id: second\n      prompt: Review supplied evidence\n      output: second.md\n{selector}---\nReview");
        let (_root, mut engine, s) = fixture("provider_roles:\n  coding: remote\n", &step);
        let project = script(
            &mut engine.provider,
            vec![Ok("Project report"), Ok("Project report")],
        );
        let remote = script(
            engine.provider_transports.get_mut("remote").unwrap(),
            vec![Ok("Remote report"), Ok("Remote report")],
        );
        engine.run(&s.id, None, None).await.unwrap();
        let done = engine.store.session(&s.id).unwrap();
        assert_eq!(done.status, "completed");
        let report = engine.store.usage_report(&done, Scope::Session).unwrap();
        assert_eq!(report.calls.len(), 2);
        assert_eq!(
            report.calls[0].provider_profile.as_deref(),
            Some(task_profile.unwrap_or("local"))
        );
        assert_eq!(
            report.calls[0].model,
            if task_profile.is_some() {
                "remote-model"
            } else {
                "local-model"
            }
        );
        assert_eq!(
            project.lock().unwrap().requests.len(),
            2 * usize::from(task_profile.is_none())
        );
        assert_eq!(
            remote.lock().unwrap().requests.len(),
            2 * usize::from(task_profile.is_some())
        );
    }
}

#[tokio::test]
async fn edits_to_future_step_routing_cannot_redirect_a_running_pipeline() {
    fn edit_next(messages: &[serde_json::Value]) -> Result<String, String> {
        let context = messages[1]["content"].as_str().unwrap();
        let path = context
            .strip_prefix("Session goal:\n")
            .unwrap()
            .split("\n\nStep instructions:")
            .next()
            .unwrap();
        fs::write(
            path,
            "---\nid: next\nprovider_profile: remote\nverification: {type: none}\n---\nNext",
        )
        .unwrap();
        Ok(FINISH.into())
    }
    for role in ["", "provider_roles:\n  coding: local\n"] {
        let (root, mut engine, _session) = fixture(
            role,
            "---\nid: work\nverification: {type: none}\ntransitions:\n  success: next\n---\nWork",
        );
        let folder = root.path().join("workflows/demo");
        fs::write(
            folder.join("workflow.yaml"),
            "id: demo\ntitle: Routed\nstart: work\nsteps: [work, next]\n",
        )
        .unwrap();
        let next = folder.join("next.md");
        fs::write(
            &next,
            "---\nid: next\nverification: {type: none}\n---\nNext",
        )
        .unwrap();
        let s = engine
            .store
            .create("demo", next.to_str().unwrap(), "work")
            .unwrap();
        let local = script(&mut engine.provider, vec![]);
        local.lock().unwrap().responder = Some(edit_next);
        engine.provider_transports.get_mut("local").unwrap().script = Some(local.clone());
        let remote = script(
            engine.provider_transports.get_mut("remote").unwrap(),
            vec![Ok(FINISH)],
        );
        engine.run(&s.id, None, None).await.unwrap();
        let done = engine.store.session(&s.id).unwrap();
        assert_eq!(done.status, "blocked");
        assert_eq!(local.lock().unwrap().requests.len(), 1);
        assert!(remote.lock().unwrap().requests.is_empty());
        assert!(
            engine
                .store
                .history(&done)
                .unwrap()
                .iter()
                .any(|event| event.2 == "step.blocked"
                    && event.3.contains("provider routing changed"))
        );
    }
}

#[tokio::test]
async fn review_step_model_inherits_until_a_task_selects_its_own_provider() {
    for own_route in [false, true] {
        let selector = if own_route {
            "      provider_profile: remote\n"
        } else {
            ""
        };
        let step = format!("---\nid: work\nkind: parallel_review\nprovider_profile: local\nmodel: explicit-review-model\ntools: []\nverification: {{type: none}}\nreview:\n  tasks:\n    - id: reviewer\n      prompt: Review\n      output: report.md\n{selector}    - id: second\n      prompt: Review supplied evidence\n      output: second.md\n{selector}---\nReview");
        let (_root, mut engine, s) = fixture("", &step);
        script(
            engine.provider_transports.get_mut("local").unwrap(),
            vec![Ok("Local report"), Ok("Local report")],
        );
        script(
            engine.provider_transports.get_mut("remote").unwrap(),
            vec![Ok("Remote report"), Ok("Remote report")],
        );
        engine.run(&s.id, None, None).await.unwrap();
        let done = engine.store.session(&s.id).unwrap();
        assert_eq!(done.status, "completed");
        let report = engine.store.usage_report(&done, Scope::Session).unwrap();
        assert_eq!(
            report.calls[0].model,
            if own_route {
                "remote-model"
            } else {
                "explicit-review-model"
            }
        );
    }
}

#[tokio::test]
async fn context_measurements_use_selected_capacity_and_exact_traced_messages() {
    use sha2::{Digest, Sha256};
    let (_root, mut engine, s) = fixture("provider_roles:\n  coding: remote\n", WORK);
    let remote = engine.provider_transports.get_mut("remote").unwrap();
    remote.cfg.max_tokens = 200;
    remote.cfg.model_metadata.insert(
        "remote-model".into(),
        serde_json::from_value(json!({
            "context_window":{"tokens":4096,"source":"fixture server setting","safety_margin":100}
        }))
        .unwrap(),
    );
    let script = script(remote, vec![Ok("fixture response")]);
    let messages = vec![
        json!({"role":"system","content":"Rules"}),
        json!({"role":"user","content":"Unicode 🦀 and tool evidence"}),
    ];
    engine
        .dispatch_model_call(&s, "work", "coding", "remote-model", &messages, None)
        .await
        .unwrap();
    assert_eq!(script.lock().unwrap().requests, vec![messages.clone()]);
    let call = engine
        .store
        .usage_report(&s, Scope::Session)
        .unwrap()
        .calls
        .remove(0);
    let measurement = call.context.as_ref().unwrap();
    assert_eq!(measurement.input_allowance, Some(3796));
    assert_eq!(measurement.requested_output_tokens, 200);
    assert_eq!(call.provider_profile.as_deref(), Some("remote"));
    let history = engine.store.history(&s).unwrap();
    let trace: serde_json::Value =
        serde_json::from_str(&history.iter().find(|e| e.2 == "model.request").unwrap().3).unwrap();
    let traced = trace["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| {
            crate::conversation_dump::load_message(&engine.store, id.as_str().unwrap()).unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(traced, messages);
    assert_eq!(
        measurement.messages_sha256,
        format!("{:x}", Sha256::digest(serde_json::to_vec(&traced).unwrap()))
    );
    assert!(history
        .iter()
        .any(|e| e.2 == "context.measured" && e.3.contains(&call.id)));
    let mut finished = call.clone();
    finished.finish(&crate::provider::Completion {
        failure: None,
        content: Ok("reply".into()),
        raw_usage: Some(json!({"prompt_tokens":99999,"completion_tokens":1})),
        response_id: None,
        response_model: None,
        finish_reason: None,
    });
    assert_eq!(finished.counts.input.value, Some(99999));
    assert_eq!(
        finished.context.as_ref().unwrap().input_estimate.value,
        measurement.input_estimate.value
    );
    let mut legacy = serde_json::to_value(call).unwrap();
    legacy.as_object_mut().unwrap().remove("context");
    assert!(serde_json::from_value::<crate::usage::Call>(legacy)
        .unwrap()
        .context
        .is_none());
}
