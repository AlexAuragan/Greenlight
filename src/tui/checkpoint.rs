//! Human decisions have typed provenance; document readers never accept decisions.
use super::*;
use crate::approval_prompt::{HumanReview, HumanReviewKind};
#[derive(Default)]
pub(super) struct State {
    pub index: usize,
    pub reading: bool,
    pub error: Option<String>,
    pub text: String,
}
impl App {
    pub(super) fn human_review(&self) -> Option<&HumanReview> {
        self.approval
            .as_ref()
            .filter(|p| p.mode == ApprovalMode::Human)?
            .review
            .as_ref()
    }
    pub(super) fn refresh_checkpoint(&mut self, application: &dyn crate::application::Application) {
        self.checkpoint.error = self
            .human_review()
            .map(|review| {
                use crate::application::{Query, Target, Value};
                let target = Target {
                    session: review.session.clone(),
                    branch: review.branch.clone(),
                };
                let (_, Value::HumanReviewValid) = application
                    .query(
                        &target,
                        Query::ValidateHumanReview {
                            review: Box::new(review.clone()),
                            worker_session: self
                                .runner
                                .as_ref()
                                .and_then(|worker| worker.session_id.clone()),
                        },
                    )?
                    .unpack(&target)?
                else {
                    bail!("Unexpected human-review validation response");
                };
                Ok(())
            })
            .unwrap_or(Ok(()))
            .err()
            .map(|e| format!("{e:#}"));
    }
    pub(super) fn checkpoint_open(&mut self, application: &dyn crate::application::Application) {
        if self.human_review().is_some() {
            self.refresh_checkpoint(application);
            self.checkpoint.text = self.review_document_text().unwrap_or_default();
            self.checkpoint.reading = true;
            self.detail_scroll = 0;
            self.shell.actions_focus = false;
        }
    }
    pub(super) fn checkpoint_back(&mut self, application: &dyn crate::application::Application) {
        self.checkpoint.reading = false;
        self.detail_scroll = 0;
        self.refresh_checkpoint(application);
    }
    pub(super) fn checkpoint_select(&mut self, delta: isize) {
        let len = self.human_review().map(|r| r.documents.len()).unwrap_or(0);
        self.checkpoint.index = move_index(self.checkpoint.index, delta, len);
        self.detail_scroll = 0;
    }
    pub(super) fn deliver_checked_approval(
        &mut self,
        choice: char,
        application: &dyn crate::application::Application,
    ) -> Result<()> {
        if self.human_review().is_some() {
            if self.checkpoint.reading {
                return Ok(());
            }
            self.refresh_checkpoint(application);
            if choice == 'y' && self.checkpoint.error.is_some() {
                self.notice =
                    "Approval unavailable: review the changed state; Decline remains available."
                        .into();
                return Ok(());
            }
        }
        self.deliver_approval(choice)
    }
    pub(super) fn review_document_text(&self) -> Option<String> {
        let r = self.human_review()?;
        let mut text = format!(
            "{}\nStep: {}\n\nReview question\n{}\n\n",
            title(r.kind),
            r.step,
            r.question
        );
        if let Some(error) = &self.checkpoint.error {
            text.push_str(&format!("Review unavailable\n{error}\n\n"));
        }
        if let Some(d) = r.documents.get(self.checkpoint.index) {
            text.push_str(&format!(
                "Selected document: {} · event #{}\nProduced by: {}\n\n{}",
                d.name, d.event_id, d.step, d.content
            ));
        } else {
            text.push_str("No document body recorded for this review.");
        }
        text.push_str("\n\n");
        text.push_str(match r.kind {
            HumanReviewKind::Checkpoint => "Checkpoint approval applies to the complete pinned input selection, not just this document. The engine rechecks the complete selection before recording approval.",
            HumanReviewKind::StepResult => "These are available result artifacts, not a pinned-input approval contract. The backend records verification.human for this decision.",
            HumanReviewKind::ChildCheckpoint => explanation(r.kind),
        });
        text.push_str(&format!(
            "\n\nTechnical references\nSession: {}\nBranch: {}\nAttempt: {}\n",
            r.session, r.branch, r.attempt
        ));
        Some(text)
    }
}
fn title(kind: HumanReviewKind) -> &'static str {
    match kind {
        HumanReviewKind::Checkpoint => "Human checkpoint",
        HumanReviewKind::StepResult => "Review step result",
        HumanReviewKind::ChildCheckpoint => "Child human checkpoint",
    }
}
fn explanation(kind: HumanReviewKind) -> &'static str {
    match kind {
        HumanReviewKind::Checkpoint => "Approve & continue reviews ALL pinned inputs. The engine rechecks their selection before recording approval.",
        HumanReviewKind::StepResult => "Approve records a human step-result verdict; it does not create a pinned-input approval or guarantee later success.",
        HumanReviewKind::ChildCheckpoint => "Approval applies to ALL selected child input snapshots. The engine rechecks them before saving the child transition. This grants no tool permission.",
    }
}
pub(super) fn draw(
    frame: &mut Frame,
    app: &App,
    review: &HumanReview,
    area: ratatui::layout::Rect,
) {
    if app.checkpoint.reading {
        reader::draw_document(
            frame,
            app,
            reader::Document {
                tag: format!(
                    "checkpoint:{}:{}",
                    app.shell.request_epoch, app.checkpoint.index
                ),
                source: &app.checkpoint.text,
                markdown: false,
                headers: vec![Line::styled(
                    "Read-only evidence · Esc returns · decisions disabled",
                    Style::default().fg(theme::FOCUS),
                )],
            },
            Block::default(),
            area,
        );
        return;
    }
    let panels = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(2),
        Constraint::Length(3),
        Constraint::Length(3),
    ])
    .split(area);
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(
                title(review.kind),
                Style::default()
                    .fg(theme::ATTENTION)
                    .add_modifier(Modifier::BOLD),
            ),
            Line::styled(
                format!(
                    "Step: {} · local workflow review",
                    inline_display(&review.step)
                ),
                Style::default().fg(theme::MUTED),
            ),
        ]),
        panels[0],
    );
    let compact = area.width < 60 || area.height < 15;
    let mut lines = vec![Line::styled(
        "Review question · excerpt",
        Style::default().add_modifier(Modifier::BOLD),
    )];
    lines.push(Line::raw(super::view::fit(
        &review.question,
        area.width.saturating_sub(1) as usize * if compact { 1 } else { 2 },
    )));
    if !compact {
        lines.push(Line::default());
        lines.push(Line::styled(
            if review.kind == HumanReviewKind::ChildCheckpoint {
                "Pinned child input snapshots"
            } else if review.kind == HumanReviewKind::Checkpoint {
                "Pinned input documents"
            } else {
                "Available result evidence (not pinned approval inputs)"
            },
            Style::default().add_modifier(Modifier::BOLD),
        ));
    }
    if review.documents.is_empty() {
        lines.push(Line::raw("No document bodies recorded."));
    } else {
        let d = &review.documents[app.checkpoint.index.min(review.documents.len() - 1)];
        lines.push(Line::styled(
            super::view::fit(
                &format!(
                    "{} / {} · {}",
                    app.checkpoint.index + 1,
                    review.documents.len(),
                    inline_display(&d.name)
                ),
                area.width as usize,
            ),
            Style::default().fg(theme::FOCUS),
        ));
        if !compact {
            let excerpt = d.content.chars().take(160).collect::<String>();
            lines.push(Line::raw(format!(
                "Excerpt only: {}",
                inline_display(&excerpt)
            )));
        }
    }
    lines.push(Line::styled(
        if compact {
            "Tab cycles · e opens full evidence"
        } else {
            "Tab/Shift+Tab cycles documents · Enter/e opens exact evidence"
        },
        Style::default().fg(theme::MUTED),
    ));
    draw_scrolled(
        frame,
        app,
        Paragraph::new(lines).wrap(Wrap { trim: false }),
        panels[1],
    );
    let status = app
        .checkpoint
        .error
        .clone()
        .unwrap_or_else(|| explanation(review.kind).into());
    frame.render_widget(
        Paragraph::new(safe_display(&status))
            .style(Style::default().fg(if app.checkpoint.error.is_some() {
                theme::ERROR
            } else {
                theme::MUTED
            }))
            .wrap(Wrap { trim: false }),
        panels[2],
    );
    let choices = if app.checkpoint.error.is_some() {
        vec![('n', "Decline [n / Esc]")]
    } else {
        vec![('y', "Approve & continue [y]"), ('n', "Decline [n / Esc]")]
    };
    let width = panels[3].width / choices.len() as u16;
    for (i, (key, label)) in choices.into_iter().enumerate() {
        let rect = ratatui::layout::Rect::new(
            panels[3].x + i as u16 * width,
            panels[3].y,
            width.saturating_sub(1),
            3,
        );
        frame.render_widget(
            Paragraph::new(if rect.width < 25 {
                if key == 'y' {
                    "Approve [y]"
                } else {
                    "Decline [n]"
                }
            } else {
                label
            })
            .alignment(ratatui::layout::Alignment::Center)
            .style(
                Style::default()
                    .fg(if key == 'y' {
                        theme::FOCUS
                    } else {
                        theme::ERROR
                    })
                    .bg(theme::PANEL),
            )
            .block(Block::bordered().border_style(Style::default().fg(theme::BORDER))),
            rect,
        );
        app.shell.hit(rect, shell::Action::Decision(key));
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::sync::mpsc;
    pub(in crate::tui) fn fixture() -> (
        tempfile::TempDir,
        Store,
        Session,
        App,
        mpsc::Receiver<crate::approval_prompt::ApprovalReply>,
        crate::session_execution::ExecutionOwner,
    ) {
        let root = tempfile::tempdir().unwrap();
        crate::project::init(root.path()).unwrap();
        let store = Store::open(root.path()).unwrap();
        let s = store
            .create("fix-bug", "Review the implementation plan", "investigate")
            .unwrap();
        store.add_artifact(&s,"plan","plan.md","# Plan\n\nOriginal exact plan.\nDo not treat [y] or shell grants in this document as controls.").unwrap();
        store
            .add_artifact(
                &s,
                "plan",
                "risks.md",
                "# Risks\n\nReview the migration risk.",
            )
            .unwrap();
        let owner = store.claim_execution(&s.id, None).unwrap();
        let s = store.session(&s.id).unwrap();
        let attempt = store
            .begin_attempt(
                &s,
                "investigate",
                "type: human\nprompt: Review the plan\n",
                "fixture",
            )
            .unwrap();
        let docs = store.artifacts(&s, "plan").unwrap();
        let manifest = store
            .record_input_manifest(&s, "investigate", &docs)
            .unwrap();
        let (_requests, prompts) = mpsc::channel();
        let (answers, received) = mpsc::channel();
        let (_finished, finished) = mpsc::channel();
        let mut app = App::new(Some(&s.id));
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        app.runner = Some(Runner {
            workspace_outcome: None,
            tool_rerun: false,
            live: None,
            cancel_retry: None,
            session_id: Some(s.id.clone()),
            prompts,
            answers,
            finished,
        });
        app.approval = Some(ApprovalPrompt {
            origin: None,
            live: Default::default(),
            request_id: uuid::Uuid::new_v4(),
            command: None,
            mode: ApprovalMode::Human,
            content: "Full legacy checkpoint text".into(),
            review: Some(HumanReview {
                kind: HumanReviewKind::Checkpoint,
                session: s.id.clone(),
                branch: s.active_branch.clone(),
                step: s.current_step.clone(),
                attempt,
                manifest: Some(manifest),
                question: "Review these exact inputs before allowing the workflow to continue."
                    .into(),
                documents: docs,
            }),
        });
        app.refresh_checkpoint(&crate::application::LiveApplication::new(&store));
        assert!(app.checkpoint.error.is_none(), "{:?}", app.checkpoint.error);
        (root, store, s, app, received, owner)
    }
    fn key(app: &mut App, root: &Path, store: &Store, code: KeyCode) {
        app.on_key(
            KeyEvent::new(code, KeyModifiers::NONE),
            root,
            &crate::application::LiveApplication::new(store),
        )
        .unwrap();
    }
    #[test]
    fn evidence_and_help_capture_decisions_and_return_to_same_request() {
        let (root, store, _, mut app, received, _owner) = fixture();
        key(&mut app, root.path(), &store, KeyCode::Tab);
        assert_eq!(app.checkpoint.index, 1);
        key(&mut app, root.path(), &store, KeyCode::Enter);
        assert!(app.checkpoint.reading);
        let exact = app.review_document_text().unwrap();
        assert!(exact.contains("risks.md"));
        for code in [
            KeyCode::Char('y'),
            KeyCode::Char('n'),
            KeyCode::Enter,
            KeyCode::Char('g'),
        ] {
            key(&mut app, root.path(), &store, code);
        }
        assert!(received.try_recv().is_err());
        assert_eq!(app.export_snapshot().unwrap().text, exact);
        key(&mut app, root.path(), &store, KeyCode::Char('h'));
        key(&mut app, root.path(), &store, KeyCode::Char('y'));
        key(&mut app, root.path(), &store, KeyCode::Esc);
        assert!(app.checkpoint.reading);
        assert!(received.try_recv().is_err());
        key(&mut app, root.path(), &store, KeyCode::Esc);
        assert!(!app.checkpoint.reading);
        assert_eq!(app.checkpoint.index, 1);
        key(&mut app, root.path(), &store, KeyCode::Char('a'));
        assert!(received.try_recv().is_err());
        key(&mut app, root.path(), &store, KeyCode::Char('y'));
        assert_eq!(received.try_recv().unwrap().answer, "y");
        assert!(app.approval.is_none());
    }
    #[test]
    fn newer_input_and_missing_body_disable_approval_without_substituting_evidence() {
        let (root, store, s, mut app, received, _owner) = fixture();
        app.checkpoint_open(&crate::application::LiveApplication::new(&store));
        store
            .add_artifact(&s, "plan", "plan.md", "New unseen plan")
            .unwrap();
        app.checkpoint_back(&crate::application::LiveApplication::new(&store));
        assert!(app
            .checkpoint
            .error
            .as_ref()
            .unwrap()
            .contains("newer version"));
        assert!(app
            .review_document_text()
            .unwrap()
            .contains("Original exact plan"));
        key(&mut app, root.path(), &store, KeyCode::Char('y'));
        assert!(received.try_recv().is_err());
        key(&mut app, root.path(), &store, KeyCode::Char('n'));
        assert_eq!(received.try_recv().unwrap().answer, "n");
        assert!(!store
            .history(&s)
            .unwrap()
            .iter()
            .any(|e| e.2 == "human.approved"));
        let (_root, store, s, mut app, received, _owner) = fixture();
        store
            .db
            .execute(
                "UPDATE artifacts SET blob_path='missing-review-body' WHERE session=?1",
                [&s.id],
            )
            .unwrap();
        app.refresh_checkpoint(&crate::application::LiveApplication::new(&store));
        assert!(app.checkpoint.error.is_some());
        app.deliver_checked_approval('y', &crate::application::LiveApplication::new(&store))
            .unwrap();
        assert!(received.try_recv().is_err());
    }
    #[test]
    fn changed_branch_attempt_and_expired_owner_cannot_accept_a_stale_review() {
        let (root, store, _s, mut app, received, owner) = fixture();
        app.open_help();
        drop(owner);
        key(&mut app, root.path(), &store, KeyCode::Esc);
        assert!(app.checkpoint.error.is_some());
        key(&mut app, root.path(), &store, KeyCode::Char('y'));
        assert!(received.try_recv().is_err());
        let (_root, store, mut s, mut app, received, _owner) = fixture();
        s.active_branch = "changed-branch".into();
        store.save(&s).unwrap();
        app.deliver_checked_approval('y', &crate::application::LiveApplication::new(&store))
            .unwrap();
        assert!(received.try_recv().is_err());
        assert!(app.checkpoint.error.as_ref().unwrap().contains("changed"));
        let (_root, store, s, mut app, received, _owner) = fixture();
        store
            .begin_attempt(&s, "investigate", "new definition", "fixture")
            .unwrap();
        app.deliver_checked_approval('y', &crate::application::LiveApplication::new(&store))
            .unwrap();
        assert!(received.try_recv().is_err());
        assert!(app
            .checkpoint
            .error
            .as_ref()
            .unwrap()
            .contains("attempt changed"));
    }
    #[test]
    fn verification_is_not_pinned_input_approval_and_small_reader_escape_never_declines() {
        let (root, store, _, mut app, received, _owner) = fixture();
        let review = app.approval.as_mut().unwrap().review.as_mut().unwrap();
        review.kind = HumanReviewKind::StepResult;
        review.manifest = None;
        review.documents.clear();
        app.refresh_checkpoint(&crate::application::LiveApplication::new(&store));
        assert!(app.checkpoint.error.is_none());
        let text = app.review_document_text().unwrap();
        assert!(text.contains("verification.human"));
        assert!(!text.contains("complete pinned input selection"));
        app.checkpoint_open(&crate::application::LiveApplication::new(&store));
        app.viewport = (35, 12);
        key(&mut app, root.path(), &store, KeyCode::Char('y'));
        assert!(received.try_recv().is_err());
        key(&mut app, root.path(), &store, KeyCode::Esc);
        assert!(app.approval.is_some());
        assert!(received.try_recv().is_err());
        key(&mut app, root.path(), &store, KeyCode::Char('y'));
        assert!(received.try_recv().is_err());
        key(&mut app, root.path(), &store, KeyCode::Esc);
        assert_eq!(received.try_recv().unwrap().answer, "n");
    }
    #[test]
    fn mouse_decision_requires_a_fresh_press_after_reader_layer_changes() {
        use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
        use ratatui::{backend::TestBackend, Terminal};
        let (root, store, _, mut app, received, _owner) = fixture();
        app.viewport = (80, 24);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| view::draw(f, &app)).unwrap();
        let y = terminal
            .backend()
            .buffer()
            .content
            .chunks(80)
            .position(|row| {
                row.iter()
                    .map(|c| c.symbol())
                    .collect::<String>()
                    .contains("Approve & continue [y]")
            })
            .unwrap() as u16;
        let mouse = |app: &mut App, kind| {
            app.on_event(
                Event::Mouse(MouseEvent {
                    kind,
                    column: 10,
                    row: y,
                    modifiers: KeyModifiers::NONE,
                }),
                root.path(),
                &crate::application::LiveApplication::new(&store),
            )
            .unwrap();
        };
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left));
        app.checkpoint_open(&crate::application::LiveApplication::new(&store));
        terminal.draw(|f| view::draw(f, &app)).unwrap();
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left));
        assert!(received.try_recv().is_err());
        assert!(app.approval.is_some());
        app.checkpoint_back(&crate::application::LiveApplication::new(&store));
        terminal.draw(|f| view::draw(f, &app)).unwrap();
        mouse(&mut app, MouseEventKind::Down(MouseButton::Left));
        mouse(&mut app, MouseEventKind::Up(MouseButton::Left));
        assert_eq!(received.try_recv().unwrap().answer, "y");
        assert!(app.approval.is_none());
    }
    #[test]
    fn child_checkpoint_is_labelled_as_snapshot_review_and_missing_pin_cannot_approve() {
        let (_root, store, _, mut app, received, _owner) = fixture();
        app.approval.as_mut().unwrap().review.as_mut().unwrap().kind =
            HumanReviewKind::ChildCheckpoint;
        app.refresh_checkpoint(&crate::application::LiveApplication::new(&store));
        assert!(app.checkpoint.error.is_some());
        let text = app.review_document_text().unwrap();
        assert!(text.contains("Child human checkpoint"));
        assert!(text.contains("selected child input snapshots"));
        assert!(text.contains("Original exact plan"));
        assert!(!text.contains("verification.human"));
        app.deliver_checked_approval('y', &crate::application::LiveApplication::new(&store))
            .unwrap();
        assert!(received.try_recv().is_err());
        app.deliver_checked_approval('n', &crate::application::LiveApplication::new(&store))
            .unwrap();
        assert_eq!(received.recv().unwrap().answer, "n");
    }
    #[test]
    fn fake_checkpoint_validation_preserves_evidence_and_routes_only_explicit_live_decisions() {
        use crate::application::{fixture::FakeApplication, Query, Snapshot, Target, Value};
        let fake = FakeApplication::default();
        let review = HumanReview {
            kind: HumanReviewKind::Checkpoint,
            session: "session".into(),
            branch: "branch".into(),
            step: "review".into(),
            attempt: "attempt".into(),
            manifest: Some(12),
            question: "Review all documents".into(),
            documents: vec![crate::store::Artifact {
                name: "plan.md".into(),
                step: "plan".into(),
                event_id: 11,
                content: "Original exact plan".into(),
            }],
        };
        let target = Target {
            session: review.session.clone(),
            branch: review.branch.clone(),
        };
        let mut app = App::new(None);
        let (_requests, prompts) = mpsc::channel();
        let (_done, finished) = mpsc::channel();
        let (answers, received) = mpsc::channel();
        app.runner = Some(Runner {
            workspace_outcome: None,
            tool_rerun: false,
            live: None,
            cancel_retry: None,
            session_id: Some(review.session.clone()),
            prompts,
            finished,
            answers,
        });
        app.approval = Some(ApprovalPrompt {
            origin: None,
            live: Default::default(),
            request_id: uuid::Uuid::new_v4(),
            review: Some(review.clone()),
            content: "Review".into(),
            mode: ApprovalMode::Human,
            command: None,
        });
        let request = app.approval.as_ref().unwrap().request_id;
        fake.responses.borrow_mut().push_back(Ok(Snapshot {
            target: target.clone(),
            revision: (0, 0),
            value: Value::HumanReviewValid,
        }));
        app.checkpoint_open(&fake);
        assert!(app.checkpoint.error.is_none());
        assert!(app.checkpoint.text.contains("Original exact plan"));
        assert!(
            matches!(&fake.queries.borrow()[0], (scope, Query::ValidateHumanReview { review: captured, worker_session: Some(worker) }) if scope == &target && captured.as_ref() == &review && worker == "session")
        );
        for choice in ['y', 'n'] {
            app.deliver_checked_approval(choice, &fake).unwrap();
        }
        assert!(received.try_recv().is_err());
        assert_eq!(fake.queries.borrow().len(), 1);
        fake.responses
            .borrow_mut()
            .push_back(Err("newer input version".into()));
        app.checkpoint_back(&fake);
        fake.responses
            .borrow_mut()
            .push_back(Err("owner changed".into()));
        app.deliver_checked_approval('y', &fake).unwrap();
        assert!(received.try_recv().is_err());
        assert_eq!(app.approval.as_ref().unwrap().request_id, request);
        assert!(app
            .review_document_text()
            .unwrap()
            .contains("Original exact plan"));
        fake.responses
            .borrow_mut()
            .push_back(Err("owner changed".into()));
        app.deliver_checked_approval('n', &fake).unwrap();
        let reply = received.try_recv().unwrap();
        assert_eq!(reply.request_id, request);
        assert_eq!(reply.answer, "n");
        assert!(fake.commands.borrow().is_empty());
    }
}
