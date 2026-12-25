//! Engine-backed UI acceptance tests with an 80×24 terminal buffer.
use super::*;
use crate::{engine::Engine, provider::Script};
use ratatui::{backend::TestBackend, Terminal};
use std::{
    fs,
    sync::{mpsc, Arc, Mutex},
    thread,
};

fn screen(app: &App) -> String {
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| draw(frame, app)).unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>()
}

fn key(app: &mut App, store: &Store, root: &Path, code: KeyCode) {
    assert!(!app
        .on_key(
            KeyEvent::new(code, KeyModifiers::NONE),
            root,
            &crate::application::LiveApplication::new(store)
        )
        .unwrap());
}

fn wait(app: &mut App, store: &Store, predicate: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !predicate(app) {
        assert!(
            Instant::now() < deadline,
            "UI did not reach expected state: {}",
            app.notice
        );
        app.tick(&crate::application::LiveApplication::new(store));
        app.refresh(&crate::application::LiveApplication::new(store))
            .unwrap();
        thread::sleep(Duration::from_millis(1));
    }
}

fn start(app: &mut App, root: &Path, session: &str, instruction: &str, responses: &[&str]) {
    let mut engine = Engine::open(root).unwrap();
    engine.tools.approvals = crate::approvals::ApprovalStore::isolated(root).unwrap();
    engine.provider.script = Some(Arc::new(Mutex::new(Script {
        responses: responses.iter().map(|text| Ok((*text).into())).collect(),
        requests: Vec::new(),
        ..Default::default()
    })));
    let (prompts_tx, prompts) = mpsc::channel();
    let (answers, answer_rx) = mpsc::channel();
    let (finished_tx, finished) = mpsc::channel();
    let session = session.to_string();
    let instruction = instruction.to_string();
    let owner_session = session.clone();
    engine.tools.use_tui(prompts_tx, answer_rx);
    thread::spawn(move || {
        let result = tokio::runtime::Runtime::new().unwrap().block_on(engine.run(
            &session,
            Some(&instruction),
            None,
        ));
        let _ = finished_tx.send(result.map_err(crate::tui_actions::RunnerError::from));
    });
    app.runner = Some(Runner {
        workspace_outcome: None,
        tool_rerun: false,
        live: None,
        cancel_retry: None,
        session_id: Some(owner_session),
        prompts,
        answers,
        finished,
    });
}

#[test]
fn confirmation_is_visible_at_80x24_and_rejects_enter_repeat_and_global_shortcuts() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let mut app = App::new(None);
    let (_pt, prompts) = mpsc::channel();
    let (answers, received) = mpsc::channel();
    let (_ft, finished) = mpsc::channel();
    app.runner = Some(Runner {
        workspace_outcome: None,
        tool_rerun: false,
        live: None,
        cancel_retry: None,
        session_id: None,
        prompts,
        answers,
        finished,
    });
    app.approval=Some(ApprovalPrompt { origin:None, live:Default::default(), request_id: uuid::Uuid::new_v4(), review: None, command: None,content:"ALL native writes in ALL projects\nFuture matching requests may skip prompts.\n[y] save / [n] cancel".into(),mode:ApprovalMode::ConfirmPersistent});
    let request_id = app.approval.as_ref().unwrap().request_id;
    let rendered = screen(&app);
    assert!(rendered.contains("Confirm persistent grant"));
    assert!(rendered.contains("Save grant and allow"));
    key(&mut app, &store, root.path(), KeyCode::Enter);
    key(&mut app, &store, root.path(), KeyCode::Char('g'));
    let repeated =
        KeyEvent::new_with_kind(KeyCode::Char('y'), KeyModifiers::NONE, KeyEventKind::Repeat);
    app.on_key(
        repeated,
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert!(received.try_recv().is_err());
    key(&mut app, &store, root.path(), KeyCode::Esc);
    assert!(received.try_recv().is_err());
    assert!(app.approval_hidden);
    key(&mut app, &store, root.path(), KeyCode::Char('a'));
    assert!(!app.approval_hidden);
    key(&mut app, &store, root.path(), KeyCode::Char('n'));
    let reply = received.try_recv().unwrap();
    assert_eq!(reply.request_id, request_id);
    assert_eq!(reply.answer, "n");
}

