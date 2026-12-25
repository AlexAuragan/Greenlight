//! Real permission/supervisor boundaries with synthetic process results and model completions.
use super::*;
use std::os::unix::process::ExitStatusExt;
fn command_child(root: &Path, both: bool) -> std::path::PathBuf {
    let folder = reusable_child(root, both);
    let path = folder.join("workflow.yaml");
    fs::write(
        &path,
        fs::read_to_string(&path)
            .unwrap()
            .replace("start: gather", "start: collect")
            .replace("steps: [gather]", "steps: [collect, gather]"),
    )
    .unwrap();
    let path = folder.join("gather.md");
    fs::write(&path,fs::read_to_string(&path).unwrap().replace("kind: agent","kind: agent\ntools: []\ninputs:\n  required: [command.txt]\n  from:\n    - source: previous")).unwrap();
    fs::write(folder.join("collect.md"),"---\nid: collect\nkind: command\ntools: [shell]\ncommand: cat source.txt\noutputs:\n  required: [command.txt]\ntransitions:\n  success: gather\n---\nCollect source evidence in the sandbox.\n").unwrap();
    folder
}
fn output(code: i32, text: &str) -> std::process::Output {
    std::process::Output {
        status: std::process::ExitStatus::from_raw(code << 8),
        stdout: text.as_bytes().to_vec(),
        stderr: Vec::new(),
    }
}
fn command_response(messages: &[Value]) -> std::result::Result<String, String> {
    if messages[0]["content"] == SYSTEM {
        return respond(messages);
    }
    assert_eq!(messages[0]["content"], crate::child_agent::TOOL_FREE_SYSTEM);
    let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
    assert_eq!(packet["child_workflow"]["step"], "gather");
    let report = &packet["artifacts"][0];
    assert_eq!(report["command"]["command"], "cat source.txt");
    assert_eq!(report["command"]["exit_code"], 0);
    assert!(report["content"]
        .as_str()
        .unwrap()
        .contains("frozen source"));
    assert!(report["command"]["request"].as_str().is_some());
    if messages.len() == 2 {
        Ok("action: artifact\nname: report.md\ncontent: COMMAND_REPORT".into())
    } else {
        Ok("action: finish".into())
    }
}
#[tokio::test]
async fn child_command_returns_host_output_and_provenance_without_model_dispatch_for_command() {
    let (root, mut engine, s) = fixture();
    command_child(root.path(), false);
    engine.tools.policies.shell = "allow".into();
    engine
        .child_commands
        .borrow_mut()
        .push_back(Ok(output(0, "frozen source")));
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(command_response);
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    let snap = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
    assert_eq!(snap.checkpoint.schema_version, 11);
    let completed = &snap.jobs()[0].agent.as_ref().unwrap().completed[0];
    assert!(completed.model.is_empty());
    assert_eq!(completed.messages.len(), 2);
    assert_eq!(
        completed.messages[0]["content"],
        crate::child_command::CONTEXT
    );
    assert_eq!(
        completed
            .command
            .as_ref()
            .unwrap()
            .result
            .as_ref()
            .unwrap()
            .exit_code,
        0
    );
    let transcript = engine.store.child_conversation(&done, &snap, 0).unwrap();
    assert!(transcript.contains("Declared sandbox command"));
    assert!(transcript.contains("COMMAND_REPORT"));
    assert_eq!(calls.lock().unwrap().requests.len(), 3);
    assert_eq!(
        engine
            .store
            .usage_report(&done, Scope::Session)
            .unwrap()
            .totals
            .requests,
        3
    );
    assert!(engine.child_commands.borrow().is_empty());
    let history = engine.store.history(&done).unwrap();
    assert_eq!(
        history
            .iter()
            .filter(|e| e.2 == "parallel.child-command-requested")
            .count(),
        1
    );
    assert_eq!(
        history
            .iter()
            .filter(|e| e.2 == "parallel.child-command-returned")
            .count(),
        1
    );
    assert!(history.iter().any(|e| e
        .3
        .contains("inspect recorded command results and verification separately")));
    assert!(!history
        .iter()
        .any(|e| e.3.contains("no tests executed by children")));
    assert!(!history.iter().any(|e| e.2 == "file.changed"));
}
#[tokio::test]
async fn child_command_confirmed_success_survives_failed_stage_transition_without_replay() {
    let (root, mut engine, s) = fixture();
    command_child(root.path(), false);
    engine.tools.policies.shell = "allow".into();
    engine
        .child_commands
        .borrow_mut()
        .push_back(Ok(output(0, "frozen source")));
    engine.store.db.execute_batch("CREATE TRIGGER reject_command_advance BEFORE INSERT ON events WHEN NEW.kind='parallel.child-step-completed' BEGIN SELECT RAISE(ABORT,'fixture transition failure'); END;").unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(command_response);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let snap = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    let state = snap.jobs()[0].agent.as_ref().unwrap();
    assert!(state.completed.is_empty());
    assert!(state.command.as_ref().unwrap().result.is_some());
    assert!(snap.jobs()[1].report.is_some());
    assert_eq!(calls.lock().unwrap().requests.len(), 1);
    engine
        .store
        .db
        .execute_batch("DROP TRIGGER reject_command_advance;")
        .unwrap();
    drop(engine);
    let mut resumed = Engine::open(root.path()).unwrap();
    resumed.tools.policies.shell = "deny".into(); // Reuse result: no new authorization or process.
    resumed
        .child_commands
        .borrow_mut()
        .push_back(Ok(output(0, "MUST_NOT_RUN")));
    let calls = script(&mut resumed, vec![]);
    calls.lock().unwrap().responder = Some(command_response);
    resumed.resume_saved(&s.id).await.unwrap();
    let done = resumed.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
    assert_eq!(resumed.child_commands.borrow().len(), 1);
    assert_eq!(
        resumed
            .store
            .history(&done)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "parallel.child-command-requested")
            .count(),
        1
    );
}
#[tokio::test]
async fn child_command_uncertain_execution_or_failed_result_save_never_replays_on_reopen() {
    for result_save_failure in [false, true] {
        let (root, mut engine, s) = fixture();
        command_child(root.path(), false);
        engine.tools.policies.shell = "allow".into();
        if result_save_failure {
            engine.store.db.execute_batch("CREATE TRIGGER reject_command_result BEFORE INSERT ON events WHEN NEW.kind='parallel.child-command-returned' BEGIN SELECT RAISE(ABORT,'fixture result save failure'); END;").unwrap();
            engine
                .child_commands
                .borrow_mut()
                .push_back(Ok(output(0, "frozen source")));
        } else {
            engine
                .child_commands
                .borrow_mut()
                .push_back(Err("fixture cleanup/transport uncertainty".into()));
        }
        let calls = script(&mut engine, vec![]);
        calls.lock().unwrap().responder = Some(command_response);
        engine.run(&s.id, None, None).await.unwrap();
        let paused = engine.store.session(&s.id).unwrap();
        let snap = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
        assert_eq!(paused.status, "blocked");
        assert!(!snap.can_continue(0));
        assert!(snap.jobs()[0]
            .agent
            .as_ref()
            .unwrap()
            .command
            .as_ref()
            .unwrap()
            .result
            .is_none());
        assert!(engine
            .store
            .child_conversation(&paused, &snap, 0)
            .unwrap()
            .contains("UNCERTAIN"));
        assert!(snap.jobs()[1].report.is_some());
        if result_save_failure {
            engine
                .store
                .db
                .execute_batch("DROP TRIGGER reject_command_result;")
                .unwrap();
        }
        drop(engine);
        let mut resumed = Engine::open(root.path()).unwrap();
        resumed.tools.policies.shell = "allow".into();
        resumed
            .child_commands
            .borrow_mut()
            .push_back(Ok(output(0, "MUST_NOT_RUN")));
        let calls = script(&mut resumed, vec![]);
        resumed.resume_saved(&s.id).await.unwrap();
        let paused = resumed.store.session(&s.id).unwrap();
        assert_eq!(paused.status, "blocked");
        assert!(calls.lock().unwrap().requests.is_empty());
        assert_eq!(resumed.child_commands.borrow().len(), 1);
        assert!(resumed
            .store
            .artifacts(&paused, "session")
            .unwrap()
            .is_empty());
        let snap = resumed.store.reviewer_snapshot(&paused).unwrap().unwrap();
        assert!(snap.errors[0]
            .as_deref()
            .unwrap()
            .contains("outcome is uncertain"));
        assert_eq!(
            resumed
                .store
                .history(&paused)
                .unwrap()
                .iter()
                .filter(|e| e.2 == "parallel.child-command-requested")
                .count(),
            1
        );
    }
}
#[tokio::test]
async fn child_command_nonzero_exit_is_retained_and_retries_only_on_explicit_continuation() {
    let (root, mut engine, s) = fixture();
    command_child(root.path(), false);
    engine.tools.policies.shell = "allow".into();
    engine
        .child_commands
        .borrow_mut()
        .push_back(Ok(output(2, "fixture failure")));
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(command_response);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let snap = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    assert_eq!(
        snap.jobs()[0]
            .agent
            .as_ref()
            .unwrap()
            .command
            .as_ref()
            .unwrap()
            .result
            .as_ref()
            .unwrap()
            .exit_code,
        2
    );
    assert_eq!(calls.lock().unwrap().requests.len(), 1);
    engine
        .child_commands
        .borrow_mut()
        .push_back(Ok(output(0, "frozen source")));
    engine
        .resume_saved_reviewer(&s.id, &snap.checkpoint.id, "correctness")
        .await
        .unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 3);
    assert_eq!(
        engine
            .store
            .history(&done)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "parallel.child-command-requested")
            .count(),
        2
    );
}
#[tokio::test]
async fn child_command_reverse_permissions_keep_denied_sibling_unstarted_and_retain_allowed_report()
{
    let (root, mut engine, s) = fixture();
    command_child(root.path(), true);
    engine
        .child_commands
        .borrow_mut()
        .push_back(Ok(output(0, "frozen source")));
    let (prompts, answers) = attach_frontend(&mut engine);
    let frontend = std::thread::spawn(move || {
        let first = prompts
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let second = prompts
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let approved = second.origin.as_ref().unwrap().child.clone().unwrap();
        assert_ne!(
            first.origin.as_ref().unwrap().scope_id,
            second.origin.as_ref().unwrap().scope_id
        );
        assert!(first.content.contains("cat source.txt"));
        answers.send(second.reply("a")).unwrap();
        answers.send(first.reply("n")).unwrap();
        approved
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(command_response);
    engine.run(&s.id, None, None).await.unwrap();
    let approved = frontend.join().unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let snap = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    for job in snap.jobs() {
        if approved == format!("{}/collect", job.id) {
            assert!(job.report.is_some());
        } else {
            assert!(job.report.is_none());
            assert!(job.agent.as_ref().unwrap().command.is_none());
        }
    }
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
    assert!(engine.child_commands.borrow().is_empty());
    assert!(engine
        .store
        .artifacts(&paused, "session")
        .unwrap()
        .is_empty());
}
#[test]
fn child_command_configuration_rejects_unsupported_authority() {
    let (root, _, _) = fixture();
    let child = command_child(root.path(), false);
    let path = child.join("collect.md");
    let valid = fs::read_to_string(&path).unwrap();
    for source in [
        valid.replace("tools: [shell]", "tools: [read, shell]"),
        valid.replace("tools: [shell]", "tools: []"),
        valid.replace("command: cat source.txt", "command: ''"),
        valid.replace("command.txt", "../escape"),
        valid.replace(
            "kind: command",
            "kind: command\nverification:\n  type: human",
        ),
    ] {
        fs::write(&path, source).unwrap();
        assert!(crate::config::load_workflow(root.path(), "demo").is_err());
    }
    fs::write(&path, valid).unwrap();
    assert!(crate::config::load_workflow(root.path(), "demo").is_ok());
}
#[tokio::test]
async fn child_command_noninteractive_cli_refuses_permission_wait_before_dispatching_any_sibling() {
    let name = concat!(
        module_path!(),
        "::child_command_noninteractive_cli_refuses_permission_wait_before_dispatching_any_sibling"
    );
    if crate::approval_prompt::run_noninteractive_process(name.split_once("::").unwrap().1) {
        return;
    }
    let (root, mut engine, s) = fixture();
    command_child(root.path(), false);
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
                .contains("permission waits require an interactive terminal or TUI")));
}
#[tokio::test]
#[ignore = "requires bubblewrap and enabled Linux user namespaces; no paid model requests"]
async fn integration_child_command_real_sandbox_returns_output_without_project_writes() {
    let (root, mut engine, s) = fixture();
    command_child(root.path(), false);
    engine.tools.policies.shell = "allow".into();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(command_response);
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
    assert!(engine.child_commands.borrow().is_empty());
}

