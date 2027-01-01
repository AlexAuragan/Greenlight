//! End-to-end reviewer supervision, control and recovery regressions.
use super::*;
use crate::{provider::Script, usage::Scope};
use std::{
    fs,
    sync::{Arc, Mutex},
};
fn fixture() -> (tempfile::TempDir, Engine, Session) {
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("greenlight.yaml"),
        "provider:\n  model: fixture\n  pricing_discovery: false\n",
    )
    .unwrap();
    let dir = root.path().join("workflows/demo");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("workflow.yaml"),
        "id: demo\ntitle: Review\nstart: review\nsteps: [review]\n",
    )
    .unwrap();
    fs::write(dir.join("review.md"),"---\nid: review\nkind: parallel_review\ntools: []\nverification:\n  type: none\nreview:\n  files: [source.txt]\n  tasks:\n    - id: correctness\n      prompt: Check correctness\n      output: correctness.md\n    - id: risks\n      prompt: Check risks\n      output: risks.md\n---\nReview the frozen source\n").unwrap();
    fs::write(root.path().join("source.txt"), "frozen source").unwrap();
    let engine = Engine::open(root.path()).unwrap();
    let session = engine
        .store
        .create("demo", "review source", "review")
        .unwrap();
    (root, engine, session)
}
fn component(
    root: &Path,
    id: &str,
    files: &[&str],
    children: &[(&str, &str)],
    leaves: bool,
    prompt: &str,
) -> std::path::PathBuf {
    let folder = root.join("workflows").join(id);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("workflow.yaml"),
        format!("id: {id}\ntitle: Review component\nstart: review\nsteps: [review]\n"),
    )
    .unwrap();
    let tasks = if leaves {
        vec![
            json!({"id":"correctness","prompt":"Check correctness","output":"correctness.md"}),
            json!({"id":"risks","prompt":"Check risks","output":"risks.md"}),
        ]
    } else {
        vec![]
    };
    let children: Vec<_> = children
        .iter()
        .map(|(workflow, namespace)| json!({"workflow":workflow,"namespace":namespace}))
        .collect();
    let header = json!({"id":"review","kind":"parallel_review","tools":[],"verification":{"type":"none"},"review":{"files":files,"tasks":tasks,"children":children}});
    fs::write(
        folder.join("review.md"),
        format!(
            "---\n{}---\n{prompt}\n",
            serde_yaml::to_string(&header).unwrap()
        ),
    )
    .unwrap();
    folder
}
fn script(engine: &mut Engine, responses: Vec<Result<&str, &str>>) -> Arc<Mutex<Script>> {
    let script = Arc::new(Mutex::new(Script {
        responses: responses
            .into_iter()
            .map(|r| r.map(str::to_owned).map_err(str::to_owned))
            .collect(),
        ..Default::default()
    }));
    engine.provider.script = Some(script.clone());
    script
}
#[tokio::test]
async fn review_reports_are_not_actions_and_cannot_modify_source_or_approve_tools() {
    let (root, mut engine, s) = fixture();
    let script = script(
        &mut engine,
        vec![
            Ok("action: tool\ntool: write\npath: source.txt\ncontent: malicious"),
            Ok("# Findings\nModel advice only"),
        ],
    );
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
    assert_eq!(engine.store.artifacts(&done, "session").unwrap().len(), 2);
    let history = engine.store.history(&done).unwrap();
    assert!(!history.iter().any(|e| matches!(
        e.2.as_str(),
        "tool.request" | "file.changed" | "permission.decision"
    )));
    assert_eq!(script.lock().unwrap().requests.len(), 2);
    assert_eq!(
        engine
            .store
            .usage_report(&done, Scope::Session)
            .unwrap()
            .totals
            .requests,
        2
    );
    assert!(engine
        .store
        .pending_continuation(&done, false)
        .unwrap()
        .is_none());
}
#[tokio::test]
async fn reopened_group_reuses_completed_report_and_refuses_drift() {
    let (root, mut engine, s) = fixture();
    script(
        &mut engine,
        vec![Ok("retained success"), Err("fixture failure")],
    );
    engine.run(&s.id, None, None).await.unwrap();
    let blocked = engine.store.session(&s.id).unwrap();
    assert_eq!(blocked.status, "blocked");
    let cp = engine
        .store
        .pending_continuation(&blocked, false)
        .unwrap()
        .unwrap();
    assert_eq!(cp.schema_version, 4);
    let Frame::ParallelReview { jobs, .. } = cp.frame else {
        panic!("missing group checkpoint")
    };
    assert_eq!(jobs.iter().filter(|j| j.report.is_some()).count(), 1);
    assert!(engine
        .store
        .artifacts(&blocked, "session")
        .unwrap()
        .is_empty());
    let mut resumed = Engine::open(root.path()).unwrap();
    let calls = script(&mut resumed, vec![Ok("second report")]);
    fs::write(root.path().join("source.txt"), "external drift").unwrap();
    assert!(resumed.resume_saved(&s.id).await.is_err());
    assert!(calls.lock().unwrap().requests.is_empty());
    fs::write(root.path().join("source.txt"), "frozen source").unwrap();
    resumed.resume_saved(&s.id).await.unwrap();
    let done = resumed.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 1);
    assert_eq!(resumed.store.artifacts(&done, "session").unwrap().len(), 2);
    assert_eq!(
        resumed
            .store
            .usage_report(&done, Scope::Session)
            .unwrap()
            .totals
            .requests,
        3
    );
}
#[test]
fn review_configuration_rejects_tools_private_sources_duplicate_outputs_and_extra_required_outputs()
{
    for (old, new) in [
        ("tools: []", "tools: [write]"),
        ("files: [source.txt]", "files: [.env]"),
        ("output: risks.md", "output: correctness.md"),
        ("kind: parallel_review", "kind: agent"),
        (
            "kind: parallel_review",
            "kind: parallel_review\noutputs:\n  required: [missing.md]",
        ),
        (
            "verification:\n  type: none",
            "verification:\n  type: human",
        ),
    ] {
        let (root, _, _) = fixture();
        let path = root.path().join("workflows/demo/review.md");
        fs::write(&path, fs::read_to_string(&path).unwrap().replace(old, new)).unwrap();
        assert!(
            crate::config::load_workflow(root.path(), "demo").is_err(),
            "{new}"
        );
    }
}
#[tokio::test]
async fn concurrent_reports_hold_one_project_owner_until_both_requests_finish() {
    use std::{
        io::{Read, Write},
        time::{Duration, Instant},
    };
    for cancel_run in [false, true] {
        let (root, mut engine, s) = fixture();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let env = format!("GREENLIGHT_PARALLEL_TEST_{}", uuid::Uuid::new_v4().simple());
        std::env::set_var(&env, "fixture-key");
        engine.cfg.provider.base_url = format!("http://{address}/v1");
        engine.cfg.provider.api_key_env = env.clone();
        engine.provider = crate::provider::Provider::new(engine.cfg.provider.clone()).unwrap();
        let path = root.path().to_path_buf();
        let cancel = engine.provider.retry_cancel.clone();
        let server_cancel = cancel.clone();
        let server = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut sockets = Vec::new();
            // Neither response is sent until BOTH HTTP requests have arrived.
            while sockets.len() < 2 {
                match listener.accept() {
                    Ok((mut socket, _)) => {
                        socket
                            .set_read_timeout(Some(Duration::from_secs(3)))
                            .unwrap();
                        let mut bytes = Vec::new();
                        let mut buffer = [0; 4096];
                        loop {
                            let count = socket.read(&mut buffer).unwrap();
                            assert!(count > 0);
                            bytes.extend_from_slice(&buffer[..count]);
                            if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                                let headers = String::from_utf8_lossy(&bytes[..end]).to_lowercase();
                                let length: usize = headers
                                    .lines()
                                    .find_map(|line| line.strip_prefix("content-length:"))
                                    .unwrap()
                                    .trim()
                                    .parse()
                                    .unwrap();
                                if bytes.len() >= end + 4 + length {
                                    break;
                                }
                            }
                        }
                        sockets.push(socket);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(
                            Instant::now() < deadline,
                            "review requests were serialized or never arrived"
                        );
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    Err(e) => panic!("{e}"),
                }
            }
            let observer = crate::store::Store::open(&path).unwrap();
            assert!(observer.ensure_project_available().is_err());
            if cancel_run {
                server_cancel.store(true, Ordering::SeqCst);
                return;
            }
            let body = r##"{"choices":[{"message":{"content":"# Peer report"}}],"usage":{"prompt_tokens":12,"completion_tokens":4}}"##;
            for mut socket in sockets {
                write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }
        });
        engine.run(&s.id, None, None).await.unwrap();
        server.join().unwrap();
        std::env::remove_var(env);
        engine.store.ensure_project_available().unwrap();
        assert_eq!(
            engine
                .store
                .usage_report(&s, Scope::Session)
                .unwrap()
                .totals
                .requests,
            2
        );
        if cancel_run {
            assert_eq!(engine.store.session(&s.id).unwrap().status, "blocked");
            assert!(engine.store.artifacts(&s, "session").unwrap().is_empty());
            cancel.store(false, Ordering::SeqCst);
            let calls = script(&mut engine, vec![Ok("resumed A"), Ok("resumed B")]);
            engine.resume_saved(&s.id).await.unwrap();
            assert_eq!(calls.lock().unwrap().requests.len(), 2);
        }
        assert_eq!(engine.store.session(&s.id).unwrap().status, "completed");
    }
}
#[tokio::test]
async fn reviewers_share_the_session_budget_and_resume_only_unfinished_work() {
    let (_root, mut engine, s) = fixture();
    engine.cfg.budgets.session.requests = Some(1);
    let requests = script(&mut engine, vec![Ok("first"), Ok("second")]);
    engine.run(&s.id, None, None).await.unwrap();
    assert_eq!(engine.store.session(&s.id).unwrap().status, "blocked");
    assert_eq!(requests.lock().unwrap().requests.len(), 1);
    engine.cfg.budgets.session.requests = Some(2);
    engine.resume_saved(&s.id).await.unwrap();
    assert_eq!(engine.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(requests.lock().unwrap().requests.len(), 2);
    assert_eq!(
        engine
            .store
            .usage_report(&s, Scope::Session)
            .unwrap()
            .totals
            .requests,
        2
    );
}
#[tokio::test]
async fn publication_failures_roll_back_reports_and_resume_without_repeating_models() {
    let (root, mut engine, s) = fixture();
    let requests = script(&mut engine, vec![Ok("first"), Ok("second")]);
    engine.store.db.execute_batch("CREATE TRIGGER reject_second_report BEFORE INSERT ON artifacts WHEN NEW.name='risks.md' BEGIN SELECT RAISE(ABORT,'fixture batch failure'); END;").unwrap();
    engine.run(&s.id, None, None).await.unwrap();
    assert_eq!(engine.store.session(&s.id).unwrap().status, "blocked");
    assert!(engine.store.artifacts(&s, "session").unwrap().is_empty());
    assert_eq!(requests.lock().unwrap().requests.len(), 2);
    engine.store.db.execute_batch("DROP TRIGGER reject_second_report; CREATE TRIGGER reject_review_verdict BEFORE INSERT ON events WHEN NEW.kind='verification.none' BEGIN SELECT RAISE(ABORT,'fixture completion failure'); END;").unwrap();
    engine.resume_saved(&s.id).await.unwrap();
    assert_eq!(engine.store.session(&s.id).unwrap().status, "blocked");
    assert_eq!(engine.store.artifacts(&s, "session").unwrap().len(), 2);
    let cp = engine
        .store
        .pending_continuation(&s, false)
        .unwrap()
        .unwrap();
    assert!(matches!(cp.frame, Frame::Verify { .. }));
    engine
        .store
        .db
        .execute_batch("DROP TRIGGER reject_review_verdict;")
        .unwrap();
    let mut reopened = Engine::open(root.path()).unwrap();
    let calls = script(&mut reopened, vec![]);
    reopened.resume_saved(&s.id).await.unwrap();
    assert_eq!(reopened.store.session(&s.id).unwrap().status, "completed");
    assert!(calls.lock().unwrap().requests.is_empty());
    assert_eq!(reopened.store.artifacts(&s, "session").unwrap().len(), 2);
    assert!(reopened
        .store
        .pending_continuation(&s, false)
        .unwrap()
        .is_none());
}
#[tokio::test]
async fn result_progress_cannot_rebaseline_source_edits_during_inference() {
    use std::{path::PathBuf, sync::OnceLock};
    static SOURCE: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
    fn respond(_: &[Value]) -> std::result::Result<String, String> {
        if let Some(path) = SOURCE.get().unwrap().lock().unwrap().take() {
            fs::write(path, "changed while reviewers run").unwrap();
        }
        Ok("advice based on frozen input".into())
    }
    let (root, mut engine, s) = fixture();
    *SOURCE.get_or_init(|| Mutex::new(None)).lock().unwrap() = Some(root.path().join("source.txt"));
    let requests = script(&mut engine, vec![]);
    requests.lock().unwrap().responder = Some(respond);
    engine.run(&s.id, None, None).await.unwrap();
    assert_eq!(engine.store.session(&s.id).unwrap().status, "blocked");
    assert!(engine.store.artifacts(&s, "session").unwrap().is_empty());
    assert_eq!(requests.lock().unwrap().requests.len(), 2);
    fs::write(root.path().join("source.txt"), "frozen source").unwrap();
    let mut reopened = Engine::open(root.path()).unwrap();
    let calls = script(&mut reopened, vec![]);
    reopened.resume_saved(&s.id).await.unwrap();
    assert_eq!(reopened.store.session(&s.id).unwrap().status, "completed");
    assert!(calls.lock().unwrap().requests.is_empty());
}
#[tokio::test]
async fn selected_retry_is_checkpoint_bound_and_does_not_dispatch_its_sibling() {
    let (root, mut engine, s) = fixture();
    script(&mut engine, vec![Err("A paused"), Err("B paused")]);
    engine.run(&s.id, None, None).await.unwrap();
    let snapshot = engine.store.reviewer_snapshot(&s).unwrap().unwrap();
    assert!(snapshot.current);
    assert!(snapshot
        .states
        .iter()
        .all(|state| state.status == crate::reviewer_state::ReviewerStatus::Paused));
    let old = snapshot.checkpoint.id.clone();
    let mut reopened = Engine::open(root.path()).unwrap();
    let calls = script(&mut reopened, vec![Ok("only selected A")]);
    reopened
        .resume_saved_reviewer(&s.id, &old, "correctness")
        .await
        .unwrap();
    assert_eq!(calls.lock().unwrap().requests.len(), 1);
    assert_eq!(reopened.store.session(&s.id).unwrap().status, "blocked");
    assert!(reopened.store.artifacts(&s, "session").unwrap().is_empty());
    let current = reopened.store.reviewer_snapshot(&s).unwrap().unwrap();
    assert!(current.jobs()[0].report.is_some());
    assert!(current.jobs()[1].report.is_none());
    assert!(reopened
        .resume_saved_reviewer(&s.id, &old, "risks")
        .await
        .is_err());
    assert!(reopened
        .resume_saved_reviewer(&s.id, &current.checkpoint.id, "correctness")
        .await
        .is_err());
    assert_eq!(calls.lock().unwrap().requests.len(), 1);
    let final_calls = script(&mut reopened, vec![Ok("only selected B")]);
    reopened
        .resume_saved_reviewer(&s.id, &current.checkpoint.id, "risks")
        .await
        .unwrap();
    assert_eq!(reopened.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(final_calls.lock().unwrap().requests.len(), 1);
    let archived = reopened.store.reviewer_snapshot(&s).unwrap().unwrap();
    assert!(!archived.current);
    assert!(archived.jobs().iter().all(|job| job.report.is_some()));
    assert!(archived.display(0, true).contains("only selected A"));
    assert!(reopened
        .store
        .pending_continuation(&s, false)
        .unwrap()
        .is_none());
}
#[tokio::test]
async fn selected_retry_does_not_constrain_a_later_review_group() {
    let (root, mut engine, s) = fixture();
    let dir = root.path().join("workflows/demo");
    fs::write(
        dir.join("workflow.yaml"),
        "id: demo\ntitle: Review\nstart: review\nsteps: [review, second]\n",
    )
    .unwrap();
    let first = fs::read_to_string(dir.join("review.md")).unwrap();
    fs::write(
        dir.join("second.md"),
        first
            .replace("id: review\n", "id: second\n")
            .replace("correctness", "second-correctness")
            .replace("risks", "second-risks"),
    )
    .unwrap();
    fs::write(
        dir.join("review.md"),
        first.replace("tools: []", "tools: []\ntransitions:\n  success: second"),
    )
    .unwrap();
    script(&mut engine, vec![Err("paused A"), Ok("retained B")]);
    engine.run(&s.id, None, None).await.unwrap();
    let cp = engine
        .store
        .pending_continuation(&s, false)
        .unwrap()
        .unwrap();
    let requests = script(
        &mut engine,
        vec![Ok("selected A"), Ok("new C"), Ok("new D")],
    );
    engine
        .resume_saved_reviewer(&s.id, &cp.id, "correctness")
        .await
        .unwrap();
    assert_eq!(engine.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(requests.lock().unwrap().requests.len(), 3);
}
#[tokio::test]
async fn addressed_stop_cancels_one_http_request_keeps_its_sibling_and_never_replays_on_retry() {
    use std::{
        io::{Read, Write},
        time::{Duration, Instant},
    };
    let (root, mut engine, s) = fixture();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap();
    let env = format!("GREENLIGHT_CHILD_STOP_{}", uuid::Uuid::new_v4().simple());
    std::env::set_var(&env, "fixture-key");
    engine.cfg.provider.base_url = format!("http://{address}/v1");
    engine.cfg.provider.api_key_env = env.clone();
    fs::write(
        root.path().join("greenlight.yaml"),
        serde_yaml::to_string(&engine.cfg).unwrap(),
    )
    .unwrap();
    engine.provider = crate::provider::Provider::new(engine.cfg.provider.clone()).unwrap();
    let path = root.path().to_path_buf();
    let id = s.id.clone();
    let (done, finished) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut sockets = std::collections::BTreeMap::new();
        while sockets.len() < 2 {
            match listener.accept() {
                Ok((mut socket, _)) => {
                    socket
                        .set_read_timeout(Some(Duration::from_secs(3)))
                        .unwrap();
                    let mut bytes = Vec::new();
                    let mut buffer = [0; 4096];
                    let body = loop {
                        let count = socket.read(&mut buffer).unwrap();
                        assert!(count > 0);
                        bytes.extend_from_slice(&buffer[..count]);
                        if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                            let headers = String::from_utf8_lossy(&bytes[..end]).to_lowercase();
                            let len: usize = headers
                                .lines()
                                .find_map(|s| s.strip_prefix("content-length:"))
                                .unwrap()
                                .trim()
                                .parse()
                                .unwrap();
                            if bytes.len() >= end + 4 + len {
                                break serde_json::from_slice::<Value>(
                                    &bytes[end + 4..end + 4 + len],
                                )
                                .unwrap();
                            }
                        }
                    };
                    let packet: Value =
                        serde_json::from_str(body["messages"][1]["content"].as_str().unwrap())
                            .unwrap();
                    sockets.insert(packet["review_job"].as_str().unwrap().to_string(), socket);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline);
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(e) => panic!("{e}"),
            }
        }
        let store = crate::store::Store::open(&path).unwrap();
        let session = store.session(&id).unwrap();
        let snapshot = store.reviewer_snapshot(&session).unwrap().unwrap();
        assert_eq!(snapshot.stoppable, vec![true, true]);
        assert!(store
            .request_reviewer_stop(&session, "stale-checkpoint", "correctness")
            .is_err());
        assert!(store
            .request_reviewer_stop(&session, &snapshot.checkpoint.id, "unknown")
            .is_err());
        store
            .request_reviewer_stop(&session, &snapshot.checkpoint.id, "correctness")
            .unwrap();
        let _ = store.request_reviewer_stop(&session, &snapshot.checkpoint.id, "correctness");
        assert_eq!(
            store
                .history(&session)
                .unwrap()
                .iter()
                .filter(|e| e.2 == "parallel.review-cancel-requested")
                .count(),
            1
        );
        let body = r##"{"choices":[{"message":{"content":"retained sibling"}}],"usage":{"prompt_tokens":12,"completion_tokens":4}}"##;
        let mut sibling = sockets.remove("risks").unwrap();
        write!(sibling,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        // Keep the selected peer unanswered until local execution stops.
        // HTTP cancellation does not promise a remote disconnect or refund.
        finished.recv_timeout(Duration::from_secs(5)).unwrap();
    });
    tokio::time::timeout(Duration::from_secs(10), engine.run(&s.id, None, None))
        .await
        .unwrap()
        .unwrap();
    done.send(()).unwrap();
    server.join().unwrap();
    let snapshot = engine.store.reviewer_snapshot(&s).unwrap().unwrap();
    assert_eq!(engine.store.session(&s.id).unwrap().status, "blocked");
    assert!(snapshot.jobs()[0].report.is_none());
    assert_eq!(
        snapshot.jobs()[1].report.as_deref(),
        Some("retained sibling")
    );
    assert!(snapshot.states[0]
        .to_string()
        .starts_with("Stopped locally"));
    assert!(engine
        .store
        .request_reviewer_stop(&s, &snapshot.checkpoint.id, "correctness")
        .is_err());
    let usage = engine.store.usage_report(&s, Scope::Session).unwrap();
    assert_eq!(usage.totals.requests, 2);
    assert!(usage
        .calls
        .iter()
        .any(|c| c.status == "failed-or-unknown-billing"));
    let mut resumed = Engine::open(root.path()).unwrap();
    let requests = script(
        &mut resumed,
        vec![Ok("explicitly retried selected reviewer")],
    );
    resumed
        .resume_saved_reviewer(&s.id, &snapshot.checkpoint.id, "correctness")
        .await
        .unwrap();
    assert_eq!(resumed.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(requests.lock().unwrap().requests.len(), 1);
    assert_eq!(
        resumed
            .store
            .usage_report(&s, Scope::Session)
            .unwrap()
            .totals
            .requests,
        3
    );
    std::env::remove_var(env);
}
#[tokio::test]
async fn local_child_stop_keeps_later_batches_eligible_but_does_not_complete_the_group() {
    let (root, mut engine, s) = fixture();
    let path = root.path().join("workflows/demo/review.md");
    let definition=fs::read_to_string(&path).unwrap().replace("---\nReview the frozen source", "    - id: later-a\n      prompt: Review later A\n      output: later-a.md\n    - id: later-b\n      prompt: Review later B\n      output: later-b.md\n---\nReview the frozen source");
    fs::write(path, definition).unwrap();
    let requests = script(
        &mut engine,
        vec![Ok("sibling"), Ok("later A"), Ok("later B")],
    );
    let mut completion = crate::provider::Completion::parse(
        200,
        r#"{"choices":[{"message":{"content":"unused"}}]}"#,
    )
    .unwrap();
    let failure = crate::provider_failure::Failure::local(crate::provider_failure::Kind::Cancelled);
    completion.content = Err(failure.to_string());
    completion.failure = Some(failure);
    requests.lock().unwrap().completions.push_back(completion);
    engine.run(&s.id, None, None).await.unwrap();
    assert_eq!(requests.lock().unwrap().requests.len(), 4);
    assert_eq!(engine.store.session(&s.id).unwrap().status, "blocked");
    let cp = engine
        .store
        .pending_continuation(&s, false)
        .unwrap()
        .unwrap();
    let Frame::ParallelReview { jobs, .. } = &cp.frame else {
        panic!("missing group")
    };
    assert_eq!(jobs.iter().filter(|j| j.report.is_some()).count(), 3);
    assert!(engine.store.artifacts(&s, "session").unwrap().is_empty());
    assert!(!engine
        .store
        .history(&s)
        .unwrap()
        .iter()
        .any(|e| e.2 == "step.error"));
}
#[tokio::test]
async fn review_imports_namespace_reports_and_keep_child_source_and_include_origins_scoped() {
    let (root, mut engine, s) = fixture();
    component(
        root.path(),
        "demo",
        &["source.txt"],
        &[("quality", "qa")],
        true,
        "Root instructions",
    );
    let child = component(
        root.path(),
        "quality",
        &["child-only.txt"],
        &[],
        true,
        "{{ include \"policy.md\" }}",
    );
    fs::write(child.join("policy.md"), "CHILD_POLICY_MARKER").unwrap();
    fs::write(
        root.path().join("workflows/demo/policy.md"),
        "WRONG_PARENT_POLICY",
    )
    .unwrap();
    fs::write(root.path().join("child-only.txt"), "CHILD_ONLY_MARKER").unwrap();
    let requests = script(
        &mut engine,
        vec![Ok("root A"), Ok("root B"), Ok("child A"), Ok("child B")],
    );
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    for request in &requests.lock().unwrap().requests {
        let packet: Value = serde_json::from_str(request[1]["content"].as_str().unwrap()).unwrap();
        let child = packet["review_job"].as_str().unwrap().starts_with("qa--");
        assert_eq!(
            packet["files"].to_string().contains("CHILD_ONLY_MARKER"),
            child
        );
        assert_eq!(
            packet["task"]
                .as_str()
                .unwrap()
                .contains("CHILD_POLICY_MARKER"),
            child
        );
        assert!(!packet.to_string().contains("WRONG_PARENT_POLICY"));
    }
    let outputs: BTreeSet<_> = engine
        .store
        .artifacts(&done, "session")
        .unwrap()
        .into_iter()
        .map(|a| a.name)
        .collect();
    assert_eq!(
        outputs,
        BTreeSet::from([
            "correctness.md".into(),
            "risks.md".into(),
            "qa/correctness.md".into(),
            "qa/risks.md".into()
        ])
    );
    let history = engine.store.history(&done).unwrap();
    assert_eq!(history.iter().filter(|e| e.2 == "step.started").count(), 1);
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
async fn nested_review_imports_resume_only_the_unfinished_leaf_and_refuse_changed_child_policy() {
    let (root, mut engine, s) = fixture();
    component(
        root.path(),
        "demo",
        &["source.txt"],
        &[("middle", "outer")],
        false,
        "Parent",
    );
    component(
        root.path(),
        "middle",
        &[],
        &[("leaf", "inner")],
        false,
        "Middle",
    );
    let leaf = component(
        root.path(),
        "leaf",
        &[],
        &[],
        true,
        "{{ include \"policy.md\" }}",
    );
    fs::write(leaf.join("policy.md"), "ORIGINAL_POLICY").unwrap();
    let requests = script(&mut engine, vec![Ok("retained leaf"), Err("leaf paused")]);
    engine.run(&s.id, None, None).await.unwrap();
    let cp = engine
        .store
        .pending_continuation(&s, false)
        .unwrap()
        .unwrap();
    let Frame::ParallelReview { jobs, .. } = &cp.frame else {
        panic!("missing group")
    };
    assert_eq!(jobs[1].id, "outer--inner--risks");
    assert_eq!(jobs[1].output, "outer/inner/risks.md");
    let mut reopened = Engine::open(root.path()).unwrap();
    let calls = script(&mut reopened, vec![Ok("retried leaf")]);
    fs::write(leaf.join("policy.md"), "CHANGED_POLICY").unwrap();
    assert!(reopened.resume_saved(&s.id).await.is_err());
    assert!(calls.lock().unwrap().requests.is_empty());
    fs::write(leaf.join("policy.md"), "ORIGINAL_POLICY").unwrap();
    reopened
        .resume_saved_reviewer(&s.id, &cp.id, &jobs[1].id)
        .await
        .unwrap();
    assert_eq!(reopened.store.session(&s.id).unwrap().status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 1);
    assert_eq!(requests.lock().unwrap().requests.len(), 2);
}
#[tokio::test]
async fn targeted_guidance_pauses_only_its_reviewer_and_checkpoint_failures_do_not_duplicate_it() {
    use std::{path::PathBuf, sync::OnceLock};
    static TARGET: OnceLock<Mutex<Option<(PathBuf, String, u8)>>> = OnceLock::new();
    fn respond(_: &[Value]) -> std::result::Result<String, String> {
        let target = TARGET.get().unwrap().lock().unwrap().take();
        if let Some((root, session, scenario)) = target {
            let store = crate::store::Store::open(&root).unwrap();
            let s = store.session(&session).unwrap();
            let cp = store.pending_continuation(&s, false).unwrap().unwrap();
            store
                .queue_reviewer_guidance(
                    &root,
                    &s,
                    &cp.id,
                    if scenario == 2 {
                        "risks"
                    } else {
                        "correctness"
                    },
                    "TARGETED_GUIDANCE",
                )
                .unwrap();
            if scenario == 1 {
                store.db.execute_batch("CREATE TRIGGER reject_guidance_application BEFORE INSERT ON events WHEN NEW.kind='parallel.review-guidance-applied' BEGIN SELECT RAISE(ABORT,'fixture guidance persistence failure'); END;").unwrap();
            }
            return Ok("INITIAL_TARGET_REPORT".into());
        }
        Ok("SIBLING_REPORT".into())
    }
    for scenario in 0..4 {
        let (root, mut engine, s) = fixture();
        if scenario == 3 {
            let path = root.path().join("workflows/demo/review.md");
            let source = fs::read_to_string(&path).unwrap();
            let (head, body) = crate::config::frontmatter(&source).unwrap();
            let mut head: Value = serde_yaml::from_str(head).unwrap();
            for id in ["third", "fourth"] {
                head["review"]["tasks"].as_array_mut().unwrap().push(json!({"id":id,"prompt":"Review supplied evidence","output":format!("{id}.md")}));
            }
            fs::write(
                path,
                format!("---\n{}---\n{body}", serde_yaml::to_string(&head).unwrap()),
            )
            .unwrap();
        }
        *TARGET.get_or_init(|| Mutex::new(None)).lock().unwrap() =
            Some((root.path().into(), s.id.clone(), scenario));
        let calls = script(&mut engine, vec![]);
        calls.lock().unwrap().responder = Some(respond);
        engine.run(&s.id, None, None).await.unwrap();
        if scenario == 2 {
            assert_eq!(engine.store.session(&s.id).unwrap().status, "completed");
            let calls = calls.lock().unwrap();
            assert_eq!(calls.requests.len(), 2);
            assert!(!serde_json::to_string(&calls.requests[0])
                .unwrap()
                .contains("TARGETED_GUIDANCE"));
            assert!(serde_json::to_string(&calls.requests[1])
                .unwrap()
                .contains("TARGETED_GUIDANCE"));
            continue;
        }
        assert_eq!(engine.store.session(&s.id).unwrap().status, "blocked");
        assert_eq!(
            calls.lock().unwrap().requests.len(),
            if scenario == 3 { 4 } else { 2 }
        );
        assert!(engine.store.artifacts(&s, "session").unwrap().is_empty());
        let cp = engine
            .store
            .pending_continuation(&s, false)
            .unwrap()
            .unwrap();
        assert_eq!(cp.schema_version, 4);
        let Frame::ParallelReview { jobs, .. } = &cp.frame else {
            panic!("missing group")
        };
        assert!(jobs[0].report.is_none());
        assert!(jobs[1..]
            .iter()
            .all(|job| job.report.as_deref() == Some("SIBLING_REPORT")));
        assert!(!serde_json::to_string(&jobs[1].messages)
            .unwrap()
            .contains("TARGETED_GUIDANCE"));
        if scenario == 1 {
            assert!(!serde_json::to_string(&jobs[0].messages)
                .unwrap()
                .contains("TARGETED_GUIDANCE"));
            engine
                .store
                .db
                .execute_batch("DROP TRIGGER reject_guidance_application;")
                .unwrap();
        } else {
            assert_eq!(
                jobs[0].messages[jobs[0].messages.len() - 2]["content"],
                "INITIAL_TARGET_REPORT"
            );
        }
        let mut reopened = Engine::open(root.path()).unwrap();
        let retried = script(&mut reopened, vec![Ok("REVISED_TARGET_REPORT")]);
        reopened
            .resume_saved_reviewer(&s.id, &cp.id, "correctness")
            .await
            .unwrap();
        let retried = retried.lock().unwrap();
        assert_eq!(retried.requests.len(), 1);
        assert_eq!(
            serde_json::to_string(&retried.requests[0])
                .unwrap()
                .matches("TARGETED_GUIDANCE")
                .count(),
            1
        );
        assert_eq!(reopened.store.session(&s.id).unwrap().status, "completed");
        let artifacts = reopened.store.artifacts(&s, "session").unwrap();
        assert_eq!(artifacts.len(), if scenario == 3 { 4 } else { 2 });
        assert_eq!(artifacts[0].content, "REVISED_TARGET_REPORT");
        assert_eq!(artifacts[1].content, "SIBLING_REPORT");
    }
}

#[tokio::test]
async fn idle_guidance_is_bound_bounded_and_applied_before_dispatch() {
    let (root, mut engine, s) = fixture();
    script(&mut engine, vec![Err("unavailable"), Err("unavailable")]);
    engine.run(&s.id, None, None).await.unwrap();
    let cp = engine
        .store
        .pending_continuation(&s, false)
        .unwrap()
        .unwrap();
    let mut legacy = cp.clone();
    legacy.schema_version = 3;
    engine.store.save_continuation(&s, &legacy).unwrap();
    for (checkpoint, job, text) in [
        ("stale", "correctness", "note"),
        (cp.id.as_str(), "missing", "note"),
        (cp.id.as_str(), "correctness", ""),
    ] {
        assert!(engine
            .store
            .queue_reviewer_guidance(root.path(), &s, checkpoint, job, text)
            .is_err());
    }
    for i in 0..8 {
        engine
            .store
            .queue_reviewer_guidance(
                root.path(),
                &s,
                &cp.id,
                "correctness",
                &format!("GUIDANCE_{i}"),
            )
            .unwrap();
    }
    assert!(engine
        .store
        .queue_reviewer_guidance(root.path(), &s, &cp.id, "correctness", "overflow")
        .is_err());
    assert!(
        engine.store.reviewer_snapshot(&s).unwrap().unwrap().states[0]
            .to_string()
            .contains("8 guidance queued")
    );
    let calls = script(&mut engine, vec![Ok("guided report")]);
    engine
        .resume_saved_reviewer(&s.id, &cp.id, "correctness")
        .await
        .unwrap();
    assert_eq!(calls.lock().unwrap().requests.len(), 1);
    let messages = serde_json::to_string(&calls.lock().unwrap().requests[0]).unwrap();
    for i in 0..8 {
        assert!(messages.contains(&format!("GUIDANCE_{i}")));
    }
    let cp = engine
        .store
        .pending_continuation(&s, false)
        .unwrap()
        .unwrap();
    assert!(engine
        .store
        .queue_reviewer_guidance(
            root.path(),
            &s,
            &cp.id,
            "correctness",
            "cannot replace report"
        )
        .is_err());
    assert!(engine
        .store
        .reviewer_guidance(&s, "review", cp.attempt.as_deref().unwrap(), "correctness")
        .unwrap()
        .is_empty());
}

#[test]
fn review_import_cycles_depth_fanout_and_executable_children_are_rejected() {
    let (root, _, _) = fixture();
    component(
        root.path(),
        "demo",
        &[],
        &[("child", "one")],
        false,
        "Parent",
    );
    let child = component(
        root.path(),
        "child",
        &[],
        &[("demo", "back")],
        false,
        "Cycle",
    );
    assert!(crate::config::load_workflow(root.path(), "demo")
        .err()
        .unwrap()
        .to_string()
        .contains("cycle"));
    component(root.path(), "child", &[], &[], true, "Safe");
    let original = fs::read_to_string(child.join("review.md")).unwrap();
    for (old, new) in [
        ("kind: parallel_review", "kind: agent"),
        (
            "kind: parallel_review",
            "kind: parallel_review\ncommand: echo forbidden",
        ),
        ("tools: []", "tools: [write]"),
    ] {
        fs::write(child.join("review.md"), original.replace(old, new)).unwrap();
        assert!(
            crate::config::load_workflow(root.path(), "demo").is_err(),
            "{new}"
        );
    }
    fs::write(child.join("review.md"), &original).unwrap();
    component(
        root.path(),
        "demo",
        &[],
        &[("child", "one"), ("child", "two")],
        true,
        "Too many leaves",
    );
    assert!(crate::config::load_workflow(root.path(), "demo").is_err());
    component(root.path(), "demo", &[], &[("a", "a")], false, "Deep");
    component(root.path(), "a", &[], &[("b", "b")], false, "Deep");
    component(root.path(), "b", &[], &[("c", "c")], false, "Deep");
    component(root.path(), "c", &[], &[("child", "child")], false, "Deep");
    assert!(crate::config::load_workflow(root.path(), "demo").is_err());
}
#[test]
fn review_import_validation_rejects_ambiguous_namespaces_inputs_and_private_sources() {
    let (root, _, _) = fixture();
    let child = component(root.path(), "child", &[], &[], true, "Read only");
    component(
        root.path(),
        "demo",
        &[],
        &[("child", "one"), ("child", "one")],
        false,
        "Parent",
    );
    assert!(crate::config::load_workflow(root.path(), "demo").is_err());
    component(
        root.path(),
        "demo",
        &[],
        &[("child", "one")],
        false,
        "Parent",
    );
    let original = fs::read_to_string(child.join("review.md")).unwrap();
    let header: Value = serde_yaml::from_str(original.split("---").nth(1).unwrap()).unwrap();
    for case in [
        "inputs",
        "private",
        "task-private",
        "transition",
        "too-many-files",
    ] {
        let mut value = header.clone();
        match case {
            "inputs" => value["inputs"] = json!({"from":[{"source":"session"}]}),
            "private" => value["review"]["files"] = json!([".env"]),
            "task-private" => value["review"]["tasks"][0]["files"] = json!([".git/config"]),
            "transition" => value["transitions"] = json!({"success":"review"}),
            _ => {
                value["review"]["files"] =
                    json!((0..17).map(|i| format!("file-{i}.txt")).collect::<Vec<_>>())
            }
        }
        fs::write(
            child.join("review.md"),
            format!(
                "---\n{}---\nRead only\n",
                serde_yaml::to_string(&value).unwrap()
            ),
        )
        .unwrap();
        assert!(
            crate::config::load_workflow(root.path(), "demo").is_err(),
            "{case}"
        );
    }
}
#[tokio::test]
async fn stale_compiled_child_definition_is_refused_before_any_model_dispatch() {
    let (root, engine, s) = fixture();
    component(
        root.path(),
        "demo",
        &[],
        &[("child", "one")],
        false,
        "Parent",
    );
    let child = component(
        root.path(),
        "child",
        &[],
        &[],
        true,
        "{{ include \"policy.md\" }}",
    );
    fs::write(child.join("policy.md"), "Original child policy").unwrap();
    let workflow = crate::config::load_workflow(root.path(), "demo").unwrap();
    let step = workflow.steps.get("review").unwrap();
    let mut engine = engine;
    let calls = script(&mut engine, vec![]);
    let owner = engine.store.claim_execution(&s.id, None).unwrap();
    engine.store.advertise_steering().unwrap();
    engine
        .store
        .begin_attempt(
            &s,
            "review",
            &serde_yaml::to_string(step).unwrap(),
            "fixture",
        )
        .unwrap();
    engine
        .store
        .open_guidance_boundary(&s, "review", &workflow)
        .unwrap();
    fs::write(
        child.join("policy.md"),
        "Changed after workflow compilation",
    )
    .unwrap();
    let result = engine
        .parallel_review(&s, &workflow, step, "", "fixture", &[])
        .await;
    assert!(result.is_err());
    assert!(calls.lock().unwrap().requests.is_empty());
    engine
        .store
        .finish_execution(&s.id, &owner, result.as_ref().err())
        .unwrap();
}

#[path = "child_agent_tests.rs"]
mod executable_children;

#[test]
fn reviewer_absence_uses_metadata_even_when_unrelated_history_is_too_large() {
    let root = tempfile::tempdir().unwrap();
    let mut store = crate::store::Store::open(root.path()).unwrap();
    let session = store.create("demo", "No reviewers", "work").unwrap();
    let tx = store.db.unchecked_transaction().unwrap();
    for _ in 0..10_000 {
        store
            .event(&session, Some("work"), "tool.output", &"x".repeat(500))
            .unwrap();
    }
    tx.commit().unwrap();
    store.limits.materialized_bytes = 1024;
    store.history_materializations.set(0);
    let before = store.data_revision().unwrap();
    let started = std::time::Instant::now();
    for _ in 0..20 {
        assert!(store.reviewer_snapshot(&session).unwrap().is_none());
    }
    eprintln!("Reviewer absence · 10,000 unrelated events · 20 observations: {:?} · history materializations: {}", started.elapsed(), store.history_materializations.get());
    assert_eq!(store.history_materializations.get(), 0);
    assert_eq!(store.data_revision().unwrap(), before);
    assert!(store.db.is_autocommit());
    assert!(
        store.history(&session).is_err(),
        "Full inspection still obeys its original materialization limit"
    );
}

#[test]
fn reviewer_metadata_respects_branch_and_historical_cutoffs_and_bad_references() {
    let (_root, engine, mut selected) = fixture();
    let store = &engine.store;
    let parent = selected.clone();
    let mark = store.event(&selected, None, "test", "visible").unwrap();
    let hidden = store
        .event(&parent, None, "continuation.state", "malformed reference")
        .unwrap();
    store.fork(&mut selected, mark, "review").unwrap();
    store.history_materializations.set(0);
    assert!(store.reviewer_snapshot(&selected).unwrap().is_none());
    assert!(store
        .reviewer_snapshot_at(&selected, Some(mark))
        .unwrap()
        .is_none());
    assert_eq!(store.history_materializations.get(), 0);
    assert!(
        store.reviewer_snapshot(&parent).is_err(),
        "Stale branches still fail"
    );
    assert!(store.reviewer_snapshot_at(&selected, Some(-1)).is_err());
    assert!(store
        .reviewer_snapshot_at(&selected, Some(i64::MAX))
        .is_err());
    assert!(hidden > mark);
    store
        .event(&selected, None, "continuation.state", "malformed reference")
        .unwrap();
    assert!(store
        .reviewer_snapshot_at(&selected, Some(mark))
        .unwrap()
        .is_none());
    assert!(
        store.reviewer_snapshot(&selected).is_err(),
        "A visible invalid reference must not look like no requests"
    );
    assert_eq!(store.history_materializations.get(), 0);
}

#[tokio::test]
async fn current_and_archived_reviewer_observation_reads_only_control_records() {
    let (root, mut engine, session) = fixture();
    script(&mut engine, vec![Err("pause A"), Err("pause B")]);
    engine.run(&session.id, None, None).await.unwrap();
    for archived in [false, true] {
        if archived {
            script(&mut engine, vec![Ok("report A"), Ok("report B")]);
            engine.resume_saved(&session.id).await.unwrap();
        }
        let store = &engine.store;
        let selected = store.session(&session.id).unwrap();
        store.history(&selected).unwrap(); // A warm connection cache is deliberately not reused inside the transaction.
        let before = store.data_revision().unwrap();
        store.history_materializations.set(0);
        let snapshot = store.reviewer_snapshot(&selected).unwrap().unwrap();
        assert_eq!(snapshot.current, !archived);
        assert_eq!(store.history_materializations.get(), 0);
        store.history_materializations.set(0);
        let historical = store
            .reviewer_snapshot_at(&selected, Some(snapshot.captured_through))
            .unwrap()
            .unwrap();
        assert!(!historical.current);
        assert_eq!(store.history_materializations.get(), 0);
        assert_eq!(store.data_revision().unwrap(), before);
    }
    let reopened = Engine::open(root.path()).unwrap();
    reopened.store.history_materializations.set(0);
    assert!(reopened
        .store
        .reviewer_snapshot(&session)
        .unwrap()
        .is_some());
    assert_eq!(reopened.store.history_materializations.get(), 0);
}

#[tokio::test]
async fn unrelated_large_events_do_not_change_reviewer_status_or_capture_identity() {
    let (_root, mut engine, session) = fixture();
    script(&mut engine, vec![Err("pause A"), Err("pause B")]);
    engine.run(&session.id, None, None).await.unwrap();
    let baseline = engine.store.reviewer_snapshot(&session).unwrap().unwrap();
    let noise = engine
        .store
        .event(
            &session,
            Some("review"),
            "tool.output",
            &"unrelated output\n".repeat(10_000),
        )
        .unwrap();
    engine.store.limits.materialized_bytes = 16 * 1024;
    engine.store.history_materializations.set(0);
    let after = engine.store.reviewer_snapshot(&session).unwrap().unwrap();
    assert_eq!(after.checkpoint.id, baseline.checkpoint.id);
    assert_eq!(after.current, baseline.current);
    assert_eq!(after.states, baseline.states);
    assert_eq!(after.errors, baseline.errors);
    assert_eq!(after.captured_through, noise);
    let historical = engine
        .store
        .reviewer_snapshot_at(&session, Some(baseline.captured_through))
        .unwrap()
        .unwrap();
    assert_eq!(historical.captured_through, baseline.captured_through);
    assert_eq!(historical.states, baseline.states);
    assert_eq!(engine.store.history_materializations.get(), 0);
    assert!(
        engine.store.history(&session).is_err(),
        "Exact full history keeps its original materialization bound"
    );
}

#[tokio::test]
async fn reviewer_summary_matches_native_and_refreshes_liveness_without_decoding_frames() {
    let (_root, mut engine, session) = fixture();
    script(&mut engine, vec![Err("pause A"), Err("pause B")]);
    engine.run(&session.id, None, None).await.unwrap();
    let store = &engine.store;
    store.checkpoint_decodes.set(0);
    let overview = store.reviewer_overview(&session).unwrap().unwrap();
    assert_eq!(store.checkpoint_decodes.get(), 0);
    let native = store.reviewer_snapshot(&session).unwrap().unwrap();
    assert_eq!(overview.header.id, native.checkpoint.id);
    assert_eq!(overview.status.states, native.states);
    assert_eq!(overview.status.errors, native.errors);
    assert_eq!(overview.status.current, native.current);
    assert_eq!(store.checkpoint_decodes.get(), 1);
    let owner = store.claim_execution(&session.id, None).unwrap();
    // Reopen the captured attempt as resume_saved does; keep the fixture at
    // this live boundary without dispatching a provider request.
    store
        .db
        .execute(
            "UPDATE step_attempts SET status='running',end_event=NULL WHERE id=?1",
            [native.checkpoint.attempt.as_deref().unwrap()],
        )
        .unwrap();
    store
        .event(
            &session,
            Some("review"),
            "parallel.review-started",
            &json!({"job":"correctness","run":"fresh","owner":"observed"}).to_string(),
        )
        .unwrap();
    store.checkpoint_decodes.set(0);
    let live = store.reviewer_overview(&session).unwrap().unwrap();
    assert_eq!(
        live.status.states[0].status,
        crate::reviewer_state::ReviewerStatus::Running
    );
    assert_eq!(store.checkpoint_decodes.get(), 0);
    let revision = store.data_revision().unwrap();
    drop(owner);
    let interrupted = store.reviewer_overview(&session).unwrap().unwrap();
    assert_eq!(
        interrupted.status.states[0].status,
        crate::reviewer_state::ReviewerStatus::UnfinishedBilling
    );
    assert_eq!(store.data_revision().unwrap(), revision);
    assert_eq!(store.checkpoint_decodes.get(), 0);
}

#[tokio::test]
async fn reviewer_summary_legacy_fallback_checks_corruption_and_never_rewrites_on_read() {
    let (_root, mut engine, session) = fixture();
    script(&mut engine, vec![Err("pause A"), Err("pause B")]);
    engine.run(&session.id, None, None).await.unwrap();
    let store = &engine.store;
    let snapshot = store.reviewer_snapshot(&session).unwrap().unwrap();
    let source = store
        .reviewer_reference(
            &session,
            &store.lineage(&session.active_branch).unwrap(),
            None,
            crate::reviewer_observation::Reference::Pending,
        )
        .unwrap()
        .unwrap();
    store
        .db
        .execute(
            "DELETE FROM checkpoint_summaries WHERE source=?1",
            [&source],
        )
        .unwrap();
    let revision = store.data_revision().unwrap();
    store.checkpoint_decodes.set(0);
    assert!(store.reviewer_overview(&session).unwrap().is_some());
    assert_eq!(store.checkpoint_decodes.get(), 1);
    assert_eq!(store.data_revision().unwrap(), revision);
    store
        .save_checkpoint_summary(&snapshot.checkpoint, &source)
        .unwrap();
    store
        .db
        .execute(
            "UPDATE checkpoint_summaries SET payload='{}' WHERE source=?1",
            [&source],
        )
        .unwrap();
    store.checkpoint_decodes.set(0);
    assert!(store.reviewer_overview(&session).unwrap().is_some());
    assert_eq!(
        store.checkpoint_decodes.get(),
        1,
        "Damaged derived data must use the authoritative reader, not hide requests"
    );
    assert!(
        store.reviewer_snapshot(&session).unwrap().is_some(),
        "Native inspection never consumes the derived row"
    );
    store
        .save_checkpoint_summary(&snapshot.checkpoint, &source)
        .unwrap();
    let mut payload: serde_json::Value = serde_json::from_str(
        &store
            .db
            .query_row::<String, _, _>(
                "SELECT payload FROM checkpoint_summaries WHERE source=?1",
                [&source],
                |row| row.get(0),
            )
            .unwrap(),
    )
    .unwrap();
    payload["version"] = json!(2);
    let payload = payload.to_string();
    let digest = format!(
        "{:x}",
        <sha2::Sha256 as sha2::Digest>::digest(payload.as_bytes())
    );
    store
        .db
        .execute(
            "UPDATE checkpoint_summaries SET payload=?2,digest=?3 WHERE source=?1",
            rusqlite::params![source, payload, digest],
        )
        .unwrap();
    store.checkpoint_decodes.set(0);
    assert!(store.reviewer_overview(&session).unwrap().is_some());
    assert_eq!(
        store.checkpoint_decodes.get(),
        1,
        "Unsupported derived formats use the native validator"
    );
    store
        .save_checkpoint_summary(&snapshot.checkpoint, &source)
        .unwrap();
    let blob = store
        .directory
        .join("blobs")
        .join(format!("trace-{source}.json"));
    fs::write(blob, "corrupt source").unwrap();
    assert!(
        store.reviewer_overview(&session).is_err(),
        "A valid summary cannot hide corrupt source evidence"
    );
}

#[tokio::test]
async fn reviewer_summary_handles_nonreview_pending_and_omits_oversized_derived_data() {
    let (_root, mut engine, session) = fixture();
    script(&mut engine, vec![Err("pause A"), Err("pause B")]);
    engine.run(&session.id, None, None).await.unwrap();
    let mut checkpoint = engine
        .store
        .reviewer_snapshot(&session)
        .unwrap()
        .unwrap()
        .checkpoint;
    let original = checkpoint.id.clone();
    let mut other = checkpoint.clone();
    other.id = "non-review-pending".into();
    other.purpose = "coding".into();
    other.frame = Frame::Coding {
        projection: None,
        messages: vec![json!({"role":"user","content":"large".repeat(10_000)})],
        response: None,
    };
    // Exercise the bounded encoder's legacy fallback, so native large records
    // remain publishable when derived observations have a smaller budget.
    engine.store.limits.materialized_bytes = 32 * 1024;
    engine.store.save_continuation(&session, &other).unwrap();
    engine.store.checkpoint_decodes.set(0);
    let archived = engine.store.reviewer_overview(&session).unwrap().unwrap();
    assert_eq!(archived.header.id, original);
    assert!(!archived.status.current);
    assert_eq!(engine.store.checkpoint_decodes.get(), 0);
    checkpoint.id = "large-question".into();
    checkpoint.schema_version = 9;
    let Frame::ParallelReview { jobs, .. } = &mut checkpoint.frame else {
        unreachable!()
    };
    let state = jobs[0].agent.get_or_insert_default();
    state.question = Some(crate::child_agent::Question {
        id: "question-large".into(),
        text: "question text ".repeat(4_000),
    });
    engine.store.limits.materialized_bytes = 32 * 1024;
    engine
        .store
        .save_continuation(&session, &checkpoint)
        .unwrap();
    engine.store.checkpoint_decodes.set(0);
    let overview = engine.store.reviewer_overview(&session).unwrap().unwrap();
    assert_eq!(
        overview.jobs[0].question.as_ref().unwrap().id,
        "question-large"
    );
    assert_eq!(
        engine.store.checkpoint_decodes.get(),
        1,
        "Oversized summary omission must preserve native publication and reads"
    );
}

#[tokio::test]
async fn reviewer_summary_and_checkpoint_reference_publish_atomically() {
    let (_root, mut engine, session) = fixture();
    script(&mut engine, vec![Err("pause A"), Err("pause B")]);
    engine.run(&session.id, None, None).await.unwrap();
    let mut checkpoint = engine
        .store
        .reviewer_snapshot(&session)
        .unwrap()
        .unwrap()
        .checkpoint;
    let original = checkpoint.id.clone();
    checkpoint.id = "publication-failure".into();
    checkpoint.purpose = "coding".into();
    checkpoint.frame = Frame::Coding {
        projection: None,
        messages: vec![],
        response: None,
    };
    let source = crate::conversation_dump::save_message(
        &engine.store,
        &serde_json::to_value(&checkpoint).unwrap(),
    )
    .unwrap();
    engine.store.db.execute_batch("CREATE TRIGGER reject_summary_publication BEFORE INSERT ON events WHEN NEW.kind='continuation.state' BEGIN SELECT RAISE(FAIL,'fixture publication failure'); END;").unwrap();
    assert!(engine
        .store
        .save_continuation(&session, &checkpoint)
        .is_err());
    let count: usize = engine
        .store
        .db
        .query_row(
            "SELECT count(*) FROM checkpoint_summaries WHERE source=?1",
            [&source],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
    assert_eq!(
        engine
            .store
            .pending_continuation(&session, false)
            .unwrap()
            .unwrap()
            .id,
        original
    );
    assert!(engine.store.db.is_autocommit());
}