#[test]
fn workflow_at_80x24_covers_deny_inspect_instruct_verify_and_recover() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("workflows/demo");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        root.path().join("greenlight.yaml"),
        "provider:\n  model: fixture\n",
    )
    .unwrap();
    fs::write(
        folder.join("workflow.yaml"),
        "id: demo\ntitle: Demo\nstart: work\nsteps: [work, gate]\n",
    )
    .unwrap();
    fs::write(folder.join("work.md"),"---\nid: work\ntools: [write]\noutputs:\n  required: [report.md]\nverification:\n  type: agent\n  prompt: reviewer.md\ntransitions:\n  success: gate\n---\nDo the work\n").unwrap();
    fs::write(folder.join("gate.md"),"---\nid: gate\nkind: human\ninputs:\n  required: [report.md]\nverification:\n  type: none\n---\nReview the result\n").unwrap();
    fs::write(
        folder.join("reviewer.md"),
        "Require supported test evidence",
    )
    .unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store.create("demo", "fixture", "work").unwrap();
    let mut app = App::new(Some(&session.id));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    let write = "action: tool\ntool: write\npath: result.txt\ncontent: implemented";
    start(
        &mut app,
        root.path(),
        &session.id,
        "initial",
        &[
            write,
            write,
            write,
            "action: artifact\nname: report.md\ncontent: Initial report",
            "action: finish",
            "passed: false\nreason: evidence missing",
        ],
    );
    wait(&mut app, &store, |a| a.approval.is_some());
    assert!(screen(&app).contains("Tool permission required"));
    key(&mut app, &store, root.path(), KeyCode::Esc);
    assert!(app.approval_hidden && app.runner.is_some());
    for code in [
        KeyCode::Char('y'),
        KeyCode::Char('p'),
        KeyCode::Char('g'),
        KeyCode::Esc,
    ] {
        key(&mut app, &store, root.path(), code);
    }
    for _ in 0..10 {
        app.tick(&crate::application::LiveApplication::new(&store));
        thread::sleep(Duration::from_millis(1));
    }
    let pending_history = store.history(&store.session(&session.id).unwrap()).unwrap();
    assert_eq!(
        pending_history
            .iter()
            .filter(|e| e.2 == "model.output")
            .count(),
        1
    );
    assert!(!pending_history.iter().any(|e| matches!(
        e.2.as_str(),
        "tool.error" | "tool.result" | "permission.decision"
    )));
    assert!(!root.path().join("result.txt").exists());
    assert!(screen(&app).contains("Review permission"));
    key(&mut app, &store, root.path(), KeyCode::Char('a'));
    assert!(app.permission_popup_visible());
    key(&mut app, &store, root.path(), KeyCode::Enter);
    assert!(!root.path().join("result.txt").exists());
    key(&mut app, &store, root.path(), KeyCode::Char('n'));
    wait(&mut app, &store, |a| a.approval.is_some());
    assert!(!root.path().join("result.txt").exists());
    key(&mut app, &store, root.path(), KeyCode::Char('g'));
    wait(&mut app, &store, |a| {
        a.approval
            .as_ref()
            .is_some_and(|p| p.mode == ApprovalMode::ConfirmPersistent)
    });
    assert!(screen(&app).contains("Save grant and allow"));
    key(&mut app, &store, root.path(), KeyCode::Enter);
    key(&mut app, &store, root.path(), KeyCode::Char('n'));
    wait(&mut app, &store, |a| {
        a.approval
            .as_ref()
            .is_some_and(|p| p.mode == ApprovalMode::Persistent)
    });
    assert!(!root.path().join("result.txt").exists());
    assert!(crate::approvals::ApprovalStore::isolated(root.path())
        .unwrap()
        .matched_scope("write", "")
        .is_none());
    key(&mut app, &store, root.path(), KeyCode::Char('y'));
    wait(&mut app, &store, |a| a.runner.is_none());
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert_eq!(store.session(&session.id).unwrap().status, "blocked");
    assert_eq!(
        fs::read_to_string(root.path().join("result.txt")).unwrap(),
        "implemented"
    );
    assert!(screen(&app).contains("Needs attention"));
    assert!(app
        .diagnostic
        .as_ref()
        .unwrap()
        .contains("evidence missing"));
    key(&mut app, &store, root.path(), KeyCode::Esc);
    app.view = View::Artifacts;
    app.focus = Focus::Artifacts;
    key(&mut app, &store, root.path(), KeyCode::Enter);
    assert!(screen(&app).contains("Initial report"));
    start(
        &mut app,
        root.path(),
        &session.id,
        "Add the missing verification evidence",
        &[
            "action: artifact\nname: report.md\ncontent: Verified report",
            "action: finish",
            "passed: true\nreason: supported",
        ],
    );
    wait(&mut app, &store, |a| {
        a.approval
            .as_ref()
            .is_some_and(|p| p.mode == ApprovalMode::Human)
    });
    assert!(screen(&app).contains("Human checkpoint"));
    assert!(app
        .approval
        .as_ref()
        .unwrap()
        .content
        .contains("Verified report"));
    key(&mut app, &store, root.path(), KeyCode::Char('n'));
    wait(&mut app, &store, |a| a.runner.is_none());
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert_eq!(store.session(&session.id).unwrap().current_step, "gate");
    if app.diagnostic.is_some() {
        key(&mut app, &store, root.path(), KeyCode::Esc);
    }

    // Abrupt worker loss: its owner record remains, the channels disconnect,
    // and no pending answer may be replayed to the recovered worker.
    let owner = store.claim_execution(&session.id, None).unwrap();
    let (pt, prompts) = mpsc::channel();
    let (answers, old_answers) = mpsc::channel();
    let (ft, finished) = mpsc::channel();
    pt.send(ApprovalPrompt {
        origin: None,
        live: Default::default(),
        request_id: uuid::Uuid::new_v4(),
        review: None,
        command: None,
        content: "Unanswered checkpoint".into(),
        mode: ApprovalMode::Human,
    })
    .unwrap();
    app.runner = Some(Runner {
        workspace_outcome: None,
        tool_rerun: false,
        live: None,
        cancel_retry: None,
        session_id: None,
        prompts,
        answers,
        finished,
    });
    app.tick(&crate::application::LiveApplication::new(&store));
    assert!(app.approval.is_some());
    drop(owner);
    drop(pt);
    drop(ft);
    app.tick(&crate::application::LiveApplication::new(&store));
    assert!(app.approval.is_none() && app.runner.is_none());
    assert!(screen(&app).contains("Needs attention"));
    assert!(old_answers.try_recv().is_err());
    key(&mut app, &store, root.path(), KeyCode::Esc);
    app.composer = "/recover".into();
    app.submit(
        root.path(),
        &crate::application::LiveApplication::new(&store),
    );
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert_eq!(store.session(&session.id).unwrap().status, "blocked");
    if app.diagnostic.is_some() {
        key(&mut app, &store, root.path(), KeyCode::Esc);
    }
    start(
        &mut app,
        root.path(),
        &session.id,
        "Resume after inspection",
        &[],
    );
    wait(&mut app, &store, |a| a.approval.is_some());
    key(&mut app, &store, root.path(), KeyCode::Char('y'));
    wait(&mut app, &store, |a| a.runner.is_none());
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert_eq!(store.session(&session.id).unwrap().status, "completed");
    assert!(app.diagnostic.is_none());
    assert!(screen(&app).contains("Finished"));
    let history = store.history(&store.session(&session.id).unwrap()).unwrap();
    assert!(history.iter().any(
        |(_, _, k, d)| k == "user.instruction" && d == "Add the missing verification evidence"
    ));
    assert!(history
        .iter()
        .any(|(_, _, k, d)| k == "permission.decision" && d.contains("denied by user")));
    assert!(history.iter().any(|(_, _, k, _)| k == "runner.recovered"));
    let usage = store
        .usage_report(
            &store.session(&session.id).unwrap(),
            crate::usage::Scope::Session,
        )
        .unwrap();
    assert_eq!(usage.totals.requests, 9);
    assert_eq!(usage.totals.input.reported, 0);
    assert!(usage.totals.input.estimated > 0);
    app.composer = "/usage".into();
    app.submit(
        root.path(),
        &crate::application::LiveApplication::new(&store),
    );
    assert!(screen(&app).contains("Usage · this session"));
    assert!(app.details.text.contains("unknown") || app.details.text.contains("Unknown"));
    key(&mut app, &store, root.path(), KeyCode::Down);
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert_eq!(app.detail_scroll, 1);
    key(&mut app, &store, root.path(), KeyCode::Esc);
    assert!(app.details.page.is_none());
}

