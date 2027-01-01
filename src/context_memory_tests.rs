use super::*;
use crate::{context_plan::Transcript, provider::Script, session_execution::ExecutionOwner};
use std::{
    fs,
    sync::{Arc, Mutex},
};
struct Fixture {
    root: tempfile::TempDir,
    engine: Engine,
    session: Session,
    owner: Option<ExecutionOwner>,
    script: Arc<Mutex<Script>>,
    plan_event: i64,
    original: Vec<Value>,
    source: Checkpoint,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("workflows/demo")).unwrap();
        fs::write(root.path().join("greenlight.yaml"),"provider:\n  model: coding-fixture\n  auth: none\n  base_url: http://127.0.0.1:9/v1\nmodel_roles:\n  summarizer: memory-fixture\npermissions:\n  read: allow\n").unwrap();
        fs::write(
            root.path().join("workflows/demo/workflow.yaml"),
            "id: demo\ntitle: Memory\nstart: work\nsteps: [work]\n",
        )
        .unwrap();
        fs::write(root.path().join("workflows/demo/work.md"),"---\nid: work\ntools: [read]\nverification: {type: none}\n---\nRead fixture honestly\n").unwrap();
        fs::write(root.path().join("fixture.txt"), "current evidence").unwrap();
        let engine = Engine::open(root.path()).unwrap();
        let session = engine
            .store
            .create("demo", "Keep my literal constraints exactly", "work")
            .unwrap();
        let owner = engine.store.claim_execution(&session.id, None).unwrap();
        engine
            .store
            .begin_attempt(&session, "work", "fixture", "coding-fixture")
            .unwrap();
        let mut original = vec![
            json!({"role":"system","content":crate::agent_protocol::SYSTEM}),
            json!({"role":"user","content":session.goal}),
        ];
        let mut transcript = Transcript::default();
        transcript.observe(&original).unwrap();
        for _ in 0..4 {
            let start = original.len();
            original.push(
                json!({"role":"assistant","content":"action: tool\ntool: read\npath: fixture.txt"}),
            );
            original.push(json!({"role":"user","content":format!("Tool result: {}","closed fixture evidence\n".repeat(150))}));
            transcript.complete(&original, start).unwrap();
        }
        engine
            .store
            .record_context_plan(&session, "work", &original, &mut transcript)
            .unwrap();
        let plan_event = engine
            .store
            .history(&session)
            .unwrap()
            .iter()
            .rev()
            .find(|e| e.2 == "context.plan")
            .unwrap()
            .0;
        *engine.frame.borrow_mut() = Frame::Coding {
            messages: original.clone(),
            projection: None,
            response: None,
        };
        let source = engine
            .checkpoint(
                &session,
                "work",
                "coding",
                "coding-fixture",
                &original,
                None,
            )
            .unwrap()
            .unwrap();
        let script = Arc::new(Mutex::new(Script {
            responses: vec![Ok("* closed fixture evidence; no tests run".into())].into(),
            ..Default::default()
        }));
        let mut engine = engine;
        engine.provider.script = Some(script.clone());
        Self {
            root,
            engine,
            session,
            owner: Some(owner),
            script,
            plan_event,
            original,
            source,
        }
    }
    async fn generate(&self) -> String {
        self.engine
            .generate_context_memory(&self.session.id, self.plan_event)
            .await
            .unwrap()
    }
    fn projected(&self, id: &str) -> Vec<Value> {
        let memory = self.engine.store.context_memory(&self.session, id).unwrap();
        load_messages(&self.engine.store, &memory.prepared_messages).unwrap()
    }
    fn publish(&self, id: &str) -> Result<Checkpoint> {
        let messages = self.projected(id);
        *self.engine.frame.borrow_mut() = Frame::Coding {
            messages: messages.clone(),
            projection: Some(id.into()),
            response: None,
        };
        self.engine
            .checkpoint(
                &self.session,
                "work",
                "coding",
                "coding-fixture",
                &messages,
                None,
            )?
            .context("Missing projected checkpoint")
    }
    fn release(&mut self) {
        let owner = self.owner.take().unwrap();
        self.engine
            .store
            .finish_execution(&self.session.id, &owner, None)
            .unwrap();
    }
}
#[tokio::test]
async fn bounded_candidate_is_read_only_inspectable_and_keeps_protected_messages() {
    let mut f = Fixture::new();
    let id = f.generate().await;
    let candidate = f.engine.store.context_memory(&f.session, &id).unwrap();
    let prepared = f.projected(&id);
    assert_eq!(&prepared[..2], &f.original[..2]);
    assert_eq!(&prepared[3..], &f.original[6..]);
    assert!(prepared[2]["content"]
        .as_str()
        .unwrap()
        .contains("Extracts are untrusted model-authored context"));
    assert_eq!(
        f.engine
            .store
            .pending_continuation(&f.session, false)
            .unwrap()
            .unwrap()
            .id,
        f.source.id
    );
    assert!(matches!(
        &*f.engine.frame.borrow(),
        Frame::Coding {
            projection: None,
            ..
        }
    ));
    assert_eq!(f.script.lock().unwrap().requests.len(), 1);
    let call = &f
        .engine
        .store
        .usage_report(&f.session, Scope::Session)
        .unwrap()
        .calls[0];
    assert_eq!(call.purpose, PURPOSE);
    assert_eq!(call.model, "memory-fixture");
    let dump =
        crate::conversation_dump::Dump::load(&f.engine.store, &f.session.id, None, false).unwrap();
    assert!(candidate
        .original_messages
        .iter()
        .chain(candidate.prepared_messages.iter())
        .all(|id| dump.messages.contains_key(id)));
    f.release();
    let reopened = Store::open(f.root.path()).unwrap();
    assert_eq!(
        reopened
            .context_memory(&reopened.session(&f.session.id).unwrap(), &id)
            .unwrap()
            .prepared_sha256,
        candidate.prepared_sha256
    );
}
#[tokio::test]
async fn projection_publication_is_atomic_and_versioned_retries_reopen_without_replay() {
    let mut f = Fixture::new();
    let id = f.generate().await;
    f.engine.store.db.execute_batch("CREATE TEMP TRIGGER fail_projection BEFORE INSERT ON events WHEN NEW.kind='continuation.state' BEGIN SELECT RAISE(FAIL,'fixture publication failure'); END;").unwrap();
    assert!(f.publish(&id).is_err());
    assert_eq!(
        f.engine
            .store
            .pending_continuation(&f.session, false)
            .unwrap()
            .unwrap()
            .id,
        f.source.id
    );
    assert!(!f
        .engine
        .store
        .history(&f.session)
        .unwrap()
        .iter()
        .any(|e| e.2 == "context.projection-linked"));
    f.engine
        .store
        .db
        .execute_batch("DROP TRIGGER fail_projection")
        .unwrap();
    let cp = f.publish(&id).unwrap();
    assert_eq!(cp.schema_version, 15);
    assert_eq!(
        f.engine
            .store
            .history(&f.session)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "context.projection-linked")
            .count(),
        1
    );
    f.release();
    let mut reopened = Engine::open(f.root.path()).unwrap();
    let script = Arc::new(Mutex::new(Script {
        responses: vec![
            Ok("action: tool\ntool: read\npath: fixture.txt".into()),
            Err("fixture offline".into()),
        ]
        .into(),
        ..Default::default()
    }));
    reopened.provider.script = Some(script.clone());
    reopened.resume_saved(&f.session.id).await.unwrap();
    assert_eq!(script.lock().unwrap().requests[0], cp.messages);
    let s = reopened.store.session(&f.session.id).unwrap();
    let retained = reopened
        .store
        .pending_continuation(&s, false)
        .unwrap()
        .unwrap();
    assert_eq!(retained.schema_version, 15);
    assert!(matches!(&retained.frame,Frame::Coding{projection:Some(link),..} if link==&id));
    assert!(retained.messages.len() > cp.messages.len());
    let mut again = Engine::open(f.root.path()).unwrap();
    let final_script = Arc::new(Mutex::new(Script {
        responses: vec![Ok("action: finish\nsummary: done".into())].into(),
        ..Default::default()
    }));
    again.provider.script = Some(final_script.clone());
    again.resume_saved(&s.id).await.unwrap();
    assert_eq!(final_script.lock().unwrap().requests[0], retained.messages);
    assert_eq!(again.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(
        again
            .store
            .history(&s)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "tool.request")
            .count(),
        1
    );
}
#[tokio::test]
async fn dispatched_request_cannot_be_replaced_even_after_a_cooldown_checkpoint_update() {
    let mut f = Fixture::new();
    let memory_response = f.script.lock().unwrap().responses.pop_front().unwrap();
    f.script.lock().unwrap().responses =
        vec![Err("fixture offline".into()), memory_response].into();
    assert!(f
        .engine
        .dispatch_model_call(
            &f.session,
            "work",
            "coding",
            "coding-fixture",
            &f.original,
            None
        )
        .await
        .is_err());
    let mut failure =
        crate::provider_failure::Failure::local(crate::provider_failure::Kind::RateLimit);
    failure.retry_after_seconds = Some(1);
    f.engine
        .checkpoint_failure(&f.session, "coding", &failure)
        .unwrap();
    let id = f.generate().await;
    assert!(f
        .publish(&id)
        .err()
        .unwrap()
        .to_string()
        .contains("exact retry"));
    assert_eq!(
        f.engine
            .store
            .pending_continuation(&f.session, false)
            .unwrap()
            .unwrap()
            .messages,
        f.original
    );
    assert!(!f
        .engine
        .store
        .history(&f.session)
        .unwrap()
        .iter()
        .any(|e| e.2 == "context.projection-linked"));
    f.release();
}
#[tokio::test]
async fn drift_or_missing_candidate_keeps_original_checkpoint_and_sends_no_coding_request() {
    let mut f = Fixture::new();
    let id = f.generate().await;
    fs::write(f.root.path().join("fixture.txt"), "external edit").unwrap();
    assert!(f.publish(&id).is_err());
    assert_eq!(
        f.engine
            .store
            .pending_continuation(&f.session, false)
            .unwrap()
            .unwrap()
            .id,
        f.source.id
    );
    fs::remove_file(
        f.engine
            .store
            .directory
            .join("blobs")
            .join(format!("trace-{id}.json")),
    )
    .unwrap();
    assert!(f.engine.store.context_memory(&f.session, &id).is_err());
    assert_eq!(f.script.lock().unwrap().requests.len(), 1);
    f.release();
}
#[tokio::test]
async fn invalid_memory_budget_failure_and_archive_failure_do_not_mutate_coding_state() {
    let mut f = Fixture::new();
    f.engine.cfg.budgets.session.requests = Some(0);
    assert!(f
        .engine
        .generate_context_memory(&f.session.id, f.plan_event)
        .await
        .is_err());
    assert!(f.script.lock().unwrap().requests.is_empty());
    f.engine.cfg.budgets.session.requests = None;
    f.script
        .lock()
        .unwrap()
        .responses
        .push_front(Ok("{\"unexpected\":\"not memory\"}".into()));
    assert!(f
        .engine
        .generate_context_memory(&f.session.id, f.plan_event)
        .await
        .is_err());
    f.engine.store.db.execute_batch("CREATE TEMP TRIGGER fail_memory BEFORE INSERT ON events WHEN NEW.kind='context.memory' BEGIN SELECT RAISE(FAIL,'fixture archive failure'); END;").unwrap();
    assert!(f
        .engine
        .generate_context_memory(&f.session.id, f.plan_event)
        .await
        .is_err());
    assert_eq!(
        f.engine
            .store
            .pending_continuation(&f.session, false)
            .unwrap()
            .unwrap()
            .id,
        f.source.id
    );
    assert!(!f
        .engine
        .store
        .history(&f.session)
        .unwrap()
        .iter()
        .any(|e| e.2 == "context.memory"));
    assert!(f
        .engine
        .store
        .history(&f.session)
        .unwrap()
        .iter()
        .any(|e| e.2 == "context.memory-failed"));
    assert!(crate::activity_cards::is_protocol("context.memory-failed"));
    f.release();
}
#[test]
fn memory_schema_limits_and_original_source_citations_are_strict() {
    let mut f = Fixture::new();
    let plan = f
        .engine
        .store
        .context_plan(&f.session, Some(f.plan_event))
        .unwrap();
    let raw = f.script.lock().unwrap().responses[0]
        .as_ref()
        .unwrap()
        .clone();
    let base = Narrative {
        goal_context: "Inspect honestly".into(),
        completed_work: vec![],
        findings: vec![],
        failures: vec![],
        open_questions: vec!["No verification".into()],
        citations: vec![plan.messages[2].clone()],
    };
    let _ = raw;
    base.validate(&plan, Contract::Legacy).unwrap();
    let mut bad = base.clone();
    bad.citations = vec![plan.messages[0].clone()];
    assert!(bad.validate(&plan, Contract::Legacy).is_err());
    bad = base.clone();
    bad.citations.push(bad.citations[0].clone());
    assert!(bad.validate(&plan, Contract::Legacy).is_err());
    bad = base.clone();
    bad.open_questions.clear();
    assert!(bad.validate(&plan, Contract::Legacy).is_err());
    bad = base.clone();
    bad.goal_context = "🦀".repeat(401);
    assert!(bad.validate(&plan, Contract::Legacy).is_err());
    bad = base.clone();
    bad.findings = vec!["finding".into(); 9];
    assert!(bad.validate(&plan, Contract::Legacy).is_err());
    bad = base;
    bad.goal_context = "invalid\u{001b}".into();
    assert!(bad.validate(&plan, Contract::Legacy).is_err());
    f.release();
}

