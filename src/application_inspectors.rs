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
    pub details: InspectorDetails,
}
/// Diagnostic observations only: no messages, continuation frames or executable plans.
#[derive(Clone, Debug, Default)]
pub struct InspectorDetails {
    pub profile: Option<crate::child_agent::StageKind>,
    pub declared_command: Option<String>,
    pub review: Option<Vec<InspectorMember>>,
    pub command: Option<CommandObservation>,
    pub definition: Option<DefinitionObservation>,
    pub source: Option<DefinitionObservation>,
    pub progress: Option<(usize, usize)>,
}
#[derive(Clone, Debug)]
pub struct InspectorMember {
    pub id: String,
    pub model: String,
    pub report_saved: bool,
    pub failed: bool,
}
#[derive(Clone, Debug)]
pub enum CommandObservation {
    Uncertain,
    Returned { exit_code: i32, output: String },
}
#[derive(Clone, Debug)]
pub struct DefinitionObservation {
    pub workflow: String,
    pub step: String,
    pub output: String,
}
#[derive(Clone, Debug)]
pub struct ReviewerInspection {
    pub checkpoint: ReviewerIdentity,
    pub captured_through: i64,
    pub states: Vec<crate::reviewer_state::ReviewerState>,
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
/// Shared pure projection used by application reads and CLI diagnostic formatting.
pub(crate) fn reviewer_inspection(
    snapshot: &crate::parallel_review::Snapshot,
) -> ReviewerInspection {
    let cp = &snapshot.checkpoint;
    let jobs = snapshot
        .jobs()
        .iter()
        .map(|job| {
            let agent = job.agent.as_ref();
            let stage =
                agent.and_then(|agent| agent.source.as_ref()?.steps.get(agent.completed.len()));
            InspectorJob {
                id: job.id.clone(),
                model: job.model.clone(),
                output: job.output.clone(),
                report: job.report.clone(),
                details: InspectorDetails {
                    profile: agent.map(|agent| agent.kind()),
                    declared_command: stage.and_then(|stage| stage.command.clone()),
                    review: agent.and_then(|agent| agent.review.as_ref()).map(|group| {
                        group
                            .members
                            .iter()
                            .map(|member| InspectorMember {
                                id: member.id.clone(),
                                model: member.model.clone(),
                                report_saved: member.report.is_some(),
                                failed: member.error.is_some(),
                            })
                            .collect()
                    }),
                    command: agent.and_then(|agent| agent.command.as_ref()).map(|run| {
                        match &run.result {
                            Some(result) => CommandObservation::Returned {
                                exit_code: result.exit_code,
                                output: result.output.clone(),
                            },
                            None => CommandObservation::Uncertain,
                        }
                    }),
                    definition: stage.and_then(|stage| stage.definition.as_ref()).map(
                        |definition| DefinitionObservation {
                            workflow: definition.workflow.clone(),
                            step: definition.step.clone(),
                            output: definition.output.clone(),
                        },
                    ),
                    source: agent.and_then(|agent| agent.source.as_ref()).map(|source| {
                        DefinitionObservation {
                            workflow: source.workflow.clone(),
                            step: source.step.clone(),
                            output: source.output.clone(),
                        }
                    }),
                    progress: agent.and_then(|agent| {
                        agent
                            .source
                            .as_ref()
                            .filter(|source| !source.steps.is_empty())
                            .map(|source| {
                                (
                                    agent.completed.len() + usize::from(job.report.is_some()),
                                    source.steps.len(),
                                )
                            })
                    }),
                },
                agent: agent.map(|agent| InspectorAgent {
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
            }
        })
        .collect::<Vec<_>>();
    ReviewerInspection {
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
        states: snapshot.states.clone(),
        errors: snapshot.errors.clone(),
        current: snapshot.current,
        idle: snapshot.idle,
        stoppable: snapshot.stoppable.clone(),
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
        let inspection = reviewer_inspection(&snapshot);
        let mut budget = crate::resource_limits::Budget::new(self.store.limits.materialized_bytes);
        for (index, job) in inspection.jobs.iter().enumerate() {
            // Preserve the existing diagnostic/report materialization charge.
            budget.charge(
                inspection.display(index, true).len()
                    + job.report.as_ref().map_or(0, String::len)
                    + 256,
            )?;
        }
        Ok(Some(inspection))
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
