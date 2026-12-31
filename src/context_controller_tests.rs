use super::*;
use crate::{provider::Script, usage::Scope};
use std::{
    fs,
    sync::{Arc, Mutex},
    time::Duration,
};
const READ: &str = "action: tool\ntool: read\npath: fixture.txt";
const FINISH: &str = "action: finish\nsummary: Four fixture reads complete; no tests run";
fn is_memory(messages: &[Value]) -> bool {
    messages[0]["content"]
        .as_str()
        .unwrap_or("")
        .starts_with("Create a bounded memory")
        || messages[0]["content"] == crate::context_evidence::BULLET_SYSTEM
        || messages[0]["content"] == crate::context_evidence::SOURCE_BULLET_SYSTEM
        || messages[0]["content"] == crate::context_evidence::GROUPED_SOURCE_SYSTEM
}
fn respond(messages: &[Value]) -> std::result::Result<String, String> {
    if let Some(reply) = crate::context_evidence::scripted_extracts(messages) {
        return Ok(reply);
    }

    if is_memory(messages) {
        let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        let sources = packet["closed_exchanges"].as_array().unwrap();
        let reads = sources
            .iter()
            .filter(|v| v["message"]["role"] == "assistant")
            .count();
        return Ok(json!({"goal_context":"Read the fixture honestly","completed_work":[format!("Fixture reads completed: {reads}")],"findings":[],"failures":[],"open_questions":["No tests or runtime measurements were performed"],"citations":[sources[0]["message_hash"]]}).to_string());
    }
    let mut reads = messages
        .iter()
        .filter(|v| v["role"] == "assistant" && v["content"].as_str().is_some_and(|s| s == READ))
        .count();
    for message in messages {
        if let Ok(value) = serde_json::from_str::<Value>(message["content"].as_str().unwrap_or(""))
        {
            reads += value
                .pointer("/host_progress/tool_exchanges")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            if let Some(count) = value
                .pointer("/model_authored_memory/completed_work/0")
                .and_then(Value::as_str)
                .and_then(|s| s.strip_prefix("Fixture reads completed: "))
            {
                reads += count.parse::<usize>().unwrap();
            }
        }
    }
    Ok(if reads < 4 {
        READ.into()
    } else {
        FINISH.into()
    })
}
struct Fixture {
    root: tempfile::TempDir,
    engine: Engine,
    session: Session,
    script: Arc<Mutex<Script>>,
}
impl Fixture {
    fn new(enabled: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("workflows/demo")).unwrap();
        let option = if enabled {
            "context_compaction:\n  root_trigger_bytes: 1\n"
        } else {
            ""
        };
        fs::write(root.path().join("greenlight.yaml"),format!("provider:\n  model: coding-fixture\n  auth: none\n  base_url: http://127.0.0.1:9/v1\nmodel_roles:\n  summarizer: memory-fixture\nmanager:\n  enabled: true\npermissions:\n  read: allow\n{option}")).unwrap();
        fs::write(
            root.path().join("workflows/demo/workflow.yaml"),
            "id: demo\ntitle: Controller\nstart: work\nsteps: [work]\n",
        )
        .unwrap();
        fs::write(root.path().join("workflows/demo/work.md"),"---\nid: work\ntools: [read]\nverification: {type: none}\n---\nRead fixture honestly\n").unwrap();
        fs::write(
            root.path().join("fixture.txt"),
            "deterministic fixture evidence\n".repeat(150),
        )
        .unwrap();
        let mut engine = Engine::open(root.path()).unwrap();
        let script = Arc::new(Mutex::new(Script {
            responder: Some(respond),
            ..Default::default()
        }));
        engine.provider.script = Some(script.clone());
        let session = engine
            .store
            .create(
                "demo",
                "Read four times; preserve my instructions; do not claim tests ran",
                "work",
            )
            .unwrap();
        Self {
            root,
            engine,
            session,
            script,
        }
    }
    fn count(&self, kind: &str) -> usize {
        self.engine
            .store
            .history(&self.engine.store.session(&self.session.id).unwrap())
            .unwrap()
            .iter()
            .filter(|e| e.2 == kind)
            .count()
    }
}
#[test]
fn configuration_requires_an_explicit_positive_threshold_and_preserves_legacy_shape() {
    let f = Fixture::new(false);
    assert!(f.engine.cfg.context_compaction.is_none());
    assert!(serde_json::to_value(&f.engine.cfg)
        .unwrap()
        .get("context_compaction")
        .is_none());
    for value in [
        "root_trigger_bytes: 0",
        "root_trigger_bytes: -1",
        "enabled: true",
    ] {
        let config = fs::read_to_string(f.root.path().join("greenlight.yaml")).unwrap();
        fs::write(
            f.root.path().join("greenlight.yaml"),
            format!("{config}\ncontext_compaction:\n  {value}\n"),
        )
        .unwrap();
        assert!(Engine::open(f.root.path()).is_err());
        fs::write(f.root.path().join("greenlight.yaml"), config).unwrap();
    }
}
#[tokio::test]
async fn scripted_on_off_comparison_preserves_work_and_constraints_and_reports_bytes() {
    let mut reports = Vec::new();
    for enabled in [false, true] {
        let mut f = Fixture::new(enabled);
        crate::prepared_input::CONSTRUCTIONS.with(|count| count.set(0));
        f.engine.run(&f.session.id, None, None).await.unwrap();
        let s = f.engine.store.session(&f.session.id).unwrap();
        assert_eq!(s.status, "completed");
        assert_eq!(f.count("tool.request"), 4);
        assert_eq!(f.count("verification.none"), 1);
        let usage = f.engine.store.usage_report(&s, Scope::Session).unwrap();
        let coding = usage.calls.iter().filter(|c| c.purpose == "coding").count();
        let memory = usage
            .calls
            .iter()
            .filter(|c| c.purpose == crate::context_memory::PURPOSE)
            .count();
        assert_eq!(crate::prepared_input::CONSTRUCTIONS.with(|count| count.get()), coding + memory + usize::from(enabled), "one root-boundary encoding, plus independent summary input and changed compacted input");
        if !enabled {
            let history = f.engine.store.history(&s).unwrap();
            let plans = history
                .iter()
                .filter(|e| e.2 == "context.plan")
                .map(|e| serde_json::from_str::<Value>(&e.3).unwrap())
                .collect::<Vec<_>>();
            let requests = history
                .iter()
                .filter(|e| e.2 == "model.request")
                .map(|e| serde_json::from_str::<Value>(&e.3).unwrap())
                .collect::<Vec<_>>();
            assert_eq!(plans.len(), coding);
            assert_eq!(requests.len(), coding);
            for (plan, request) in plans.iter().zip(&requests) {
                assert_eq!(plan["messages"], request["messages"]);
                let call = usage
                    .calls
                    .iter()
                    .find(|call| Some(call.id.as_str()) == request["call_id"].as_str())
                    .unwrap();
                assert_eq!(
                    plan["messages_sha256"].as_str().unwrap(),
                    call.context.as_ref().unwrap().messages_sha256
                );
            }
        }
        assert_eq!(coding, 5);
        assert_eq!(memory, usize::from(enabled));
        assert_eq!(f.count("context.projection-linked"), usize::from(enabled));
        assert_eq!(
            f.count("context.compaction-attempted"),
            usize::from(enabled)
        );
        let requests = f.script.lock().unwrap().requests.clone();
        let root = requests
            .iter()
            .filter(|m| !is_memory(m))
            .collect::<Vec<_>>();
        assert!(root
            .iter()
            .all(|messages| messages[0] == root[0][0] && messages[1] == root[0][1]));
        let bytes = usage
            .calls
            .iter()
            .map(|c| c.context.as_ref().unwrap().serialized_bytes)
            .sum::<usize>();
        let condensed = f
            .engine
            .store
            .history(&s)
            .unwrap()
            .iter()
            .find(|e| e.2 == "context.compaction-used")
            .map(|e| serde_json::from_str::<Value>(&e.3).unwrap());
        if let Some(value) = &condensed {
            assert!(
                value["after_bytes"].as_u64().unwrap() < value["before_bytes"].as_u64().unwrap()
            );
        }
        reports.push(json!({"enabled":enabled,"coding_requests":coding,"compactor_requests":memory,"native_reads":4,"all_request_message_bytes":bytes,"projection":condensed,"conclusion":"four reads; no tests run","scope":"scripted acceptance only, not live quality or billing"}));
    }
    println!("GL_CONTEXT_FIXTURE {}", json!(reports));
}
#[tokio::test]
async fn failed_candidate_falls_back_once_and_saved_retry_stays_exact() {
    let mut f = Fixture::new(true);
    {
        let mut script = f.script.lock().unwrap();
        script.responder = None;
        script.responses = vec![
            Ok(READ.into()),
            Ok(READ.into()),
            Ok(READ.into()),
            Ok("invalid memory".into()),
            Err("fixture offline".into()),
        ]
        .into();
    }
    f.engine.run(&f.session.id, None, None).await.unwrap();
    let s = f.engine.store.session(&f.session.id).unwrap();
    assert_eq!(s.status, "blocked");
    assert_eq!(f.count("context.compaction-attempted"), 1);
    assert_eq!(f.count("context.projection-linked"), 0);
    let cp = f
        .engine
        .store
        .pending_continuation(&s, false)
        .unwrap()
        .unwrap();
    assert_eq!(cp.schema_version, 1);
    assert!(!serde_json::to_string(&cp.messages)
        .unwrap()
        .contains("Invalid memory JSON"));
    let mut reopened = Engine::open(f.root.path()).unwrap();
    let script = Arc::new(Mutex::new(Script {
        responses: vec![Ok(READ.into()), Ok(FINISH.into())].into(),
        ..Default::default()
    }));
    reopened.provider.script = Some(script.clone());
    reopened.resume_saved(&s.id).await.unwrap();
    assert_eq!(script.lock().unwrap().requests[0], cp.messages);
    assert_eq!(reopened.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(
        reopened
            .store
            .usage_report(&s, Scope::Session)
            .unwrap()
            .calls
            .iter()
            .filter(|c| c.purpose == crate::context_memory::PURPOSE)
            .count(),
        1
    );
}
async fn wait_for_memory(script: &Arc<Mutex<Script>>) {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if script.lock().unwrap().requests.iter().any(|m| is_memory(m)) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn stop_or_source_drift_during_compaction_never_dispatches_condensed_coding() {
    for stop in [true, false] {
        let mut f = Fixture::new(true);
        f.script.lock().unwrap().delay = Some(Duration::from_millis(150));
        let script = f.script.clone();
        let cancel = f.engine.provider.retry_cancel.clone();
        let path = f.root.path().join("fixture.txt");
        let preview = crate::provider::stream::Preview::default();
        f.engine.provider.live = Some(preview.clone());
        let watch = async {
            wait_for_memory(&script).await;
            assert!(preview.lock().unwrap().state.contains("Condensing"));
            assert!(preview.lock().unwrap().text.is_empty());
            if stop {
                cancel.store(true, Ordering::SeqCst);
            } else {
                fs::write(path, "external drift").unwrap();
            }
        };
        let (result, _) = tokio::join!(f.engine.run(&f.session.id, None, None), watch);
        result.unwrap();
        let s = f.engine.store.session(&f.session.id).unwrap();
        assert_eq!(s.status, "blocked");
        assert_eq!(f.count("context.projection-linked"), 0);
        assert_eq!(f.count("tool.request"), 3);
        let cp = f
            .engine
            .store
            .pending_continuation(&s, false)
            .unwrap()
            .unwrap();
        assert!(matches!(
            cp.frame,
            Frame::Coding {
                projection: None,
                response: None,
                ..
            }
        ));
        assert_eq!(
            f.engine
                .store
                .usage_report(&s, Scope::Session)
                .unwrap()
                .calls
                .iter()
                .filter(|c| c.purpose == "coding")
                .count(),
            3
        );
    }
}
#[tokio::test]
async fn publication_failure_before_or_after_commit_preserves_the_actual_saved_boundary() {
    for (event, linked) in [
        ("context.projection-linked", false),
        ("context.compaction-used", true),
    ] {
        let mut f = Fixture::new(true);
        f.engine.store.db.execute_batch(&format!("CREATE TEMP TRIGGER fail_controller BEFORE INSERT ON events WHEN NEW.kind='{event}' BEGIN SELECT RAISE(FAIL,'fixture publication failure'); END;")).unwrap();
        f.engine.run(&f.session.id, None, None).await.unwrap();
        let s = f.engine.store.session(&f.session.id).unwrap();
        assert_eq!(s.status, "blocked");
        assert_eq!(f.count("context.projection-linked"), usize::from(linked));
        assert_eq!(f.count("tool.request"), 3);
        let cp = f
            .engine
            .store
            .pending_continuation(&s, false)
            .unwrap()
            .unwrap();
        assert_eq!(cp.schema_version, if linked { 15 } else { 1 });
        f.engine
            .store
            .db
            .execute_batch("DROP TRIGGER fail_controller")
            .unwrap();
        let mut reopened = Engine::open(f.root.path()).unwrap();
        let script = Arc::new(Mutex::new(Script {
            responder: Some(respond),
            ..Default::default()
        }));
        reopened.provider.script = Some(script.clone());
        reopened.resume_saved(&s.id).await.unwrap();
        assert_eq!(script.lock().unwrap().requests[0], cp.messages);
        assert!(!script.lock().unwrap().requests.iter().any(|m| is_memory(m)));
        assert_eq!(reopened.store.session(&s.id).unwrap().status, "completed");
    }
}
#[tokio::test]
async fn protected_context_alone_cannot_bypass_the_byte_guard() {
    let mut f = Fixture::new(true);
    f.engine.cfg.session.max_conversation_bytes = 128;
    f.engine.run(&f.session.id, None, None).await.unwrap();
    assert!(f.script.lock().unwrap().requests.is_empty());
    assert_eq!(f.count("context.compaction-attempted"), 0);
    assert_eq!(
        f.engine.store.session(&f.session.id).unwrap().status,
        "blocked"
    );
}
fn manager_response(messages: &[Value]) -> std::result::Result<String, String> {
    let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
    Ok(json!({"schema_version":1,"message_id":packet["message_id"],"snapshot_id":packet["evidence"]["snapshot_id"],"action":"forward","step_id":"work","content":"Explanation must not replace the original instruction","citations":["workflow:demo"]}).to_string())
}
#[tokio::test]
async fn guidance_arriving_during_memory_is_delivered_verbatim_before_any_new_coding_request() {
    let mut f = Fixture::new(true);
    f.script.lock().unwrap().delay = Some(Duration::from_millis(200));
    let script = f.script.clone();
    let root = f.root.path().to_path_buf();
    let session = f.session.id.clone();
    let original = "Preserve this new literal instruction exactly";
    let guide = async {
        wait_for_memory(&script).await;
        let mut manager = Engine::open(&root).unwrap();
        manager.provider.script = Some(Arc::new(Mutex::new(Script {
            responder: Some(manager_response),
            ..Default::default()
        })));
        manager.ask_manager(&session, original, &[]).await.unwrap();
        let s = manager.store.session(&session).unwrap();
        let event = manager
            .store
            .history(&s)
            .unwrap()
            .iter()
            .rev()
            .find(|e| e.2 == "manager.result")
            .unwrap()
            .0;
        manager
            .store
            .accept_manager_route(&root, &session, event)
            .unwrap();
    };
    let (result, _) = tokio::join!(f.engine.run(&f.session.id, None, None), guide);
    result.unwrap();
    let s = f.engine.store.session(&f.session.id).unwrap();
    assert_eq!(s.status, "completed");
    assert_eq!(f.count("context.projection-linked"), 0);
    assert_eq!(f.count("context.compaction-attempted"), 1);
    let requests = f.script.lock().unwrap().requests.clone();
    let index = requests.iter().position(|m| is_memory(m)).unwrap();
    let next = &requests[index + 1];
    assert!(next
        .iter()
        .any(|m| m["role"] == "user" && m["content"] == original));
    assert_eq!(
        f.engine.store.manager_routes(&s).unwrap()[0].state,
        "included_in_request"
    );
}

#[tokio::test]
async fn opt_in_can_relieve_an_overflow_but_cannot_drop_context_after_depth_one() {
    for enabled in [false, true] {
        let mut f = Fixture::new(enabled);
        f.engine.cfg.session.max_conversation_bytes = 22_000;
        f.engine.run(&f.session.id, None, None).await.unwrap();
        let s = f.engine.store.session(&f.session.id).unwrap();
        assert_eq!(s.status, "blocked");
        assert_eq!(f.count("tool.request"), if enabled { 4 } else { 3 });
        assert_eq!(f.count("context.projection-linked"), usize::from(enabled));
        assert_eq!(
            f.count("context.compaction-attempted"),
            usize::from(enabled)
        );
        assert!(f.count("context.limit-reached") > 0);
    }
}
