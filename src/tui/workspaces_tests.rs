use super::*;
use crate::{engine::Engine, provider::Script};
use ratatui::{backend::TestBackend, Terminal};
use std::{
    fs,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

async fn setup(finish: bool) -> (tempfile::TempDir, Store, Session, App) {
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("greenlight.yaml"),
        "provider:\n  model: fixture\n  pricing_discovery: false\npermissions:\n  write: allow\n",
    )
    .unwrap();
    fs::create_dir_all(root.path().join("workflows/demo")).unwrap();
    fs::write(
        root.path().join("workflows/demo/workflow.yaml"),
        "id: demo\ntitle: Workspace UI\nstart: review\nsteps: [review]\n",
    )
    .unwrap();
    fs::write(root.path().join("workflows/demo/review.md"),"---\nid: review\nkind: parallel_review\ntools: []\nverification:\n  type: none\nreview:\n  tasks:\n    - id: first\n      prompt: Propose text edits\n      output: first.md\n      agent:\n        tools: [read, write]\n    - id: second\n      prompt: Propose alternative\n      output: second.md\n      agent:\n        tools: [read, write]\n---\nPrivate proposals only\n").unwrap();
    fs::write(root.path().join("file.txt"), "original").unwrap();
    let mut engine = Engine::open(root.path()).unwrap();
    engine.provider.script = Some(Arc::new(Mutex::new(Script::default())));
    let s = engine
        .store
        .create("demo", "Review private proposals", "review")
        .unwrap();
    engine.run(&s.id, None, None).await.unwrap();
    if finish {
        for child in ["first", "second"] {
            let receipt = engine.prepare_child_workspace(&s.id, child).unwrap();
            engine
                .bind_child_workspace(&s.id, child, &receipt.id)
                .unwrap();
        }
        engine.provider.script = Some(Arc::new(Mutex::new(Script {
            responder: Some(|messages| {
                let packet: serde_json::Value =
                    serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
                let child = packet["review_job"].as_str().unwrap();
                Ok(match messages.len() {
                    2 => format!(
                        "action: tool\ntool: write\npath: file.txt\ncontent: {child}_proposal"
                    ),
                    4 => format!(
                        "action: artifact\nname: {}\ncontent: Private proposal; no checks ran",
                        packet["output"].as_str().unwrap()
                    ),
                    6 => "action: finish".into(),
                    _ => panic!("Unexpected messages"),
                })
            }),
            ..Default::default()
        })));
        engine.resume_saved(&s.id).await.unwrap();
    }
    let store = Store::open(root.path()).unwrap();
    let s = store.session(&s.id).unwrap();
    let mut app = App::new(Some(&s.id));
    app.viewport = (100, 30);
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    app.clear_diagnostic();
    (root, store, s, app)
}
fn activate(app: &mut App, root: &Path, store: &Store, action: shell::Action) {
    assert!(!app
        .activate(
            action,
            root,
            &crate::application::LiveApplication::new(store)
        )
        .unwrap());
}
fn key(app: &mut App, root: &Path, store: &Store, key: KeyCode) {
    assert!(!app
        .on_key(
            KeyEvent::new(key, KeyModifiers::NONE),
            root,
            &crate::application::LiveApplication::new(store)
        )
        .unwrap());
}
fn settle(app: &mut App, store: &Store) {
    let deadline = Instant::now() + Duration::from_secs(8);
    while app.runner.is_some() {
        assert!(Instant::now() < deadline, "Workspace worker did not join");
        app.tick(&crate::application::LiveApplication::new(store));
        std::thread::sleep(Duration::from_millis(5));
    }
    app.refresh(&crate::application::LiveApplication::new(store))
        .unwrap();
}
fn screen(app: &mut App, width: u16, height: u16) -> String {
    app.viewport = (width, height);
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| super::super::draw(frame, app))
        .unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .chunks(width as usize)
        .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn workspace_tui_prepare_and_bind_are_explicit_and_never_request_inference() {
    let (root, store, s, mut app) = setup(false).await;
    activate(&mut app, root.path(), &store, shell::Action::Reviewers);
    assert!(app.more_actions().contains(&shell::Action::Workspaces));
    activate(&mut app, root.path(), &store, shell::Action::Workspaces);
    assert!(app
        .footer_actions()
        .contains(&shell::Action::PrepareWorkspace));
    assert!(screen(&mut app, 80, 24).contains("Prepare"));
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::PrepareWorkspace,
    );
    key(&mut app, root.path(), &store, KeyCode::Enter);
    assert!(app.runner.is_none());
    assert!(app.child_workspaces.rows.is_empty());
    key(&mut app, root.path(), &store, KeyCode::Char('y'));
    settle(&mut app, &store);
    assert!(app.notice.contains("prepared"));
    assert_eq!(app.child_workspaces.rows.len(), 1);
    assert!(app.footer_actions().contains(&shell::Action::BindWorkspace));
    activate(&mut app, root.path(), &store, shell::Action::BindWorkspace);
    key(&mut app, root.path(), &store, KeyCode::Char('y'));
    settle(&mut app, &store);
    assert!(app.notice.contains("bound"));
    assert!(app
        .footer_actions()
        .contains(&shell::Action::ContinueWorkspace));
    assert_eq!(
        store
            .usage_report(&s, crate::usage::Scope::Session)
            .unwrap()
            .totals
            .requests,
        0
    );
    assert_eq!(
        fs::read_to_string(root.path().join("file.txt")).unwrap(),
        "original"
    );
}
#[tokio::test]
async fn workspace_tui_import_requires_file_selection_explicit_peer_choice_and_separate_confirmation(
) {
    let (root, store, s, mut app) = setup(true).await;
    activate(&mut app, root.path(), &store, shell::Action::Workspaces);
    let child = app.child_workspaces.row().unwrap().child.clone();
    key(&mut app, root.path(), &store, KeyCode::Enter);
    assert_eq!(app.child_workspaces.review.as_ref().unwrap().files.len(), 1);
    assert!(app.child_workspaces.selected.is_empty());
    if let Some(directory) = std::env::var_os("GREENLIGHT_TUI_SNAPSHOTS") {
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            Path::new(&directory).join("workspace-files-80x24.txt"),
            screen(&mut app, 80, 24),
        )
        .unwrap();
    }
    assert!(!app
        .footer_actions()
        .contains(&shell::Action::ImportWorkspace));
    key(&mut app, root.path(), &store, KeyCode::Enter);
    assert_eq!(app.child_workspaces.reader, Some(Reader::Diff));
    assert!(screen(&mut app, 100, 30).contains("Private proposal"));
    key(&mut app, root.path(), &store, KeyCode::Char(' '));
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::ImportWorkspace,
    );
    let snapshot = screen(&mut app, 80, 24);
    if let Some(directory) = std::env::var_os("GREENLIGHT_TUI_SNAPSHOTS") {
        fs::write(
            Path::new(&directory).join("workspace-confirm-80x24.txt"),
            &snapshot,
        )
        .unwrap();
    }
    assert!(snapshot.contains("Import 1 selected"));
    assert!(snapshot.contains("Competing proposals"));
    key(&mut app, root.path(), &store, KeyCode::Char('h'));
    key(&mut app, root.path(), &store, KeyCode::Char('y'));
    assert!(app.runner.is_none());
    key(&mut app, root.path(), &store, KeyCode::Esc);
    key(&mut app, root.path(), &store, KeyCode::Enter);
    key(&mut app, root.path(), &store, KeyCode::Char('y'));
    assert!(app.runner.is_none()); // y cannot bypass the unchecked peer choice.
    assert_eq!(
        fs::read_to_string(root.path().join("file.txt")).unwrap(),
        "original"
    );
    key(&mut app, root.path(), &store, KeyCode::Char('o'));
    key(&mut app, root.path(), &store, KeyCode::Char('y'));
    settle(&mut app, &store);
    assert_eq!(
        fs::read_to_string(root.path().join("file.txt")).unwrap(),
        format!("{child}_proposal")
    );
    assert_eq!(store.changes(&s).unwrap().len(), 1);
    assert!(app.notice.contains("fresh validation"));
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::WorkspaceStatus,
    );
    assert!(app.details.text.contains("completed"));
}
#[tokio::test]
async fn workspace_tui_refresh_and_scope_changes_clear_selection_and_confirmation() {
    let (root, store, _s, mut app) = setup(true).await;
    activate(&mut app, root.path(), &store, shell::Action::Workspaces);
    activate(&mut app, root.path(), &store, shell::Action::OpenWorkspace);
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::ToggleWorkspaceFile,
    );
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::RefreshWorkspaces,
    );
    assert!(app.child_workspaces.review.is_none());
    assert!(app.child_workspaces.selected.is_empty());
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::DiscardWorkspace,
    );
    assert!(app.child_workspaces.pending.is_some());
    let other = store.create("demo", "Other session", "review").unwrap();
    app.requested_session = Some(other.id);
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert!(app.child_workspaces.pending.is_none());
    assert!(app.details.page.is_none());
    assert!(app
        .activate(
            shell::Action::ConfirmWorkspace,
            root.path(),
            &crate::application::LiveApplication::new(&store)
        )
        .is_err());
    assert!(app.runner.is_none());
}
#[tokio::test]
async fn workspace_tui_discard_confirmation_pins_private_bytes_and_keeps_history_and_live_source() {
    let (root, store, s, mut app) = setup(true).await;
    activate(&mut app, root.path(), &store, shell::Action::Workspaces);
    let id = app.child_workspaces.row().unwrap().id.clone();
    let receipt = crate::child_workspace::load(&store, &s, &id).unwrap();
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::DiscardWorkspace,
    );
    let source = store
        .directory
        .join("child-workspaces")
        .join(&receipt.directory)
        .join("source/file.txt");
    fs::write(&source, "late manual edit").unwrap();
    key(&mut app, root.path(), &store, KeyCode::Char('y'));
    settle(&mut app, &store);
    assert!(app.notice.contains("changed since discard"));
    assert!(source.exists());
    app.clear_diagnostic();
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::DiscardWorkspace,
    );
    key(&mut app, root.path(), &store, KeyCode::Char('y'));
    settle(&mut app, &store);
    assert!(!source.exists());
    assert_eq!(
        fs::read_to_string(root.path().join("file.txt")).unwrap(),
        "original"
    );
    assert!(store
        .history(&s)
        .unwrap()
        .iter()
        .any(|e| e.2 == "parallel.child-workspace-discarded"));
}

