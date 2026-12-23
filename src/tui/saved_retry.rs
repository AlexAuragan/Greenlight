//! Saved-request controls carry identity only; executable context stays in the backend.
use super::*;
use crate::application::{Application, Command, Query, Submission, Target, Value};
impl App {
    pub(super) fn retry_saved_request(&mut self, application: &dyn Application, manager: bool) {
        if self.manager_job.is_some() || (!manager && self.runner.is_some()) {
            self.notice = "A local request is already active; no retry started.".into();
            return;
        }
        let result = (|| -> Result<Submission> {
            let session = self.session().context("Choose a session before retrying")?;
            let target = Target::from(session);
            let (_, Value::SavedRequest(request)) = application
                .query(&target, Query::SavedRequest { manager })?
                .unpack(&target)?
            else {
                bail!("Unexpected saved-request response")
            };
            let request = request.context("No saved request available")?;
            if request.session != target.session
                || request.branch != target.branch
                || request.manager != manager
            {
                bail!("Saved request target changed; refresh before retrying")
            }
            application.submit(Command::RetrySaved { target, request })
        })();
        match result {
            Ok(Submission::ManagerWorker(job)) if manager => {
                self.manager_job = Some(job);
                self.notice = "Retrying the exact saved manager request; forwarding requires explicit acceptance.".into();
            }
            Ok(Submission::Worker(worker)) if !manager => {
                self.runner = Some(worker);
                self.clear_diagnostic();
                self.result_open = false;
                self.notice = "Retrying the exact saved request in the same attempt; earlier tools will not run again.".into();
            }
            Ok(_) => {
                self.notice =
                    "Unexpected retry outcome; inspect recorded state before retrying.".into()
            }
            Err(error) => {
                self.notice = format!("Saved request not started: {error:#}. Draft retained.")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::{fixture::FakeApplication, Snapshot};
    #[test]
    fn retry_captures_identity_preserves_drafts_and_keeps_manager_forwarding_explicit() {
        let session = Session {
            id: "session".into(),
            active_branch: "branch".into(),
            workflow: "demo".into(),
            goal: "Goal".into(),
            current_step: "work".into(),
            status: "blocked".into(),
        };
        let target = Target::from(&session);
        let fake = FakeApplication::default();
        let mut app = App::new(Some(&session.id));
        app.sessions = vec![session.clone()];
        app.composer = "unsent draft".into();
        for manager in [false, true] {
            let request = crate::continuation::SavedRequest {
                session: session.id.clone(),
                branch: session.active_branch.clone(),
                step: "work".into(),
                attempt: Some("attempt".into()),
                checkpoint: "checkpoint".into(),
                purpose: if manager { "manager" } else { "step" }.into(),
                manager,
                reference: "exact-reference".into(),
            };
            fake.responses.borrow_mut().push_back(Ok(Snapshot {
                target: target.clone(),
                revision: (0, 0),
                value: Value::SavedRequest(Some(request.clone())),
            }));
            app.retry_saved_request(&fake, manager);
            let commands = fake.commands.borrow();
            assert!(
                matches!(commands.last().unwrap(), Command::RetrySaved { target: scope, request: capture } if scope == &target && capture == &request)
            );
            assert_eq!(app.composer, "unsent draft");
            if manager {
                assert!(!app.manager_job.as_ref().unwrap().automatic);
                assert!(!app.manager_job.as_ref().unwrap().summary);
            } else {
                assert!(app.runner.is_some());
                app.runner = None;
            }
        }
        app.manager_job = None;
        fake.responses
            .borrow_mut()
            .push_back(Err("stale snapshot".into()));
        app.retry_saved_request(&fake, false);
        assert_eq!(fake.commands.borrow().len(), 2);
        assert_eq!(app.composer, "unsent draft");
        assert!(app.runner.is_none());
    }
}
