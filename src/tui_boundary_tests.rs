//! Whole-frontend fixture flows: no Store, credentials, inference or OS tools.
use super::*;
use crate::application::{fixture::FakeApplication, *};

fn fixture() -> (FakeApplication, Session, ChildTarget) {
    let fake = FakeApplication::default();
    let session = Session {
        id: "fixture".into(),
        workflow: "demo".into(),
        goal: "Review evidence".into(),
        active_branch: "branch".into(),
        current_step: "review".into(),
        status: "blocked".into(),
    };
    let target = Target::from(&session);
    fake.generation.set((1, 42));
    fake.looked_up.borrow_mut().push_back(Ok(session.clone()));
    for _ in 0..4 {
        fake.projects.borrow_mut().push_back(Ok(ProjectState {
            writes: Ok(()),
            mcp_pending: false,
            ownership: Ok(None),
            configuration: None,
            state_directory: "/no-filesystem-needed/project/.greenlight/state".into(),
            sandbox_capabilities: "fixture".into(),
        }));
        fake.catalogs.borrow_mut().push_back(Ok(SessionCatalog {
            sessions: vec![session.clone()],
            activity: Default::default(),
        }));
    }
    let children = ["correctness", "safety"].map(|job| ChildTarget {
        checkpoint: "checkpoint".into(),
        job: job.into(),
        attempt: Some("attempt".into()),
        question: Some(crate::child_agent::Question {
            id: format!("question-{job}"),
            text: format!("Supply {job} evidence"),
        }),
    });
    *fake.pending_value.borrow_mut() = Some(PendingPage {
        rows: children
            .iter()
            .map(|child| {
                let question = child.question.as_ref().unwrap();
                PendingInteraction {
                    id: format!("{}:{}:{}", session.id, session.active_branch, question.id),
                    session: session.id.clone(),
                    branch: session.active_branch.clone(),
                    title: format!("{} agent · answer needed", child.job),
                    body: question.text.clone(),
                    target: PendingTarget::Question {
                        child: child.job.clone(),
                        attempt: child.attempt.clone(),
                        question: question.id.clone(),
                    },
                }
            })
            .collect(),
        next: None,
        revision: fake.generation.get(),
        scanned: 1,
        incomplete: false,
        covers_scope: true,
    });
    let state = crate::reviewer_state::ReviewerState {
        status: crate::reviewer_state::ReviewerStatus::WaitingReply,
        queued_guidance: 1,
    };
    let inspector = ReviewerInspection {
        materialized_limit: crate::resource_limits::Limits::default().materialized_bytes,
        checkpoint: ReviewerIdentity {
            id: "checkpoint".into(),
            session: session.id.clone(),
            branch: session.active_branch.clone(),
            step: "review".into(),
            attempt: Some("attempt".into()),
        },
        captured_through: 42,
        states: vec![state; 2],
        errors: vec![None; 2],
        current: true,
        idle: true,
        stoppable: vec![false; 2],
        continuable: vec![true; 2],
        jobs: children
            .iter()
            .map(|child| InspectorJob {
                id: child.job.clone(),
                model: "fixture-model".into(),
                output: format!("{}.md", child.job),
                report: None,
                details: Default::default(),
                agent: Some(InspectorAgent {
                    writer: false,
                    workspace: None,
                    stage: None,
                    command_uncertain: false,
                    question: child.question.clone(),
                }),
            })
            .collect(),
    };
    let mut values = vec![
        (Query::Session, Value::Session(session.clone())),
        (
            Query::ExecutionState,
            Value::ExecutionState(crate::session_execution::ExecutionState::Idle),
        ),
        (
            Query::History,
            Value::History(HistoryView::Complete(Vec::new().into())),
        ),
        (Query::Attempts, Value::Attempts(vec![])),
        (
            Query::NativeEdits,
            Value::NativeEdits(crate::edit_review::Snapshot {
                cutoff: None,
                files: vec![],
            }),
        ),
        (
            Query::Artifacts {
                step: "session".into(),
            },
            Value::Artifacts(vec![]),
        ),
        (
            Query::ManagerClarifications,
            Value::ManagerClarifications(vec![]),
        ),
        (
            Query::Usage,
            Value::Usage(Box::new(crate::usage::Report {
                scope: "session".into(),
                session: session.id.clone(),
                branch: session.active_branch.clone(),
                totals: Default::default(),
                by_model: Default::default(),
                by_attempt: Default::default(),
                calls: vec![],
            })),
        ),
        (
            Query::Reviewers,
            Value::Reviewers(Some(Reviewers {
                current: true,
                jobs: children
                    .iter()
                    .map(|child| ReviewerSummary {
                        target: child.clone(),
                        status: state,
                        report_saved: false,
                        needs_input: false,
                        error: None,
                    })
                    .collect(),
            })),
        ),
        (
            Query::ReviewerInspection,
            Value::ReviewerInspection(Some(Box::new(inspector.clone()))),
        ),
        (
            Query::Workspace,
            Value::Workspace(Box::new(crate::workspace_view::SessionWorkspace {
                goal: session.goal.clone(),
                steps: vec![],
                attempt: None,
                attempt_number: 1,
                next_attempt: false,
                objective: "Review evidence".into(),
                outputs: Some(vec![]),
                context_source: "fixture".into(),
                inputs: Some(vec![]),
                approval_events: vec![],
                verification: "not run".into(),
                blocker: None,
                primary: crate::workspace_view::PrimaryAction::Resume,
                warning: None,
            })),
        ),
    ];
    for (index, child) in children.iter().enumerate() {
        values.push((
            Query::InboxChild {
                job: child.job.clone(),
                attempt: child.attempt.clone(),
                question: Some(child.question.as_ref().unwrap().id.clone()),
            },
            Value::InboxChild(Box::new(InboxChild {
                snapshot: inspector.clone(),
                index,
            })),
        ));
        values.push((
            Query::ChildConversation(ConversationTarget::from(child)),
            Value::ChildConversation(Box::new(ChildConversation {
                target: child.clone(),
                entries: vec![(
                    1,
                    ChatEntry::ProtocolError("Invalid action; no tool executed".into()),
                )],
                error: None,
            })),
        ));
    }
    fake.values.borrow_mut().extend(
        values
            .into_iter()
            .map(|(query, value)| (target.clone(), query, value)),
    );
    (fake, session, children[0].clone())
}
pub(super) fn render(app: &mut App, needle: &str) {
    for (width, height) in [(48, 24), (120, 32)] {
        app.viewport = (width, height);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(text.contains(needle), "{width}x{height}: {text}");
    }
}
fn key(app: &mut App, fake: &FakeApplication, code: KeyCode) {
    app.on_key(
        KeyEvent::new(code, KeyModifiers::NONE),
        Path::new("/no-filesystem-needed/project"),
        fake,
    )
    .unwrap();
}
#[test]
fn initialize_inbox_chat_stale_reply_and_scoped_continuation_use_one_fake_adapter() {
    let (fake, session, child) = fixture();
    let mut app = App::initialize(
        Path::new("/no-filesystem-needed/project"),
        &fake,
        Some(&session.id),
    )
    .unwrap();
    assert_eq!(app.questions.pending.len(), 2);
    assert_eq!(app.inbox.pending_count(), 2);
    assert!(!app.inbox.availability_unknown());
    assert!(app.usage_error.is_none());
    app.composer = "main step draft".into();
    render(&mut app, "Inbox");
    key(&mut app, &fake, KeyCode::Char('4'));
    assert_eq!(app.details.page, Some(details::Page::Inbox));
    render(&mut app, "Inbox");
    key(&mut app, &fake, KeyCode::Enter);
    assert!(app.replying_to_child());
    assert_eq!(app.focus, Focus::Compose);
    assert_eq!(
        app.compose.reviewer_targets[&app.compose.scope].job,
        child.job
    );
    render(&mut app, "Supply correctness evidence");
    let literal = "  /restart is literal\nevidence is not verification  ";
    app.on_event(
        Event::Paste(literal.into()),
        Path::new("/no-filesystem-needed/project"),
        &fake,
    )
    .unwrap();
    fake.outcomes
        .borrow_mut()
        .push_back(Err("question expired".into()));
    key(&mut app, &fake, KeyCode::Enter);
    assert_eq!(app.composer, literal);
    assert!(app.notice.contains("Draft retained"));
    assert!(app.runner.is_none());
    render(&mut app, "Supply correctness evidence");
    fake.outcomes.borrow_mut().push_back(Ok(Submission::Saved {
        continuation: Some(ReviewerContinuation {
            checkpoint: "saved-checkpoint".into(),
            job: child.job.clone(),
        }),
    }));
    key(&mut app, &fake, KeyCode::Enter);
    assert!(app.composer.is_empty());
    assert!(app.runner.is_some());
    assert_eq!(
        app.drafts
            .get(&(
                Some(session.id.clone()),
                Some(session.active_branch.clone()),
                compose::Mode::Step
            ))
            .map(String::as_str),
        Some("main step draft")
    );
    let commands = fake.commands.borrow();
    assert_eq!(commands.len(), 3);
    for command in &commands[..2] {
        assert!(
            matches!(command, Command::ChildMessage { target, child: actual, text } if *target == Target::from(&session) && *actual == ConversationTarget::from(&child) && text == literal)
        );
    }
    assert!(
        matches!(&commands[2], Command::ContinueReviewer { target, checkpoint, job } if *target == Target::from(&session) && checkpoint == "saved-checkpoint" && job == &child.job)
    );
    assert_eq!(
        fake.workers.borrow().len(),
        1,
        "A channel endpoint only; no native thread starts"
    );
    for (target, query) in fake.queries.borrow().iter() {
        assert!(
            fake.values
                .borrow()
                .iter()
                .any(|(scope, key, _)| scope == target && key == query),
            "Unconfigured read: {query:?}"
        );
    }
}

#[test]
fn historical_inspector_formats_scope_without_rewriting_question_or_diagnostic_content() {
    let (fake, _, _) = fixture();
    let values = fake.values.borrow();
    let Value::ReviewerInspection(Some(snapshot)) = &values
        .iter()
        .find(|(_, query, _)| *query == Query::ReviewerInspection)
        .unwrap()
        .2
    else {
        panic!("inspector")
    };
    let mut snapshot = snapshot.clone();
    let literal = "Saved group · retry requires idle ownership and unchanged context\n[r] Reply to this child · literal text, not tool permission.";
    snapshot.jobs[0]
        .agent
        .as_mut()
        .unwrap()
        .question
        .as_mut()
        .unwrap()
        .text = literal.into();
    snapshot.current = false;
    let text = snapshot.display(0, true);
    assert!(text.contains(literal));
    assert!(text.contains("Retained group · read-only"));
    assert!(text.ends_with("Historical question · read-only\n"));
    assert!(fake.commands.borrow().is_empty());
}
