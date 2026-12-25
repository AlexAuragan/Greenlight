//! Guarded restart selection, preview and confirmation.
use super::*;

impl App {
    fn restart_read(
        &self,
        application: &dyn crate::application::Application,
        query: crate::application::Query,
    ) -> Result<crate::application::Value> {
        let session = self.session().context("No selected session")?;
        let target = crate::application::Target::from(session);
        Ok(application.query(&target, query)?.unpack(&target)?.1)
    }
    fn capture_restart_review(&mut self, value: crate::application::Value) -> Result<()> {
        let crate::application::Value::RestartReview(review) = value else {
            bail!("Unexpected restart preview snapshot")
        };
        let session = self.session().context("No selected session")?;
        if review.target != crate::application::Target::from(session) {
            bail!("Restart preview scope changed")
        }
        self.restart_preview = if let Some(route) = &review.route {
            format!(
                "Confirm restart to {} with this original instruction:\n{}\n\n{}",
                review.candidate.step, route.original, review.preview
            )
        } else {
            format!(
                "Restart '{}' from event #{} (the previous checkpoint).\n\n{}",
                crate::workspace_presentation::restart_label(
                    &self.restart_choices,
                    self.restart_cursor
                ),
                review.candidate.prior_event,
                review.preview
            )
        };
        self.restart_review = Some(*review);
        self.detail_scroll = 0;
        Ok(())
    }
    pub(super) fn prepare_manager_restart(
        &mut self,
        application: &dyn crate::application::Application,
        message: &str,
    ) -> Result<()> {
        if self.runner.is_some() {
            bail!("Stop the worker before reviewing a restart")
        }
        let value = self.restart_read(
            application,
            crate::application::Query::ManagerRestartPreview {
                message: message.into(),
            },
        )?;
        let crate::application::Value::RestartReview(review) = &value else {
            bail!("Unexpected restart preview snapshot")
        };
        let candidate = review.candidate.clone();
        self.capture_restart_review(value)?;
        self.restart_choices = vec![candidate];
        self.restart_cursor = 0;
        self.result_open = false;
        self.clear_diagnostic();
        self.notice =
            "Review restore and original instruction. y confirms; n/Esc cancels without delivery."
                .into();
        Ok(())
    }
    pub(super) fn open_restart(&mut self, application: &dyn crate::application::Application) {
        self.result_open = false;
        if self.runner.is_some() {
            self.notice = "Cannot restart while an agent is running.".into();
            return;
        }
        let current_step = self.session().map(|session| session.current_step.clone());
        match self.restart_read(application, crate::application::Query::RestartCandidates) {
            Ok(crate::application::Value::RestartCandidates(choices)) if !choices.is_empty() => {
                self.restart_cursor = choices
                    .iter()
                    .rposition(|candidate| Some(&candidate.step) == current_step.as_ref())
                    .unwrap_or(choices.len() - 1);
                self.restart_choices = choices;
                self.notice =
                    "Select a historical run/checkpoint. Enter previews; Esc cancels.".into();
            }
            Ok(crate::application::Value::RestartCandidates(_)) => {
                self.notice = "No recorded step attempts to restart.".into()
            }
            Ok(_) => self.notice = "Unexpected restart candidates snapshot".into(),
            Err(error) => self.notice = format!("Restart unavailable: {error:#}"),
        }
    }
    pub(super) fn prepare_restart(&mut self, application: &dyn crate::application::Application) {
        self.prepare_restart_with(application);
    }
    pub(super) fn prepare_restart_with(
        &mut self,
        application: &dyn crate::application::Application,
    ) {
        let Some(candidate) = self.restart_choices.get(self.restart_cursor).cloned() else {
            return;
        };
        let result = self.restart_read(application, crate::application::Query::RestartPreview { candidate: candidate.clone() })
            .and_then(|value| {
                if !matches!(&value, crate::application::Value::RestartReview(review) if review.candidate == candidate) { bail!("Restart candidate changed; no preview substituted") }
                self.capture_restart_review(value)
            });
        match result {
            Ok(()) => self.notice = "Review the entire diff, then y confirms / n cancels.".into(),
            Err(error) => self.notice = format!("Restart refused: {error:#}"),
        }
    }
    pub(super) fn confirm_restart_with(
        &mut self,
        application: &dyn crate::application::Application,
    ) -> bool {
        use crate::application::{Command, Submission, Target};
        if self.runner.is_some() {
            self.notice = "Stop execution before confirming restart.".into();
            return false;
        }
        let Some(review) = self.restart_review.take() else {
            return false;
        };
        if self
            .session()
            .is_none_or(|session| Target::from(session) != review.target)
        {
            self.notice = "Restart cancelled: session changed since preview.".into();
            self.restart_choices.clear();
            return false;
        }
        let candidate = review.candidate.clone();
        let result = application.submit(Command::ConfirmRestart { review });
        self.restart_choices.clear();
        self.detail_scroll = 0;
        match result {
            Ok(Submission::Restarted { session, route }) => {
                self.requested_session = Some(session.id.clone());
                if let Some(route) = route {
                    self.compose.last_instruction = Some((
                        (
                            Some(session.id.clone()),
                            Some(session.active_branch.clone()),
                            compose::Mode::Step,
                        ),
                        route.original,
                    ));
                    let command = Command::ContinueRoute {
                        target: Target::from(&session),
                        message: route.message,
                    };
                    match application
                        .submit(command)
                        .and_then(Submission::into_worker)
                    {
                        Ok(worker) => {
                            self.runner = Some(worker);
                            self.notice = "Restart confirmed; original instruction reserved for the target. Starting the new attempt with normal approvals and verification.".into();
                        }
                        Err(error) => {
                            self.notice = format!("Restart confirmed; original instruction queued, but execution did not start: {error:#}. Inspect the saved route before continuing.");
                        }
                    }
                } else {
                    self.notice = format!(
                        "Forked from event #{} to '{}'. Type an instruction or /resume.",
                        candidate.prior_event, candidate.step
                    );
                    self.focus_composer();
                }
                true
            }
            Ok(_) => {
                self.raise_diagnostic(
                    "Unexpected restart outcome; inspect workspace/history before retrying.".into(),
                );
                false
            }
            Err(error) => {
                self.raise_diagnostic(format!(
                    "Restart failed: {error:#}. Inspect workspace and history before retrying."
                ));
                false
            }
        }
    }
    pub(super) fn confirm_restart(&mut self, application: &dyn crate::application::Application) {
        if self.confirm_restart_with(application) {
            if let Err(error) = self.refresh(application) {
                self.notice.push_str(&format!(
                    " View refresh failed: {error:#}; the restart was already confirmed."
                ));
            }
        }
    }
}

