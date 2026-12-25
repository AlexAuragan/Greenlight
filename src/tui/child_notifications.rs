//! Read-only current-child question notifications. Opening one never sends it.
use super::*;

#[derive(Default)]
pub(super) struct Questions {
    pub generation: Option<(String, String, (u64, i64))>,
    pub pending: Vec<compose::ReviewerTarget>,
    pub error: Option<String>,
    pub announcement: Option<String>,
}
impl App {
    pub(super) fn refresh_question_notifications(
        &mut self,
        application: &dyn crate::application::Application,
        session: &Session,
        generation: (String, String, (u64, i64)),
    ) {
        if self.questions.generation.as_ref() == Some(&generation) {
            return;
        }
        let same_scope = self
            .questions
            .generation
            .as_ref()
            .is_some_and(|old| old.0 == session.id && old.1 == session.active_branch);
        let previous = if same_scope {
            self.questions
                .pending
                .iter()
                .filter_map(|target| target.question.as_ref().map(|q| q.id.clone()))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        self.questions = Questions {
            generation: Some(generation),
            ..Default::default()
        };
        use crate::application::{Query, Target, Value};
        let target = Target::from(session);
        let result = application
            .query(&target, Query::Reviewers)
            .and_then(|snapshot| snapshot.unpack(&target))
            .and_then(|(_, value)| {
                let Value::Reviewers(reviewers) = value else {
                    bail!("Unexpected application question snapshot");
                };
                Ok(reviewers)
            });
        match result {
            Ok(Some(snapshot)) if snapshot.current => {
                self.questions.pending = snapshot
                    .jobs
                    .into_iter()
                    .filter(|job| job.target.question.is_some())
                    .map(|job| job.target)
                    .collect();
                if let Some(target) = self.questions.pending.iter().find(|target| {
                    target
                        .question
                        .as_ref()
                        .is_some_and(|q| !previous.contains(&q.id))
                }) {
                    self.questions.announcement = Some(format!("{} needs your answer · {} pending · [a] opens the conversation. Esc postpones without answering.", super::safe_display(&target.job), self.questions.pending.len()));
                }
            }
            Ok(_) => {}
            Err(error) => {
                self.questions.error = Some(format!("Question status unavailable: {error:#}"))
            }
        }
    }
    pub(super) fn open_pending_question(
        &mut self,
        root: &Path,
        application: &dyn crate::application::Application,
    ) -> Result<bool> {
        if let Some(error) = &self.questions.error {
            bail!("{error}");
        }
        let session = self.session().cloned().context("No selected session")?;
        let scope = self
            .questions
            .generation
            .as_ref()
            .context("Refresh question status first")?;
        if scope.0 != session.id || scope.1 != session.active_branch {
            bail!("Session or branch changed; refresh questions first");
        }
        let Some(target) = self.questions.pending.first().cloned() else {
            self.notice = "No unanswered child questions in this session.".into();
            return Ok(false);
        };
        let snapshot = crate::tui::reviewers::read(application, &session)?
            .context("Child group no longer available")?;
        let index = snapshot
            .jobs()
            .iter()
            .enumerate()
            .find(|(index, job)| {
                job.id == target.job
                    && snapshot.current
                    && snapshot.checkpoint.attempt == target.attempt
                    && snapshot.states[*index] == "Waiting for your reply"
                    && job
                        .agent
                        .as_ref()
                        .and_then(|state| state.question.as_ref())
                        .is_some_and(|question| {
                            target
                                .question
                                .as_ref()
                                .is_some_and(|old| old.id == question.id)
                        })
            })
            .map(|(index, _)| index)
            .context(
                "Question changed or was answered; refresh before opening another conversation",
            )?;
        self.close_navigator();
        self.clear_diagnostic();
        self.artifact_browser = None;
        self.context_detail = None;
        self.details.reviewers = Some(snapshot);
        self.details.reviewer_index = index;
        self.activate(shell::Action::ReplyChild, root, application)
    }
}
