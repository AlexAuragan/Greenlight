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
    /// Captured output bound for rendering this observation; never execution authority.
    pub materialized_limit: usize,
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
    limit: usize,
) -> Result<ReviewerInspection> {
    use std::mem::size_of;
    let cp = &snapshot.checkpoint;
    let mut budget = crate::resource_limits::Budget::new(limit);
    budget.charge(size_of::<ReviewerInspection>())?;
    for value in [&cp.id, &cp.session, &cp.branch, &cp.step]
        .into_iter()
        .chain(cp.attempt.iter())
    {
        budget.charge(value.len())?;
    }
    for _ in &snapshot.states {
        budget.charge(size_of::<crate::reviewer_state::ReviewerState>())?;
    }
    for error in &snapshot.errors {
        budget.charge(size_of::<Option<String>>())?;
        budget.charge(error.as_ref().map_or(0, String::len))?;
    }
    for _ in &snapshot.stoppable {
        budget.charge(size_of::<bool>())?;
    }
    // Charge exactly the projected fields, not messages, plans or diagnostic wording.
    // Complete this pass before cloning any field or allocating output containers.
    for job in snapshot.jobs() {
        budget.charge(size_of::<InspectorJob>())?;
        budget.charge(size_of::<bool>())?; // continuable entry
        for value in [&job.id, &job.model, &job.output]
            .into_iter()
            .chain(job.report.iter())
        {
            budget.charge(value.len())?;
        }
        if let Some(agent) = &job.agent {
            if let Some(workspace) = &agent.workspace {
                budget.charge(workspace.id.len())?;
            }
            if let Some(question) = &agent.question {
                budget.charge(question.id.len())?;
                budget.charge(question.text.len())?;
            }
            let stage = agent
                .source
                .as_ref()
                .and_then(|source| source.steps.get(agent.completed.len()));
            if let Some(command) = stage.and_then(|stage| stage.command.as_ref()) {
                budget.charge(command.len())?;
            }
            if let Some(group) = &agent.review {
                for member in &group.members {
                    budget.charge(size_of::<InspectorMember>())?;
                    budget.charge(member.id.len())?;
                    budget.charge(member.model.len())?;
                }
            }
            if let Some(result) = agent.command.as_ref().and_then(|run| run.result.as_ref()) {
                budget.charge(result.output.len())?;
            }
            if let Some(definition) = stage.and_then(|stage| stage.definition.as_ref()) {
                for value in [&definition.workflow, &definition.step, &definition.output] {
                    budget.charge(value.len())?;
                }
            }
            if let Some(source) = &agent.source {
                for value in [&source.workflow, &source.step, &source.output] {
                    budget.charge(value.len())?;
                }
                budget.charge(source.step.len())?; // separate agent.stage copy
            }
        }
    }
    #[cfg(test)]
    PROJECTIONS.with(|count| count.set(count.get() + 1));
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
    Ok(ReviewerInspection {
        materialized_limit: limit,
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
    })
}
impl LiveApplication<'_> {
    pub(super) fn read_reviewer_inspection(
        &self,
        session: &Session,
    ) -> Result<Option<ReviewerInspection>> {
        let Some(snapshot) = self.store.reviewer_snapshot(session)? else {
            return Ok(None);
        };
        let inspection = reviewer_inspection(&snapshot, self.store.limits.materialized_bytes)?;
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

#[cfg(test)]
thread_local! {
    static PROJECTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        child_agent,
        continuation::{Checkpoint, Frame},
        parallel_review::{Job, Snapshot},
    };
    use serde_json::json;

    fn fixture() -> Snapshot {
        let agent: child_agent::State = serde_json::from_value(json!({
            "question": {"id":"question", "text":"Please supply evidence 🚦"},
            "workspace": {"id":"workspace", "head":"head", "source_device":1, "source_inode":1},
            "source": {"workflow":"child", "step":"review", "output":"local.md", "steps":[{
                "id":"review", "prompt":"native instructions", "output":"local.md", "model":null, "inputs":[],
                "command":"printf evidence", "definition":{"workflow":"nested", "step":"check", "output":"nested.md"}
            }]},
            "command":{"request":"request", "command":"printf evidence", "result":{"exit_code":1,"output":"confirmed failure"}},
            "review":{"bundle":null,"members":[{
                "id":"member", "stage":"check", "output":"member.md", "model":"fixture", "messages":[],
                "report":"model advice", "error":null
            }]}
        })).unwrap();
        Snapshot {
            checkpoint: Checkpoint {
                schema_version: 1,
                id: "checkpoint".into(),
                session: "session".into(),
                branch: "branch".into(),
                step: "review".into(),
                attempt: Some("attempt".into()),
                purpose: "parallel-review".into(),
                model: "fixture".into(),
                messages: vec![],
                interaction: None,
                checks: vec![],
                fingerprint: "fingerprint".into(),
                cooldown_until: None,
                frame: Frame::ParallelReview {
                    baseline: "baseline".into(),
                    jobs: vec![Job {
                        provider_profile: None,
                        agent: Some(agent),
                        id: "correctness".into(),
                        output: "review.md".into(),
                        model: "fixture".into(),
                        messages: vec![],
                        report: Some("Retained report".into()),
                    }],
                },
            },
            captured_through: 42,
            states: vec![crate::reviewer_state::ReviewerState {
                status: crate::reviewer_state::ReviewerStatus::WaitingReply,
                queued_guidance: 0,
            }],
            errors: vec![Some("exact diagnostic".into())],
            current: true,
            idle: true,
            stoppable: vec![false],
        }
    }

    #[test]
    fn inspector_checks_borrowed_fields_before_any_projection() {
        for field in 0..19 {
            let mut snapshot = fixture();
            let huge = "é".repeat(16_384);
            let Frame::ParallelReview { jobs, .. } = &mut snapshot.checkpoint.frame else {
                unreachable!()
            };
            let job = &mut jobs[0];
            let agent = job.agent.as_mut().unwrap();
            match field {
                0 => snapshot.checkpoint.id = huge,
                1 => job.id = huge,
                2 => job.model = huge,
                3 => job.output = huge,
                4 => job.report = Some(huge),
                5 => snapshot.errors[0] = Some(huge),
                6 => agent.question.as_mut().unwrap().text = huge,
                7 => agent.question.as_mut().unwrap().id = huge,
                8 => agent.workspace.as_mut().unwrap().id = huge,
                9 => {
                    agent
                        .command
                        .as_mut()
                        .unwrap()
                        .result
                        .as_mut()
                        .unwrap()
                        .output = huge
                }
                10 => agent.source.as_mut().unwrap().workflow = huge,
                11 => agent.source.as_mut().unwrap().step = huge,
                12 => agent.source.as_mut().unwrap().output = huge,
                13 => agent.source.as_mut().unwrap().steps[0].command = Some(huge),
                14 => {
                    agent.source.as_mut().unwrap().steps[0]
                        .definition
                        .as_mut()
                        .unwrap()
                        .workflow = huge
                }
                15 => {
                    agent.source.as_mut().unwrap().steps[0]
                        .definition
                        .as_mut()
                        .unwrap()
                        .step = huge
                }
                16 => {
                    agent.source.as_mut().unwrap().steps[0]
                        .definition
                        .as_mut()
                        .unwrap()
                        .output = huge
                }
                17 => agent.review.as_mut().unwrap().members[0].id = huge,
                _ => agent.review.as_mut().unwrap().members[0].model = huge,
            }
            let before = PROJECTIONS.with(std::cell::Cell::get);
            let error = reviewer_inspection(&snapshot, 8192).unwrap_err();
            assert!(error
                .downcast_ref::<crate::resource_limits::Exceeded>()
                .is_some());
            assert_eq!(
                PROJECTIONS.with(std::cell::Cell::get),
                before,
                "field {field}"
            );
        }
    }

    #[test]
    fn inspector_budget_tracks_structured_fields_not_hidden_messages_or_rendering() {
        let mut snapshot = fixture();
        let inspection = reviewer_inspection(&snapshot, 8192).unwrap();
        assert_eq!(inspection.checkpoint.id, "checkpoint");
        assert_eq!(
            inspection.jobs[0].report.as_deref(),
            Some("Retained report")
        );
        assert_eq!(inspection.errors[0].as_deref(), Some("exact diagnostic"));
        assert_eq!(
            inspection.jobs[0]
                .agent
                .as_ref()
                .unwrap()
                .question
                .as_ref()
                .unwrap()
                .text,
            "Please supply evidence 🚦"
        );
        assert_eq!(
            inspection.jobs[0].details.review.as_ref().unwrap()[0].id,
            "member"
        );
        let exact = inspection.display_with_limit(0, true, 8192).unwrap();
        assert!(exact.contains("Please supply evidence 🚦"));
        assert_eq!(
            inspection.display_with_limit(0, true, exact.len()).unwrap(),
            exact
        );
        assert!(inspection
            .display_with_limit(0, true, exact.len() - 1)
            .is_err());
        assert!(inspection.display_with_limit(0, false, 1).is_err());
        // Execution-only data is intentionally absent from the returned projection.
        snapshot
            .checkpoint
            .messages
            .push(json!({"content":"hidden".repeat(10_000)}));
        let Frame::ParallelReview { jobs, .. } = &mut snapshot.checkpoint.frame else {
            unreachable!()
        };
        jobs[0]
            .messages
            .push(json!({"content":"hidden".repeat(10_000)}));
        jobs[0]
            .agent
            .as_mut()
            .unwrap()
            .source
            .as_mut()
            .unwrap()
            .steps[0]
            .prompt = "hidden".repeat(10_000);
        assert!(reviewer_inspection(&snapshot, 8192).is_ok());
        let before = PROJECTIONS.with(std::cell::Cell::get);
        snapshot.errors = vec![None; 10_000];
        assert!(reviewer_inspection(&snapshot, 8192).is_err());
        assert_eq!(PROJECTIONS.with(std::cell::Cell::get), before);
    }
}