#[test]
fn malformed_events_and_missing_artifacts_remain_inspectable() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store.create("demo", "goal", "step").unwrap();
    store
        .event(&session, Some("step"), "context.inputs", "{broken-json")
        .unwrap();
    let mut app = App::new(Some(&session.id));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert!(screen(&app).contains("Needs attention"));
    assert!(app
        .events
        .iter()
        .any(|e| e.kind == "event.invalid" && e.data.contains("{broken-json")));
    key(&mut app, &store, root.path(), KeyCode::Down);
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert_eq!(app.detail_scroll, 1);
    key(&mut app, &store, root.path(), KeyCode::Esc);
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert!(app.diagnostic.is_none());
    store
        .add_artifact(&session, "step", "report.md", "contents")
        .unwrap();
    let blob = fs::read_dir(store.directory.join("blobs"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    fs::remove_file(blob).unwrap();
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert!(app
        .artifact_error
        .as_ref()
        .unwrap()
        .contains("Artifact body unavailable"));
    assert_eq!(app.artifacts.len(), 1);
    assert!(!app.events.is_empty());
}

#[test]
fn partial_restore_is_reported_and_does_not_fork_or_claim_success() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let mut session = store.create("demo", "goal", "edit").unwrap();
    let checkpoint = store.history(&session).unwrap()[0].0;
    for name in ["a.txt", "b.txt", "c.txt"] {
        store
            .add_change(&session, "edit", name, Some("old"), "new")
            .unwrap();
        fs::write(root.path().join(name), "new").unwrap();
    }
    session.status = "blocked".into();
    store.save(&session).unwrap();
    store.db.execute_batch("CREATE TRIGGER reject_second_restore BEFORE INSERT ON restore_changes WHEN NEW.path='b.txt' BEGIN SELECT RAISE(ABORT,'injected journal failure'); END;").unwrap();
    let mut app = App::new(Some(&session.id));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    app.restart_choices = vec![RestartCandidate {
        step: "edit".into(),
        prior_event: checkpoint,
    }];
    app.prepare_restart(&crate::application::LiveApplication::new(&store));
    key(&mut app, &store, root.path(), KeyCode::Char('n'));
    assert_eq!(
        fs::read_to_string(root.path().join("a.txt")).unwrap(),
        "new"
    );
    assert_eq!(
        fs::read_to_string(root.path().join("b.txt")).unwrap(),
        "new"
    );
    app.restart_choices = vec![RestartCandidate {
        step: "edit".into(),
        prior_event: checkpoint,
    }];
    app.prepare_restart(&crate::application::LiveApplication::new(&store));
    app.confirm_restart(&crate::application::LiveApplication::new(&store));
    let message = app.diagnostic.as_ref().unwrap();
    assert!(message.contains("2 file(s) changed (1 journaled)"));
    assert!(screen(&app).contains("Needs attention"));
    assert_eq!(
        store.session(&session.id).unwrap().active_branch,
        session.active_branch
    );
    assert_eq!(store.workspace_edits(&session).unwrap().len(), 4);
    // The journal failure occurs after b's mutation. Keep a/b's applied
    // contents visible, but never continue to the later c target.
    for name in ["a.txt", "b.txt"] {
        assert_eq!(fs::read_to_string(root.path().join(name)).unwrap(), "old");
    }
    assert_eq!(
        fs::read_to_string(root.path().join("c.txt")).unwrap(),
        "new"
    );
    let history = store.history(&session).unwrap();
    assert_eq!(
        history
            .iter()
            .filter(|(_, _, k, _)| k == "workspace.restored")
            .count(),
        1
    );
    assert!(history
        .iter()
        .any(|(_, _, k, _)| k == "workspace.restore-failed"));
    assert!(!history.iter().any(|(_, _, k, _)| k == "branch.forked"));
    assert!(!history
        .iter()
        .any(|(_, _, k, _)| k == "workspace.restore-completed"));
}