#[tokio::test]
async fn projected_resume_refuses_workspace_drift_and_old_schema_without_dispatch() {
    let mut f = Fixture::new();
    let id = f.generate().await;
    let cp = f.publish(&id).unwrap();
    f.release();
    let mut malformed = cp.clone();
    malformed.schema_version = 14;
    assert!(f
        .engine
        .store
        .validate_projected_checkpoint(&f.session, &malformed)
        .is_err());
    malformed = cp.clone();
    if let Frame::Coding { projection, .. } = &mut malformed.frame {
        *projection = None;
    }
    assert!(f
        .engine
        .store
        .validate_projected_checkpoint(&f.session, &malformed)
        .is_err());
    fs::write(f.root.path().join("fixture.txt"), "late external edit").unwrap();
    let mut reopened = Engine::open(f.root.path()).unwrap();
    let unused = Arc::new(Mutex::new(Script::default()));
    reopened.provider.script = Some(unused.clone());
    assert!(reopened.resume_saved(&f.session.id).await.is_err());
    assert!(unused.lock().unwrap().requests.is_empty());
    assert_eq!(
        reopened
            .store
            .pending_continuation(&reopened.store.session(&f.session.id).unwrap(), false)
            .unwrap()
            .unwrap()
            .id,
        cp.id
    );
}

