//! Reviewer inspector presentation and scoped application reads, without executable checkpoints.
use super::*;
use crate::application::{Application, Query, ReviewerInspection, Target, Value};

pub(super) fn read(
    application: &dyn Application,
    session: &Session,
) -> Result<Option<ReviewerInspection>> {
    let target = Target::from(session);
    let (_, value) = application
        .query(&target, Query::ReviewerInspection)?
        .unpack(&target)?;
    let Value::ReviewerInspection(snapshot) = value else {
        bail!("Unexpected reviewer inspector snapshot")
    };
    let Some(snapshot) = snapshot else {
        return Ok(None);
    };
    if snapshot.checkpoint.session != session.id
        || snapshot.checkpoint.branch != session.active_branch
    {
        bail!("Reviewer inspector scope changed");
    }
    let count = snapshot.jobs.len();
    if [
        snapshot.states.len(),
        snapshot.errors.len(),
        snapshot.stoppable.len(),
        snapshot.continuable.len(),
    ]
    .iter()
    .any(|length| *length != count)
    {
        bail!("Incomplete reviewer inspector snapshot");
    }
    Ok(Some(*snapshot))
}
pub(super) fn transcript(
    application: &dyn Application,
    session: &Session,
    snapshot: &ReviewerInspection,
    index: usize,
) -> Result<String> {
    if snapshot.checkpoint.session != session.id
        || snapshot.checkpoint.branch != session.active_branch
    {
        bail!("Reviewer transcript scope changed")
    }
    let job = snapshot.jobs().get(index).context("No selected agent")?;
    let target = Target::from(session);
    let (_, value) = application
        .query(
            &target,
            Query::ReviewerTranscript {
                capture: snapshot.capture(),
                job: job.id.clone(),
            },
        )?
        .unpack(&target)?;
    let Value::ReviewerTranscript(text) = value else {
        bail!("Unexpected reviewer transcript snapshot")
    };
    Ok(text)
}
impl ReviewerInspection {
    pub fn display(&self, selected: usize, report: bool) -> String {
        if report {
            let text = self
                .jobs()
                .get(selected)
                .map(|job| job.detail.clone())
                .unwrap_or_default();
            return if self.current {
                text
            } else {
                text.replace(
                    "Saved group · retry requires idle ownership and unchanged context",
                    "Retained group · read-only; reviewer retry unavailable",
                )
                .replace(
                    "[r] Reply to this child · literal text, not tool permission.",
                    "Historical question · read-only",
                )
                .replace(
                    "[t] Continue selected child when the active worker stops; a reply is saved.",
                    "Historical question · read-only",
                )
            };
        }
        let mut out = format!(
            "Reviewers · {}\n{}\nReports are model-authored advice, not verification.\n\n",
            self.checkpoint.step,
            if self.current {
                "Saved group · retry requires idle ownership and unchanged context"
            } else {
                "Retained group · read-only; reviewer retry unavailable"
            }
        );
        for (index, job) in self.jobs().iter().enumerate() {
            out.push_str(&format!(
                "{} {} · {}\n    {} · {}{}\n",
                if selected == index { "›" } else { " " },
                job.id,
                self.states[index],
                job.model,
                job.output,
                job.agent
                    .as_ref()
                    .and_then(|agent| agent.stage.as_ref())
                    .map(|source| format!(" · step {}", source))
                    .unwrap_or_default()
            ));
            if let Some(error) = &self.errors[index] {
                out.push_str(&format!(
                    "    {}\n",
                    error.chars().take(240).collect::<String>()
                ));
            }
        }
        out.push_str("\nArrows select · Enter reads a retained report · Refresh updates this snapshot.\nRetry selected runs one unfinished reviewer; earlier reports remain saved.\nStop active execution before retrying. No report is applied as code.\n");
        out
    }
}