#[test]
fn workspace_cards_expose_context_and_exact_blocker_at_80x24() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let mut session = store
        .create("missing", "Repair the parser", "repair")
        .unwrap();
    store
        .begin_attempt(
            &session,
            "repair",
            "id: repair\nprompt: Repair parsing\n",
            "fixture",
        )
        .unwrap();
    let evidence = store
        .event(
            &session,
            Some("repair"),
            "step.blocked",
            "Parser tests failed",
        )
        .unwrap();
    session.status = "blocked".into();
    store.save(&session).unwrap();
    let mut app = App::new(Some(&session.id));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    key(&mut app, &store, root.path(), KeyCode::Esc);
    let rendered = screen(&app);
    assert!(!rendered.contains("Repair the parser"));
    assert!(rendered.contains("Parser tests failed"));
    key(&mut app, &store, root.path(), KeyCode::Char('c'));
    assert!(app.details.text.contains("Repair the parser"));
    app.detail_scroll = 2;
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert_eq!(app.detail_scroll, 2);
    key(&mut app, &store, root.path(), KeyCode::Esc);
    key(&mut app, &store, root.path(), KeyCode::Char('e'));
    assert_eq!(app.events[app.event_index].id, evidence);
    assert_eq!(app.focus, Focus::Detail);
    key(&mut app, &store, root.path(), KeyCode::Char('H'));
    assert!(!app.blocker_card);
    assert_eq!(app.focus, Focus::Events);
}