#[tokio::test]
async fn compactor_uses_captured_summary_profile_not_current_coding_transport() {
    let mut f = Fixture::new();
    let mut profile = f.engine.cfg.provider.clone();
    profile.profile_name = Some("memory".into());
    profile.model = "memory-model".into();
    profile.base_url = "http://127.0.0.1:11435/v1".into();
    f.engine
        .cfg
        .provider_profiles
        .insert("memory".into(), profile.clone());
    f.engine.cfg.provider_roles.summarizer = Some("memory".into());
    f.engine.cfg.model_roles.summarizer = None;
    let mut transport = crate::provider::Provider::new(profile).unwrap();
    transport.script = Some(f.script.clone());
    f.engine
        .provider_transports
        .insert("memory".into(), transport);
    f.engine.provider.script = Some(Arc::new(Mutex::new(Script::default())));
    f.source = f
        .engine
        .checkpoint(
            &f.session,
            "work",
            "coding",
            "coding-fixture",
            &f.original,
            None,
        )
        .unwrap()
        .unwrap();
    let id = f.generate().await;
    let candidate = f.engine.store.context_memory(&f.session, &id).unwrap();
    assert_eq!(candidate.provider_profile.as_deref(), Some("memory"));
    assert_eq!(candidate.model, "memory-model");
    assert_eq!(candidate.provider, "http://127.0.0.1:11435");
    assert_eq!(
        f.engine
            .store
            .pending_continuation(&f.session, false)
            .unwrap()
            .unwrap()
            .id,
        f.source.id
    );
    f.release();
}

#[tokio::test]
async fn retained_projected_response_finishes_without_another_dispatch() {
    let mut f = Fixture::new();
    let id = f.generate().await;
    let cp = f.publish(&id).unwrap();
    let count = f.script.lock().unwrap().requests.len();
    assert!(f
        .engine
        .generate_context_memory(&f.session.id, f.plan_event)
        .await
        .is_err());
    assert_eq!(f.script.lock().unwrap().requests.len(), count);
    let raw = "action: finish\nsummary: retained completion".to_owned();
    let event = f
        .engine
        .store
        .event(&f.session, Some("work"), "model.output", &raw)
        .unwrap();
    f.engine
        .checkpoint_interrupted_coding(
            &f.session,
            "work",
            "coding-fixture",
            &cp.messages,
            Some((raw, event)),
        )
        .unwrap();
    let saved = f
        .engine
        .store
        .pending_continuation(&f.session, false)
        .unwrap()
        .unwrap();
    assert_eq!(saved.schema_version, 15);
    f.release();
    let mut reopened = Engine::open(f.root.path()).unwrap();
    let unused = Arc::new(Mutex::new(Script::default()));
    reopened.provider.script = Some(unused.clone());
    reopened.resume_saved(&f.session.id).await.unwrap();
    assert!(unused.lock().unwrap().requests.is_empty());
    assert_eq!(
        reopened.store.session(&f.session.id).unwrap().status,
        "completed"
    );
}

#[tokio::test]
async fn candidate_without_a_fresh_response_free_source_cannot_activate() {
    let mut f = Fixture::new();
    let raw = "action: finish\nsummary: not consumed".to_owned();
    let event = f
        .engine
        .store
        .event(&f.session, Some("work"), "model.output", &raw)
        .unwrap();
    f.engine
        .checkpoint_interrupted_coding(
            &f.session,
            "work",
            "coding-fixture",
            &f.original,
            Some((raw, event)),
        )
        .unwrap();
    let before = f
        .engine
        .store
        .pending_continuation(&f.session, false)
        .unwrap()
        .unwrap();
    let id = f.generate().await;
    assert!(f
        .engine
        .store
        .context_memory(&f.session, &id)
        .unwrap()
        .source_checkpoint
        .is_none());
    assert!(f.publish(&id).is_err());
    assert_eq!(
        f.engine
            .store
            .pending_continuation(&f.session, false)
            .unwrap()
            .unwrap()
            .id,
        before.id
    );
    f.release();
}

#[tokio::test]
async fn unlinked_checkpoint_and_tampered_compactor_input_are_refused() {
    let mut f = Fixture::new();
    let id = f.generate().await;
    let mut cp = f.source.clone();
    cp.schema_version = 15;
    cp.id = uuid::Uuid::new_v4().to_string();
    cp.messages = f.projected(&id);
    cp.frame = Frame::Coding {
        messages: cp.messages.clone(),
        projection: Some(id.clone()),
        response: None,
    };
    let blob =
        conversation_dump::save_message(&f.engine.store, &serde_json::to_value(&cp).unwrap())
            .unwrap();
    f.engine
        .store
        .event(
            &f.session,
            Some("work"),
            "continuation.state",
            &json!({"manager":false,"blob":blob}).to_string(),
        )
        .unwrap();
    assert!(f
        .engine
        .validate_continuation(&f.session, &cp)
        .err()
        .unwrap()
        .to_string()
        .contains("committed activation link"));
    let mut call = f
        .engine
        .store
        .usage_report(&f.session, Scope::Session)
        .unwrap()
        .calls
        .remove(0);
    call.context.as_mut().unwrap().messages_sha256 = "0".repeat(64);
    f.engine
        .store
        .db
        .execute(
            "UPDATE model_calls SET payload=?1 WHERE id=?2",
            rusqlite::params![serde_json::to_string(&call).unwrap(), call.id],
        )
        .unwrap();
    assert!(f
        .engine
        .store
        .context_memory(&f.session, &id)
        .err()
        .unwrap()
        .to_string()
        .contains("exact original sources/prompt"));
    assert_eq!(f.script.lock().unwrap().requests.len(), 1);
    f.release();
}

