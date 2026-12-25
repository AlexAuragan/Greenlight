//! Controller regression tests.
use super::*;

#[test]
fn disconnected_worker_expires_approval_and_does_not_replay_it() {
    let (prompt_tx, prompts) = std::sync::mpsc::channel();
    let (answers, old_answers) = std::sync::mpsc::channel();
    let (finished_tx, finished) = std::sync::mpsc::channel();
    let mut app = App::new(None);
    app.runner = Some(Runner {
        workspace_outcome: None,
        tool_rerun: false,
        live: None,
        cancel_retry: None,
        prompts,
        answers,
        finished,
        session_id: None,
    });
    app.approval = Some(ApprovalPrompt {
        origin: None,
        live: Default::default(),
        request_id: uuid::Uuid::new_v4(),
        review: None,
        command: None,
        content: "old request".into(),
        mode: ApprovalMode::Persistent,
    });
    drop(prompt_tx);
    drop(finished_tx); // A worker panic disconnects without a completion message.
    app.tick(&crate::application::fixture::FakeApplication::default());
    assert!(app.runner.is_none());
    assert!(app.approval.is_none());
    assert!(app.notice.contains("pending approval expired"));
    assert!(old_answers.try_recv().is_err());
    let (_prompt_tx, prompts) = std::sync::mpsc::channel();
    let (answers, fresh_answers) = std::sync::mpsc::channel();
    let (_finished_tx, finished) = std::sync::mpsc::channel();
    app.runner = Some(Runner {
        workspace_outcome: None,
        tool_rerun: false,
        live: None,
        cancel_retry: None,
        prompts,
        answers,
        finished,
        session_id: None,
    });
    assert!(app.deliver_approval('y').is_err());
    assert!(fresh_answers.try_recv().is_err());
}