#[tokio::test]
async fn child_command_stop_expires_only_selected_permission_without_recording_execution_intent() {
    let (root, mut engine, s) = fixture();
    command_child(root.path(), true);
    engine
        .child_commands
        .borrow_mut()
        .push_back(Ok(output(0, "frozen source")));
    let (prompts, answers) = attach_frontend(&mut engine);
    let path = root.path().to_owned();
    let id = s.id.clone();
    let frontend = std::thread::spawn(move || {
        let first = prompts
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let second = prompts
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        let (cancelled, sibling) =
            if first.origin.as_ref().unwrap().child.as_deref() == Some("correctness/collect") {
                (first, second)
            } else {
                (second, first)
            };
        let store = crate::store::Store::open(&path).unwrap();
        let s = store.session(&id).unwrap();
        let cp = store.pending_continuation(&s, false).unwrap().unwrap();
        store
            .request_reviewer_stop(&s, &cp.id, "correctness")
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while cancelled.live.is_pending() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(sibling.live.is_pending());
        answers.send(cancelled.reply("y")).unwrap();
        answers.send(sibling.reply("y")).unwrap();
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(command_response);
    engine.run(&s.id, None, None).await.unwrap();
    frontend.join().unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let snap = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    assert!(snap.jobs()[0].agent.as_ref().unwrap().command.is_none());
    assert_eq!(snap.states[0].to_string(), "Stopped locally · unfinished");
    assert!(snap.jobs()[1].report.is_some());
    let started: Vec<_> = engine
        .store
        .history(&paused)
        .unwrap()
        .into_iter()
        .filter(|e| e.2 == "parallel.child-command-requested")
        .collect();
    assert_eq!(started.len(), 1);
    assert_eq!(
        serde_json::from_str::<Value>(&started[0].3).unwrap()["job"],
        "risks"
    );
    assert!(engine.store.steering(&paused).unwrap().is_none());
}

#[tokio::test]
async fn child_command_lifecycle_monitor_observes_scope_expiry_without_stopping_sibling() {
    let (_root, engine, s) = fixture();
    let _owner = engine.store.claim_execution(&s.id, None).unwrap();
    engine
        .store
        .begin_attempt(&s, "review", "fixture", "fixture")
        .unwrap();
    let (parent, _parent_guard) = engine.store.approval_context(&s, "review").unwrap();
    let (child, _child_guard) = parent.fork(Some("command")).unwrap();
    let (sibling, _sibling_guard) = parent.fork(Some("sibling")).unwrap();
    let observed = engine.review_stopped(&s, "owner", "run", 0, &child);
    let revoke = async {
        tokio::task::yield_now().await;
        child.expire();
    };
    let (result, ()) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        tokio::join!(observed, revoke)
    })
    .await
    .unwrap();
    result.unwrap();
    assert!(sibling.is_live());
    assert!(!engine.provider.retry_cancel.load(Ordering::SeqCst));
}