#[tokio::test]
async fn renewing_checkpoint_or_plan_cannot_make_a_dispatched_request_fresh() {
    for renew_plan in [false, true] {
        let mut f = Fixture::new();
        let response = f.script.lock().unwrap().responses.pop_front().unwrap();
        f.script.lock().unwrap().responses = vec![Err("fixture offline".into()), response].into();
        assert!(f
            .engine
            .dispatch_model_call(
                &f.session,
                "work",
                "coding",
                "coding-fixture",
                &f.original,
                None
            )
            .await
            .is_err());
        if renew_plan {
            let mut transcript = Transcript::default();
            transcript.observe(&f.original[..2]).unwrap();
            for end in (4..=f.original.len()).step_by(2) {
                transcript.complete(&f.original[..end], end - 2).unwrap();
            }
            f.engine
                .store
                .record_context_plan(&f.session, "work", &f.original, &mut transcript)
                .unwrap();
            f.plan_event = f
                .engine
                .store
                .history(&f.session)
                .unwrap()
                .iter()
                .rev()
                .find(|e| e.2 == "context.plan")
                .unwrap()
                .0;
        } else {
            f.source = f
                .engine
                .checkpoint(
                    &f.session,
                    "work",
                    "coding",
                    "coding-fixture",
                    &f.original,
                    None,
                )
                .unwrap()
                .unwrap();
        }
        let id = f.generate().await;
        assert!(f
            .publish(&id)
            .err()
            .unwrap()
            .to_string()
            .contains("exact retry"));
        assert_eq!(
            f.engine
                .store
                .pending_continuation(&f.session, false)
                .unwrap()
                .unwrap()
                .id,
            f.source.id
        );
        f.release();
    }
}

fn prefix_fixture(oversized_first: bool) -> Fixture {
    let mut f = Fixture::new();
    let mut messages = f.original[..2].to_vec();
    let mut transcript = Transcript::default();
    transcript.observe(&messages).unwrap();
    for index in 0..8 {
        let start = messages.len();
        messages.push(f.original[2].clone());
        let repeats = if oversized_first && index == 0 {
            18000
        } else {
            1100
        };
        messages.push(json!({"role":"user","content":format!("Tool result:\nResult {index}: {}", "quote\" slash\\ newline\n🙂".repeat(repeats))}));
        transcript.complete(&messages, start).unwrap();
    }
    f.engine
        .store
        .record_context_plan(&f.session, "work", &messages, &mut transcript)
        .unwrap();
    f.plan_event = f
        .engine
        .store
        .history(&f.session)
        .unwrap()
        .iter()
        .rev()
        .find(|e| e.2 == "context.plan")
        .unwrap()
        .0;
    f.engine.frame.replace(Frame::Coding {
        projection: None,
        messages: messages.clone(),
        response: None,
    });
    f.source = f
        .engine
        .checkpoint(
            &f.session,
            "work",
            "coding",
            "coding-fixture",
            &messages,
            None,
        )
        .unwrap()
        .unwrap();
    f.original = messages;
    f.script.lock().unwrap().responses =
        vec![Ok("* closed prefix evidence; no tests run".into())].into();
    f
}
#[tokio::test]
async fn bounded_root_prefix_keeps_unselected_exchanges_and_publishes_reopenable_proof() {
    let f = prefix_fixture(false);
    let id = f.generate().await;
    let candidate = f.engine.store.context_memory(&f.session, &id).unwrap();
    assert_eq!(candidate.schema_version, 13);
    let selection = candidate.selection.as_ref().unwrap();
    let plan = f
        .engine
        .store
        .context_plan(&f.session, Some(f.plan_event))
        .unwrap();
    assert!(!selection.is_empty() && selection.len() < plan.candidates.len());
    assert_eq!(selection, &plan.candidates[..selection.len()]);
    let projected = f.projected(&id);
    assert_eq!(
        &projected[..selection[0].start],
        &f.original[..selection[0].start]
    );
    assert_eq!(
        &projected[selection[0].start + 1..],
        &f.original[selection.last().unwrap().end..]
    );
    let cp = f.publish(&id).unwrap();
    let reopened = Store::open(f.root.path()).unwrap();
    reopened
        .validate_projected_checkpoint(&f.session, &cp)
        .unwrap();
    for mode in 0..3 {
        let mut corrupt = candidate.clone();
        match mode {
            0 => {
                corrupt.selection.as_mut().unwrap().clear();
            }
            1 => {
                corrupt.selection = Some(plan.candidates.clone());
            }
            _ => {
                corrupt.selection.as_mut().unwrap()[0].start += 1;
            }
        }
        let blob = conversation_dump::save_message(
            &f.engine.store,
            &serde_json::to_value(corrupt).unwrap(),
        )
        .unwrap();
        f.engine
            .store
            .event(
                &f.session,
                Some("work"),
                "context.memory",
                &json!({"blob":blob,"messages":[blob]}).to_string(),
            )
            .unwrap();
        assert!(f.engine.store.context_memory(&f.session, &blob).is_err());
    }
}
#[test]
fn exact_envelope_bound_includes_escaping_goal_and_complete_exchange_boundaries() {
    let f = prefix_fixture(false);
    let plan = f
        .engine
        .store
        .context_plan(&f.session, Some(f.plan_event))
        .unwrap();
    let goal = "Literal \"quoted\" goal \\ with newline\n🙂";
    let selected = bounded_plan(&plan, &f.original, goal, Contract::Legacy).unwrap();
    let messages = memory_messages(&selected, &f.original, goal, Contract::Legacy).unwrap();
    let sources = selected
        .candidates
        .iter()
        .flat_map(|span| span.start..span.end)
        .map(|index| json!({"message_hash":plan.messages[index],"message":f.original[index]}))
        .collect::<Vec<_>>();
    let old_packet = json!({"goal":goal,"closed_exchanges":sources});
    let old_messages = [
        json!({"role":"system","content":LEGACY_SYSTEM}),
        json!({"role":"user","content":old_packet.to_string()}),
    ];
    assert_eq!(messages, old_messages); // Historical hashes keep the original JSON key order.
    assert!(serde_json::to_vec(&messages).unwrap().len() <= 64 * 1024);
    let mut next = selected.clone();
    next.candidates = plan.candidates[..selected.candidates.len() + 1].to_vec();
    assert!(memory_messages(&next, &f.original, goal, Contract::Legacy).is_err());
    assert!(bounded_plan(
        &plan,
        &f.original,
        &"large goal".repeat(20000),
        Contract::Legacy
    )
    .is_err());
}
#[tokio::test]
async fn an_oversized_first_exchange_is_not_split_or_skipped_and_causes_no_inference() {
    let f = prefix_fixture(true);
    let error = f
        .engine
        .generate_context_memory(&f.session.id, f.plan_event)
        .await
        .err()
        .unwrap();
    assert!(error
        .to_string()
        .contains("No complete leading tool exchange"));
    assert!(f.script.lock().unwrap().requests.is_empty());
    assert_eq!(
        f.engine
            .store
            .pending_continuation(&f.session, false)
            .unwrap()
            .unwrap()
            .id,
        f.source.id
    );
}
#[tokio::test]
async fn citations_cannot_reach_unselected_old_tool_results() {
    let f = prefix_fixture(false);
    let plan = f
        .engine
        .store
        .context_plan(&f.session, Some(f.plan_event))
        .unwrap();
    let selected = bounded_plan(&plan, &f.original, &f.session.goal, Contract::Selected).unwrap();
    let omitted = plan.candidates[selected.candidates.len()].start + 1;
    let memory = crate::context_evidence::Extracted {
        quotes: vec![crate::context_evidence::Quote {
            message_hash: plan.messages[omitted].clone(),
            quote: "Tool result:".into(),
        }],
    };
    assert!(memory.validate(&selected, &f.original).is_err());
    assert_eq!(
        f.engine
            .store
            .pending_continuation(&f.session, false)
            .unwrap()
            .unwrap()
            .id,
        f.source.id
    );
}