#[test]
fn approval_prompt_returns_to_its_owning_session_after_sidebar_navigation() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let owner = store.create("demo", "Owner goal", "work").unwrap();
    let other = store.create("demo", "Other goal", "work").unwrap();
    let mut app = App::new(Some(&other.id));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    let (sender, prompts) = mpsc::channel();
    let (answers, _received) = mpsc::channel();
    let (_finished, finished) = mpsc::channel();
    app.runner = Some(Runner {
        workspace_outcome: None,
        tool_rerun: false,
        live: None,
        cancel_retry: None,
        session_id: Some(owner.id.clone()),
        prompts,
        answers,
        finished,
    });
    sender
        .send(ApprovalPrompt {
            origin: None,
            live: Default::default(),
            request_id: uuid::Uuid::new_v4(),
            review: None,
            command: None,
            content: "Owner permission".into(),
            mode: ApprovalMode::Human,
        })
        .unwrap();
    app.tick(&crate::application::LiveApplication::new(&store));
    assert_eq!(app.session().unwrap().id, owner.id);
    assert!(app.workspace.is_none());
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert_eq!(app.workspace.as_ref().unwrap().goal, "Owner goal");
    assert!(screen(&app).contains("Owner permission"));
    key(&mut app, &store, root.path(), KeyCode::Char('c'));
    assert!(app.context_detail.is_none());
}

#[test]
fn human_result_verification_transports_recorded_outputs_without_pinned_approval_claims() {
    let root = tempfile::tempdir().unwrap();
    crate::project::init(root.path()).unwrap();
    fs::write(
        root.path().join(".greenlight/config.yaml"),
        "provider:\n  model: fixture\n  pricing_discovery: false\n",
    )
    .unwrap();
    let folder = root.path().join(".greenlight/workflows/review-result");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("workflow.yaml"),
        "id: review-result\ntitle: Review result\nstart: work\nsteps: [work]\n",
    )
    .unwrap();
    fs::write(folder.join("work.md"),"---\nid: work\noutputs:\n  required: [result.md]\nverification:\n  type: human\n---\nPrepare a result for human review\n").unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store
        .create("review-result", "Review the generated result", "work")
        .unwrap();
    let mut app = App::new(Some(&session.id));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    start(
        &mut app,
        root.path(),
        &session.id,
        "Prepare the result",
        &[
            "action: artifact\nname: result.md\ncontent: Exact result evidence",
            "action: finish\nsummary: Result prepared",
        ],
    );
    wait(&mut app, &store, |a| a.approval.is_some());
    let review = app.human_review().unwrap();
    assert_eq!(
        review.kind,
        crate::approval_prompt::HumanReviewKind::StepResult
    );
    assert!(review.manifest.is_none());
    assert_eq!(review.documents.len(), 1);
    assert_eq!(review.documents[0].content, "Exact result evidence");
    assert!(screen(&app).contains("Review step result"));
    key(&mut app, &store, root.path(), KeyCode::Char('y'));
    wait(&mut app, &store, |a| a.runner.is_none());
    let history = store.history(&store.session(&session.id).unwrap()).unwrap();
    assert!(history
        .iter()
        .any(|e| e.2 == "verification.human" && e.3 == "approved"));
    assert!(!history.iter().any(|e| e.2 == "human.approved"));
    assert_eq!(store.session(&session.id).unwrap().status, "completed");
}

