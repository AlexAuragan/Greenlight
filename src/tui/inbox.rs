//! Pending requests projected from current host state; opening never decides.
use super::*;

#[derive(Clone)]
pub(super) enum Target {
    Question {
        child: String,
        attempt: Option<String>,
        question: String,
    },
    Child {
        child: String,
        attempt: Option<String>,
    },
    Live(uuid::Uuid),
    Attention,
    Clarification(i64),
    Unavailable,
}
#[derive(Clone)]
pub(super) struct Item {
    pub id: String,
    pub session: String,
    pub branch: String,
    pub title: String,
    pub body: String,
    pub target: Target,
}
#[derive(Default)]
pub(super) struct Inbox {
    pub rows: Vec<Item>,
    pub selected: Option<String>,
    pub project: bool,
    generation: Option<String>,
    pub note: String,
    pub incomplete: bool,
}
impl Inbox {
    pub fn pending_count(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| !matches!(row.target, Target::Unavailable))
            .count()
    }
    pub fn availability_unknown(&self) -> bool {
        self.incomplete
            || self
                .rows
                .iter()
                .any(|row| matches!(row.target, Target::Unavailable))
            || self.note.contains("unavailable")
            || self.note.contains("unknown")
    }
    pub fn index(&self) -> Option<usize> {
        self.selected
            .as_ref()
            .and_then(|id| self.rows.iter().position(|row| &row.id == id))
    }
    pub fn item(&self) -> Option<&Item> {
        self.index().and_then(|i| self.rows.get(i))
    }
}
impl App {
    pub(super) fn refresh_inbox(
        &mut self,
        application: &dyn crate::application::Application,
        force: bool,
    ) -> Result<()> {
        self.load_inbox(application, force)
    }
    pub(super) fn load_inbox(
        &mut self,
        application: &dyn crate::application::Application,
        force: bool,
    ) -> Result<()> {
        let session = self.session().cloned();
        let live = self
            .approval
            .iter()
            .chain(self.approval_queue.iter())
            .filter(|p| p.live.is_pending())
            .cloned()
            .collect::<Vec<_>>();
        let generation = match application.generation() {
            Ok(generation) => generation,
            Err(error) => {
                self.inbox.incomplete = true;
                self.inbox.generation = None;
                return Err(error);
            }
        };
        let key = format!(
            "{:?}:{:?}:{}:{:?}",
            generation,
            session.as_ref().map(|s| (&s.id, &s.active_branch)),
            self.inbox.project,
            live.iter().map(|p| p.request_id).collect::<Vec<_>>()
        );
        if !force && self.inbox.generation.as_ref() == Some(&key) {
            return Ok(());
        }
        // A failed refresh must never leave the old count looking complete.
        self.inbox.incomplete = true;
        self.inbox.generation = None;
        let previous = self.inbox.selected.clone();
        let mut rows = Vec::new();
        let mut sessions = if self.inbox.project {
            application.sessions()?.sessions
        } else {
            session.into_iter().collect()
        };
        self.inbox.incomplete = sessions.len() > 128;
        self.inbox.note = if self.inbox.incomplete {
            "Project scope limited to 128 sessions; pending count is partial. Open an older session to inspect its requests.".into()
        } else {
            String::new()
        };
        sessions.truncate(128);
        for s in sessions {
            let mut add = |id: String, title: String, body: String, target: Target| {
                rows.push(Item {
                    id: format!("{}:{}:{id}", s.id, s.active_branch),
                    session: s.id.clone(),
                    branch: s.active_branch.clone(),
                    title: format!("{} · {title}", s.goal),
                    body,
                    target,
                })
            };
            let scope = crate::application::Target::from(&s);
            let execution = application
                .query(&scope, crate::application::Query::ExecutionState)
                .and_then(|snapshot| snapshot.unpack(&scope))
                .and_then(|(_, value)| match value {
                    crate::application::Value::ExecutionState(execution) => Ok(execution),
                    _ => bail!("Unexpected application execution snapshot"),
                });
            let execution = match execution {
                Ok(execution) => execution,
                Err(error) => {
                    add(
                        "execution-unavailable".into(),
                        "Execution status unavailable".into(),
                        format!("{error:#}"),
                        Target::Unavailable,
                    );
                    continue;
                }
            };
            if execution == crate::session_execution::ExecutionState::Live
                && self
                    .runner
                    .as_ref()
                    .and_then(|runner| runner.session_id.as_deref())
                    != Some(s.id.as_str())
            {
                add("remote-decisions".into(),"Another process owns live decisions".into(),"Saved requests appear below. Live tool permissions belong to the owning TUI/CLI and cannot be reconstructed here; their count is unknown.".into(),Target::Unavailable);
            }
            let history = match Self::read_history(application, &s) {
                Ok(crate::application::HistoryView::Complete(history)) => history,
                Ok(crate::application::HistoryView::Preview { reason, .. }) => {
                    add(
                        "unavailable".into(),
                        "Requests unavailable".into(),
                        reason,
                        Target::Unavailable,
                    );
                    continue;
                }
                Err(error) => {
                    add(
                        "unavailable".into(),
                        "Requests unavailable".into(),
                        format!("{error:#}"),
                        Target::Unavailable,
                    );
                    continue;
                }
            };
            let prompts = live
                .iter()
                .filter(|p| {
                    p.origin
                        .as_ref()
                        .map(|o| o.session.as_str())
                        .or_else(|| p.review.as_ref().map(|r| r.session.as_str()))
                        .or_else(|| self.runner.as_ref().and_then(|r| r.session_id.as_deref()))
                        == Some(s.id.as_str())
                })
                .collect::<Vec<_>>();
            for prompt in &prompts {
                let kind = match prompt.mode {
                    ApprovalMode::Human => "Human decision",
                    ApprovalMode::ProviderRetry => "Provider retry / stop",
                    _ => "Tool permission",
                };
                add(
                    prompt.request_id.to_string(),
                    kind.into(),
                    prompt.content.clone(),
                    Target::Live(prompt.request_id),
                );
            }
            let mut child_waits = false;
            use crate::application::{Query, Target as Scope, Value};
            let scope = Scope::from(&s);
            let reviewers = application
                .query(&scope, Query::Reviewers)
                .and_then(|snapshot| snapshot.unpack(&scope))
                .and_then(|(_, value)| {
                    let Value::Reviewers(reviewers) = value else {
                        bail!("Unexpected application Inbox reviewer snapshot");
                    };
                    Ok(reviewers)
                });
            match reviewers {
                Ok(Some(snapshot)) if snapshot.current => {
                    child_waits = snapshot.jobs.iter().any(|job| !job.report_saved);
                    for job in &snapshot.jobs {
                        let state = &job.status;
                        let live_child = prompts.iter().any(|p| {
                            p.origin.as_ref().and_then(|o| o.child.as_deref())
                                == Some(job.target.job.as_str())
                        });
                        if let Some(q) = job.target.question.as_ref() {
                            add(
                                q.id.clone(),
                                format!("{} agent · answer needed", job.target.job),
                                q.text.clone(),
                                Target::Question {
                                    child: job.target.job.clone(),
                                    attempt: job.target.attempt.clone(),
                                    question: q.id.clone(),
                                },
                            );
                        } else if !job.report_saved && !live_child && job.needs_input {
                            add(
                                format!("child:{}:{}", job.target.checkpoint, job.target.job),
                                format!("{} agent · {state}", job.target.job),
                                job.error.clone().unwrap_or_else(|| {
                                    format!(
                                        "{} agent · {state} · Enter opens its conversation",
                                        job.target.job
                                    )
                                }),
                                Target::Child {
                                    child: job.target.job.clone(),
                                    attempt: job.target.attempt.clone(),
                                },
                            );
                        }
                    }
                }
                Ok(_) => {}
                Err(error) => add(
                    "children-unavailable".into(),
                    "Child status unavailable".into(),
                    format!("{error:#}"),
                    Target::Unavailable,
                ),
            }
            match application
                .query(&scope, crate::application::Query::ManagerClarifications)
                .and_then(|snapshot| snapshot.unpack(&scope))
            {
                Ok((_, crate::application::Value::ManagerClarifications(requests))) => {
                    for request in requests.into_iter().filter(|request| !request.answered) {
                        add(
                            format!("clarify:{}", request.event),
                            "Manager clarification".into(),
                            request.content,
                            Target::Clarification(request.event),
                        );
                    }
                }
                Ok(_) => add(
                    "clarifications-unavailable".into(),
                    "Manager requests unavailable".into(),
                    "Unexpected manager clarification response".into(),
                    Target::Unavailable,
                ),
                Err(error) => add(
                    "clarifications-unavailable".into(),
                    "Manager requests unavailable".into(),
                    format!("{error:#}"),
                    Target::Unavailable,
                ),
            }
            if let Ok(workspace) = Self::read_workspace(application, &s) {
                if let Some(state) = attention::project(&s, &workspace, &history, false, &[]) {
                    if !(child_waits && state.kind == attention::Kind::Blocked)
                        && state.kind != attention::Kind::ChildInput
                        && state.kind != attention::Kind::Observing
                        && !(state.kind == attention::Kind::Provider
                            && prompts
                                .iter()
                                .any(|p| p.mode == ApprovalMode::ProviderRetry))
                    {
                        add(
                            format!("attention:{:?}:{:?}", state.kind, state.evidence),
                            state.title,
                            state.reason,
                            Target::Attention,
                        );
                    }
                }
            }
        }
        self.inbox.rows = rows;
        self.inbox.selected = previous.filter(|id| self.inbox.rows.iter().any(|row| &row.id == id));
        if force && self.inbox.selected.is_none() {
            self.inbox.selected = self.inbox.rows.first().map(|row| row.id.clone());
        }
        // Retry transient read failures even when no database commit changes the key.
        self.inbox.generation = if self
            .inbox
            .rows
            .iter()
            .any(|row| matches!(row.target, Target::Unavailable))
        {
            None
        } else {
            Some(key)
        };
        Ok(())
    }
    pub(super) fn open_inbox_item(
        &mut self,
        root: &Path,
        application: &dyn crate::application::Application,
    ) -> Result<bool> {
        let row = self
            .inbox
            .item()
            .cloned()
            .context("Select a pending request")?;
        self.refresh_inbox(application, false)?;
        if !self.inbox.rows.iter().any(|item| item.id == row.id) {
            bail!("Request expired or changed; choose another entry");
        }
        let session = Self::read_session(
            application,
            &crate::application::Target {
                session: row.session.clone(),
                branch: row.branch.clone(),
            },
        )?;
        if session.active_branch != row.branch {
            bail!("Request branch changed; refresh Inbox");
        }
        self.details.close();
        self.clear_diagnostic();
        self.context_detail = None;
        self.artifact_browser = None;
        self.close_navigator();
        self.requested_session = Some(session.id.clone());
        self.refresh(application)?;
        self.clear_diagnostic();
        match row.target {
            Target::Question {
                child,
                attempt,
                question,
            } => {
                let crate::application::Value::InboxChild(opened) = Self::read_inspection(
                    application,
                    &session,
                    crate::application::Query::InboxChild {
                        job: child,
                        attempt,
                        question: Some(question),
                    },
                )?
                else {
                    bail!("Unexpected Inbox child response");
                };
                self.details.reviewers = Some(opened.snapshot);
                self.details.reviewer_index = opened.index;
                self.location.chat_return =
                    Some((location::Tab::Inbox, Some(details::Page::Inbox), None));
                return self.activate(shell::Action::ReplyChild, root, application);
            }
            Target::Child { child, attempt } => {
                let crate::application::Value::InboxChild(opened) = Self::read_inspection(
                    application,
                    &session,
                    crate::application::Query::InboxChild {
                        job: child,
                        attempt,
                        question: None,
                    },
                )?
                else {
                    bail!("Unexpected Inbox child response");
                };
                self.open_run_details(details::Page::Reviewers, application);
                self.details.reviewers = Some(opened.snapshot);
                self.details.reviewer_index = opened.index;
                self.location.chat_return =
                    Some((location::Tab::Inbox, Some(details::Page::Inbox), None));
                return self.activate(shell::Action::OpenReviewer, root, application);
            }
            Target::Live(id) => {
                if !self
                    .approval
                    .as_ref()
                    .is_some_and(|p| p.request_id == id && p.live.is_pending())
                {
                    let index = self
                        .approval_queue
                        .iter()
                        .position(|p| p.request_id == id && p.live.is_pending())
                        .context("Decision request expired; no answer sent")?;
                    let selected = self.approval_queue.remove(index).unwrap();
                    if let Some(old) = self.approval.take().filter(|p| p.live.is_pending()) {
                        self.approval_queue.push_front(old);
                    }
                    self.approval = Some(selected);
                    self.checkpoint = Default::default();
                    self.shell.request_epoch += 1;
                }
                self.approval_hidden = false;
                self.focus = self.main_focus();
                self.detail_scroll = 0;
            }
            Target::Attention => {
                self.blocker_card = true;
                self.inspect_attention();
            }
            Target::Clarification(id) => {
                self.progress.raw = true;
                self.show_all = true;
                self.refresh(application)?;
                self.event_index = self
                    .events
                    .iter()
                    .position(|e| e.id == id)
                    .context("Clarification record unavailable")?;
                return self.activate(shell::Action::ReplyClarification, root, application);
            }
            Target::Unavailable => {
                self.context_detail = Some(row.body);
            }
        }
        Ok(false)
    }
}
pub(super) fn draw(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let rows = Layout::vertical([Constraint::Length(0), Constraint::Min(1)]).split(area);
    if app.inbox.rows.is_empty() {
        frame.render_widget(
            Paragraph::new("No pending requests in this scope. [p] changes scope; [R] refreshes."),
            rows[1],
        );
        return;
    }
    let items = app
        .inbox
        .rows
        .iter()
        .map(|row| {
            ListItem::new(vec![
                Line::styled(
                    super::safe_display(&row.title),
                    Style::default()
                        .fg(theme::ATTENTION)
                        .add_modifier(Modifier::BOLD),
                ),
                Line::styled(
                    super::view::fit(
                        &inline_display(&row.body),
                        rows[1].width.saturating_sub(3) as usize,
                    ),
                    Style::default().fg(theme::TEXT),
                ),
            ])
        })
        .collect::<Vec<_>>();
    let mut state = ListState::default().with_selected(app.inbox.index());
    frame.render_stateful_widget(
        List::new(items)
            .highlight_symbol("› ")
            .highlight_style(Style::default().fg(theme::FOCUS).bg(theme::PANEL)),
        rows[1],
        &mut state,
    );
    for (index, _) in app
        .inbox
        .rows
        .iter()
        .enumerate()
        .skip(state.offset())
        .take(rows[1].height as usize / 2)
    {
        let y = rows[1].y + (index - state.offset()) as u16 * 2;
        app.shell.hit(
            ratatui::layout::Rect::new(rows[1].x, y, rows[1].width, 2),
            shell::Action::InboxRow(index),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn clarification(store: &Store, session: &Session) -> i64 {
        let reply = crate::manager::Reply {
            decision: crate::manager::Decision::Clarify {
                schema_version: 1,
                message_id: "m".into(),
                snapshot_id: "s".into(),
                content: "Which target?".into(),
                citations: vec![],
            },
            status: "clarification".into(),
            snapshot_changed: false,
            captured_at: "recorded".into(),
            sources: vec![],
        };
        store
            .event(
                session,
                None,
                "manager.result",
                &serde_json::to_string(&reply).unwrap(),
            )
            .unwrap()
    }
    #[test]
    fn inbox_scope_resolution_and_selection_are_identity_based_and_read_only() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let a = store.create("demo", "A", "work").unwrap();
        let b = store.create("demo", "B", "work").unwrap();
        let question = clarification(&store, &a);
        clarification(&store, &b);
        let mut app = App::new(Some(&a.id));
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        app.refresh_inbox(&crate::application::LiveApplication::new(&store), true)
            .unwrap();
        assert_eq!(app.inbox.pending_count(), 1);
        assert_eq!(app.inbox.item().unwrap().session, a.id);
        let selected = app.inbox.selected.clone();
        app.inbox.project = true;
        app.refresh_inbox(&crate::application::LiveApplication::new(&store), false)
            .unwrap();
        assert_eq!(app.inbox.pending_count(), 2);
        assert_eq!(app.inbox.selected, selected);
        let before = store.history(&a).unwrap();
        app.open_run_details(
            details::Page::Inbox,
            &crate::application::LiveApplication::new(&store),
        );
        app.refresh_run_details(&crate::application::LiveApplication::new(&store));
        for (w, h) in [(80, 24), (120, 40)] {
            crate::tui::presentation_tests::screen(&mut app, w, h, "inbox-project");
        }
        assert_eq!(store.history(&a).unwrap(), before);
        store.event(&a, None, "manager.message", &serde_json::json!({"message_id":"answer", "text":"A", "clarification_thread":[{"question_event":question}]}).to_string()).unwrap();
        app.refresh_inbox(&crate::application::LiveApplication::new(&store), false)
            .unwrap();
        assert_eq!(app.inbox.pending_count(), 1);
        assert!(
            app.inbox.item().is_none(),
            "expired selection must not retarget sibling"
        );
        assert!(app
            .open_inbox_item(
                root.path(),
                &crate::application::LiveApplication::new(&store)
            )
            .is_err());
        assert!(app.runner.is_none() && app.manager_job.is_none());
    }
    #[test]
    fn queued_live_decisions_open_by_identity_and_expiry_cannot_retarget() {
        let (root, store, session, mut app, received, _owner) =
            crate::tui::checkpoint::tests::fixture();
        app.approval.as_mut().unwrap().mode = ApprovalMode::Tool;
        app.approval.as_mut().unwrap().review = None;
        let first = app.approval.as_ref().unwrap().request_id;
        let (_answers, receiver) = std::sync::mpsc::channel();
        let router = crate::approval_prompt::Router::new(receiver);
        let second = uuid::Uuid::new_v4();
        let pending = router.register(second, ApprovalMode::Tool, None).unwrap();
        let mut prompt = app.approval.as_ref().unwrap().clone();
        prompt.request_id = second;
        prompt.live = pending.live.clone();
        app.approval_queue.push_back(prompt);
        app.dismiss_permission();
        app.activate(
            shell::Action::Inbox,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert_eq!(
            app.inbox
                .rows
                .iter()
                .filter(|r| matches!(r.target, Target::Live(_)))
                .count(),
            2
        );
        app.inbox.selected = app
            .inbox
            .rows
            .iter()
            .find(|r| matches!(r.target,Target::Live(id) if id == second))
            .map(|r| r.id.clone());
        let before = store.history(&session).unwrap();
        app.open_inbox_item(
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert_eq!(app.approval.as_ref().unwrap().request_id, second);
        assert_eq!(app.approval_queue.front().unwrap().request_id, first);
        assert!(received.try_recv().is_err());
        assert!(pending.receiver.try_recv().is_err());
        assert_eq!(store.history(&session).unwrap(), before);
        app.dismiss_permission();
        drop(pending);
        app.refresh_inbox(&crate::application::LiveApplication::new(&store), false)
            .unwrap();
        assert!(app
            .inbox
            .rows
            .iter()
            .all(|r| !matches!(r.target,Target::Live(id) if id == second)));
        assert!(app.inbox.item().is_none());
        assert!(app
            .open_inbox_item(
                root.path(),
                &crate::application::LiveApplication::new(&store)
            )
            .is_err());
        assert!(received.try_recv().is_err());
    }
    #[test]
    fn another_process_has_explicit_unknown_live_decisions_not_zero() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let s = store.create("demo", "A", "work").unwrap();
        let owner = store.claim_execution(&s.id, None).unwrap();
        let mut app = App::new(Some(&s.id));
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        assert!(app.inbox.availability_unknown());
        assert!(app
            .inbox
            .rows
            .iter()
            .any(|r| matches!(r.target, Target::Unavailable)));
        store.finish_execution(&s.id, &owner, None).unwrap();
    }
    #[test]
    fn limited_project_inbox_marks_its_count_partial_and_session_scope_can_reach_older_requests() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let oldest = store
            .create("demo", "Old unanswered request", "work")
            .unwrap();
        clarification(&store, &oldest);
        let mut newest = oldest.clone();
        for index in 0..128 {
            newest = store
                .create("demo", &format!("New session {index}"), "work")
                .unwrap();
        }
        clarification(&store, &newest);
        let application = crate::application::LiveApplication::new(&store);
        let mut app = App::new(Some(&oldest.id));
        app.refresh(&application).unwrap();
        app.inbox.project = true;
        app.refresh_inbox(&application, true).unwrap();
        assert_eq!(app.inbox.pending_count(), 1);
        assert!(app.inbox.incomplete && app.inbox.availability_unknown());
        assert!(app.inbox.note.contains("pending count is partial"));
        assert!(app.inbox.rows.iter().all(|row| row.session != oldest.id));
        let rendered =
            crate::tui::presentation_tests::screen(&mut app, 120, 32, "inbox-limited-partial");
        let text = rendered
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(text.contains("1+?"));
        app.inbox.project = false;
        app.refresh_inbox(&application, true).unwrap();
        assert!(!app.inbox.incomplete && !app.inbox.availability_unknown());
        assert_eq!(app.inbox.pending_count(), 1);
        assert_eq!(app.inbox.item().unwrap().session, oldest.id);
        assert!(app.runner.is_none() && app.manager_job.is_none());
    }

    #[test]
    fn one_session_read_failure_preserves_healthy_requests_and_retries_without_a_commit() {
        use crate::application::{
            fixture::FakeApplication, HistoryView, Query, SessionCatalog, Target as Scope, Value,
        };
        for fail_execution in [true, false] {
            let fake = FakeApplication::default();
            let bad = Session {
                id: "bad".into(),
                active_branch: "branch-bad".into(),
                workflow: "demo".into(),
                goal: "Unavailable owner".into(),
                current_step: "work".into(),
                status: "ready".into(),
            };
            let good = Session {
                id: "good".into(),
                active_branch: "branch-good".into(),
                goal: "Healthy question".into(),
                ..bad.clone()
            };
            for _ in 0..2 {
                fake.catalogs.borrow_mut().push_back(Ok(SessionCatalog {
                    sessions: vec![bad.clone(), good.clone()],
                    activity: Default::default(),
                }));
            }
            for session in [&bad, &good] {
                let values = [
                    (
                        Query::ExecutionState,
                        Value::ExecutionState(crate::session_execution::ExecutionState::Idle),
                    ),
                    (
                        Query::History,
                        Value::History(HistoryView::Complete(Vec::new().into())),
                    ),
                    (Query::Reviewers, Value::Reviewers(None)),
                    (
                        Query::ManagerClarifications,
                        Value::ManagerClarifications(if session.id == good.id {
                            vec![crate::manager::Clarification {
                                event: 42,
                                content: "Which target?".into(),
                                automatic: false,
                                answered: false,
                            }]
                        } else {
                            vec![]
                        }),
                    ),
                    (
                        Query::Workspace,
                        Value::Workspace(Box::new(crate::workspace_view::SessionWorkspace {
                            goal: session.goal.clone(),
                            steps: vec![],
                            attempt: None,
                            attempt_number: 1,
                            next_attempt: false,
                            objective: "Observe".into(),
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
                fake.values.borrow_mut().extend(
                    values
                        .into_iter()
                        .map(|(query, value)| (Scope::from(session), query, value)),
                );
            }
            if fail_execution {
                fake.responses
                    .borrow_mut()
                    .push_back(Err("owner status unavailable".into()));
            } else {
                fake.values
                    .borrow_mut()
                    .iter_mut()
                    .find(|(target, query, _)| {
                        *target == Scope::from(&bad) && *query == Query::ManagerClarifications
                    })
                    .unwrap()
                    .2 = Value::ExecutionState(crate::session_execution::ExecutionState::Idle);
            }
            let mut app = App::new(Some(&bad.id));
            app.sessions = vec![bad.clone(), good.clone()];
            app.inbox.project = true;
            app.refresh_inbox(&fake, true).unwrap();
            assert_eq!(app.inbox.pending_count(), 1);
            assert!(app.inbox.availability_unknown());
            assert!(app.inbox.rows.iter().any(
                |row| row.session == good.id && matches!(row.target, Target::Clarification(42))
            ));
            let unavailable = app
                .inbox
                .rows
                .iter()
                .find(|row| matches!(row.target, Target::Unavailable))
                .unwrap()
                .id
                .clone();
            app.inbox.selected = Some(unavailable);
            fake.values
                .borrow_mut()
                .iter_mut()
                .find(|(target, query, _)| {
                    *target == Scope::from(&bad) && *query == Query::ManagerClarifications
                })
                .unwrap()
                .2 = Value::ManagerClarifications(vec![]);
            // Same generation: a transient failure must not be cached indefinitely.
            app.refresh_inbox(&fake, false).unwrap();
            assert_eq!(app.inbox.pending_count(), 1);
            assert!(!app.inbox.availability_unknown());
            assert!(
                app.inbox.item().is_none(),
                "An expired row must not retarget a healthy request"
            );
            assert!(fake.commands.borrow().is_empty() && fake.workers.borrow().is_empty());
            // A forced catalog failure must also invalidate the old generation key.
            fake.catalogs
                .borrow_mut()
                .push_back(Err("catalog unavailable".into()));
            assert!(app.refresh_inbox(&fake, true).is_err());
            assert!(app.inbox.availability_unknown());
            assert_eq!(app.inbox.pending_count(), 1);
            fake.catalogs.borrow_mut().push_back(Ok(SessionCatalog {
                sessions: vec![bad.clone(), good.clone()],
                activity: Default::default(),
            }));
            app.refresh_inbox(&fake, false).unwrap();
            assert!(!app.inbox.availability_unknown());
            assert_eq!(app.inbox.pending_count(), 1);
        }
    }
}