impl App {
    pub(super) fn stop_inspected_reviewer(&mut self, application: &dyn Application) {
        let result = (|| -> Result<_> {
            let session = self.session().context("No selected session")?;
            let snapshot = self
                .details
                .reviewers
                .as_ref()
                .context("No reviewer snapshot")?;
            if snapshot.checkpoint.session != session.id
                || snapshot.checkpoint.branch != session.active_branch
            {
                bail!("Reviewer scope changed")
            }
            let job = snapshot
                .jobs()
                .get(self.details.reviewer_index)
                .context("No selected reviewer")?;
            application.submit(crate::application::Command::StopReviewer {
                target: Target::from(session),
                checkpoint: snapshot.checkpoint.id.clone(),
                job: job.id.clone(),
            })
        })();
        self.notice = match result {
            Ok(crate::application::Submission::Saved { .. }) => "Reviewer cancellation requested; wait for acknowledgement. Its sibling continues; completion/billing may be uncertain.".into(),
            Ok(crate::application::Submission::Worker(_)) => "Unexpected cancellation outcome; inspect current state before retrying.".into(),
            Err(error) => format!("Reviewer stop not requested: {error:#}"),
        };
    }
    pub(super) fn continue_inspected_reviewer(
        &mut self,
        application: &dyn Application,
    ) -> Result<()> {
        if self.runner.is_some() || self.manager_job.is_some() {
            self.notice = "Stop active execution before retrying a reviewer.".into();
            return Ok(());
        }
        let session = self.session().context("No selected session")?;
        let snapshot = self
            .details
            .reviewers
            .as_ref()
            .context("No reviewer snapshot")?;
        if snapshot.checkpoint.session != session.id
            || snapshot.checkpoint.branch != session.active_branch
        {
            bail!("Reviewer scope changed")
        }
        let job = snapshot
            .jobs()
            .get(self.details.reviewer_index)
            .context("No selected reviewer")?;
        if !snapshot.can_continue(self.details.reviewer_index) {
            self.notice = if job
                .agent
                .as_ref()
                .is_some_and(|state| state.command_uncertain)
            {
                "Command outcome uncertain; replay refused. Inspect the conversation and sandbox recovery, then use a fresh attempt.".into()
            } else {
                "Reviewer is historical, active or already retained; refresh before retrying."
                    .into()
            };
            return Ok(());
        }
        let worker = application
            .submit(crate::application::Command::ContinueReviewer {
                target: Target::from(session),
                checkpoint: snapshot.checkpoint.id.clone(),
                job: job.id.clone(),
            })?
            .into_worker()?;
        self.runner = Some(worker);
        self.details.close();
        self.clear_diagnostic();
        self.result_open = false;
        self.notice = "Validating selected reviewer and saved workspace; other reviewers will not be dispatched.".into();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::{
        fixture::FakeApplication, Command, InspectorAgent, InspectorJob, ReviewerIdentity, Snapshot,
    };
    fn fixture() -> (Session, ReviewerInspection) {
        let session = Session {
            id: "fixture".into(),
            workflow: "demo".into(),
            goal: "Goal".into(),
            active_branch: "branch".into(),
            current_step: "review".into(),
            status: "blocked".into(),
        };
        let inspector = ReviewerInspection {
            checkpoint: ReviewerIdentity {
                id: "checkpoint".into(),
                session: session.id.clone(),
                branch: session.active_branch.clone(),
                step: "review".into(),
                attempt: Some("attempt".into()),
            },
            captured_through: 42,
            states: vec!["Waiting for your reply".into()],
            errors: vec![None],
            current: true,
            idle: true,
            stoppable: vec![false],
            continuable: vec![true],
            jobs: vec![InspectorJob {
                id: "reader".into(),
                model: "fixture-model".into(),
                output: "report.md".into(),
                report: None,
                detail: "Captured question details".into(),
                agent: Some(InspectorAgent {
                    writer: false,
                    workspace: None,
                    stage: None,
                    command_uncertain: false,
                    question: Some(crate::child_agent::Question {
                        id: "question".into(),
                        text: "Supply evidence".into(),
                    }),
                }),
            }],
        };
        (session, inspector)
    }
    #[test]
    fn application_reviewer_inspection_and_transcript_use_captured_scope_without_workers() {
        let (session, inspector) = fixture();
        let fake = FakeApplication::default();
        fake.responses.borrow_mut().push_back(Ok(Snapshot {
            target: Target::from(&session),
            revision: (1, 42),
            value: Value::ReviewerInspection(Some(Box::new(inspector.clone()))),
        }));
        let opened = read(&fake, &session).unwrap().unwrap();
        assert_eq!(
            opened.jobs()[0]
                .agent
                .as_ref()
                .unwrap()
                .question
                .as_ref()
                .unwrap()
                .id,
            "question"
        );
        fake.responses.borrow_mut().push_back(Ok(Snapshot {
            target: Target::from(&session),
            revision: (1, 43),
            value: Value::ReviewerTranscript("frozen input and error feedback".into()),
        }));
        assert_eq!(
            transcript(&fake, &session, &opened, 0).unwrap(),
            "frozen input and error feedback"
        );
        assert!(
            matches!(&fake.queries.borrow()[1].1, Query::ReviewerTranscript { capture, job } if capture.through == 42 && capture.checkpoint.id == "checkpoint" && job == "reader")
        );
        let mut malformed = inspector;
        malformed.states.clear();
        fake.responses.borrow_mut().push_back(Ok(Snapshot {
            target: Target::from(&session),
            revision: (1, 43),
            value: Value::ReviewerInspection(Some(Box::new(malformed))),
        }));
        assert!(read(&fake, &session).is_err());
        fake.responses.borrow_mut().push_back(Ok(Snapshot {
            target: Target {
                session: session.id.clone(),
                branch: "foreign".into(),
            },
            revision: (1, 44),
            value: Value::ReviewerTranscript("wrong transcript".into()),
        }));
        assert!(transcript(&fake, &session, &opened, 0).is_err());
        assert_eq!(opened.captured_through, 42);
        assert!(fake.commands.borrow().is_empty());
        assert!(fake.workers.borrow().is_empty());
    }
    #[test]
    fn application_reviewer_controls_keep_exact_targets_and_retain_inspection_on_rejection() {
        let (session, inspector) = fixture();
        let fake = FakeApplication::default();
        let mut app = App::new(Some(&session.id));
        app.sessions = vec![session.clone()];
        app.details.reviewers = Some(inspector.clone());
        app.composer = "unsent draft".into();
        app.stop_inspected_reviewer(&fake);
        assert!(app.notice.contains("cancellation requested"));
        assert!(
            matches!(&fake.commands.borrow()[0], Command::StopReviewer { target, checkpoint, job } if target == &Target::from(&session) && checkpoint == "checkpoint" && job == "reader")
        );
        fake.outcomes
            .borrow_mut()
            .push_back(Err("checkpoint changed".into()));
        assert!(app.continue_inspected_reviewer(&fake).is_err());
        assert!(app.details.reviewers.is_some());
        assert_eq!(app.composer, "unsent draft");
        assert!(app.runner.is_none());
        assert!(
            matches!(&fake.commands.borrow()[1], Command::ContinueReviewer { target, checkpoint, job } if target == &Target::from(&session) && checkpoint == "checkpoint" && job == "reader")
        );
        app.details.reviewers.as_mut().unwrap().current = false;
        app.continue_inspected_reviewer(&fake).unwrap();
        assert_eq!(fake.commands.borrow().len(), 2);
        app.details.reviewers = Some(inspector.clone());
        let uncertain = app.details.reviewers.as_mut().unwrap();
        uncertain.continuable[0] = false;
        uncertain.jobs[0].agent.as_mut().unwrap().command_uncertain = true;
        app.continue_inspected_reviewer(&fake).unwrap();
        assert!(app.notice.contains("Command outcome uncertain"));
        assert_eq!(fake.commands.borrow().len(), 2);
        app.details.reviewers = Some(inspector);
        app.continue_inspected_reviewer(&fake).unwrap();
        assert!(app.runner.is_some());
        assert!(app.details.reviewers.is_none());
        assert_eq!(fake.workers.borrow().len(), 1);
        assert_eq!(app.composer, "unsent draft");
    }
}