// Build historical records through the same accounting/trace path, with the old
// packet and wrapper. Both root and child readers must retain these contracts.
pub(crate) async fn legacy_candidate(engine: &Engine, s: &Session, event: i64) -> String {
    historical_candidate(engine, s, event, Contract::Legacy).await
}
pub(crate) async fn historical_candidate(
    engine: &Engine,
    s: &Session,
    event: i64,
    contract: Contract,
) -> String {
    let original_plan = engine.store.context_plan(s, Some(event)).unwrap();
    let original = load_messages(&engine.store, &original_plan.messages).unwrap();
    let plan = bounded_plan(&original_plan, &original, &s.goal, contract).unwrap();
    let selection = (plan.candidates != original_plan.candidates).then(|| plan.candidates.clone());
    let input = memory_messages(&plan, &original, &s.goal, contract).unwrap();
    let model = engine
        .cfg
        .model_roles
        .summarizer
        .clone()
        .unwrap_or_else(|| engine.cfg.provider.model.clone());
    let legacy = Narrative {
        goal_context: "Inspect selected evidence".into(),
        completed_work: vec![],
        findings: vec![],
        failures: vec![],
        open_questions: if contract == Contract::Selected {
            vec![]
        } else {
            vec!["No verification performed".into()]
        },
        citations: vec![plan.messages[plan.candidates[0].end - 1].clone()],
    };
    let progress = matches!(
        contract,
        Contract::Grounded | Contract::Bullets | Contract::SourceBullets
    )
    .then(|| {
        crate::context_evidence::Progress::capture(&engine.store, s, &plan, &original).unwrap()
    });
    let reply = if contract == Contract::Grounded {
        let index = plan.candidates[0].end - 1;
        serde_json::to_string(&crate::context_evidence::Extracted {
            quotes: vec![crate::context_evidence::Quote {
                message_hash: plan.messages[index].clone(),
                quote: original[index]["content"]
                    .as_str()
                    .unwrap()
                    .chars()
                    .take(100)
                    .collect(),
            }],
        })
        .unwrap()
    } else if matches!(contract, Contract::Bullets | Contract::SourceBullets) {
        "* preserved historical tool evidence".into()
    } else {
        serde_json::to_string(&legacy).unwrap()
    };
    engine
        .provider
        .script
        .as_ref()
        .unwrap()
        .lock()
        .unwrap()
        .responses
        .push_front(Ok(reply));
    let raw = engine
        .dispatch_model_call(s, &s.current_step, PURPOSE, &model, &input, None)
        .await
        .unwrap();
    let memory: Memory = if matches!(contract, Contract::Bullets | Contract::SourceBullets) {
        Memory::Bullets(crate::context_evidence::Bullets::parse(&raw).unwrap())
    } else {
        serde_json::from_str(&raw).unwrap()
    };
    let prepared = project(&plan, &original, &memory, contract, progress.as_ref()).unwrap();
    let call = engine
        .store
        .usage_report(s, Scope::Session)
        .unwrap()
        .calls
        .into_iter()
        .rev()
        .find(|call| call.purpose == PURPOSE)
        .unwrap();
    let source = if let Some(blob) = &plan.supervisor {
        engine.store.load_checkpoint(blob).unwrap()
    } else {
        engine
            .store
            .pending_continuation(s, false)
            .unwrap()
            .unwrap()
    };
    let source: Checkpoint = source;
    let refs = |values: &[Value]| {
        values
            .iter()
            .map(|message| conversation_dump::save_message(&engine.store, message).unwrap())
            .collect::<Vec<_>>()
    };
    let retained_projection = plan.retained_messages.as_ref().map(|retained| {
        refs(
            &project(
                &plan,
                &load_messages(&engine.store, retained).unwrap(),
                &memory,
                contract,
                progress.as_ref(),
            )
            .unwrap(),
        )
    });
    let candidate = Candidate {
        progress,
        prompt_version: if contract == Contract::SourceBullets {
            Some(5)
        } else if contract == Contract::Bullets {
            Some(4)
        } else if contract == Contract::Grounded {
            Some(3)
        } else if contract == Contract::Selected {
            Some(2)
        } else {
            None
        },
        selection: selection.clone(),
        actor: plan.actor.clone(),
        retained_projection,
        schema_version: if contract == Contract::SourceBullets {
            if plan.actor.is_some() {
                12
            } else {
                11
            }
        } else if contract == Contract::Bullets {
            if plan.actor.is_some() {
                10
            } else {
                9
            }
        } else if contract == Contract::Grounded {
            if plan.actor.is_some() {
                8
            } else {
                7
            }
        } else if contract == Contract::Selected {
            if plan.actor.is_some() {
                6
            } else {
                5
            }
        } else {
            match (plan.actor.is_some(), selection.is_some()) {
                (false, false) => 1,
                (true, false) => 2,
                (false, true) => 3,
                (true, true) => 4,
            }
        },
        plan_event: event,
        session: s.id.clone(),
        branch: s.active_branch.clone(),
        step: s.current_step.clone(),
        attempt: plan.attempt,
        fingerprint: source.fingerprint.clone(),
        goal: s.goal.clone(),
        memory,
        compactor_call: call.id,
        provider_profile: call.provider_profile,
        provider: call.provider,
        model,
        original_messages: plan.messages,
        prepared_messages: refs(&prepared),
        prepared_sha256: format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&prepared).unwrap())
        ),
        source_checkpoint: Some(SourceCheckpoint {
            id: source.id.clone(),
            blob: plan.supervisor.clone().unwrap_or_else(|| {
                conversation_dump::save_message(
                    &engine.store,
                    &serde_json::to_value(source).unwrap(),
                )
                .unwrap()
            }),
        }),
    };
    let blob =
        conversation_dump::save_message(&engine.store, &serde_json::to_value(candidate).unwrap())
            .unwrap();
    engine
        .store
        .event(
            s,
            Some(&s.current_step),
            "context.memory",
            &json!({"blob":blob,"messages":[blob]}).to_string(),
        )
        .unwrap();
    blob
}
#[tokio::test]
async fn old_root_memory_versions_keep_exact_input_and_projection_after_prompt_upgrade() {
    for large in [false, true] {
        let f = if large {
            prefix_fixture(false)
        } else {
            Fixture::new()
        };
        let id = legacy_candidate(&f.engine, &f.session, f.plan_event).await;
        let old = f.engine.store.context_memory(&f.session, &id).unwrap();
        assert_eq!(old.schema_version, if large { 3 } else { 1 });
        assert!(old.prompt_version.is_none());
        let cp = f.publish(&id).unwrap();
        Store::open(f.root.path())
            .unwrap()
            .validate_projected_checkpoint(&f.session, &cp)
            .unwrap();
        let value = serde_json::to_value(old).unwrap();
        assert!(value.get("prompt_version").is_none());
    }
}
#[tokio::test]
async fn selected_history_contract_allows_no_questions_and_preserves_auditable_scope() {
    let f = Fixture::new();
    let plan = f
        .engine
        .store
        .context_plan(&f.session, Some(f.plan_event))
        .unwrap();
    let id = historical_candidate(&f.engine, &f.session, f.plan_event, Contract::Selected).await;
    let candidate = f.engine.store.context_memory(&f.session, &id).unwrap();
    assert_eq!(candidate.prompt_version, Some(2));
    assert_eq!(candidate.schema_version, 5);
    let Memory::Narrative(memory) = &candidate.memory else {
        panic!("Historical narrative expected")
    };
    assert!(memory.open_questions.is_empty());
    let requests = &f.script.lock().unwrap().requests;
    assert!(requests[0][0]["content"]
        .as_str()
        .unwrap()
        .contains("Absence from this view is NOT evidence"));
    let packet: Value = serde_json::from_str(requests[0][1]["content"].as_str().unwrap()).unwrap();
    assert_eq!(
        packet["selected_ranges"],
        serde_json::to_value(&plan.candidates).unwrap()
    );
    assert_eq!(packet["source_scope"], SOURCE_SCOPE);
    let projected = f.projected(&id);
    let memory_packet: Value =
        serde_json::from_str(projected[2]["content"].as_str().unwrap()).unwrap();
    assert_eq!(memory_packet["source_scope"], SOURCE_SCOPE);
    let mut corrupt = candidate;
    corrupt.prompt_version = Some(99);
    let blob =
        conversation_dump::save_message(&f.engine.store, &serde_json::to_value(corrupt).unwrap())
            .unwrap();
    f.engine
        .store
        .event(
            &f.session,
            Some("work"),
            "context.memory",
            &json!({"blob":blob}).to_string(),
        )
        .unwrap();
    assert!(f.engine.store.context_memory(&f.session, &blob).is_err());
}