#[tokio::test]
async fn workspace_tui_captured_head_survives_passive_refresh_and_late_copy_changes_never_import() {
    let (root, store, s, mut app) = setup(true).await;
    activate(&mut app, root.path(), &store, shell::Action::Workspaces);
    activate(&mut app, root.path(), &store, shell::Action::OpenWorkspace);
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::ToggleWorkspaceFile,
    );
    let captured = app.child_workspaces.review.as_ref().unwrap().head.clone();
    let id = app.child_workspaces.row().unwrap().id.clone();
    let receipt = crate::child_workspace::load(&store, &s, &id).unwrap();
    fs::write(
        store
            .directory
            .join("child-workspaces")
            .join(&receipt.directory)
            .join("source/file.txt"),
        "unconfirmed late contents",
    )
    .unwrap();
    app.refresh(&crate::application::LiveApplication::new(&store))
        .unwrap();
    assert_eq!(app.child_workspaces.review.as_ref().unwrap().head, captured);
    assert!(app.child_workspaces.selected.contains("file.txt"));
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::ImportWorkspace,
    );
    let tui_actions::WorkspaceWork::Import {
        head, workspace, ..
    } = &app.child_workspaces.pending.as_ref().unwrap().work
    else {
        panic!("missing import")
    };
    assert_eq!(head, &captured);
    assert_eq!(workspace, &id);
    key(&mut app, root.path(), &store, KeyCode::Char('o'));
    key(&mut app, root.path(), &store, KeyCode::Char('y'));
    settle(&mut app, &store);
    assert!(app.notice.contains("uncertain"));
    assert_eq!(
        fs::read_to_string(root.path().join("file.txt")).unwrap(),
        "original"
    );
    assert!(store.changes(&s).unwrap().is_empty());
    key(&mut app, root.path(), &store, KeyCode::Esc);
    assert_eq!(app.details.page, Some(details::Page::Workspaces));
    assert!(app.child_workspaces.selected.is_empty());
}
#[tokio::test]
async fn workspace_tui_repeat_permission_priority_and_stale_mouse_release_cannot_confirm() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let (root, store, _s, mut app) = setup(true).await;
    activate(&mut app, root.path(), &store, shell::Action::Workspaces);
    activate(&mut app, root.path(), &store, shell::Action::OpenWorkspace);
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::ToggleWorkspaceFile,
    );
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::ImportWorkspace,
    );
    key(&mut app, root.path(), &store, KeyCode::Char('o'));
    app.on_key(
        KeyEvent {
            code: KeyCode::Char('y'),
            kind: KeyEventKind::Repeat,
            modifiers: KeyModifiers::NONE,
            state: crossterm::event::KeyEventState::NONE,
        },
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert!(app.runner.is_none());
    app.approval = Some(crate::approval_prompt::ApprovalPrompt {
        origin: None,
        live: Default::default(),
        request_id: uuid::Uuid::new_v4(),
        review: None,
        content: "Unrelated permission".into(),
        mode: ApprovalMode::Tool,
        command: Some("fixture".into()),
    });
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::ConfirmWorkspace,
    );
    assert!(app.runner.is_none());
    assert!(app.child_workspaces.pending.is_some());
    app.approval = None;
    app.raise_diagnostic("Background status changed while reviewing".into());
    let modal = screen(&mut app, 120, 40);
    assert!(modal.contains("Import 1 selected"));
    app.clear_diagnostic();
    let text = screen(&mut app, 120, 40);
    let (y, line) = text
        .lines()
        .collect::<Vec<_>>()
        .into_iter()
        .enumerate()
        .rev()
        .find(|(_, line)| line.contains("[y] Confirm"))
        .unwrap();
    let x = line.find("[y] Confirm").unwrap() as u16 + 2;
    let mouse = |kind| {
        Event::Mouse(MouseEvent {
            kind,
            column: x,
            row: y as u16,
            modifiers: KeyModifiers::NONE,
        })
    };
    app.on_event(
        mouse(MouseEventKind::Down(MouseButton::Left)),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    // Change the dialog twice; the final visible choice agrees, but its epoch differs.
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::ChooseWorkspace,
    );
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::ChooseWorkspace,
    );
    screen(&mut app, 120, 40);
    app.on_event(
        mouse(MouseEventKind::Up(MouseButton::Left)),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert!(app.runner.is_none());
    app.on_event(
        mouse(MouseEventKind::Down(MouseButton::Left)),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    app.on_event(
        mouse(MouseEventKind::Up(MouseButton::Left)),
        root.path(),
        &crate::application::LiveApplication::new(&store),
    )
    .unwrap();
    assert!(app.runner.is_some());
    settle(&mut app, &store);
    assert_ne!(
        fs::read_to_string(root.path().join("file.txt")).unwrap(),
        "original"
    );
}
#[tokio::test]
async fn workspace_tui_untrusted_metadata_is_visible_and_discarded_imports_keep_status_access() {
    let (root, store, s, mut app) = setup(true).await;
    key(&mut app, root.path(), &store, KeyCode::Char('w'));
    let id = app.child_workspaces.row().unwrap().id.clone();
    let receipt = crate::child_workspace::load(&store, &s, &id).unwrap();
    let manifest = store
        .directory
        .join("child-workspaces")
        .join(&receipt.directory)
        .join("manifest.json");
    let original = fs::read(&manifest).unwrap();
    fs::write(&manifest, "{}").unwrap();
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::RefreshWorkspaces,
    );
    assert!(app
        .child_workspaces
        .rows
        .iter()
        .any(|row| row.id == id && row.unavailable.is_some()));
    assert!(!app
        .footer_actions()
        .contains(&shell::Action::DiscardWorkspace));
    fs::write(manifest, original).unwrap();
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::RefreshWorkspaces,
    );
    activate(&mut app, root.path(), &store, shell::Action::OpenWorkspace);
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::ToggleWorkspaceFile,
    );
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::ImportWorkspace,
    );
    key(&mut app, root.path(), &store, KeyCode::Char('o'));
    key(&mut app, root.path(), &store, KeyCode::Char('y'));
    settle(&mut app, &store);
    activate(
        &mut app,
        root.path(),
        &store,
        shell::Action::DiscardWorkspace,
    );
    key(&mut app, root.path(), &store, KeyCode::Char('y'));
    settle(&mut app, &store);
    assert!(app.child_workspaces.row().unwrap().discarded);
    assert!(!app
        .footer_actions()
        .contains(&shell::Action::DiscardWorkspace));
    activate(&mut app, root.path(), &store, shell::Action::OpenWorkspace);
    assert!(app.details.text.contains("completed"));
    assert_eq!(app.child_workspaces.reader, Some(Reader::Status));
}