pub(super) fn draw(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    if app.restart_review.is_some() {
        draw_scrolled(
            frame,
            app,
            Paragraph::new(safe_display(&app.restart_preview))
                .wrap(Wrap { trim: false })
                .block(border(" Restart preview — y confirm / n cancel ", true)),
            area,
        );
    } else if !app.restart_choices.is_empty() {
        let choices = app.restart_choices.iter().enumerate().map(|(index, _)| {
            ListItem::new(crate::workspace_presentation::restart_label(
                &app.restart_choices,
                index,
            ))
        });
        let choices_widget = List::new(choices)
            .block(border(
                " Restart historical run — Enter previews / Esc cancels ",
                true,
            ))
            .highlight_symbol("▶ ")
            .highlight_style(Style::default().fg(Color::Black).bg(Color::Cyan));
        let mut state = ListState::default();
        state.select(Some(app.restart_cursor));
        frame.render_stateful_widget(choices_widget, area, &mut state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn historical_picker_previews_the_selected_retry_and_preserves_manual_files() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("workflows/demo");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            root.path().join("greenlight.yaml"),
            "provider:\n  model: fixture\n",
        )
        .unwrap();
        std::fs::write(
            folder.join("workflow.yaml"),
            "id: demo\ntitle: Demo\nstart: work\nsteps: [work]\n",
        )
        .unwrap();
        std::fs::write(
            folder.join("work.md"),
            "---\nid: work\nverification:\n  type: none\n---\nWork\n",
        )
        .unwrap();
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "Goal", "work").unwrap();
        crate::workspace::record(root.path(), &store, &session, "work", "before").unwrap();
        store
            .begin_attempt(&session, "work", "definition", "fixture")
            .unwrap();
        store
            .apply_native_write(root.path(), &session, "work", "code.txt", None, "first")
            .unwrap();
        let checkpoint = store
            .event(&session, Some("work"), "step.completed", "first done")
            .unwrap();
        store
            .event(&session, Some("work"), "step.started", "retry")
            .unwrap();
        store
            .apply_native_write(
                root.path(),
                &session,
                "work",
                "code.txt",
                Some("first"),
                "second",
            )
            .unwrap();
        std::fs::write(root.path().join("manual.txt"), "keep this").unwrap();
        let mut app = App::new(Some(&session.id));
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        app.open_restart(&crate::application::LiveApplication::new(&store));
        assert_eq!(app.restart_choices.len(), 2);
        assert_eq!(app.restart_cursor, 1);
        assert_eq!(app.restart_choices[1].prior_event, checkpoint);
        app.prepare_restart(&crate::application::LiveApplication::new(&store));
        assert!(app.restart_preview.contains("run 2"));
        assert!(app.restart_preview.contains("manual.txt"));
        assert_eq!(
            std::fs::read_to_string(root.path().join("code.txt")).unwrap(),
            "second"
        );
        app.confirm_restart(&crate::application::LiveApplication::new(&store));
        assert_eq!(
            std::fs::read_to_string(root.path().join("code.txt")).unwrap(),
            "first"
        );
        assert_eq!(
            std::fs::read_to_string(root.path().join("manual.txt")).unwrap(),
            "keep this"
        );
        assert_ne!(
            store.session(&session.id).unwrap().active_branch,
            session.active_branch
        );
        assert!(app.runner.is_none());
    }
}