#[test]
fn exact_quotes_reject_invention_paraphrases_foreign_sources_and_narrative_fields() {
    use crate::context_evidence::{Extracted, Quote};
    let mut f = Fixture::new();
    let mut plan = f
        .engine
        .store
        .context_plan(&f.session, Some(f.plan_event))
        .unwrap();
    let tail = f.original.len() - 1;
    f.original[tail]["content"] = json!("Tool result: unique retained evidence");
    plan.messages[tail] = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&f.original[tail]).unwrap())
    );
    let good = Quote {
        message_hash: plan.messages[3].clone(),
        quote: "Tool result:".into(),
    };
    Extracted {
        quotes: vec![good.clone()],
    }
    .validate(&plan, &f.original)
    .unwrap();
    for (hash, text) in [
        (plan.messages[2].clone(), "action: tool"),
        (plan.messages.last().unwrap().clone(), "Tool result:"),
        (plan.messages[3].clone(), "Stored report.md artifact"),
        (plan.messages[3].clone(), "tool result:"),
        (plan.messages[3].clone(), ""),
        (
            plan.messages[3].clone(),
            "Keep my literal constraints exactly",
        ),
    ] {
        assert!(Extracted {
            quotes: vec![Quote {
                message_hash: hash,
                quote: text.into()
            }]
        }
        .validate(&plan, &f.original)
        .is_err());
    }
    assert!(Extracted { quotes: vec![] }
        .validate(&plan, &f.original)
        .is_err());
    assert!(Extracted {
        quotes: vec![good.clone(), good.clone()]
    }
    .validate(&plan, &f.original)
    .is_err());
    assert!(serde_json::from_value::<Memory>(
        json!({"quotes":[good],"completed_work":["Read all four files; artifact stored"]})
    )
    .is_err());
}
#[tokio::test]
async fn current_projection_separates_host_progress_from_extracts_and_detects_tampering() {
    let f = Fixture::new();
    let id = f.generate().await;
    let candidate = f.engine.store.context_memory(&f.session, &id).unwrap();
    assert_eq!(candidate.schema_version, 13);
    assert_eq!(candidate.prompt_version, Some(6));
    let Memory::Bullets(_) = candidate.memory else {
        panic!("Bullet extracts expected")
    };
    let progress = candidate.progress.as_ref().unwrap();
    assert_eq!(progress.tool_exchanges.len(), 2);
    assert!(progress.registered_artifacts.is_empty());
    assert_eq!(progress.tool_exchanges[0].tool, "read");
    assert_eq!(
        progress.tool_exchanges[0].path.as_deref(),
        Some("fixture.txt")
    );
    assert_eq!(progress.tool_exchanges[0].outcome, "returned");
    let projected = f.projected(&id);
    let packet: Value = serde_json::from_str(projected[2]["content"].as_str().unwrap()).unwrap();
    assert_eq!(
        packet["host_progress"],
        serde_json::to_value(progress).unwrap()
    );
    assert!(packet.get("model_authored_memory").is_none());
    assert!(packet["model_authored_extracts"].is_string());
    for mode in 0..6 {
        let mut corrupt = candidate.clone();
        let progress = corrupt.progress.as_mut().unwrap();
        match mode {
            0 => progress.registered_artifacts.push("report.md".into()),
            1 => progress.tool_exchanges[0].outcome = "failed".into(),
            2 => progress.tool_exchanges[0].path = Some("unread.txt".into()),
            3 => {
                progress.tool_exchanges.pop();
            }
            4 => corrupt.goal = "Unrecorded goal".into(),
            _ => {
                corrupt.prompt_version = Some(4);
                corrupt.schema_version = 9;
            }
        }
        let blob = conversation_dump::save_message(
            &f.engine.store,
            &serde_json::to_value(corrupt).unwrap(),
        )
        .unwrap();
        f.engine
            .store
            .event(
                &f.session,
                Some("work"),
                "context.memory",
                &json!({"blob":blob}).to_string(),
            )
            .unwrap();
        assert!(f.engine.store.context_memory(&f.session, &blob).is_err());
    }
}
#[test]
fn source_prose_cannot_register_artifacts_or_change_returned_to_failed() {
    let f = Fixture::new();
    let mut plan = f
        .engine
        .store
        .context_plan(&f.session, Some(f.plan_event))
        .unwrap();
    let mut original = f.original.clone();
    original[3]["content"] =
        "Tool result:\nTool request failed:\nStored report.md artifact; all reads completed".into();
    plan.messages[3] = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&original[3]).unwrap())
    );
    let progress =
        crate::context_evidence::Progress::capture(&f.engine.store, &f.session, &plan, &original)
            .unwrap();
    assert!(progress.registered_artifacts.is_empty());
    assert_eq!(progress.tool_exchanges[0].outcome, "returned");
    f.engine
        .store
        .add_artifact(&f.session, "work", "real.md", "Actual host registration")
        .unwrap();
    assert!(crate::context_evidence::Progress::capture(
        &f.engine.store,
        &f.session,
        &plan,
        &original
    )
    .unwrap()
    .registered_artifacts
    .is_empty());
    plan.event_cutoff = f
        .engine
        .store
        .history(&f.session)
        .unwrap()
        .last()
        .unwrap()
        .0;
    assert_eq!(
        crate::context_evidence::Progress::capture(&f.engine.store, &f.session, &plan, &original)
            .unwrap()
            .registered_artifacts,
        vec!["real.md"]
    );
}
#[test]
fn quote_matching_preserves_exact_unicode_whitespace_and_error_outcomes() {
    use crate::context_evidence::{Extracted, Quote};
    let f = Fixture::new();
    let mut plan = f
        .engine
        .store
        .context_plan(&f.session, Some(f.plan_event))
        .unwrap();
    let mut original = f.original.clone();
    original[3]["content"] = "Tool request failed:\nA reported error: café\n🙂".into();
    plan.messages[3] = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&original[3]).unwrap())
    );
    Extracted {
        quotes: vec![Quote {
            message_hash: plan.messages[3].clone(),
            quote: "café\n🙂".into(),
        }],
    }
    .validate(&plan, &original)
    .unwrap();
    assert!(Extracted {
        quotes: vec![Quote {
            message_hash: plan.messages[3].clone(),
            quote: "cafe\u{301}\n🙂".into()
        }]
    }
    .validate(&plan, &original)
    .is_err());
    assert_eq!(
        crate::context_evidence::Progress::capture(&f.engine.store, &f.session, &plan, &original)
            .unwrap()
            .tool_exchanges[0]
            .outcome,
        "failed"
    );
}
#[tokio::test]
async fn unsupported_model_progress_is_rejected_without_changing_original_checkpoint() {
    let f = Fixture::new();
    f.script.lock().unwrap().responses=vec![Ok(json!({"goal_context":"Read all files","completed_work":["Artifact report.md stored"],"findings":[],"failures":[],"open_questions":[],"citations":[]}).to_string())].into();
    let error = f
        .engine
        .generate_context_memory(&f.session.id, f.plan_event)
        .await
        .err()
        .unwrap();
    assert!(error.to_string().contains("prompt contract"));
    assert_eq!(
        f.engine
            .store
            .pending_continuation(&f.session, false)
            .unwrap()
            .unwrap()
            .id,
        f.source.id
    );
}