#[test]
fn application_adapter_workspace_confirmation_keeps_exact_payload_and_can_reject_without_a_worker()
{
    use crate::application::{fixture::FakeApplication, Command};
    let session = Session {
        id: "fixture".into(),
        workflow: "review".into(),
        goal: "Inspect".into(),
        active_branch: "branch-a".into(),
        current_step: "review".into(),
        status: "blocked".into(),
    };
    let mut app = App::new(Some(&session.id));
    app.sessions = vec![session.clone()];
    app.viewport = (120, 40);
    app.details.page = Some(details::Page::Workspaces);
    app.child_workspaces.scope = Some((session.id.clone(), session.active_branch.clone()));
    app.child_workspaces.pending = Some(Pending {
        session: session.id.clone(),
        branch: session.active_branch.clone(),
        text: "Review selected files".into(),
        work: tui_actions::WorkspaceWork::Import {
            workspace: "copy-a".into(),
            head: "captured-head".into(),
            files: vec!["src/a.rs".into()],
            choose: false,
        },
        conflicts: true,
        choose: false,
    });
    let fake = FakeApplication::default();
    app.confirm_workspace(&fake).unwrap();
    assert!(
        fake.commands.borrow().is_empty(),
        "Competing copies still need an explicit choice"
    );
    app.child_workspaces.pending.as_mut().unwrap().choose = true;
    *fake.submit_error.borrow_mut() = Some("captured head is stale".into());
    assert!(app.confirm_workspace(&fake).is_err());
    assert!(app.runner.is_none());
    assert_eq!(
        app.child_workspaces.pending.as_ref().unwrap().branch,
        "branch-a"
    );
    *fake.submit_error.borrow_mut() = None;
    app.confirm_workspace(&fake).unwrap();
    assert!(app.child_workspaces.pending.is_none());
    let commands = fake.commands.borrow();
    assert_eq!(commands.len(), 2);
    for command in commands.iter() {
        let Command::Workspace { target, work } = command else {
            panic!("Workspace command")
        };
        assert_eq!(target.session, "fixture");
        assert_eq!(target.branch, "branch-a");
        let tui_actions::WorkspaceWork::Import {
            workspace,
            head,
            files,
            choose,
        } = work
        else {
            panic!("Import payload")
        };
        assert_eq!(workspace, "copy-a");
        assert_eq!(head, "captured-head");
        assert_eq!(files, &["src/a.rs"]);
        assert!(*choose);
    }
    fake.workers.borrow()[0].finished.send(Ok(())).unwrap();
    assert!(app
        .runner
        .as_ref()
        .unwrap()
        .finished
        .try_recv()
        .unwrap()
        .is_ok());
}