#[test]
fn enter_toggles_evidence_and_i_opens_editable_composer() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store.create("example", "goal", "plan").unwrap();
    let mut app = App::new(Some(&session.id));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert_eq!(
        app.focus,
        Focus::Events,
        "opening a session must not auto-focus the composer"
    );
    app.on_key(
        KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.focus, Focus::Detail);
    app.on_key(
        KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.focus, Focus::Events);
    app.on_key(
        KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.focus, Focus::Compose);
    app.on_key(
        KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    app.on_key(
        KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    app.on_key(
        KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.composer, "x");
    app.on_key(
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.focus, Focus::Events);
}

#[test]
fn focus_moves_across_panes_and_arrows_scroll_detail() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store.create("example", "goal", "plan").unwrap();
    store
        .add_artifact(&session, "plan", "plan.md", "# Heading\n\nLong artifact")
        .unwrap();
    let mut app = App::new(None);
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert_eq!(app.focus, Focus::Events);
    assert_eq!(app.focus, Focus::Events);
    app.on_key(
        KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.focus, Focus::Artifacts);
    app.on_key(
        KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.focus, Focus::Detail);
    let selected = app.artifact_index;
    app.on_key(
        KeyEvent::new(KeyCode::Down, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    app.on_key(
        KeyEvent::new(KeyCode::Down, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.detail_scroll, 2);
    app.on_key(
        KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(
        app.detail_scroll, 10,
        "PageDown adds a page without changing selection"
    );
    assert_eq!(app.artifact_index, selected);
    app.on_key(
        KeyEvent::new(KeyCode::Up, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.detail_scroll, 9);
    app.on_key(
        KeyEvent::new(KeyCode::Left, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.focus, Focus::Artifacts);
    app.on_key(
        KeyEvent::new(KeyCode::Left, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.focus, Focus::Sessions);
    app.on_key(
        KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.focus, Focus::Compose);
    app.on_key(
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.focus, Focus::Artifacts);
}

#[test]
fn restart_confirmation_restores_and_creates_fork() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let mut session = store.create("example", "goal", "plan").unwrap();
    let checkpoint = store
        .event(&session, Some("plan"), "step.completed", "ok")
        .unwrap();
    store
        .event(&session, Some("implement"), "step.started", "model")
        .unwrap();
    store
        .add_change(
            &session,
            "implement",
            "file.txt",
            Some("before\n"),
            "after\n",
        )
        .unwrap();
    std::fs::write(root.path().join("file.txt"), "after\n").unwrap();
    session.status = "blocked".into();
    store.save(&session).unwrap();
    let previous_branch = session.active_branch.clone();
    let mut app = App::new(Some(&session.id));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    app.restart_choices = vec![RestartCandidate {
        step: "implement".into(),
        prior_event: checkpoint,
    }];
    app.prepare_restart(&crate::application::LiveApplication::new(&store));
    assert!(app.restart_review.is_some(), "{}", app.notice);
    app.confirm_restart(&crate::application::LiveApplication::new(&store));
    assert_eq!(
        std::fs::read_to_string(root.path().join("file.txt")).unwrap(),
        "before\n"
    );
    let fork = store.session(&session.id).unwrap();
    assert_ne!(fork.active_branch, previous_branch);
    assert_eq!(fork.current_step, "implement");
    assert_eq!(fork.status, "ready");
    assert!(app.restart_choices.is_empty());
    assert_eq!(app.focus, Focus::Compose);
}

#[test]
fn approval_shortcuts_submit_immediately_but_enter_does_not() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let (prompts_tx, prompts_rx) = std::sync::mpsc::channel();
    let (answer_tx, answer_rx) = std::sync::mpsc::channel();
    let (_finish_tx, finish_rx) = std::sync::mpsc::channel();
    let mut app = App::new(None);
    app.runner = Some(Runner {
        workspace_outcome: None,
        tool_rerun: false,
        live: None,
        cancel_retry: None,
        session_id: None,
        prompts: prompts_rx,
        answers: answer_tx,
        finished: finish_rx,
    });
    app.approval = Some(ApprovalPrompt {
        origin: None,
        live: Default::default(),
        request_id: uuid::Uuid::new_v4(),
        review: None,
        command: None,
        content: "Approve a shell command".into(),
        mode: ApprovalMode::Persistent,
    });
    app.on_key(
        KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert!(answer_rx.try_recv().is_err());
    assert!(app.approval.is_some());
    app.on_key(
        KeyEvent::new(KeyCode::Down, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.detail_scroll, 1);
    app.on_key(
        KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.detail_scroll, 9);
    app.on_key(
        KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(answer_rx.try_recv().unwrap().answer, "g");
    assert!(app.approval.is_none());
    drop(prompts_tx);
}

#[test]
fn human_approval_rejects_global_scope_and_escape_denies() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let (_prompts_tx, prompts_rx) = std::sync::mpsc::channel();
    let (answer_tx, answer_rx) = std::sync::mpsc::channel();
    let (_finish_tx, finish_rx) = std::sync::mpsc::channel();
    let mut app = App::new(None);
    app.runner = Some(Runner {
        workspace_outcome: None,
        tool_rerun: false,
        live: None,
        cancel_retry: None,
        session_id: None,
        prompts: prompts_rx,
        answers: answer_tx,
        finished: finish_rx,
    });
    app.approval = Some(ApprovalPrompt {
        origin: None,
        live: Default::default(),
        request_id: uuid::Uuid::new_v4(),
        review: None,
        command: None,
        content: "Human checkpoint".into(),
        mode: ApprovalMode::Human,
    });
    app.on_key(
        KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert!(answer_rx.try_recv().is_err());
    assert!(app.approval.is_some());
    app.on_key(
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(answer_rx.try_recv().unwrap().answer, "n");
    app.approval = Some(ApprovalPrompt {
        origin: None,
        live: Default::default(),
        request_id: uuid::Uuid::new_v4(),
        review: None,
        command: None,
        content: "Another human checkpoint".into(),
        mode: ApprovalMode::Human,
    });
    app.on_key(
        KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(answer_rx.try_recv().unwrap().answer, "y");
}

#[test]
fn artifact_tab_displays_latest_branch_artifacts() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store.create("example", "goal", "plan").unwrap();
    store
        .add_artifact(&session, "plan", "plan.md", "first version")
        .unwrap();
    store
        .add_artifact(&session, "plan", "plan.md", "revised version")
        .unwrap();
    store
        .add_artifact(&session, "plan", "notes.md", "Notes")
        .unwrap();

    let mut app = App::new(Some(&session.id));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    app.on_key(
        KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.view, View::Artifacts);
    assert_eq!(app.focus, Focus::Artifacts);
    assert_eq!(app.artifacts.len(), 2);
    let plan_index = app
        .artifacts
        .iter()
        .position(|a| a.name == "plan.md")
        .unwrap();
    app.artifact_index = plan_index;
    app.load_selected_artifact(&crate::application::LiveApplication::new(&store));
    assert_eq!(app.artifact().unwrap().content, "revised version");
    store
        .add_artifact(&session, "plan", "plan.md", "third version")
        .unwrap();
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert_eq!(app.artifact().unwrap().name, "plan.md");
    assert_eq!(app.artifact().unwrap().content, "third version");
    assert!(app.render_markdown);
    app.detail_scroll = 10;
    app.on_key(
        KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert!(!app.render_markdown);
    assert_eq!(app.detail_scroll, 0);
    app.on_key(
        KeyEvent::new(KeyCode::Char('m'), KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert!(app.render_markdown);
    let backend = ratatui::backend::TestBackend::new(110, 32);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal.draw(|frame| draw(frame, &app)).unwrap();
    app.on_key(
        KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.view, View::Conversation);
    assert_eq!(app.focus, Focus::Events);
}

#[test]
fn artifact_tab_handles_no_saved_artifacts() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    store.create("example", "goal", "plan").unwrap();
    let mut app = App::new(None);
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    app.switch_view(View::Artifacts);
    let backend = ratatui::backend::TestBackend::new(100, 26);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal.draw(|frame| draw(frame, &app)).unwrap();
    assert!(app.artifact().is_none());
}

#[test]
fn navigation_clamps_at_boundaries() {
    assert_eq!(move_index(0, -1, 0), 0);
    assert_eq!(move_index(0, -1, 5), 0);
    assert_eq!(move_index(3, 1, 4), 3);
    assert_eq!(move_index(2, -1, 4), 1);
}

#[test]
fn concise_history_filters_protocol_chatter() {
    let temp = tempfile::tempdir().unwrap();
    let store = Store::open(temp.path()).unwrap();
    let session = store.create("fix-bug", "test", "explore").unwrap();
    store
        .event(&session, Some("explore"), "model.output", "raw response")
        .unwrap();
    store
        .event(&session, Some("explore"), "protocol.error", "bad action")
        .unwrap();
    store
        .event(
            &session,
            Some("explore"),
            "permission.decision",
            "write: approved once",
        )
        .unwrap();
    store
        .event(&session, Some("explore"), "tool.error", "user denied write")
        .unwrap();
    store
        .event(&session, Some("explore"), "human.approved", "")
        .unwrap();
    let mut app = App::new(Some(&session.id));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert!(app.events.iter().any(|e| e.kind == "protocol.error"));
    assert!(app.events.iter().all(|e| e.kind != "model.output"));
    assert!(app.events.iter().all(|e| e.kind != "permission.decision"));
    assert!(app.events.iter().any(|e| e.kind == "tool.error"));
    assert!(app.events.iter().any(|e| e.kind == "human.approved"));
    app.toggle_verbose();
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert!(app.events.iter().any(|e| e.kind == "model.output"));
    assert!(app.events.iter().any(|e| e.kind == "permission.decision"));
}

#[test]
fn session_refresh_preserves_selected_event() {
    let temp = tempfile::tempdir().unwrap();
    let store = Store::open(temp.path()).unwrap();
    let session = store.create("fix-bug", "test", "explore").unwrap();
    store
        .event(&session, Some("explore"), "step.started", "start")
        .unwrap();
    let mut app = App::new(Some(&session.id));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    app.focus = Focus::Events;
    app.navigate(-1);
    let selected = app.event().unwrap().id;
    store
        .event(&session, Some("explore"), "step.completed", "done")
        .unwrap();
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert_eq!(app.event().unwrap().id, selected);
}

#[test]
fn renders_dashboard_with_test_backend() {
    let temp = tempfile::tempdir().unwrap();
    let store = Store::open(temp.path()).unwrap();
    store.create("add-feature", "test", "explore").unwrap();
    let mut app = App::new(None);
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    let backend = ratatui::backend::TestBackend::new(100, 30);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();
    terminal.draw(|frame| draw(frame, &app)).unwrap();
}

#[test]
fn diff_reads_original_journal_snapshots() {
    let temp = tempfile::tempdir().unwrap();
    let store = Store::open(temp.path()).unwrap();
    let session = store.create("add-feature", "test", "implement").unwrap();
    store
        .add_change(&session, "implement", "file.txt", Some("old\n"), "new\n")
        .unwrap();
    let mut app = App::new(Some(&session.id));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    app.toggle_diff(&crate::application::LiveApplication::new(&store))
        .unwrap();
    let detail = app.detail();
    assert!(detail.contains("-old"));
    assert!(detail.contains("+new"));
    app.toggle_diff(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert!(!app.detail().contains("--- a/file.txt"));
}

#[test]
fn idle_refresh_shares_activity_rows_and_reads_no_unchanged_artifact_bodies() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store.create("demo", "goal", "step").unwrap();
    store
        .add_artifact(&session, "step", "a.md", "first")
        .unwrap();
    store
        .add_artifact(&session, "step", "b.md", "second")
        .unwrap();
    let mut app = App::new(Some(&session.id));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    let rows = app.activity_rows.clone();
    let reads = store.blob_reads.get();
    assert_eq!(reads, 1);
    for _ in 0..10 {
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
    }
    assert_eq!(store.blob_reads.get(), reads);
    assert!(rows
        .iter()
        .zip(&app.activity_rows)
        .all(|(a, b)| std::sync::Arc::ptr_eq(a, b)));
    app.on_key(
        KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    app.on_key(
        KeyEvent::new(KeyCode::Down, KeyModifiers::NONE),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert_eq!(app.artifact().unwrap().content, "second");
    assert_eq!(store.blob_reads.get(), reads + 1);
}

#[test]
fn oversized_history_is_labelled_and_only_selected_exact_body_is_materialized() {
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open(root.path()).unwrap();
    let session = store.create("demo", "goal", "step").unwrap();
    let id = store
        .event(&session, None, "test", &"evidence".repeat(200))
        .unwrap();
    store.limits.materialized_bytes = 1024;
    let mut app = App::new(Some(&session.id));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert!(app.partial_history);
    assert!(app.workspace.is_none());
    app.event_index = app.events.iter().position(|e| e.id == id).unwrap();
    assert!(app.event().unwrap().data.contains("Preview only"));
    assert!(app.export_snapshot().is_err());
    app.load_selected_event(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert_eq!(app.event().unwrap().data, "evidence".repeat(200));
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert_eq!(app.event().unwrap().data, "evidence".repeat(200));
    assert!(app
        .activity_rows
        .iter()
        .find(|e| e.id == id)
        .unwrap()
        .data
        .contains("Preview only"));
    assert!(app
        .export_snapshot()
        .unwrap()
        .text
        .contains(&"evidence".repeat(200)));
}

#[test]
#[ignore = "manual refresh/diff profiling; deterministic read-count coverage runs normally"]
fn profile_large_history_refresh_and_diff() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store.create("demo", "goal", "step").unwrap();
    let tx = store.db.unchecked_transaction().unwrap();
    for _ in 0..5000 {
        store
            .event(&session, None, "test", &"x".repeat(512))
            .unwrap();
    }
    tx.commit().unwrap();
    for i in 0..20 {
        store
            .add_artifact(
                &session,
                "step",
                &format!("{i:02}.md"),
                &"x".repeat(16 * 1024),
            )
            .unwrap();
    }
    let mut app = App::new(Some(&session.id));
    let start = std::time::Instant::now();
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    let cold = start.elapsed();
    let reads = store.blob_reads.get();
    let start = std::time::Instant::now();
    for _ in 0..100 {
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
    }
    let idle = start.elapsed() / 100;
    assert_eq!(store.blob_reads.get(), reads);
    let old = (0..10000)
        .map(|n| format!("line {n}\n"))
        .collect::<String>();
    let new = old.replace("line 5000\n", "updated line\n");
    let start = std::time::Instant::now();
    let diff = crate::changes::unified("fixture.txt", Some(&old), &new);
    assert!(diff.contains("+updated line"));
    eprintln!("GL-005 profile (debug): cold={cold:?}, mean idle={idle:?}, artifact reads on 100 idle refreshes=0, 10k-line one-edit diff={:?}",start.elapsed());
}

#[test]
fn fixture_inspection_reads_keep_exact_event_and_reject_replacement_session_scopes() {
    use crate::application::{fixture::FakeApplication, Query, Snapshot, Target, Value};
    let session = Session {
        id: "session".into(),
        active_branch: "branch".into(),
        workflow: "demo".into(),
        goal: "Goal".into(),
        current_step: "work".into(),
        status: "ready".into(),
    };
    let target = Target::from(&session);
    let fake = FakeApplication::default();
    let mut app = App::new(Some(&session.id));
    app.sessions = vec![session.clone()];
    app.partial_history = true;
    app.events = vec![EventRow {
        id: 42,
        step: "work".into(),
        kind: "tool.output".into(),
        data: "Preview only".into(),
    }
    .into()];
    fake.responses.borrow_mut().push_back(Ok(Snapshot {
        target: target.clone(),
        revision: (0, 1),
        value: Value::EventBody("Exact recorded output".into()),
    }));
    app.load_selected_event(&fake).unwrap();
    assert_eq!(app.event().unwrap().data, "Exact recorded output");
    app.load_selected_event(&fake).unwrap();
    assert_eq!(fake.queries.borrow().len(), 1);
    assert!(
        matches!(&fake.queries.borrow()[0], (scope, Query::EventBody { event: 42 }) if scope == &target)
    );
    app.exact_event = None;
    let mut foreign = target.clone();
    foreign.branch = "other-branch".into();
    fake.responses.borrow_mut().push_back(Ok(Snapshot {
        target: foreign,
        revision: (0, 1),
        value: Value::EventBody("Wrong evidence".into()),
    }));
    assert!(app.load_selected_event(&fake).is_err());
    assert!(app.exact_event.is_none());
    assert_eq!(app.event().unwrap().data, "Preview only");
    fake.responses.borrow_mut().push_back(Ok(Snapshot {
        target: target.clone(),
        revision: (0, 1),
        value: Value::Session(Session {
            active_branch: "replacement".into(),
            ..session.clone()
        }),
    }));
    assert!(App::read_session(&fake, &target).is_err());
    assert_eq!(app.requested_session.as_deref(), Some("session"));
    fake.responses.borrow_mut().push_back(Ok(Snapshot {
        target: target.clone(),
        revision: (0, 1),
        value: Value::Session(session),
    }));
    assert_eq!(
        App::read_session(&fake, &target).unwrap().active_branch,
        "branch"
    );
    assert!(fake.commands.borrow().is_empty());
}

#[test]
fn injected_bootstrap_renders_without_storage_and_reports_backend_write_observations() {
    use crate::application::{fixture::FakeApplication, ProjectState, SessionCatalog};
    let fake = FakeApplication::default();
    fake.looked_up
        .borrow_mut()
        .push_back(Err("missing fixture session".into()));
    assert!(App::initialize(
        Path::new("/no-filesystem-needed/project"),
        &fake,
        Some("missing")
    )
    .is_err());
    assert_eq!(fake.lookups.borrow().as_slice(), &["missing"]);
    assert_eq!(fake.project_reads.get(), 0);
    fake.projects.borrow_mut().push_back(Ok(ProjectState {
        writes: Err("retained write requires inspection".into()),
        mcp_pending: false,
        ownership: Ok(None),
        configuration: None,
        state_directory: "/no-filesystem-needed/project/.greenlight/state".into(),
        sandbox_capabilities: "fixture capabilities".into(),
    }));
    fake.catalogs.borrow_mut().push_back(Ok(SessionCatalog {
        sessions: vec![],
        activity: Default::default(),
    }));
    let mut app = App::initialize(Path::new("/no-filesystem-needed/project"), &fake, None).unwrap();
    assert!(app.notice.contains("Recovery required: retained write"));
    assert_eq!(app.shell.project, "project");
    for (width, height) in [(48, 18), (120, 32)] {
        app.viewport = (width, height);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, &app)).unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(text.contains("Greenlight"));
    }
    assert_eq!(fake.project_reads.get(), 1);
    assert!(fake.commands.borrow().is_empty());
    assert!(fake.workers.borrow().is_empty());
}

#[test]
fn injected_manager_polling_uses_captured_scope_without_reopening_storage_or_stealing_drafts() {
    use crate::application::{fixture::FakeApplication, Query, Snapshot, Target, Value};
    let fake = FakeApplication::default();
    let session = Session {
        id: "session".into(),
        active_branch: "branch".into(),
        workflow: "demo".into(),
        goal: "Goal".into(),
        current_step: "work".into(),
        status: "ready".into(),
    };
    let target = Target::from(&session);
    let mut app = App::new(Some(&session.id));
    app.sessions = vec![session.clone()];
    app.composer = "unsent literal draft".into();
    let snapshot = crate::manager::Snapshot {
        snapshot_id: "snapshot".into(),
        message_id: "message".into(),
        session: session.clone(),
        captured_at: "fixture".into(),
        event_cutoff: 17,
        control_fingerprint: "fixture".into(),
        prompt_sha256: "fixture".into(),
        provider: "fixture".into(),
        model: "fixture-model".into(),
        owner_observation: "No active owner".into(),
        live_delivery_supported: false,
        route_execution_supported: false,
        valid_steps: Default::default(),
        sources: vec![],
        omissions: vec![],
    };
    fake.responses.borrow_mut().push_back(Ok(Snapshot {
        target: target.clone(),
        revision: (0, 17),
        value: Value::SummaryResult(Box::new(crate::summarizer::SavedSummary {
            snapshot,
            summary: crate::summarizer::Summary {
                text: "Captured summary".into(),
                citations: vec![],
            },
        })),
    }));
    let (sent, finished) = std::sync::mpsc::channel();
    sent.send(Ok(17)).unwrap();
    app.manager_job = Some(tui_actions::ManagerJob {
        session: session.id.clone(),
        branch: session.active_branch.clone(),
        finished,
        automatic: false,
        summary: true,
        cancel: Default::default(),
    });
    app.tick(&fake);
    assert!(app
        .context_detail
        .as_ref()
        .unwrap()
        .contains("Captured summary"));
    assert_eq!(app.composer, "unsent literal draft");
    assert!(
        matches!(&fake.queries.borrow()[0], (scope, Query::SummaryResult { event: 17 }) if scope == &target)
    );
    let (sent, finished) = std::sync::mpsc::channel();
    sent.send(Ok(18)).unwrap();
    app.manager_job = Some(tui_actions::ManagerJob {
        session: "other-session".into(),
        branch: "other-branch".into(),
        finished,
        automatic: true,
        summary: false,
        cancel: Default::default(),
    });
    app.tick(&fake);
    assert!(app.notice.contains("original session/branch"));
    assert_eq!(fake.queries.borrow().len(), 1);
    let (sent, finished) = std::sync::mpsc::channel();
    sent.send(Err("provider unavailable".into())).unwrap();
    app.manager_job = Some(tui_actions::ManagerJob {
        session: session.id,
        branch: session.active_branch,
        finished,
        automatic: true,
        summary: false,
        cancel: Default::default(),
    });
    app.tick(&fake);
    assert!(app.notice.contains("provider unavailable"));
    assert_eq!(app.composer, "unsent literal draft");
    assert!(app.manager_job.is_none() && app.runner.is_none());
    assert!(fake.commands.borrow().is_empty());
    assert_eq!(fake.project_reads.get(), 0);
}

#[test]
fn injected_running_permissions_and_provider_retry_render_and_route_without_native_services() {
    use crate::application::fixture::FakeApplication;
    let fake = FakeApplication::default();
    let root = Path::new("/no-filesystem-needed/project");
    let mut app = App::new(None);
    app.sessions = vec![Session {
        id: "fixture".into(),
        workflow: "demo".into(),
        goal: "Review evidence".into(),
        active_branch: "branch".into(),
        current_step: "review".into(),
        status: "running".into(),
    }];
    app.sync_draft();
    app.shell.project = "fixture project".into();
    app.composer = "  unsent literal draft\nkeep identifiers  ".into();
    let draft = app.composer.clone();
    let (prompt_tx, prompts) = std::sync::mpsc::channel();
    let (answers, answer_rx) = std::sync::mpsc::channel();
    let (finished_tx, finished) = std::sync::mpsc::channel();
    app.runner = Some(Runner {
        workspace_outcome: None,
        tool_rerun: false,
        live: None,
        cancel_retry: None,
        prompts,
        answers,
        finished,
        session_id: Some("fixture".into()),
    });
    let request = |mode, text: &str| ApprovalPrompt {
        origin: None,
        live: Default::default(),
        request_id: uuid::Uuid::new_v4(),
        review: None,
        command: None,
        content: text.into(),
        mode,
    };
    let provider = request(
        ApprovalMode::ProviderRetry,
        "Model busy (HTTP 429); retry the same prepared request",
    );
    let permission = request(ApprovalMode::Tool, "Read requested evidence");
    let provider_id = provider.request_id;
    let permission_id = permission.request_id;
    prompt_tx.send(provider).unwrap();
    prompt_tx.send(permission).unwrap();
    app.tick(&fake);
    assert_eq!(app.approval_queue.len(), 1);
    assert_eq!(app.approval.as_ref().unwrap().request_id, provider_id);
    for (width, height) in [(48, 18), (48, 24), (120, 32)] {
        app.viewport = (width, height);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, &app)).unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        if height < 20 {
            assert!(text.contains("Resize to at least"));
            app.on_key(
                KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE),
                root,
                &fake,
            )
            .unwrap();
            assert!(
                answer_rx.try_recv().is_err(),
                "A cramped decision cannot be approved"
            );
        } else {
            assert!(
                text.contains("Provider request paused"),
                "{width}x{height}: {text}"
            );
        }
    }
    app.viewport = (120, 32);
    app.on_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), root, &fake)
        .unwrap();
    assert!(app.approval_hidden);
    assert!(answer_rx.try_recv().is_err(), "Esc must not decide");
    app.reopen_permission();
    app.on_key(
        KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE),
        root,
        &fake,
    )
    .unwrap();
    let reply = answer_rx.try_recv().unwrap();
    assert_eq!(reply.request_id, provider_id);
    assert_eq!(reply.answer, "y");
    app.tick(&fake);
    assert_eq!(app.approval.as_ref().unwrap().request_id, permission_id);
    assert_eq!(app.composer, draft);
    // Losing the worker invalidates its remaining decision; it cannot reach a successor.
    drop(finished_tx);
    app.tick(&fake);
    assert!(app.runner.is_none());
    assert!(app.approval.is_none());
    app.on_key(
        KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE),
        root,
        &fake,
    )
    .unwrap();
    assert!(answer_rx.try_recv().is_err());
    assert_eq!(app.composer, draft);
    assert!(
        fake.commands.borrow().is_empty(),
        "Only exact request-ID reply transport is used"
    );
    assert!(fake.queries.borrow().is_empty());
    assert!(fake.workers.borrow().is_empty());
}