#[cfg(test)]
mod application_tests {
    use super::*;
    use crate::application::{
        fixture::FakeApplication, Command, RestartDelivery, RestartReview, Snapshot, Submission,
        Target, Value,
    };
    #[test]
    fn application_restart_review_keeps_confirmation_explicit_and_saved_route_on_start_failure() {
        let session = Session {
            id: "fixture".into(),
            workflow: "demo".into(),
            goal: "Goal".into(),
            active_branch: "branch".into(),
            current_step: "work".into(),
            status: "blocked".into(),
        };
        let candidate = RestartCandidate {
            step: "work".into(),
            prior_event: 12,
        };
        let fake = FakeApplication::default();
        let review = RestartReview {
            target: Target::from(&session),
            candidate: candidate.clone(),
            stamp: "captured-stamp".into(),
            route: None,
            preview: "captured diff".into(),
        };
        fake.responses.borrow_mut().push_back(Ok(Snapshot {
            target: Target::from(&session),
            revision: (1, 13),
            value: Value::RestartReview(Box::new(review.clone())),
        }));
        let mut app = App::new(Some(&session.id));
        app.sessions = vec![session.clone()];
        app.restart_choices = vec![candidate];
        app.prepare_restart_with(&fake);
        assert!(app.restart_preview.contains("captured diff"));
        assert!(fake.commands.borrow().is_empty());
        let preview = app.restart_preview.clone();
        let mut wrong = review.clone();
        wrong.target.branch = "foreign".into();
        fake.responses.borrow_mut().push_back(Ok(Snapshot {
            target: Target::from(&session),
            revision: (1, 14),
            value: Value::RestartReview(Box::new(wrong)),
        }));
        app.prepare_restart_with(&fake);
        assert_eq!(app.restart_preview, preview);
        assert_eq!(app.restart_review.as_ref().unwrap().stamp, "captured-stamp");
        app.composer = "unsent draft".into();
        fake.outcomes
            .borrow_mut()
            .push_back(Err("history changed".into()));
        assert!(!app.confirm_restart_with(&fake));
        assert_eq!(app.composer, "unsent draft");
        assert!(app.runner.is_none());
        assert!(
            matches!(&fake.commands.borrow()[0], Command::ConfirmRestart { review } if review.stamp == "captured-stamp" && review.target == Target::from(&session))
        );
        let delivery = RestartDelivery {
            message: "message-id".into(),
            original: "  literal instruction\n".into(),
            fingerprint: "fingerprint".into(),
            route_stamp: "route-stamp".into(),
        };
        let mut guided = review;
        guided.route = Some(delivery.clone());
        app.restart_review = Some(guided);
        let mut fork = session.clone();
        fork.active_branch = "fork".into();
        fake.outcomes
            .borrow_mut()
            .push_back(Ok(Submission::Restarted {
                session: fork.clone(),
                route: Some(delivery),
            }));
        fake.outcomes
            .borrow_mut()
            .push_back(Err("project changed".into()));
        assert!(app.confirm_restart_with(&fake));
        assert!(app.notice.contains(
            "Restart confirmed; original instruction queued, but execution did not start"
        ));
        assert!(app.runner.is_none());
        assert_eq!(
            app.compose.last_instruction.as_ref().unwrap().1,
            "  literal instruction\n"
        );
        assert_eq!(
            app.compose
                .last_instruction
                .as_ref()
                .unwrap()
                .0
                 .1
                .as_deref(),
            Some("fork")
        );
        assert!(
            matches!(fake.commands.borrow().last().unwrap(), Command::ContinueRoute { target, message } if target == &Target::from(&fork) && message == "message-id")
        );
        assert!(fake.workers.borrow().is_empty());
    }
}