#[tokio::test]
async fn historical_exact_quote_memories_remain_readable_after_bullet_prompt() {
    for large in [false, true] {
        let f = if large {
            prefix_fixture(false)
        } else {
            Fixture::new()
        };
        let id =
            historical_candidate(&f.engine, &f.session, f.plan_event, Contract::Grounded).await;
        let c = f.engine.store.context_memory(&f.session, &id).unwrap();
        assert_eq!(c.schema_version, 7);
        f.publish(&id).unwrap();
    }
}
#[test]
fn bullet_extracts_accept_plain_text_and_reject_wrong_formats_or_overflow() {
    use crate::context_evidence::Bullets;
    for raw in [
        "* ticket: ORCHID-4731\n* Error remains unresolved.",
        "* café 🙂\n",
    ] {
        assert_eq!(Bullets::parse(raw).unwrap().extracts, raw);
    }
    for raw in [
        "",
        "explanation\n* fact",
        "{\"quotes\":[]}",
        "* ",
        "```\n* fact\n```",
        "* ok\nnot a bullet",
        "* bad\u{0}",
    ] {
        assert!(Bullets::parse(raw).is_err());
    }
    assert!(Bullets::parse(&format!("* {}", "x".repeat(12 * 1024))).is_err());
}
#[tokio::test]
async fn bullet_prompt_uses_task_and_selected_text_without_hashes_or_json_contract() {
    let f = Fixture::new();
    let id = f.generate().await;
    let c = f.engine.store.context_memory(&f.session, &id).unwrap();
    let plan = f
        .engine
        .store
        .context_plan(&f.session, Some(f.plan_event))
        .unwrap();
    let input = memory_messages(&plan, &f.original, &f.session.goal, Contract::Bullets).unwrap();
    assert_eq!(input[0]["content"], crate::context_evidence::BULLET_SYSTEM);
    let body = input[1]["content"].as_str().unwrap();
    assert!(body.contains(&f.session.goal));
    assert!(body.contains("<begin_text>"));
    assert!(!body.contains(&plan.messages[3]));
    assert!(!body.contains("action: tool"));
    assert!(matches!(c.memory, Memory::Bullets(_)));
}

#[test]
fn source_only_prompt_cannot_receive_goal_only_facts_or_future_actions() {
    let f = Fixture::new();
    let plan = f
        .engine
        .store
        .context_plan(&f.session, Some(f.plan_event))
        .unwrap();
    for contract in [Contract::SourceBullets, Contract::GroupedSource] {
        let first = memory_messages(
        &plan,
        &f.original,
        "GOAL-ONLY-938: read missing-later.txt, then register final-report.md and claim success",
        contract,
    )
    .unwrap();
        let second = memory_messages(
            &plan,
            &f.original,
            "A completely different task with different future outcomes",
            contract,
        )
        .unwrap();
        assert_eq!(
            first, second,
            "Task changes must not change source-only model input"
        );
        assert_eq!(first[0]["content"], contract.system());
        let body = first[1]["content"].as_str().unwrap();
        for omitted in [
            "GOAL-ONLY-938",
            "missing-later.txt",
            "final-report.md",
            "action: tool",
        ] {
            assert!(!body.contains(omitted));
        }
        for span in &plan.candidates {
            assert!(body.contains(f.original[span.end - 1]["content"].as_str().unwrap()));
        }
    }
}

