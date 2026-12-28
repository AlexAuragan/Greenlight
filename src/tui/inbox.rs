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
    pub next: Option<crate::application::PendingCursor>,
    pub cursors: Vec<crate::application::PendingCursor>,
    scope: Option<crate::application::Target>,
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
        let scope = (!self.inbox.project)
            .then(|| session.as_ref().map(crate::application::Target::from))
            .flatten();
        if self.inbox.scope != scope {
            self.inbox.cursors.clear();
        }
        let key = format!(
            "{:?}:{:?}:{}:{:?}:{:?}",
            generation,
            session.as_ref().map(|s| (&s.id, &s.active_branch)),
            self.inbox.project,
            live.iter().map(|p| p.request_id).collect::<Vec<_>>(),
            self.inbox.cursors.last()
        );
        if !force && self.inbox.generation.as_ref() == Some(&key) {
            return Ok(());
        }
        // A failed refresh must never leave the old count looking complete.
        self.inbox.incomplete = true;
        self.inbox.generation = None;
        let previous = self.inbox.selected.clone();
        let page = if self.inbox.project || scope.is_some() {
            application.pending_interactions(scope.as_ref(), self.inbox.cursors.last())?
        } else {
            crate::application::PendingPage {
                rows: vec![],
                next: None,
                revision: generation,
                scanned: 0,
                incomplete: false,
                covers_scope: true,
            }
        };
        self.inbox.scope = scope;
        let retry_needed = page.incomplete || page.revision != generation;
        self.inbox.next = page.next;
        self.inbox.incomplete = page.incomplete || !page.covers_scope;
        self.inbox.note = if self.inbox.project {
            format!("Page {} · {} sessions inspected · {}. [>] next page · [<] previous · [R] start over",
                self.inbox.cursors.len()+1, page.scanned,
                if self.inbox.incomplete {"pending count is partial"} else {"all sessions inspected"})
        } else if self.inbox.incomplete || !self.inbox.cursors.is_empty() {
            format!(
                "Request page {} · count is partial. [>] next · [<] previous · [R] start over",
                self.inbox.cursors.len() + 1
            )
        } else {
            String::new()
        };
        let mut rows = Vec::new();
        for row in page.rows {
            use crate::application::PendingTarget as Pending;
            let own = self
                .runner
                .as_ref()
                .and_then(|runner| runner.session_id.as_deref())
                == Some(row.session.as_str());
            let child_live = |child: &str| {
                live.iter().any(|prompt| {
                    prompt.origin.as_ref().is_some_and(|origin| {
                        origin.session == row.session && origin.child.as_deref() == Some(child)
                    })
                })
            };
            let target = match row.target {
                Pending::Question {
                    child,
                    attempt,
                    question,
                } => Target::Question {
                    child,
                    attempt,
                    question,
                },
                Pending::Child { child, .. } if child_live(&child) => continue,
                Pending::Child { child, attempt } => Target::Child { child, attempt },
                Pending::Attention {
                    kind: crate::attention_state::Kind::Provider,
                } if live.iter().any(|prompt| {
                    prompt.mode == ApprovalMode::ProviderRetry
                        && prompt
                            .origin
                            .as_ref()
                            .map(|origin| origin.session.as_str())
                            .or_else(|| {
                                self.runner
                                    .as_ref()
                                    .and_then(|runner| runner.session_id.as_deref())
                            })
                            == Some(row.session.as_str())
                }) =>
                {
                    continue
                }
                Pending::Attention { .. } => Target::Attention,
                Pending::Clarification(event) => Target::Clarification(event),
                Pending::LiveOwner if own => continue,
                Pending::LiveOwner | Pending::Unavailable => Target::Unavailable,
            };
            rows.push(Item {
                id: row.id,
                session: row.session,
                branch: row.branch,
                title: row.title,
                body: row.body,
                target,
            });
        }
        // Reply channels are process-local and never reconstructed from persisted rows.
        // Keep local prompts reachable even when their session lies on another page.
        for prompt in &live {
            let id = prompt
                .origin
                .as_ref()
                .map(|origin| origin.session.as_str())
                .or_else(|| prompt.review.as_ref().map(|review| review.session.as_str()))
                .or_else(|| {
                    self.runner
                        .as_ref()
                        .and_then(|runner| runner.session_id.as_deref())
                });
            let Some(id) = id else { continue };
            if !self.inbox.project && session.as_ref().is_none_or(|session| session.id != id) {
                continue;
            }
            let owner = self
                .sessions
                .iter()
                .find(|session| session.id == id)
                .cloned()
                .map(Ok)
                .unwrap_or_else(|| application.lookup_session(id))?;
            let kind = match prompt.mode {
                ApprovalMode::Human => "Human decision",
                ApprovalMode::ProviderRetry => "Provider retry / stop",
                _ => "Tool permission",
            };
            rows.push(Item {
                id: format!("{}:{}:{}", owner.id, owner.active_branch, prompt.request_id),
                session: owner.id,
                branch: owner.active_branch,
                title: format!("{} · {kind}", owner.goal),
                body: prompt.content.clone(),
                target: Target::Live(prompt.request_id),
            });
        }
        self.inbox.rows = rows;
        self.inbox.selected = previous.filter(|id| self.inbox.rows.iter().any(|row| &row.id == id));
        if force && self.inbox.selected.is_none() {
            self.inbox.selected = self.inbox.rows.first().map(|row| row.id.clone());
        }
        // Retry transient read failures even when no database commit changes the key.
        self.inbox.generation = if retry_needed
            || self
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
    let rows = Layout::vertical([Constraint::Length(2), Constraint::Min(1)]).split(area);
    frame.render_widget(
        Paragraph::new(app.inbox.note.as_str()).style(Style::default().fg(theme::MUTED)),
        rows[0],
    );
    if app.inbox.rows.is_empty() {
        frame.render_widget(
            Paragraph::new(if app.inbox.availability_unknown() { "No requests loaded on this page. More sessions or unavailable records remain; use Next page or Refresh." } else { "No pending requests in this scope. [p] changes scope; [R] refreshes." }),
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
    fn project_paging_reaches_old_requests_and_does_not_retarget_selection() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let old = store.create("demo", "Old question", "work").unwrap();
        clarification(&store, &old);
        let mut newest = old.clone();
        for n in 0..128 {
            newest = store.create("demo", &format!("Quiet {n}"), "work").unwrap();
        }
        clarification(&store, &newest);
        let application = crate::application::LiveApplication::new(&store);
        let mut app = App::new(Some(&old.id));
        app.refresh(&application).unwrap();
        app.inbox.project = true;
        app.refresh_inbox(&application, true).unwrap();
        app.open_run_details(details::Page::Inbox, &application);
        assert_eq!(app.inbox.pending_count(), 1);
        assert!(app.inbox.availability_unknown());
        assert_eq!(app.inbox.item().unwrap().session, newest.id);
        app.activate(shell::Action::InboxNext, root.path(), &application)
            .unwrap();
        assert_eq!(app.inbox.pending_count(), 0);
        assert!(app.inbox.item().is_none());
        assert!(app.inbox.availability_unknown());
        let rendered =
            crate::tui::presentation_tests::screen(&mut app, 120, 32, "inbox-paged-empty");
        let text = rendered
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(text.contains("0+?") && text.contains("No requests loaded on this page"));
        app.activate(shell::Action::InboxNext, root.path(), &application)
            .unwrap();
        assert_eq!(app.inbox.item().unwrap().session, old.id);
        assert!(app.inbox.next.is_none());
        let selected = app.inbox.selected.clone();
        store
            .event(&newest, None, "tool.output", "newer session activity")
            .unwrap();
        app.refresh_inbox(&application, false).unwrap();
        assert_eq!(app.inbox.cursors.len(), 2);
        assert_eq!(
            app.inbox.selected, selected,
            "New activity cannot retarget or reset an older page"
        );
        assert!(
            app.inbox.availability_unknown(),
            "Last page is still not the total"
        );
        assert!(!app.footer_actions().contains(&shell::Action::InboxNext));
        app.activate(shell::Action::InboxPrevious, root.path(), &application)
            .unwrap();
        assert!(app.inbox.item().is_none());
        app.activate(shell::Action::RefreshInbox, root.path(), &application)
            .unwrap();
        assert!(app.inbox.cursors.is_empty());
        assert_eq!(app.inbox.item().unwrap().session, newest.id);
        assert!(app.runner.is_none() && app.manager_job.is_none());
    }
    #[test]
    fn failed_inventory_retries_at_same_generation_without_retarget_or_other_queries() {
        use crate::application::{
            fixture::FakeApplication, PendingInteraction, PendingPage, PendingTarget,
        };
        let fake = FakeApplication::default();
        let healthy = PendingInteraction {
            id: "good-question".into(),
            session: "good".into(),
            branch: "branch".into(),
            title: "Which target?".into(),
            body: "Question".into(),
            target: PendingTarget::Clarification(42),
        };
        let unavailable = PendingInteraction {
            id: "unavailable".into(),
            session: "bad".into(),
            target: PendingTarget::Unavailable,
            ..healthy.clone()
        };
        fake.pending_pages.borrow_mut().extend([
            Ok(PendingPage {
                rows: vec![unavailable, healthy.clone()],
                next: None,
                revision: (0, 0),
                scanned: 2,
                incomplete: true,
                covers_scope: true,
            }),
            Ok(PendingPage {
                rows: vec![healthy.clone()],
                next: None,
                revision: (0, 0),
                scanned: 2,
                incomplete: false,
                covers_scope: true,
            }),
            Err("inventory unavailable".into()),
            Ok(PendingPage {
                rows: vec![healthy],
                next: None,
                revision: (0, 0),
                scanned: 2,
                incomplete: false,
                covers_scope: true,
            }),
        ]);
        let mut app = App::new(None);
        app.inbox.project = true;
        app.refresh_inbox(&fake, true).unwrap();
        assert_eq!(app.inbox.pending_count(), 1);
        assert!(app.inbox.availability_unknown());
        assert_eq!(app.inbox.selected.as_deref(), Some("unavailable"));
        app.refresh_inbox(&fake, false).unwrap();
        assert!(!app.inbox.availability_unknown());
        assert!(app.inbox.item().is_none());
        assert!(app.refresh_inbox(&fake, true).is_err());
        assert!(app.inbox.availability_unknown());
        app.refresh_inbox(&fake, false).unwrap();
        assert!(!app.inbox.availability_unknown());
        assert!(app.inbox.item().is_none());
        assert_eq!(fake.pending_reads.borrow().len(), 4);
        assert!(
            fake.queries.borrow().is_empty()
                && fake.commands.borrow().is_empty()
                && fake.workers.borrow().is_empty()
        );
    }
}