#[test]
fn provider_retry_keeps_exact_messages_attempt_and_branch_without_replaying_a_tool() {
    use crate::provider::Completion;
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("greenlight.yaml"),
        "provider:\n  model: fixture\n",
    )
    .unwrap();
    let folder = root.path().join("workflows/demo");
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("workflow.yaml"),
        "id: demo\ntitle: Demo\nstart: work\nsteps: [work]\n",
    )
    .unwrap();
    fs::write(
        folder.join("work.md"),
        "---\nid: work\ntools: [read]\nverification:\n  type: none\n---\nRead notes then finish.\n",
    )
    .unwrap();
    fs::write(root.path().join("notes.txt"), "ALREADY_READ_ONCE").unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store.create("demo", "retry fixture", "work").unwrap();
    let mut app = App::new(Some(&session.id));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    let response = |text: &str| {
        Completion::parse(
            200,
            &serde_json::json!({"choices":[{"message":{"content":text}}]}).to_string(),
        )
        .unwrap()
    };
    // An ambiguous 429 is not automatically repeated. A one-second header also
    // checks that an immediate manual choice respects the remaining cooldown.
    let mut failure = Completion::parse(429, "{}").unwrap();
    failure.failure.as_mut().unwrap().retry_after_seconds = Some(1);
    let script = Arc::new(Mutex::new(Script {
        completions: vec![
            response("action: tool\ntool: read\npath: notes.txt"),
            failure,
            response("action: finish\nsummary: done"),
        ]
        .into(),
        ..Default::default()
    }));
    let mut engine = Engine::open(root.path()).unwrap();
    engine.provider.script = Some(script.clone());
    engine.interactive_provider_retry = true;
    let (pt, prompts) = mpsc::channel();
    let (answers, rx) = mpsc::channel();
    let (ft, finished) = mpsc::channel();
    engine.tools.use_tui(pt, rx);
    let id = session.id.clone();
    thread::spawn(move || {
        let result = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(engine.run(&id, None, None));
        let _ = ft.send(result.map_err(crate::tui_actions::RunnerError::from));
    });
    app.runner = Some(Runner {
        workspace_outcome: None,
        tool_rerun: false,
        live: None,
        cancel_retry: None,
        session_id: Some(session.id.clone()),
        prompts,
        answers,
        finished,
    });
    wait(&mut app, &store, |a| {
        a.approval
            .as_ref()
            .is_some_and(|p| p.mode == ApprovalMode::ProviderRetry)
    });
    let paused = Instant::now();
    let output = screen(&app);
    assert!(output.contains("Retry request"));
    assert!(output.contains("Stop for now"));
    assert!(!output.contains("Allow once"));
    assert_eq!(script.lock().unwrap().requests.len(), 2);
    key(&mut app, &store, root.path(), KeyCode::Esc);
    for c in ['y', 'p', 'g'] {
        key(&mut app, &store, root.path(), KeyCode::Char(c));
    }
    app.tick(&crate::application::LiveApplication::new(&store));
    assert_eq!(script.lock().unwrap().requests.len(), 2);
    assert!(screen(&app).contains("Review retry"));
    key(&mut app, &store, root.path(), KeyCode::Char('a'));
    assert!(app.provider_retry_pending());
    key(&mut app, &store, root.path(), KeyCode::Char('y'));
    wait(&mut app, &store, |a| a.runner.is_none());
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert!(paused.elapsed() >= Duration::from_millis(850));
    let requests = &script.lock().unwrap().requests;
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[1], requests[2]);
    assert!(requests[2].last().unwrap()["content"]
        .as_str()
        .unwrap()
        .contains("ALREADY_READ_ONCE"));
    let current = store.session(&session.id).unwrap();
    assert_eq!(current.status, "completed");
    assert_eq!(current.active_branch, session.active_branch);
    let history = store.history(&current).unwrap();
    assert_eq!(history.iter().filter(|e| e.2 == "tool.request").count(), 1);
    assert_eq!(store.attempts(&current).unwrap().len(), 1);
    assert_eq!(
        history
            .iter()
            .filter(|e| e.2 == "provider.retry-decision")
            .count(),
        1
    );
    assert_eq!(
        store
            .usage_report(&current, crate::usage::Scope::Session)
            .unwrap()
            .calls
            .len(),
        3
    );
}