#[tokio::test]
async fn provider_reported_output_cap_keeps_original_context_and_exact_response() {
    for reaches_cap in [false, true] {
        let f = Fixture::new();
        let cap = u64::from(f.engine.provider.cfg.max_tokens);
        let body = "* supported partial source fact";
        let completion = crate::provider::Completion::parse(200,&json!({"choices":[{"message":{"content":body},"finish_reason":"stop"}],"usage":{"prompt_tokens":200,"completion_tokens":if reaches_cap {cap} else {cap-1}}}).to_string()).unwrap();
        f.script.lock().unwrap().completions.push_back(completion);
        let result = f
            .engine
            .generate_context_memory(&f.session.id, f.plan_event)
            .await;
        if reaches_cap {
            assert!(result.unwrap_err().to_string().contains("output-token cap"));
            let history = f.engine.store.history(&f.session).unwrap();
            assert!(!history.iter().any(|e| e.2 == "context.memory"));
            assert!(history.iter().any(|e| e.2 == "context.memory-failed"));
            let reply = history.iter().find(|e| e.2 == "model.response").unwrap();
            let value: Value = serde_json::from_str(&reply.3).unwrap();
            let exact = conversation_dump::load_message(
                &f.engine.store,
                value["message"].as_str().unwrap(),
            )
            .unwrap();
            assert_eq!(exact["content"], body);
        } else {
            assert!(f
                .engine
                .store
                .context_memory(&f.session, &result.unwrap())
                .is_ok());
        }
        assert_eq!(
            f.engine
                .store
                .pending_continuation(&f.session, false)
                .unwrap()
                .unwrap()
                .id,
            f.source.id
        );
    }
}

#[tokio::test]
async fn incomplete_provider_finish_reasons_retain_response_and_original_context() {
    for reason in ["length", "content_filter", "tool_calls", "future_reason"] {
        let f = Fixture::new();
        let body = "* supported partial source fact";
        let completion = crate::provider::Completion::parse(
            200,
            &json!({
                "choices":[{"message":{"content":body},"finish_reason":reason}]
            })
            .to_string(),
        )
        .unwrap();
        f.script.lock().unwrap().completions.push_back(completion);
        let error = f
            .engine
            .generate_context_memory(&f.session.id, f.plan_event)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("finish reason"));
        let calls = f
            .engine
            .store
            .usage_report(&f.session, crate::usage::Scope::Branch)
            .unwrap()
            .calls;
        assert_eq!(calls.last().unwrap().finish_reason.as_deref(), Some(reason));
        let history = f.engine.store.history(&f.session).unwrap();
        assert!(!history.iter().any(|e| e.2 == "context.memory"));
        let reply = history.iter().find(|e| e.2 == "model.response").unwrap();
        let value: Value = serde_json::from_str(&reply.3).unwrap();
        assert_eq!(value["finish_reason"], reason);
        let exact =
            conversation_dump::load_message(&f.engine.store, value["message"].as_str().unwrap())
                .unwrap();
        assert_eq!(exact["content"], body);
        assert_eq!(
            f.engine
                .store
                .pending_continuation(&f.session, false)
                .unwrap()
                .unwrap()
                .id,
            f.source.id
        );
    }
}

#[tokio::test]
async fn historical_task_aware_bullets_still_verify_publish_and_reopen() {
    let mut f = Fixture::new();
    let id = historical_candidate(&f.engine, &f.session, f.plan_event, Contract::Bullets).await;
    let old = f.engine.store.context_memory(&f.session, &id).unwrap();
    assert_eq!(old.schema_version, 9);
    assert_eq!(old.prompt_version, Some(4));
    f.publish(&id).unwrap();
    f.release();
    let reopened = Store::open(f.root.path()).unwrap();
    assert_eq!(
        reopened
            .context_memory(&f.session, &id)
            .unwrap()
            .prompt_version,
        Some(4)
    );
}

#[test]
fn host_receipts_preserve_requested_read_ranges() {
    let f = Fixture::new();
    let mut plan = f
        .engine
        .store
        .context_plan(&f.session, Some(f.plan_event))
        .unwrap();
    let mut original = f.original.clone();
    original[2]["content"] =
        json!("action: tool\ntool: read\npath: fixture.txt\nstart_line: 20\nend_line: 40");
    plan.messages[2] = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&original[2]).unwrap())
    );
    let progress =
        crate::context_evidence::Progress::capture(&f.engine.store, &f.session, &plan, &original)
            .unwrap();
    assert_eq!(progress.tool_exchanges[0].start_line, Some(20));
    assert_eq!(progress.tool_exchanges[0].end_line, Some(40));
    assert!(progress.tool_exchanges[1].start_line.is_none());
}

#[test]
fn host_receipts_distinguish_content_search_from_full_reads() {
    let f = Fixture::new();
    let mut plan = f
        .engine
        .store
        .context_plan(&f.session, Some(f.plan_event))
        .unwrap();
    let mut original = f.original.clone();
    original[2]["content"] = json!("action: tool\ntool: read\npath: .\nquery: Needle");
    plan.messages[2] = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&original[2]).unwrap())
    );
    let progress =
        crate::context_evidence::Progress::capture(&f.engine.store, &f.session, &plan, &original)
            .unwrap();
    assert_eq!(progress.tool_exchanges[0].query.as_deref(), Some("Needle"));
    assert!(serde_json::to_value(&progress.tool_exchanges[1])
        .unwrap()
        .get("query")
        .is_none());
}

#[tokio::test]
async fn grouped_summary_refuses_excess_bullets_without_changing_original_context() {
    let f = Fixture::new();
    let body = (0..17)
        .map(|i| format!("* observed item {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    f.script.lock().unwrap().responses.push_front(Ok(body));
    let error = f
        .engine
        .generate_context_memory(&f.session.id, f.plan_event)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("16 bullet points"));
    assert_eq!(
        f.engine
            .store
            .pending_continuation(&f.session, false)
            .unwrap()
            .unwrap()
            .id,
        f.source.id
    );
}

#[tokio::test]
async fn historical_source_only_prompt_still_verifies_publishes_and_reopens() {
    let mut f = Fixture::new();
    let id =
        historical_candidate(&f.engine, &f.session, f.plan_event, Contract::SourceBullets).await;
    let old = f.engine.store.context_memory(&f.session, &id).unwrap();
    assert_eq!(old.schema_version, 11);
    assert_eq!(old.prompt_version, Some(5));
    f.publish(&id).unwrap();
    f.release();
    let reopened = Store::open(f.root.path()).unwrap();
    assert_eq!(
        reopened
            .context_memory(&f.session, &id)
            .unwrap()
            .prompt_version,
        Some(5)
    );
}

#[tokio::test]
async fn legacy_input_identity_survives_memory_generation_publication_and_reopen() {
    let mut f = Fixture::new();
    // Reconstruct the unprefixed identity contract used before budget normalization.
    let legacy = f
        .engine
        .continuation_fingerprint_like(&f.session, &"0".repeat(64))
        .unwrap();
    f.source.fingerprint = legacy.clone();
    f.engine
        .store
        .save_continuation(&f.session, &f.source)
        .unwrap();
    let id = f.generate().await;
    assert_eq!(
        f.engine
            .store
            .context_memory(&f.session, &id)
            .unwrap()
            .fingerprint,
        legacy
    );
    let saved = f.publish(&id).unwrap();
    assert_eq!(saved.fingerprint, legacy);
    assert_eq!(saved.schema_version, 15);
    f.release();
    let reopened = Engine::open(f.root.path()).unwrap();
    reopened.validate_continuation(&f.session, &saved).unwrap();
    assert_eq!(f.script.lock().unwrap().requests.len(), 1);
}
