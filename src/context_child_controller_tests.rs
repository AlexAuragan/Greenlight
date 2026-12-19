use super::*;
use crate::{provider::Script, store::Store, usage::Scope};
use std::{
    fs,
    sync::{Arc, Mutex},
    time::Duration,
};
const READ: &str = "action: tool\ntool: read\npath: source.txt";
fn is_memory(messages: &[Value]) -> bool {
    messages[0]["content"]
        .as_str()
        .unwrap_or("")
        .starts_with("Create a bounded memory")
        || messages[0]["content"] == crate::context_evidence::BULLET_SYSTEM
        || messages[0]["content"] == crate::context_evidence::SOURCE_BULLET_SYSTEM
        || messages[0]["content"] == crate::context_evidence::GROUPED_SOURCE_SYSTEM
}
fn remembered(messages: &[Value]) -> usize {
    messages
        .iter()
        .filter_map(|m| serde_json::from_str::<Value>(m["content"].as_str().unwrap_or("")).ok())
        .filter_map(|v| {
            if let Some(receipts) = v
                .pointer("/host_progress/tool_exchanges")
                .and_then(Value::as_array)
            {
                return Some(receipts.len());
            }
            v.pointer("/model_authored_memory/completed_work/0")
                .and_then(Value::as_str)
                .and_then(|v| v.strip_prefix("Reads completed: "))
                .and_then(|v| v.parse::<usize>().ok())
        })
        .sum()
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
        return Ok(json!({"goal_context":"Read honestly","completed_work":[format!("Reads completed: {reads}")],"findings":[],"failures":[],"open_questions":["No tests performed"],"citations":[sources[0]["message_hash"]]}).to_string());
    }
    if messages[0]["content"] == crate::parallel_review::SYSTEM {
        return Ok("Frozen supplied-evidence report".into());
    }
    let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
    if packet["host_execution_phase"]
        .as_str()
        .unwrap_or("")
        .contains("registered.")
    {
        return Ok("action: finish\nsummary: Four reads recorded; no tests run".into());
    }
    let reads = messages
        .iter()
        .filter(|v| v["role"] == "assistant" && v["content"] == READ)
        .count()
        + remembered(messages);
    if reads < 4 {
        return Ok(READ.into());
    }
    Ok(format!(
        "action: artifact\nname: {}\ncontent: Four reads recorded; no tests run",
        packet["output"].as_str().unwrap()
    ))
}
fn bad_memory(messages: &[Value]) -> std::result::Result<String, String> {
    if is_memory(messages) {
        Ok("invalid JSON".into())
    } else {
        respond(messages)
    }
}
fn fail_after_memory(messages: &[Value]) -> std::result::Result<String, String> {
    if remembered(messages) > 0 {
        Err("fixture coding unavailable".into())
    } else {
        respond(messages)
    }
}
struct Fixture {
    root: tempfile::TempDir,
    engine: Engine,
    s: Session,
    script: Arc<Mutex<Script>>,
}
impl Fixture {
    fn new(enabled: bool, two_agents: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("workflows/demo");
        fs::create_dir_all(&folder).unwrap();
        let option = if enabled {
            "context_compaction:\n  child_trigger_bytes: 1\n"
        } else {
            ""
        };
        fs::write(root.path().join("greenlight.yaml"),format!("provider:\n  model: fixture\n  auth: none\n  base_url: http://127.0.0.1:9/v1\nmodel_roles:\n  summarizer: memory-fixture\npermissions:\n  read: allow\n{option}")).unwrap();
        fs::write(
            root.path().join("source.txt"),
            "Native read evidence\n".repeat(150),
        )
        .unwrap();
        fs::write(
            folder.join("workflow.yaml"),
            "id: demo\ntitle: Child control\nstart: review\nsteps: [review]\n",
        )
        .unwrap();
        let second = if two_agents {
            "      agent: {tools: [read]}\n"
        } else {
            ""
        };
        fs::write(folder.join("review.md"),format!("---\nid: review\nkind: parallel_review\ntools: []\nverification: {{type: none}}\noutputs:\n  required: [left.md, right.md]\nreview:\n  tasks:\n    - id: left\n      prompt: Read four times honestly\n      output: left.md\n      agent: {{tools: [read]}}\n    - id: right\n      prompt: Independent evidence\n      output: right.md\n{second}---\nIndependent reviewers\n")).unwrap();
        let mut engine = Engine::open(root.path()).unwrap();
        let script = Arc::new(Mutex::new(Script {
            responder: Some(respond),
            ..Default::default()
        }));
        engine.provider.script = Some(script.clone());
        let s = engine
            .store
            .create(
                "demo",
                "Keep my literal constraints; never claim tests ran",
                "review",
            )
            .unwrap();
        Self {
            root,
            engine,
            s,
            script,
        }
    }
    fn events(&self, kind: &str) -> Vec<Value> {
        self.engine
            .store
            .history(&self.engine.store.session(&self.s.id).unwrap())
            .unwrap()
            .iter()
            .filter(|e| e.2 == kind)
            .map(|e| serde_json::from_str(&e.3).unwrap())
            .collect()
    }
}
async fn wait_for_memory(script: &Arc<Mutex<Script>>) {
    tokio::time::timeout(Duration::from_secs(10), async {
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
#[test]
fn independent_thresholds_are_explicit_positive_and_preserve_root_serialization() {
    let root: crate::context_controller::Config =
        serde_yaml::from_str("root_trigger_bytes: 42").unwrap();
    root.validate().unwrap();
    assert_eq!(
        serde_json::to_value(root).unwrap(),
        json!({"root_trigger_bytes":42})
    );
    let child: crate::context_controller::Config =
        serde_yaml::from_str("child_trigger_bytes: 42").unwrap();
    child.validate().unwrap();
    assert!(child.root_trigger_bytes.is_none());
    for value in [
        "{}",
        "child_trigger_bytes: 0",
        "child_trigger_bytes: -1",
        "enabled: true",
    ] {
        assert!(
            serde_yaml::from_str::<crate::context_controller::Config>(value)
                .and_then(|cfg| cfg.validate().map_err(serde::de::Error::custom))
                .is_err()
        );
    }
}
#[tokio::test]
async fn two_children_compact_independently_preserving_native_reads_and_actual_call_identity() {
    for enabled in [false, true] {
        let mut f = Fixture::new(enabled, true);
        f.script.lock().unwrap().delay = Some(Duration::from_millis(15));
        f.engine.run(&f.s.id, None, None).await.unwrap();
        let s = f.engine.store.session(&f.s.id).unwrap();
        assert_eq!(s.status, "completed");
        assert_eq!(
            f.events("context.child-compaction-attempted").len(),
            if enabled { 2 } else { 0 }
        );
        assert_eq!(
            f.events("context.child-projection-linked").len(),
            if enabled { 2 } else { 0 }
        );
        let history = f.engine.store.history(&s).unwrap();
        assert_eq!(
            history
                .iter()
                .filter(|e| e.2 == "parallel.child-tool-requested")
                .count(),
            8
        );
        assert!(!history
            .iter()
            .any(|e| e.2 == "context.compaction-attempted"));
        let calls = f
            .engine
            .store
            .usage_report(&s, Scope::Session)
            .unwrap()
            .calls;
        assert_eq!(
            calls
                .iter()
                .filter(|c| c.purpose == crate::context_memory::PURPOSE)
                .count(),
            if enabled { 2 } else { 0 }
        );
        for entry in f.events("context.memory") {
            let id = entry["blob"].as_str().unwrap();
            let candidate = f.engine.store.context_memory(&s, id).unwrap();
            let call = calls
                .iter()
                .find(|c| c.id == candidate.compactor_call)
                .unwrap();
            assert_eq!(call.actor, candidate.actor);
            let other = calls
                .iter()
                .find(|other| {
                    other.purpose == crate::context_memory::PURPOSE
                        && other.actor != candidate.actor
                })
                .unwrap();
            let mut corrupt = candidate.clone();
            corrupt.compactor_call = other.id.clone();
            let blob = crate::conversation_dump::save_message(
                &f.engine.store,
                &serde_json::to_value(corrupt).unwrap(),
            )
            .unwrap();
            f.engine
                .store
                .event(
                    &s,
                    Some("review"),
                    "context.memory",
                    &json!({"blob":blob,"messages":[blob]}).to_string(),
                )
                .unwrap();
            assert!(f.engine.store.context_memory(&s, &blob).is_err());
        }
        assert!(f.script.lock().unwrap().peak <= 2);
        for request in &f.script.lock().unwrap().requests {
            if !is_memory(request) {
                assert!(serde_json::to_string(request)
                    .unwrap()
                    .contains("Keep my literal constraints"));
            }
        }
    }
}
#[tokio::test]
async fn invalid_memory_falls_back_once_and_does_not_change_child_execution() {
    let mut f = Fixture::new(true, false);
    f.script.lock().unwrap().responder = Some(bad_memory);
    f.engine.run(&f.s.id, None, None).await.unwrap();
    assert_eq!(f.engine.store.session(&f.s.id).unwrap().status, "completed");
    assert_eq!(f.events("context.child-compaction-attempted").len(), 1);
    assert!(f.events("context.child-projection-linked").is_empty());
    assert_eq!(
        f.script
            .lock()
            .unwrap()
            .requests
            .iter()
            .filter(|m| is_memory(m))
            .count(),
        1
    );
}
#[tokio::test]
async fn projected_failed_request_reopens_exactly_without_repeating_memory_or_tools() {
    let mut f = Fixture::new(true, false);
    f.script.lock().unwrap().responder = Some(fail_after_memory);
    f.engine.run(&f.s.id, None, None).await.unwrap();
    let s = f.engine.store.session(&f.s.id).unwrap();
    assert_eq!(s.status, "blocked");
    let failed = f
        .script
        .lock()
        .unwrap()
        .requests
        .iter()
        .find(|m| remembered(m) > 0)
        .unwrap()
        .clone();
    let mut reopened = Engine::open(f.root.path()).unwrap();
    let script = Arc::new(Mutex::new(Script {
        responder: Some(respond),
        ..Default::default()
    }));
    reopened.provider.script = Some(script.clone());
    reopened.resume_saved(&s.id).await.unwrap();
    assert_eq!(reopened.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(script.lock().unwrap().requests[0], failed);
    assert!(!script.lock().unwrap().requests.iter().any(|m| is_memory(m)));
    assert_eq!(
        reopened
            .store
            .history(&s)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "parallel.child-tool-requested")
            .count(),
        4
    );
}
#[tokio::test]
async fn local_stop_during_compaction_keeps_sibling_progress_and_never_activates_cancelled_child() {
    let mut f = Fixture::new(true, false);
    f.script.lock().unwrap().delay = Some(Duration::from_millis(100));
    let script = f.script.clone();
    let root = f.root.path().to_owned();
    let s = f.s.clone();
    let watch = async {
        wait_for_memory(&script).await;
        let store = Store::open(&root).unwrap();
        let call = store
            .usage_report(&s, Scope::Session)
            .unwrap()
            .calls
            .into_iter()
            .find(|c| c.purpose == crate::context_memory::PURPOSE)
            .unwrap();
        let actor = call.actor.unwrap();
        store
            .event(
                &s,
                Some("review"),
                "parallel.review-cancel-requested",
                &json!({"owner":actor.owner,"run":actor.run,"job":actor.job}).to_string(),
            )
            .unwrap();
    };
    let (result, _) = tokio::join!(f.engine.run(&f.s.id, None, None), watch);
    result.unwrap();
    let s = f.engine.store.session(&f.s.id).unwrap();
    assert_eq!(s.status, "blocked");
    assert!(f.events("context.child-projection-linked").is_empty());
    let cp = f
        .engine
        .store
        .pending_continuation(&s, false)
        .unwrap()
        .unwrap();
    let Frame::ParallelReview { jobs, .. } = cp.frame else {
        panic!("Missing supervisor")
    };
    assert!(jobs
        .iter()
        .find(|j| j.id == "right")
        .unwrap()
        .report
        .is_some());
    assert!(jobs
        .iter()
        .find(|j| j.id == "left")
        .unwrap()
        .agent
        .as_ref()
        .unwrap()
        .projection
        .is_none());
    assert_eq!(script.lock().unwrap().active, 0);
}
#[tokio::test]
async fn root_stop_or_source_drift_during_generation_cannot_publish_child_memory() {
    for stop in [true, false] {
        let mut f = Fixture::new(true, false);
        f.script.lock().unwrap().delay = Some(Duration::from_millis(100));
        let script = f.script.clone();
        let cancel = f.engine.provider.retry_cancel.clone();
        let path = f.root.path().join("source.txt");
        let watch = async {
            wait_for_memory(&script).await;
            if stop {
                cancel.store(true, Ordering::SeqCst);
            } else {
                fs::write(path, "external drift").unwrap();
            }
        };
        let (result, _) = tokio::join!(f.engine.run(&f.s.id, None, None), watch);
        result.unwrap();
        assert_eq!(f.engine.store.session(&f.s.id).unwrap().status, "blocked");
        assert!(f.events("context.child-projection-linked").is_empty());
        assert_eq!(script.lock().unwrap().active, 0);
    }
}
#[tokio::test]
async fn guidance_arriving_during_memory_is_literal_and_precedes_next_child_dispatch() {
    let mut f = Fixture::new(true, false);
    f.script.lock().unwrap().delay = Some(Duration::from_millis(100));
    let script = f.script.clone();
    let root = f.root.path().to_owned();
    let s = f.s.clone();
    let watch = async {
        wait_for_memory(&script).await;
        let store = Store::open(&root).unwrap();
        let cp = store.pending_continuation(&s, false).unwrap().unwrap();
        store
            .queue_reviewer_guidance(
                &root,
                &s,
                &cp.id,
                "left",
                "Literal guidance: inspect honestly; do not claim tests ran",
            )
            .unwrap();
    };
    let (result, _) = tokio::join!(f.engine.run(&f.s.id, None, None), watch);
    result.unwrap();
    assert_eq!(f.engine.store.session(&f.s.id).unwrap().status, "completed");
    assert!(f.events("context.child-projection-linked").is_empty());
    assert_eq!(f.events("context.child-compaction-attempted").len(), 1);
    let requests = &script.lock().unwrap().requests;
    let index = requests.iter().position(|m| is_memory(m)).unwrap();
    let next = requests[index + 1..]
        .iter()
        .find(|m| m[0]["content"] == crate::child_agent::SYSTEM)
        .unwrap();
    assert!(serde_json::to_string(next)
        .unwrap()
        .contains("Literal guidance: inspect honestly"));
}

#[tokio::test]
async fn sequential_stages_compact_once_each_and_archive_their_own_links() {
    let mut f = Fixture::new(true, false);
    let review = f.root.path().join("workflows/demo/review.md");
    fs::write(
        &review,
        fs::read_to_string(&review)
            .unwrap()
            .replace("agent: {tools: [read]}", "agent: {workflow: child}"),
    )
    .unwrap();
    let folder = f.root.path().join("workflows/child");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("workflow.yaml"),"id: child\ntitle: Child\nstart: one\nsteps: [one, two]\ndefaults:\n  tools: [read]\n  verification: {type: none}\n").unwrap();
    fs::write(folder.join("one.md"),"---\nid: one\nkind: agent\noutputs:\n  required: [one.md]\ntransitions:\n  success: two\n---\nRead evidence\n").unwrap();
    fs::write(folder.join("two.md"),"---\nid: two\nkind: agent\ninputs:\n  required: [one.md]\n  from:\n    - source: previous\noutputs:\n  required: [two.md]\n---\nRead again\n").unwrap();
    f.engine = Engine::open(f.root.path()).unwrap();
    f.engine.provider.script = Some(f.script.clone());
    f.engine.run(&f.s.id, None, None).await.unwrap();
    let s = f.engine.store.session(&f.s.id).unwrap();
    assert_eq!(s.status, "completed");
    let links = f.events("context.child-projection-linked");
    assert_eq!(links.len(), 2);
    assert_eq!(links[0]["stage_index"], 0);
    assert_eq!(links[1]["stage_index"], 1);
    let snapshot = f.engine.store.reviewer_snapshot(&s).unwrap().unwrap();
    let Frame::ParallelReview { jobs, .. } = &snapshot.checkpoint.frame else {
        panic!("Missing supervisor")
    };
    let state = jobs
        .iter()
        .find(|job| job.id == "left")
        .unwrap()
        .agent
        .as_ref()
        .unwrap();
    assert!(state.completed[0].projection.is_some());
    assert!(state.projection.is_some());
    assert_eq!(
        f.engine
            .store
            .history(&s)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "parallel.child-tool-requested")
            .count(),
        8
    );
}
#[tokio::test]
async fn publication_failure_rolls_back_live_and_durable_state_and_resumes_original_once() {
    let mut f = Fixture::new(true, false);
    f.engine.store.db.execute_batch("CREATE TEMP TRIGGER fail_child_projection BEFORE INSERT ON events WHEN NEW.kind='continuation.state' AND EXISTS(SELECT 1 FROM events WHERE kind='context.child-projection-linked') BEGIN SELECT RAISE(FAIL,'fixture publication failure'); END;").unwrap();
    f.engine.run(&f.s.id, None, None).await.unwrap();
    let s = f.engine.store.session(&f.s.id).unwrap();
    assert_eq!(s.status, "blocked");
    assert!(f.events("context.child-projection-linked").is_empty());
    assert!(f.events("context.child-compaction-used").is_empty());
    let cp = f
        .engine
        .store
        .pending_continuation(&s, false)
        .unwrap()
        .unwrap();
    assert!(cp.schema_version < 16);
    let mut reopened = Engine::open(f.root.path()).unwrap();
    let script = Arc::new(Mutex::new(Script {
        responder: Some(respond),
        ..Default::default()
    }));
    reopened.provider.script = Some(script.clone());
    reopened.resume_saved(&s.id).await.unwrap();
    assert_eq!(reopened.store.session(&s.id).unwrap().status, "completed");
    assert!(!script.lock().unwrap().requests.iter().any(|m| is_memory(m)));
}