#[test]
fn approval_fifo_keeps_the_current_prompt_and_skips_cancelled_requests() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let (pt, prompts) = mpsc::channel();
    let (answers, received) = mpsc::channel();
    let router = crate::approval_prompt::Router::new(received);
    let (_ft, finished) = mpsc::channel();
    let mut app = App::new(None);
    app.runner = Some(Runner {
        workspace_outcome: None,
        tool_rerun: false,
        live: None,
        cancel_retry: None,
        session_id: None,
        prompts,
        answers,
        finished,
    });
    let mut pending = Vec::new();
    let mut ids = Vec::new();
    for name in ["FIRST_COMMAND", "CANCELLED_QUEUED_COMMAND", "LAST_COMMAND"] {
        let id = uuid::Uuid::new_v4();
        let request = router.register(id, ApprovalMode::Tool, None).unwrap();
        pt.send(ApprovalPrompt {
            origin: None,
            live: request.live.clone(),
            request_id: id,
            review: None,
            command: Some(name.into()),
            content: name.into(),
            mode: ApprovalMode::Tool,
        })
        .unwrap();
        pending.push(request);
        ids.push(id);
    }
    app.tick(&crate::application::LiveApplication::new(&store));
    assert_eq!(app.approval.as_ref().unwrap().request_id, ids[0]);
    app.dismiss_permission();
    app.tick(&crate::application::LiveApplication::new(&store));
    assert_eq!(app.approval.as_ref().unwrap().request_id, ids[0]);
    assert!(app.approval_hidden);
    drop(pending.remove(1)); // Cancel an item still queued in the foreground channel.
    drop(pending.remove(0)); // Cancel the visible/hidden current item.
    assert!(!app.approval_visible());
    assert!(app.deliver_approval('y').is_err());
    key(&mut app, &store, root.path(), KeyCode::Char('n'));
    assert!(app.new_session.is_none());
    assert!(pending[0].receiver.try_recv().is_err());
    assert_eq!(app.approval.as_ref().unwrap().request_id, ids[2]);
    assert!(app.permission_popup_visible());
    assert!(screen(&app).contains("LAST_COMMAND"));
    app.deliver_approval('n').unwrap();
    let reply = pending[0]
        .receiver
        .recv_timeout(Duration::from_secs(5))
        .unwrap();
    assert_eq!(reply.request_id, ids[2]);
    assert_eq!(reply.answer, "n");
}

