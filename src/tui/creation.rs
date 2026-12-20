//! Workflow choice and goal drafts are presentation state; saving and starting are separate operations.
use super::*;
#[derive(Default)]
pub(super) struct Form {
    pub workflows: Vec<crate::session_picker::WorkflowChoice>,
    pub cursor: usize,
    pub goal: Option<String>,
    pub error: Option<String>,
}
impl App {
    pub(super) fn create_selected_session(
        &mut self,
        application: &dyn crate::application::Application,
    ) -> Option<Session> {
        let Some(form) = &mut self.new_session else {
            return None;
        };
        if form.goal.is_none() {
            if let Some(choice) = form.workflows.get(form.cursor) {
                if let Some(error) = &choice.error {
                    form.error = Some(error.clone());
                } else {
                    form.goal = Some(self.compose.creation_goal.clone());
                    self.goal_editor.reset();
                    form.error = None;
                }
            }
            return None;
        }
        let Some(choice) = form.workflows.get(form.cursor) else {
            form.error = Some("Cannot create session: No workflow selected".into());
            return None;
        };
        let created =
            match application.create_session(&choice.id, form.goal.as_deref().unwrap_or("")) {
                Ok(session) => session,
                Err(error) => {
                    form.error = Some(format!("Cannot create session: {error:#}"));
                    return None;
                }
            };
        self.new_session = None;
        self.session_query.clear();
        self.requested_session = Some(created.id.clone());
        self.diagnostic = None;
        self.context_detail = None;
        self.details.close();
        self.focus = Focus::Events;
        self.set_content_view(View::Conversation);
        self.follow_activity = true;
        self.activity_query.clear();
        self.compose.creation_goal.clear();
        self.compose.creation_workflow.clear();
        Some(created)
    }
    pub(super) fn start_created_session(
        &mut self,
        application: &dyn crate::application::Application,
        created: &Session,
    ) {
        use crate::application::{Command, Target};
        if self.runner.is_some() || self.manager_job.is_some() || self.summary_running() {
            self.notice = "Created; not started — wait for active work to stop before starting this saved session.".into();
            return;
        }
        // Persistence already succeeded. Never advise creating the session again.
        match application
            .submit(Command::StartSession {
                target: Target::from(created),
                step: created.current_step.clone(),
            })
            .and_then(crate::application::Submission::into_worker)
        {
            Ok(worker) => {
                self.runner = Some(worker);
                self.notice =
                    "Starting workflow. Model output and approval requests will appear here."
                        .into();
            }
            Err(error) => self.notice = format!("Created; not started — {error:#}"),
        }
    }
    pub(super) fn submit_new_session(&mut self, store: &Store) -> Result<()> {
        let application = crate::application::LiveApplication::new(store);
        let Some(created) = self.create_selected_session(&application) else {
            return Ok(());
        };
        if let Err(error) = self.refresh(store) {
            self.notice = format!("Session created; refresh failed and execution was not started: {error:#}. Open the saved session rather than creating it again.");
            return Ok(());
        }
        self.start_created_session(&application, &created);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::{fixture::FakeApplication, Command};
    #[test]
    fn application_creation_keeps_drafts_on_rejection_and_saved_sessions_on_start_failure() {
        let fake = FakeApplication::default();
        fake.workflow_catalogs.borrow_mut().push_back(Ok(vec![
            crate::session_picker::WorkflowChoice {
                id: "demo".into(),
                title: "Demo".into(),
                error: None,
                child_only: false,
                summary: "work".into(),
            },
        ]));
        let mut app = App::new(None);
        app.new_form(&fake).unwrap();
        assert!(app.create_selected_session(&fake).is_none()); // Choosing only opens the goal editor.
        assert!(fake.creations.borrow().is_empty());
        let literal = "  /restart is a goal\nnot a command  ";
        app.new_session.as_mut().unwrap().goal = Some(literal.into());
        fake.created
            .borrow_mut()
            .push_back(Err("definition changed".into()));
        assert!(app.create_selected_session(&fake).is_none());
        assert_eq!(
            app.new_session.as_ref().unwrap().goal.as_deref(),
            Some(literal)
        );
        assert!(app
            .new_session
            .as_ref()
            .unwrap()
            .error
            .as_ref()
            .unwrap()
            .contains("definition changed"));
        let created = Session {
            id: "new-session".into(),
            workflow: "demo".into(),
            goal: literal.trim().into(),
            active_branch: "new-branch".into(),
            current_step: "work".into(),
            status: "ready".into(),
        };
        fake.created.borrow_mut().push_back(Ok(created.clone()));
        let saved = app.create_selected_session(&fake).unwrap();
        assert_eq!(saved.id, created.id);
        assert!(app.new_session.is_none());
        assert!(fake.commands.borrow().is_empty()); // Persistence does not dispatch a worker.
        fake.outcomes
            .borrow_mut()
            .push_back(Err("project busy".into()));
        app.start_created_session(&fake, &saved);
        assert!(app.notice.contains("Created; not started"));
        assert!(app.runner.is_none());
        assert_eq!(app.requested_session.as_deref(), Some("new-session"));
        assert_eq!(fake.creations.borrow().len(), 2); // One rejected creation, one saved creation.
        assert!(fake
            .creations
            .borrow()
            .iter()
            .all(|(workflow, goal)| workflow == "demo" && goal == literal));
        assert!(
            matches!(&fake.commands.borrow()[0], Command::StartSession { target, step } if target.session == "new-session" && target.branch == "new-branch" && step == "work")
        );
        // An explicit retry starts the saved target; it never creates another session.
        app.start_created_session(&fake, &saved);
        assert!(app.runner.is_some());
        assert_eq!(fake.creations.borrow().len(), 2);
        assert_eq!(fake.workers.borrow().len(), 1);
        app.start_created_session(&fake, &saved);
        assert_eq!(fake.commands.borrow().len(), 2); // A local active worker prevents another dispatch.
    }
}
