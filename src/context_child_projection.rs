//! Scoped child memory links. No trigger or activation command is installed.
use crate::{
    context_child::{Actor, Kind},
    context_memory::{load_messages, project, Candidate},
    context_plan::{Boundary, Plan},
    continuation::{Checkpoint, Frame},
    conversation_dump,
    store::{Session, Store},
};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub(crate) fn has_links(frame: &Frame) -> bool {
    matches!(frame, Frame::ParallelReview { jobs, .. } if jobs.iter().any(|job| {
        job.agent.as_ref().is_some_and(|state| state.projection.is_some()
            || state.completed.iter().any(|stage| stage.projection.is_some()))
    }))
}
pub(crate) fn eligible(plan: &Plan) -> Result<()> {
    let actor = plan.actor.as_ref().context("Missing child actor")?;
    if actor.kind != Kind::ReadAgent
        || actor.member.is_some()
        || plan.boundary != Boundary::NewRequest
        || plan.candidates.is_empty()
    {
        bail!("Child memory requires a fresh read-agent boundary with eligible closed tools; writers, frozen reports and host stages remain unsupported");
    }
    Ok(())
}
pub(crate) fn validate_candidate(store: &Store, candidate: &Candidate, plan: &Plan) -> Result<()> {
    eligible(plan)?;
    let source = candidate
        .source_checkpoint
        .as_ref()
        .context("Missing child source checkpoint")?;
    let cp: Checkpoint =
        serde_json::from_value(conversation_dump::load_message(store, &source.blob)?)?;
    if plan.supervisor.as_deref() != Some(source.blob.as_str())
        || cp.id != source.id
        || cp.fingerprint != candidate.fingerprint
    {
        bail!("Child candidate supervisor/fingerprint mismatch");
    }
    let retained = load_messages(
        store,
        plan.retained_messages
            .as_ref()
            .context("Missing retained child evidence")?,
    )?;
    let projected = project(
        plan,
        &retained,
        &candidate.memory,
        candidate.contract()?,
        candidate.progress.as_ref(),
    )?;
    if projected
        != load_messages(
            store,
            candidate
                .retained_projection
                .as_ref()
                .context("Missing retained child projection")?,
        )?
        || plan.actor.as_ref().unwrap().prepare(&projected)
            != load_messages(store, &candidate.prepared_messages)?
    {
        bail!("Child retained/prepared projection mismatch");
    }
    let Frame::ParallelReview { jobs, .. } = &cp.frame else {
        bail!("Missing child supervisor frame");
    };
    if jobs
        .iter()
        .find(|job| job.id == plan.actor.as_ref().unwrap().job)
        .and_then(|job| job.agent.as_ref())
        .is_none_or(|state| state.projection.is_some())
    {
        bail!("Missing child source or repeated child compaction");
    }
    Ok(())
}
impl Store {
    pub(crate) fn validate_child_projections(
        &self,
        s: &Session,
        cp: &Checkpoint,
        committed: bool,
    ) -> Result<()> {
        let history = if has_links(&cp.frame) {
            Some(self.history(s)?)
        } else {
            None
        };
        self.validate_child_projections_from_history(
            s,
            cp,
            committed,
            history.as_deref().map_or(&[], Vec::as_slice),
        )
    }
    /// A caller already observing a read transaction supplies that same history;
    /// never promote transaction-local rows into the connection-wide cache.
    pub(crate) fn validate_child_projections_from_history(
        &self,
        s: &Session,
        cp: &Checkpoint,
        committed: bool,
        history: &[(i64, String, String, String)],
    ) -> Result<()> {
        if !has_links(&cp.frame) {
            if cp.schema_version == 16 {
                bail!("Child projection checkpoint is missing its links");
            }
            return Ok(());
        }
        if cp.schema_version != 16 || cp.purpose != crate::parallel_review::PURPOSE {
            bail!("Child projection requires a version-16 supervisor");
        }
        let Frame::ParallelReview { jobs, .. } = &cp.frame else {
            unreachable!()
        };
        let mut seen = BTreeSet::new();
        for job in jobs {
            let Some(state) = &job.agent else { continue };
            let active = state
                .projection
                .as_ref()
                .map(|id| (id, state.completed.len(), &job.messages, None));
            let archived = state
                .completed
                .iter()
                .enumerate()
                .filter_map(|(index, stage)| {
                    stage
                        .projection
                        .as_ref()
                        .map(|id| (id, index, &stage.messages, Some(stage.step.as_str())))
                });
            for (id, index, messages, archived_step) in active.into_iter().chain(archived) {
                if !seen.insert(id) {
                    bail!("Child projection reused across stages/jobs");
                }
                let candidate = self.context_memory_from_history(s, id, history)?;
                let actor = candidate
                    .actor
                    .as_ref()
                    .context("Root memory cannot be a child projection")?;
                let workflow = state.source.as_ref().map(|source| source.workflow.as_str());
                let step = archived_step
                    .or_else(|| state.source.as_ref().map(|source| source.step.as_str()));
                if actor.job != job.id
                    || actor.stage_index != index
                    || actor.workflow.as_deref() != workflow
                    || actor.stage.as_deref() != step
                    || candidate.branch != cp.branch
                    || candidate.step != cp.step
                    || cp.attempt.as_deref() != Some(candidate.attempt.as_str())
                    || candidate.fingerprint != cp.fingerprint
                    || !messages.starts_with(&load_messages(
                        self,
                        candidate
                            .retained_projection
                            .as_ref()
                            .context("Missing child projected input")?,
                    )?)
                {
                    bail!("Child projection scope or retained prefix changed");
                }
                if archived_step.is_none() {
                    let current = Actor::job(job, &actor.run, &actor.owner, &actor.scope);
                    if current.kind != actor.kind
                        || current.model != actor.model
                        || current.provider_profile != actor.provider_profile
                        || current.output != actor.output
                    {
                        bail!("Child projection route/output changed");
                    }
                }
                if committed
                    && !history.iter().any(|e| {
                        e.2 == "context.child-projection-linked"
                            && serde_json::from_str::<Value>(&e.3).ok().is_some_and(|v| {
                                v["blob"] == *id && v["job"] == job.id && v["stage_index"] == index
                            })
                    })
                {
                    bail!("Child projection has no committed activation link");
                }
            }
        }
        Ok(())
    }
    /// Inside save_continuation's transaction; first publication may replace only one fresh child.
    pub(crate) fn link_child_projections(&self, s: &Session, cp: &Checkpoint) -> Result<()> {
        self.validate_child_projections(s, cp, false)?;
        if cp.purpose == "manager" {
            return Ok(());
        }
        if let Some(old) = self
            .pending_continuation(s, false)?
            .filter(|old| old.attempt == cp.attempt && old.step == cp.step && has_links(&old.frame))
        {
            let links = |frame: &Frame| -> BTreeSet<String> {
                let Frame::ParallelReview { jobs, .. } = frame else {
                    return BTreeSet::new();
                };
                jobs.iter()
                    .filter_map(|job| job.agent.as_ref())
                    .flat_map(|state| {
                        state
                            .projection
                            .iter()
                            .chain(
                                state
                                    .completed
                                    .iter()
                                    .filter_map(|stage| stage.projection.as_ref()),
                            )
                            .cloned()
                    })
                    .collect()
            };
            let finalizing = cp.purpose == crate::parallel_review::PURPOSE
                && matches!(cp.frame, Frame::Verify { .. })
                && matches!(&old.frame, Frame::ParallelReview { jobs, .. } if jobs.iter().all(|job| job.report.is_some()));
            if !finalizing && !links(&old.frame).is_subset(&links(&cp.frame)) {
                bail!("Saved child projection links cannot be dropped");
            }
        }
        if !has_links(&cp.frame) {
            return Ok(());
        }
        let history = self.history(s)?;
        let Frame::ParallelReview { jobs, .. } = &cp.frame else {
            unreachable!()
        };
        for job in jobs {
            let Some(id) = job
                .agent
                .as_ref()
                .and_then(|state| state.projection.as_ref())
            else {
                continue;
            };
            if history.iter().any(|e| {
                e.2 == "context.child-projection-linked"
                    && serde_json::from_str::<Value>(&e.3)
                        .ok()
                        .is_some_and(|v| v["blob"] == *id)
            }) {
                continue;
            }
            let candidate = self.context_memory(s, id)?;
            let actor = candidate.actor.as_ref().unwrap();
            let plan = self.context_plan(s, Some(candidate.plan_event))?;
            let lease = self
                .active_project
                .borrow()
                .upgrade()
                .context("No child projection execution capability")?;
            self.check_project(&lease, s)?;
            let current = self.session(&s.id)?;
            if cp.session != s.id
                || cp.branch != current.active_branch
                || cp.step != current.current_step
                || candidate.goal != current.goal
                || self.latest_attempt(&current, &cp.step)?.0 != candidate.attempt
            {
                bail!("Child projection session/step/attempt changed");
            }
            self.ensure_no_pending_writes()?;
            crate::sandbox_job::ensure_clean(&self.directory_fd)?;
            if plan.owner != lease.record.token
                || !self
                    .reviewer_guidance(s, &cp.step, &candidate.attempt, &job.id)?
                    .is_empty()
                || self
                    .manager_routes(s)?
                    .iter()
                    .any(|r| r.state == "queued" && r.step == cp.step)
            {
                bail!("Child projection owner/guidance changed");
            }
            let latest_run = history
                .iter()
                .rev()
                .filter(|e| e.2 == "parallel.review-started")
                .filter_map(|e| serde_json::from_str::<Value>(&e.3).ok())
                .find(|v| v["job"] == actor.job);
            if latest_run.is_none_or(|v| {
                v["run"] != actor.run
                    || v["owner"] != actor.owner
                    || v["attempt"] != candidate.attempt
            }) {
                bail!("Child projection source run changed");
            }
            if history
                .iter()
                .filter(|e| e.2 == "parallel.review-cancel-requested")
                .filter_map(|e| serde_json::from_str::<Value>(&e.3).ok())
                .any(|value| value["owner"] == actor.owner && value["run"] == actor.run)
            {
                bail!("Cancelled child cannot publish a projection");
            }
            let source = candidate.source_checkpoint.as_ref().unwrap();
            let original: Checkpoint =
                serde_json::from_value(conversation_dump::load_message(self, &source.blob)?)?;
            let old = self
                .pending_continuation(s, false)?
                .context("Missing current child supervisor")?;
            let Frame::ParallelReview { jobs: old_jobs, .. } = &old.frame else {
                bail!("Changed child supervisor frame");
            };
            let Frame::ParallelReview {
                jobs: source_jobs, ..
            } = &original.frame
            else {
                unreachable!()
            };
            let source_job = source_jobs
                .iter()
                .find(|j| j.id == job.id)
                .context("Missing child source job")?;
            let old_job = old_jobs
                .iter()
                .find(|j| j.id == job.id)
                .context("Missing current child job")?;
            if serde_json::to_value(source_job)? != serde_json::to_value(old_job)?
                || old.fingerprint != candidate.fingerprint
                || old.attempt != cp.attempt
                || old.branch != cp.branch
                || old.step != cp.step
            {
                bail!("Child source changed before projection publication");
            }
            let mut expected = old.clone();
            let Frame::ParallelReview {
                jobs: expected_jobs,
                ..
            } = &mut expected.frame
            else {
                unreachable!()
            };
            let target = expected_jobs.iter_mut().find(|j| j.id == job.id).unwrap();
            target.messages = load_messages(self, candidate.retained_projection.as_ref().unwrap())?;
            target.agent.as_mut().unwrap().projection = Some(id.clone());
            if serde_json::to_value(&expected.frame)? != serde_json::to_value(&cp.frame)? {
                bail!("Child projection publication changed siblings or child state");
            }
            let mut query = self.db.prepare("SELECT payload FROM model_calls WHERE session=?1 AND branch=?2 AND created_event>?3")?;
            for row in query.query_map(
                rusqlite::params![s.id, s.active_branch, plan.event_cutoff],
                |row| row.get::<_, String>(0),
            )? {
                let call: crate::usage::Call = serde_json::from_str(&row?)?;
                if call.purpose == crate::parallel_review::PURPOSE
                    && call.status != "not-sent"
                    && call.actor.as_ref().is_none_or(|a| a.job == actor.job)
                {
                    bail!("Dispatched child input must remain an exact retry");
                }
            }
            self.event(s, Some(&cp.step), "context.child-projection-linked", &json!({"blob":id,"job":job.id,"stage_index":actor.stage_index,"checkpoint":cp.id,"messages":[id]}).to_string())?;
        }
        // Archived links cannot first appear at stage transition.
        self.validate_child_projections(s, cp, true)
    }
}

#[cfg(test)]
#[path = "context_child_projection_tests.rs"]
mod tests;
