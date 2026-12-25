//! Independent manager inference; ordinary conversation routes through validated host controls.
use super::*;
use crate::application::{Application, Command, Query, Submission, Target, Value};
use std::sync::atomic::Ordering;

pub(super) use crate::tui_actions::ManagerJob;
impl App {
    pub(super) fn start_manager(
        &mut self,
        application: &dyn Application,
        text: String,
        automatic: bool,
    ) {
        if self.manager_job.is_some() {
            self.notice = "A background request is already running; your draft is retained.".into();
            return;
        }
        let Some(session) = self.session() else {
            self.notice = "Choose a session before asking the manager.".into();
            return;
        };
        let parent = if automatic || self.compose.mode == compose::Mode::Manager {
            self.compose.clarification.get(&self.compose.scope).copied()
        } else {
            None
        };
        let result = application.submit(Command::AskManager {
            target: Target::from(session),
            text,
            parent,
            automatic,
        });
        match result {
            Ok(Submission::ManagerWorker(worker)) => {
                self.manager_job = Some(worker);
                self.compose.clarification.remove(&self.compose.scope);
                self.composer.clear();
                self.focus = self.main_focus();
                self.follow_activity = true;
                self.notice = if automatic { "Message saved. Manager is deciding whether to answer, clarify or route to a step." } else { "Question saved. Manager is answering (read-only)." }.into();
            }
            Ok(Submission::ManagerSaved { message, error }) => {
                self.notice = format!("Original saved ({message}); {error}. Draft retained.")
            }
            Ok(_) => {
                self.notice =
                    "Unexpected manager outcome; inspect recorded state. Draft retained.".into()
            }
            Err(error) => {
                self.notice =
                    format!("Manager message could not be saved: {error:#}. Draft retained.")
            }
        }
    }
    pub(super) fn summary_running(&self) -> bool {
        self.manager_job.as_ref().is_some_and(|job| job.summary)
    }
    pub(super) fn start_summary(&mut self, application: &dyn Application) -> Result<()> {
        if self.manager_job.is_some() {
            bail!("A background request is already running; wait or stop it first");
        }
        let target = Target::from(self.session().context("Select a session")?);
        let Submission::ManagerWorker(worker) =
            application.submit(Command::Summarize { target })?
        else {
            bail!("Unexpected summary outcome; inspect recorded state");
        };
        self.manager_job = Some(worker);
        self.notice = "Generating an optional summary in the background (provider usage is recorded). Workflow continues independently.".into();
        Ok(())
    }
    pub(super) fn poll_manager(&mut self, application: &dyn Application) {
        let Some(job) = self.manager_job.as_ref() else {
            return;
        };
        let result = match job.finished.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(
                "Manager worker disconnected; inspect saved history/usage before retrying.".into(),
            ),
            Ok(result) => result,
        };
        let selected = self
            .session()
            .is_some_and(|s| s.id == job.session && s.active_branch == job.branch);
        let automatic = job.automatic && !job.cancel.load(Ordering::SeqCst);
        let scope = (job.session.clone(), job.branch.clone());
        let summary = job.summary;
        self.manager_job = None;
        let handled = (|| -> Result<()> {
            let event = result.map_err(anyhow::Error::msg)?;
            if !selected {
                self.notice = "Background result saved for its original session/branch; inspect its recorded history. No workflow execution started.".into();
                return Ok(());
            }
            let may_present = !self.reading_overlay() && self.focus != Focus::Compose;
            let target = Target {
                session: scope.0,
                branch: scope.1,
            };
            let query = if summary {
                Query::SummaryResult { event }
            } else {
                Query::ManagerReply { event }
            };
            let (_, result) = application.query(&target, query)?.unpack(&target)?;
            if let Value::SummaryResult(saved) = result {
                if may_present {
                    self.context_detail = Some(saved.display());
                    self.detail_scroll = 0;
                }
                self.notice="Summary saved for its captured evidence. More → Latest summary reopens it; workflow state is unchanged.".into();
                return Ok(());
            }
            let Value::ManagerReply(reply) = result else {
                bail!("Unexpected manager result response");
            };
            self.refresh(application)?;
            if automatic && matches!(reply.decision, crate::manager::Decision::Forward { .. }) {
                self.deliver_manager_result(application, event)?;
            } else {
                self.notice=if matches!(reply.decision,crate::manager::Decision::Clarify{..}) {"Manager needs clarification. Open Manager replies and choose Reply to clarification."} else {"Manager reply saved. Any proposed route still requires explicit acceptance."}.into();
                if may_present {
                    self.switch_view(View::Conversation);
                    self.result_open = false;
                    if let Some(index) = self.events.iter().position(|e| e.id == event) {
                        self.event_index = index;
                        self.inspector_open = true;
                        self.focus = Focus::Detail;
                        self.detail_scroll = 0;
                    }
                }
            }
            Ok(())
        })();
        if let Err(error) = handled {
            self.notice=format!("Background request/result unavailable: {error:#}. Inspect recorded history and provider diagnostics; no fallback execution was attempted.");
        }
    }
    pub(super) fn deliver_manager_result(
        &mut self,
        application: &dyn crate::application::Application,
        event: i64,
    ) -> Result<()> {
        let route = self.accept_manager_result(application, event)?;
        if let Err(error) = self.refresh(application) {
            self.notice = format!(
                "{} View refresh failed: {error:#}. Saved delivery state is retained.",
                self.notice
            );
            return Ok(());
        }
        if route.state == "restart_proposed"
            && !self.reading_overlay()
            && self.focus != Focus::Compose
        {
            if let Err(error) = self.prepare_manager_restart(application, &route.message_id) {
                self.notice = format!(
                    "Restart proposed; stop the worker before reviewing restoration: {error:#}"
                );
            }
        }
        Ok(())
    }
    pub(super) fn accept_manager_result(
        &mut self,
        application: &dyn Application,
        event: i64,
    ) -> Result<crate::manager_delivery::Route> {
        let session = self.session().context("No selected session")?.clone();
        let Submission::RouteAccepted(accepted) = application.submit(Command::AcceptRoute {
            target: Target::from(&session),
            event,
        })?
        else {
            bail!("Unexpected delivery outcome; inspect recorded state");
        };
        let route = accepted.route;
        self.notice = match route.state.as_str() {
            "queued" if route.attempt.is_some() => format!(
                "Instruction queued for {}'s next coding request; current work may finish first.",
                route.step
            ),
            "queued" => format!(
                "Instruction queued for the next visit to {} on this branch.",
                route.step
            ),
            "restart_proposed" => format!(
                "Restart proposed for {}. Review restart to continue; no files restored.",
                route.step
            ),
            "included_in_request" => format!(
                "Instruction already included for {}; no new attempt started.",
                route.step
            ),
            _ => format!(
                "Instruction status: {}. Inspect Instruction delivery for details.",
                route.state
            ),
        };
        if accepted.newly_accepted && accepted.start_current && self.runner.is_none() {
            self.compose.last_instruction = Some((
                (
                    Some(session.id.clone()),
                    Some(session.active_branch.clone()),
                    compose::Mode::Step,
                ),
                route.original.clone(),
            ));
            let command = Command::ContinueRoute {
                target: Target::from(&session),
                message: route.message_id.clone(),
            };
            match application
                .submit(command)
                .and_then(crate::application::Submission::into_worker)
            {
                Ok(worker) => {
                    self.runner = Some(worker);
                    self.notice = "Starting the routed step with your saved original. Permissions and verification remain separate.".into();
                }
                Err(error) => {
                    self.notice = format!("Instruction saved; route execution did not start: {error:#}. Inspect its saved delivery state before continuing.");
                }
            }
        }
        Ok(route)
    }
    pub(super) fn reply_to_manager_clarification(
        &mut self,
        application: &dyn Application,
        event: i64,
    ) -> Result<()> {
        let target = Target::from(self.session().context("No selected session")?);
        let (_, Value::ManagerClarifications(requests)) = application
            .query(&target, Query::ManagerClarifications)?
            .unpack(&target)?
        else {
            bail!("Unexpected clarification response");
        };
        let automatic = requests
            .iter()
            .find(|request| request.event == event)
            .context("Selected clarification is unavailable on this branch")?
            .automatic;
        self.clear_diagnostic();
        self.set_message_mode(if automatic {
            compose::Mode::Conversation
        } else {
            compose::Mode::Manager
        });
        self.compose
            .clarification
            .insert(self.compose.scope.clone(), event);
        self.focus_composer();
        self.notice = "Reply to the selected clarification. Original request is preserved; the visible recipient determines whether a validated forward can be delivered.".into();
        Ok(())
    }
    pub(super) fn continue_guidance(&self, application: &dyn Application) -> Result<()> {
        let target = Target::from(self.session().context("No selected session")?);
        let (_, Value::GuidanceHold(hold)) = application
            .query(&target, Query::GuidanceHold)?
            .unpack(&target)?
        else {
            bail!("Unexpected guidance hold response");
        };
        let Submission::DecisionRecorded =
            application.submit(Command::ContinueGuidance { target, hold })?
        else {
            bail!("Unexpected guidance outcome; inspect recorded state");
        };
        Ok(())
    }
    pub(super) fn cancel_manager(&mut self) {
        if let Some(job) = &self.manager_job {
            job.cancel.store(true, Ordering::SeqCst);
            self.notice =
                "Stopping background request… Remote processing/billing may be uncertain.".into();
        } else {
            self.notice = "No background request is active.".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manager::{Decision, Reply};
    use serde_json::json;
    use std::sync::{atomic::AtomicBool, mpsc, Arc};
    fn fixture(visited: bool) -> (tempfile::TempDir, Store, Session, App, i64) {
        let root = tempfile::tempdir().unwrap();
        crate::project::init(root.path()).unwrap();
        std::fs::write(
            root.path().join(".greenlight/config.yaml"),
            "provider:\n  model: fixture\nmanager:\n  enabled: true\n",
        )
        .unwrap();
        let folder = root.path().join(".greenlight/workflows/demo");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("workflow.yaml"),
            "id: demo\ntitle: Demo\nstart: work\nsteps: [work, later]\n",
        )
        .unwrap();
        for step in ["work", "later"] {
            std::fs::write(
                folder.join(format!("{step}.md")),
                format!("---\nid: {step}\nverification:\n  type: none\n---\nWork\n"),
            )
            .unwrap();
        }
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "Goal", "work").unwrap();
        if visited {
            store
                .event(
                    &session,
                    Some("later"),
                    "step.started",
                    "Legacy previous run",
                )
                .unwrap();
        }
        let saved =
            crate::manager::save_message(&store, &session.id, "  Use threads — é\n ").unwrap();
        let snapshot =
            crate::manager::capture(root.path(), &store, &session.id, &saved.message_id, &[])
                .unwrap();
        store
            .event(
                &session,
                None,
                "manager.snapshot",
                &serde_json::to_string(&snapshot).unwrap(),
            )
            .unwrap();
        let decision=Decision::parse(&json!({"schema_version":1,"message_id":saved.message_id,"snapshot_id":snapshot.snapshot_id,"action":"forward","step_id":"later","content":"Route explanation","citations":["workflow:demo"]}).to_string(),&snapshot).unwrap();
        let reply = Reply {
            decision,
            status: "forward_proposed".into(),
            snapshot_changed: false,
            captured_at: snapshot.captured_at,
            sources: snapshot.sources,
        };
        let event = store
            .event(
                &session,
                None,
                "manager.result",
                &serde_json::to_string(&reply).unwrap(),
            )
            .unwrap();
        let mut app = App::new(Some(&session.id));
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        let (sent, finished) = mpsc::channel();
        sent.send(Ok(event)).unwrap();
        app.manager_job = Some(ManagerJob {
            session: session.id.clone(),
            branch: session.active_branch.clone(),

            automatic: true,
            summary: false,
            finished,
            cancel: Arc::new(AtomicBool::new(false)),
        });
        (root, store, session, app, event)
    }
    #[test]
    fn automatic_forward_respects_cancellation_state_changes_and_session_navigation() {
        for scenario in ["cancel", "stale", "other-session", "error"] {
            let (_root, store, session, mut app, _event) = fixture(false);
            match scenario {
                "cancel" => app.cancel_manager(),
                "error" => {
                    let (sent, finished) = mpsc::channel();
                    sent.send(Err("Fixture provider failure".into())).unwrap();
                    app.manager_job.as_mut().unwrap().finished = finished;
                }
                "stale" => {
                    store
                        .event(
                            &session,
                            Some("work"),
                            "human.approved",
                            "Changed since inference",
                        )
                        .unwrap();
                }
                _ => {
                    let other = store.create("demo", "Other", "work").unwrap();
                    app.requested_session = Some(other.id);
                    app.refresh(&crate::application::LiveApplication::new(&store))
                        .unwrap();
                }
            }
            app.poll_manager(&crate::application::LiveApplication::new(&store));
            assert!(
                store.manager_routes(&session).unwrap().is_empty(),
                "{scenario}"
            );
            assert!(app.runner.is_none());
            assert_eq!(store.session(&session.id).unwrap().status, "ready");
        }
    }
    #[test]
    fn filtered_future_route_queues_without_stealing_an_approval_or_a_new_draft() {
        for approval in [false, true] {
            let (_root, store, session, mut app, _event) = fixture(false);
            app.activity_query = "no matching result".into();
            app.refresh(&crate::application::LiveApplication::new(&store))
                .unwrap();
            if approval {
                app.approval = Some(ApprovalPrompt {
                    origin: None,
                    live: Default::default(),
                    request_id: uuid::Uuid::new_v4(),
                    review: None,
                    command: None,
                    content: "Human gate remains pending".into(),
                    mode: ApprovalMode::Human,
                });
            } else {
                app.focus = Focus::Compose;
                app.composer = "Unsent next message".into();
            }
            app.poll_manager(&crate::application::LiveApplication::new(&store));
            let routes = store.manager_routes(&session).unwrap();
            assert_eq!(routes.len(), 1, "{}", app.notice);
            assert_eq!(routes[0].state, "queued");
            assert_eq!(routes[0].step, "later");
            assert!(routes[0].attempt.is_none());
            assert!(app.runner.is_none());
            if approval {
                assert!(app.approval.is_some());
            } else {
                assert_eq!(app.focus, Focus::Compose);
                assert_eq!(app.composer, "Unsent next message");
            }
        }
    }
    #[test]
    fn automatic_restart_requires_review_and_does_not_restore_or_fork() {
        let (_root, store, session, mut app, _event) = fixture(true);
        let before = store.session(&session.id).unwrap();
        app.poll_manager(&crate::application::LiveApplication::new(&store));
        let after = store.session(&session.id).unwrap();
        assert_eq!(before.active_branch, after.active_branch);
        assert_eq!(before.current_step, after.current_step);
        assert!(app.runner.is_none());
        assert_eq!(
            store.manager_routes(&after).unwrap()[0].state,
            "restart_proposed"
        );
        assert!(!store.history(&after).unwrap().iter().any(|e| matches!(
            e.2.as_str(),
            "manager.restart-authorized" | "workspace.restore-completed" | "branch.forked"
        )));
    }
    #[test]
    fn fake_manager_commands_keep_literal_drafts_and_saved_delivery_when_startup_fails() {
        use crate::application::fixture::FakeApplication;
        let session = Session {
            id: "session".into(),
            active_branch: "branch".into(),
            workflow: "demo".into(),
            current_step: "work".into(),
            goal: "Goal".into(),
            status: "blocked".into(),
        };
        let fake = FakeApplication::default();
        let mut app = App::new(Some(&session.id));
        app.sessions = vec![session.clone()];
        app.compose.mode = compose::Mode::Manager;
        app.compose
            .clarification
            .insert(app.compose.scope.clone(), 42);
        app.composer = "  Literal reply — é\n".into();
        *fake.submit_error.borrow_mut() = Some("stale target".into());
        app.start_manager(&fake, app.composer.clone(), false);
        assert_eq!(app.composer, "  Literal reply — é\n");
        assert!(app.manager_job.is_none());
        assert_eq!(app.compose.clarification[&app.compose.scope], 42);
        *fake.submit_error.borrow_mut() = None;
        fake.outcomes
            .borrow_mut()
            .push_back(Ok(Submission::ManagerSaved {
                message: "saved".into(),
                error: "routing metadata failed".into(),
            }));
        app.start_manager(&fake, app.composer.clone(), true);
        assert!(app.notice.contains("Original saved"));
        assert!(!app.composer.is_empty());
        app.start_manager(&fake, app.composer.clone(), true);
        assert!(app.manager_job.as_ref().unwrap().automatic);
        assert!(app.composer.is_empty());
        assert!(!app.compose.clarification.contains_key(&app.compose.scope));
        assert!(
            matches!(fake.commands.borrow().last().unwrap(), Command::AskManager { text, parent: Some(42), automatic: true, target } if text == "  Literal reply — é\n" && target == &Target::from(&session))
        );
        let count = fake.commands.borrow().len();
        app.start_manager(&fake, "duplicate".into(), true);
        assert_eq!(fake.commands.borrow().len(), count);
        app.manager_job = None;
        let route = crate::manager_delivery::Route {
            message_id: "message".into(),
            session: session.id.clone(),
            branch: session.active_branch.clone(),
            step: "work".into(),
            original: "literal instruction".into(),
            clarification_thread: vec![],
            workflow_digest: "digest".into(),
            decision_event: 99,
            state: "queued".into(),
            attempt: None,
            call: None,
            owner_token: None,
        };
        fake.outcomes
            .borrow_mut()
            .push_back(Ok(Submission::RouteAccepted(
                crate::manager_delivery::AcceptedRoute {
                    route: route.clone(),
                    newly_accepted: true,
                    start_current: true,
                },
            )));
        fake.outcomes
            .borrow_mut()
            .push_back(Err("project busy".into()));
        let accepted = app.accept_manager_result(&fake, 99).unwrap();
        assert_eq!(accepted, route);
        assert!(app
            .notice
            .contains("Instruction saved; route execution did not start"));
        assert!(app.runner.is_none());
        assert!(
            matches!(fake.commands.borrow().last().unwrap(), Command::ContinueRoute { message, .. } if message == "message")
        );
        fake.responses
            .borrow_mut()
            .push_back(Ok(crate::application::Snapshot {
                target: Target::from(&session),
                revision: (0, 0),
                value: Value::ManagerClarifications(vec![crate::manager::Clarification {
                    event: 42,
                    content: "Which file?".into(),
                    automatic: true,
                    answered: false,
                }]),
            }));
        app.reply_to_manager_clarification(&fake, 42).unwrap();
        assert_eq!(app.compose.mode, compose::Mode::Conversation);
        assert_eq!(app.compose.clarification[&app.compose.scope], 42);
        assert_eq!(app.focus, Focus::Compose);
        let hold = crate::manager_inbox::GuidanceHold {
            event: 100,
            step: "work".into(),
            attempt: "attempt".into(),
        };
        fake.responses
            .borrow_mut()
            .push_back(Ok(crate::application::Snapshot {
                target: Target::from(&session),
                revision: (0, 0),
                value: Value::GuidanceHold(hold.clone()),
            }));
        app.continue_guidance(&fake).unwrap();
        assert!(
            matches!(fake.commands.borrow().last().unwrap(), Command::ContinueGuidance { target, hold: capture } if target == &Target::from(&session) && capture == &hold)
        );
        app.start_summary(&fake).unwrap();
        assert!(app.manager_job.as_ref().unwrap().summary);
        assert!(!app.manager_job.as_ref().unwrap().automatic);
    }
}
