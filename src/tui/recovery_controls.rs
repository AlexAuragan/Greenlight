//! Explicit owner/MCP recovery commands. Recovery never starts a worker or replays remote effects.
use super::*;
use crate::application::{Application, Command, Submission, Target};
impl App {
    pub(super) fn recover_selected_owner(
        &mut self,
        application: &dyn Application,
    ) -> Result<String> {
        if self.runner.is_some() {
            bail!("A local worker is active. No work resumed")
        }
        let session = self.session().context("No selected session")?;
        let result = application.submit(Command::RecoverOwner {
            target: Target::from(session),
        })?;
        let Submission::OwnerRecovered { message } = result else {
            bail!("Unexpected recovery outcome; inspect recorded state before retrying")
        };
        Ok(message)
    }
    pub(super) fn open_mcp_recovery(&mut self, application: &dyn Application) {
        match application.mcp_report() {
            Ok(report) => {
                self.clear_diagnostic();
                self.context_detail = Some(report);
                self.detail_scroll = 0;
                self.composer.clear();
            }
            Err(error) => self.raise_diagnostic(format!("MCP outcomes unavailable: {error:#}")),
        }
    }
    pub(super) fn acknowledge_mcp_recovery(
        &mut self,
        application: &dyn Application,
        id: &str,
        note: &str,
    ) {
        if self.runner.is_some() || self.manager_job.is_some() {
            self.notice = "Stop execution before acknowledging remote effects.".into();
            return;
        }
        if let Err(error) = application.acknowledge_mcp(id, note) {
            self.raise_diagnostic(format!("MCP recovery refused: {error:#}"));
            return;
        }
        self.composer.clear();
        self.detail_scroll = 0;
        self.notice = match application.mcp_report() {
            Ok(report) => {
                self.context_detail = Some(report);
                "Recovery note recorded. No remote call was rerun or verified; workflow stays stopped.".into()
            }
            Err(error) => {
                self.context_detail = None;
                format!("Recovery note recorded; report unavailable: {error:#}. No remote call was rerun or verified; workflow stays stopped.")
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::fixture::FakeApplication;
    #[test]
    fn application_recovery_preserves_drafts_on_refusal_and_distinguishes_acknowledgement_from_report_failure(
    ) {
        let session = Session {
            id: "fixture".into(),
            workflow: "demo".into(),
            goal: "Goal".into(),
            active_branch: "branch".into(),
            current_step: "work".into(),
            status: "running".into(),
        };
        let fake = FakeApplication::default();
        let mut app = App::new(Some(&session.id));
        app.sessions = vec![session.clone()];
        app.composer = "/mcp".into();
        fake.mcp_reports
            .borrow_mut()
            .push_back(Ok("Recorded uncertain outcome".into()));
        app.open_mcp_recovery(&fake);
        assert_eq!(
            app.context_detail.as_deref(),
            Some("Recorded uncertain outcome")
        );
        assert!(app.composer.is_empty());
        app.composer = "recovery draft".into();
        *fake.mcp_error.borrow_mut() = Some("project busy".into());
        app.acknowledge_mcp_recovery(&fake, "intent-id", "literal note");
        assert_eq!(app.composer, "recovery draft");
        assert!(app
            .diagnostic
            .as_ref()
            .unwrap()
            .contains("MCP recovery refused"));
        app.clear_diagnostic();
        *fake.mcp_error.borrow_mut() = None;
        fake.mcp_reports
            .borrow_mut()
            .push_back(Err("report unavailable".into()));
        app.acknowledge_mcp_recovery(&fake, "intent-id", "literal note");
        assert!(app.composer.is_empty());
        assert!(app.context_detail.is_none());
        assert!(app
            .notice
            .contains("Recovery note recorded; report unavailable"));
        assert!(app.notice.contains("No remote call was rerun or verified"));
        assert_eq!(
            fake.mcp_notes.borrow().as_slice(),
            &[
                ("intent-id".into(), "literal note".into()),
                ("intent-id".into(), "literal note".into())
            ]
        );
        app.composer = "unsent instruction".into();
        assert!(app
            .recover_selected_owner(&fake)
            .unwrap()
            .contains("no work resumed"));
        assert!(
            matches!(&fake.commands.borrow()[0], Command::RecoverOwner { target } if target == &Target::from(&session))
        );
        fake.outcomes
            .borrow_mut()
            .push_back(Err("branch changed".into()));
        assert!(app.recover_selected_owner(&fake).is_err());
        assert_eq!(app.composer, "unsent instruction");
        assert!(fake.workers.borrow().is_empty());
        let worker = fake
            .submit(Command::StartSession {
                target: Target::from(&session),
                step: "work".into(),
            })
            .unwrap()
            .into_worker()
            .unwrap();
        app.runner = Some(worker);
        let commands = fake.commands.borrow().len();
        let notes = fake.mcp_notes.borrow().len();
        assert!(app.recover_selected_owner(&fake).is_err());
        app.acknowledge_mcp_recovery(&fake, "intent-id", "not sent while running");
        assert_eq!(fake.commands.borrow().len(), commands);
        assert_eq!(fake.mcp_notes.borrow().len(), notes);
        assert_eq!(app.composer, "unsent instruction");
    }
}