#[test]
fn scoped_approval_labels_identify_the_child_and_expiry_blocks_decisions() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let s = store.create("demo", "goal", "work").unwrap();
    let owner = store.claim_execution(&s.id, None).unwrap();
    store
        .begin_attempt(&s, "work", "fixture", "fixture")
        .unwrap();
    let (parent, parent_guard) = store.approval_context(&s, "work").unwrap();
    for mode in [ApprovalMode::Tool, ApprovalMode::Human] {
        let (child, child_guard) = parent.fork(Some("security")).unwrap();
        let (pt, prompts) = mpsc::channel();
        let (answers, received) = mpsc::channel();
        let router = crate::approval_prompt::Router::new(received);
        let (_ft, finished) = mpsc::channel();
        let id = uuid::Uuid::new_v4();
        let pending = router.register(id, mode, Some(child.clone())).unwrap();
        let review = (mode == ApprovalMode::Human).then(|| crate::approval_prompt::HumanReview {
            kind: crate::approval_prompt::HumanReviewKind::Checkpoint,
            session: s.id.clone(),
            branch: s.active_branch.clone(),
            step: "work".into(),
            attempt: child.origin().attempt.clone(),
            manifest: None,
            question: "Review child evidence".into(),
            documents: vec![],
        });
        pt.send(ApprovalPrompt {
            origin: Some(child.origin().clone()),
            live: pending.live.clone(),
            request_id: id,
            review,
            command: None,
            content: "Read project evidence".into(),
            mode,
        })
        .unwrap();
        let mut app = App::new(None);
        app.runner = Some(Runner {
            workspace_outcome: None,
            tool_rerun: false,
            live: None,
            cancel_retry: None,
            session_id: None,
            prompts,
            answers,
            finished,
        });
        app.tick(&crate::application::LiveApplication::new(&store));
        assert!(screen(&app).contains("child security"));
        drop(child_guard);
        assert!(!app.approval_visible());
        key(&mut app, &store, root.path(), KeyCode::Char('y'));
        assert!(pending.receiver.try_recv().is_err());
        assert!(app.approval.is_none());
        assert!(app.new_session.is_none());
        assert!(parent.is_live());
    }
    drop(parent_guard);
    store.finish_execution(&s.id, &owner, None).unwrap();
}

#[test]
fn mcp_recovery_is_visible_and_acknowledgement_never_resumes_or_reruns() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store.create("demo", "Remote task", "work").unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    let intent = crate::mcp_journal::Intent {
        id: id.clone(),
        session: session.id.clone(),
        branch: session.active_branch.clone(),
        step: "work".into(),
        attempt: uuid::Uuid::new_v4().to_string(),
        tool: crate::mcp_journal::GrantKey {
            alias: "mcp.issues.lookup".into(),
            registration_sha256: "a".repeat(64),
            definition_sha256: "b".repeat(64),
        },
        arguments: serde_json::json!({"issue_key":"GL-1"}),
        arguments_sha256: "c".repeat(64),
        authorization: crate::mcp_journal::Authorization::Once,
        state: crate::mcp_journal::State::OutcomeUnknown,
        evidence: Some(serde_json::json!({"error":"Connection closed after send"})),
        request_event: None,
    };
    store.db.execute("INSERT INTO mcp_intents(id,session,branch,state,payload) VALUES (?1,?2,?3,'outcome_unknown',?4)",rusqlite::params![id,session.id,session.active_branch,serde_json::to_string(&intent).unwrap()]).unwrap();
    let mut app = App::new(Some(&session.id));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    app.raise_diagnostic("Remote request interrupted".into());
    assert!(app.footer_actions().contains(&shell::Action::McpOutcomes));
    key(&mut app, &store, root.path(), KeyCode::Char('Y'));
    assert!(app.context_detail.as_ref().unwrap().contains("UNCERTAIN"));
    let rendered = screen(&app);
    assert!(rendered.contains("UNCERTAIN"));
    assert!(rendered.contains("Connection closed after send"));
    assert!(app
        .context_detail
        .as_ref()
        .unwrap()
        .contains("Connection closed after send"));
    assert!(store.has_pending_mcp().unwrap());
    key(&mut app, &store, root.path(), KeyCode::Esc);
    assert!(store.has_pending_mcp().unwrap());
    app.composer = format!("/mcp-ack {id} Checked service state; continue without replay");
    app.submit(
        root.path(),
        &crate::application::LiveApplication::new(&store),
    );
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert!(!store.has_pending_mcp().unwrap());
    assert!(app.runner.is_none());
    assert!(!app.shell.mcp_pending);
    assert_eq!(
        store.mcp_intents().unwrap()[0].state,
        crate::mcp_journal::State::Acknowledged
    );
    assert_eq!(
        store
            .db
            .query_row("SELECT count(*) FROM model_calls", [], |r| r
                .get::<_, usize>(0))
            .unwrap(),
        0
    );
    assert!(!store
        .history(&session)
        .unwrap()
        .iter()
        .any(|e| e.2 == "tool.request" || e.2 == "tool.rerun"));
}