#[tokio::test]
#[ignore = "requires bubblewrap and enabled Linux user namespaces; no paid model requests"]
async fn integration_child_command_real_sandbox_stop_joins_process_and_refuses_uncertain_replay() {
    let (root, mut engine, s) = fixture();
    let child = command_child(root.path(), false);
    let path = child.join("collect.md");
    fs::write(
        &path,
        fs::read_to_string(&path).unwrap().replace(
            "command: cat source.txt",
            "command: printf started > /cache/gl021-ready; sleep 30",
        ),
    )
    .unwrap();
    engine.tools.policies.shell = "allow".into();
    let marker = engine.store.directory.join("sandbox-cache/gl021-ready");
    let project = root.path().to_owned();
    let id = s.id.clone();
    let frontend = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while fs::read_to_string(&marker).unwrap_or_default() != "started" {
            assert!(
                std::time::Instant::now() < deadline,
                "Sandbox payload did not start"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let store = crate::store::Store::open(&project).unwrap();
        let s = store.session(&id).unwrap();
        assert!(crate::sandbox_job::ensure_clean(&store.directory_fd).is_err());
        let cp = store.pending_continuation(&s, false).unwrap().unwrap();
        store
            .request_reviewer_stop(&s, &cp.id, "correctness")
            .unwrap();
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(command_response);
    tokio::time::timeout(
        std::time::Duration::from_secs(10),
        engine.run(&s.id, None, None),
    )
    .await
    .expect("Selected Stop did not join the sandbox process")
    .unwrap();
    frontend.join().unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    assert!(!engine.provider.retry_cancel.load(Ordering::SeqCst));
    crate::sandbox_job::ensure_clean(&engine.store.directory_fd).unwrap();
    assert!(engine.store.steering(&paused).unwrap().is_none());
    let snap = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    assert!(snap.jobs()[1].report.is_some());
    assert!(snap.jobs()[0]
        .agent
        .as_ref()
        .unwrap()
        .command
        .as_ref()
        .unwrap()
        .result
        .is_none());
    assert!(!snap.can_continue(0));
    assert_eq!(calls.lock().unwrap().requests.len(), 1);
    engine.resume_saved(&s.id).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    assert_eq!(calls.lock().unwrap().requests.len(), 1);
    assert_eq!(
        engine
            .store
            .history(&paused)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "parallel.child-command-requested")
            .count(),
        1
    );
    assert_eq!(
        fs::read_to_string(root.path().join("source.txt")).unwrap(),
        "frozen source"
    );
}

#[test]
#[ignore = "requires bubblewrap and enabled Linux user namespaces; subprocess exits abruptly; no paid model requests"]
fn integration_child_command_parent_exit_preserves_uncertain_intent_and_quarantines_recovery() {
    const FIXTURE: &str = "GREENLIGHT_GL021_PARENT_EXIT_PROJECT";
    const SESSION: &str = "GREENLIGHT_GL021_PARENT_EXIT_SESSION";
    if let Some(project) = std::env::var_os(FIXTURE) {
        let root = std::path::PathBuf::from(project);
        let id = std::env::var(SESSION).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut engine = Engine::open(&root).unwrap();
        engine.tools.policies.shell = "allow".into();
        let marker = engine
            .store
            .directory
            .join("sandbox-cache/gl021-crash-ready");
        let project = root.clone();
        let session = id.clone();
        std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
            let store = crate::store::Store::open(&project).unwrap();
            loop {
                let ready = fs::read_to_string(&marker).unwrap_or_default() == "started";
                let retained = store
                    .session(&session)
                    .ok()
                    .and_then(|s| store.reviewer_snapshot(&s).ok().flatten())
                    .is_some_and(|snapshot| snapshot.jobs()[1].report.is_some());
                if ready && retained {
                    // No Rust destructors: OS descriptor closure must notify the supervisor.
                    std::process::exit(0);
                }
                if std::time::Instant::now() > deadline {
                    std::process::exit(2);
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        });
        let calls = script(&mut engine, vec![]);
        calls.lock().unwrap().responder = Some(command_response);
        let _ = runtime.block_on(engine.run(&id, None, None));
        std::process::exit(3); // The monitor must terminate an actually running payload.
    }
    let (root, engine, s) = fixture();
    let child = command_child(root.path(), false);
    let path = child.join("collect.md");
    fs::write(
        &path,
        fs::read_to_string(&path).unwrap().replace(
            "command: cat source.txt",
            "command: printf started > /cache/gl021-crash-ready; sleep 30",
        ),
    )
    .unwrap();
    drop(engine);
    let module = module_path!().split_once("::").unwrap().1;
    let test=format!("{module}::integration_child_command_parent_exit_preserves_uncertain_intent_and_quarantines_recovery");
    let exited = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &test, "--ignored", "--nocapture"])
        .env(FIXTURE, root.path())
        .env(SESSION, &s.id)
        .output()
        .unwrap();
    assert!(
        exited.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&exited.stdout),
        String::from_utf8_lossy(&exited.stderr)
    );
    let store = crate::store::Store::open(root.path()).unwrap();
    let crashed = store.session(&s.id).unwrap();
    assert_eq!(
        store.execution_state(&s.id).unwrap(),
        crate::session_execution::ExecutionState::Interrupted
    );
    let snapshot = store.reviewer_snapshot(&crashed).unwrap().unwrap();
    assert!(snapshot.jobs()[0]
        .agent
        .as_ref()
        .unwrap()
        .command
        .as_ref()
        .unwrap()
        .result
        .is_none());
    assert!(snapshot.jobs()[1].report.is_some());
    assert!(store.claim_execution(&s.id, None).is_err());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while crate::sandbox_job::ensure_clean(&store.directory_fd).is_err() {
        assert!(
            std::time::Instant::now() < deadline,
            "Abrupt parent exit left the sandbox running"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // Missing cleanup evidence is a blocker even after the real process was reaped.
    use std::os::unix::fs::FileExt;
    let jobs = store
        .directory_fd
        .create_dirs(std::path::Path::new("sandbox-jobs"))
        .unwrap();
    let uncertain = jobs
        .lock_file(std::path::Path::new("unconfirmed-fixture.lease"))
        .unwrap();
    uncertain.write_all_at(b"pending ", 0).unwrap();
    assert!(store
        .recover_session(&s.id)
        .unwrap_err()
        .is::<crate::sandbox_job::CleanupIncomplete>());
    assert!(store.project_record().unwrap().is_some());
    assert!(store.claim_execution(&s.id, None).is_err());
    uncertain.write_all_at(b"complete", 0).unwrap();
    drop(uncertain);
    store.recover_session(&s.id).unwrap();
    let recovered = store.session(&s.id).unwrap();
    assert_eq!(recovered.status, "blocked");
    assert!(store.project_record().unwrap().is_none());
    assert_eq!(
        store
            .usage_report(&recovered, Scope::Session)
            .unwrap()
            .totals
            .requests,
        1
    );
    assert_eq!(
        store
            .history(&recovered)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "parallel.child-command-requested")
            .count(),
        1
    );
    drop(store);
    let mut resumed = Engine::open(root.path()).unwrap();
    resumed.tools.policies.shell = "allow".into();
    let calls = script(&mut resumed, vec![]);
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(resumed.resume_saved(&s.id))
        .unwrap();
    assert!(calls.lock().unwrap().requests.is_empty());
    let paused = resumed.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let snapshot = resumed.store.reviewer_snapshot(&paused).unwrap().unwrap();
    assert!(snapshot.errors[0]
        .as_deref()
        .unwrap()
        .contains("outcome is uncertain"));
    assert!(snapshot.jobs()[1].report.is_some());
    assert!(resumed
        .store
        .artifacts(&paused, "session")
        .unwrap()
        .is_empty());
    assert_eq!(
        resumed
            .store
            .history(&paused)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "parallel.child-command-requested")
            .count(),
        1
    );
}

#[tokio::test]
async fn child_command_cli_terminal_approves_exact_command_and_records_its_result() {
    let name = concat!(
        module_path!(),
        "::child_command_cli_terminal_approves_exact_command_and_records_its_result"
    );
    let name = name.split_once("::").unwrap().1;
    if let Some(transcript) = crate::approval_prompt::run_pty_process(name) {
        assert_eq!(transcript.matches("[Decision ").count(), 1);
        assert!(transcript.contains("correctness/collect"));
        assert!(transcript.contains("cat source.txt"));
        return;
    }
    let (root, mut engine, s) = fixture();
    command_child(root.path(), false);
    engine.tools.policies.shell = "ask".into();
    engine
        .child_commands
        .borrow_mut()
        .push_back(Ok(output(0, "frozen source")));
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(command_response);
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    let snapshot = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
    assert!(snapshot.jobs()[0].agent.as_ref().unwrap().completed[0]
        .command
        .as_ref()
        .unwrap()
        .result
        .is_some());
    assert_eq!(calls.lock().unwrap().requests.len(), 3);
}
