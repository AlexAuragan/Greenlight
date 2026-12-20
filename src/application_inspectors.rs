//! Neutral reviewer inspector facts. Checkpoints, messages and tool plans stay in the backend.
use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewerIdentity {
    pub id: String,
    pub session: String,
    pub branch: String,
    pub step: String,
    pub attempt: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewerCapture {
    pub checkpoint: ReviewerIdentity,
    pub through: i64,
}
#[derive(Clone, Debug)]
pub struct InspectorAgent {
    pub writer: bool,
    pub workspace: Option<String>,
    pub stage: Option<String>,
    pub command_uncertain: bool,
    pub question: Option<crate::child_agent::Question>,
}
#[derive(Clone, Debug)]
pub struct InspectorJob {
    pub id: String,
    pub model: String,
    pub output: String,
    pub report: Option<String>,
    pub agent: Option<InspectorAgent>,
    /// Existing diagnostic text, not instructions or execution authority.
    pub detail: String,
}
#[derive(Clone, Debug)]
pub struct ReviewerInspection {
    pub checkpoint: ReviewerIdentity,
    pub captured_through: i64,
    pub states: Vec<String>,
    pub errors: Vec<Option<String>>,
    pub current: bool,
    pub idle: bool,
    pub stoppable: Vec<bool>,
    pub continuable: Vec<bool>,
    pub jobs: Vec<InspectorJob>,
}
impl ReviewerInspection {
    pub fn jobs(&self) -> &[InspectorJob] {
        &self.jobs
    }
    pub fn can_continue(&self, index: usize) -> bool {
        self.current && self.idle && self.continuable.get(index) == Some(&true)
    }
    pub fn capture(&self) -> ReviewerCapture {
        ReviewerCapture {
            checkpoint: self.checkpoint.clone(),
            through: self.captured_through,
        }
    }
}
impl LiveApplication<'_> {
    pub(super) fn read_reviewer_inspection(
        &self,
        session: &Session,
    ) -> Result<Option<ReviewerInspection>> {
        let Some(snapshot) = self.store.reviewer_snapshot(session)? else {
            return Ok(None);
        };
        let cp = &snapshot.checkpoint;
        let mut budget = crate::resource_limits::Budget::new(self.store.limits.materialized_bytes);
        let mut jobs = Vec::new();
        for (index, job) in snapshot.jobs().iter().enumerate() {
            let detail = snapshot.display(index, true);
            budget.charge(detail.len() + job.report.as_ref().map_or(0, String::len) + 256)?;
            jobs.push(InspectorJob {
                id: job.id.clone(),
                model: job.model.clone(),
                output: job.output.clone(),
                report: job.report.clone(),
                detail,
                agent: job.agent.as_ref().map(|agent| InspectorAgent {
                    writer: agent.writer,
                    workspace: agent
                        .workspace
                        .as_ref()
                        .map(|workspace| workspace.id.clone()),
                    stage: agent.source.as_ref().map(|source| source.step.clone()),
                    command_uncertain: agent
                        .command
                        .as_ref()
                        .is_some_and(|command| command.result.is_none()),
                    question: agent.question.clone(),
                }),
            });
        }
        Ok(Some(ReviewerInspection {
            checkpoint: ReviewerIdentity {
                id: cp.id.clone(),
                session: cp.session.clone(),
                branch: cp.branch.clone(),
                step: cp.step.clone(),
                attempt: cp.attempt.clone(),
            },
            captured_through: snapshot.captured_through,
            continuable: (0..jobs.len())
                .map(|index| snapshot.can_continue(index))
                .collect(),
            jobs,
            states: snapshot.states,
            errors: snapshot.errors,
            current: snapshot.current,
            idle: snapshot.idle,
            stoppable: snapshot.stoppable,
        }))
    }
    pub(super) fn read_reviewer_transcript(
        &self,
        session: &Session,
        capture: &ReviewerCapture,
        job: &str,
    ) -> Result<String> {
        if capture.checkpoint.session != session.id
            || capture.checkpoint.branch != session.active_branch
        {
            bail!("Reviewer transcript scope changed");
        }
        let snapshot = self
            .store
            .reviewer_snapshot_at(session, Some(capture.through))?
            .context("Recorded reviewer capture unavailable")?;
        let cp = &snapshot.checkpoint;
        if cp.id != capture.checkpoint.id
            || cp.attempt != capture.checkpoint.attempt
            || cp.step != capture.checkpoint.step
        {
            bail!("Reviewer transcript capture changed; no other conversation opened");
        }
        let index = snapshot
            .jobs()
            .iter()
            .position(|candidate| candidate.id == job)
            .context("Agent not present in captured group")?;
        self.store.child_conversation(session, &snapshot, index)
    }
}
