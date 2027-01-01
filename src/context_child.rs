//! Child-only advisory provenance. No candidate generation, activation or checkpoint changes.
use crate::{
    context_plan::{Boundary, Plan, Transcript},
    continuation::Frame,
    engine::Engine,
    parallel_review::{ChildRun, Job},
    store::{Session, Store},
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(crate) const POLICY: &str = "child-advisory:closed-tool-exchanges:keep-last-2:v1";
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    ReadAgent,
    PrivateWriter,
    ToolFreeAgent,
    FrozenReport,
    FrozenMember,
    HumanGate,
    Command,
    ReviewGroup,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub id: String,
    pub head: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Actor {
    pub job: String,
    pub run: String,
    pub owner: String,
    pub scope: String,
    pub workflow: Option<String>,
    pub stage: Option<String>,
    pub stage_index: usize,
    pub member: Option<String>,
    pub kind: Kind,
    pub output: String,
    pub model: String,
    pub provider_profile: Option<String>,
    /// None means this is not a phase-guided executable-agent request.
    pub draft_registered: Option<bool>,
    pub workspace: Option<Workspace>,
}
impl Actor {
    pub(crate) fn job(job: &Job, run: &str, owner: &str, scope: &str) -> Self {
        use crate::child_agent::StageKind;
        let state = job.agent.as_ref();
        let kind = match state {
            None => Kind::FrozenReport,
            Some(s) if s.writer => Kind::PrivateWriter,
            Some(s) => match s.kind() {
                StageKind::Agent => Kind::ReadAgent,
                StageKind::ToolFreeAgent => Kind::ToolFreeAgent,
                StageKind::Human => Kind::HumanGate,
                StageKind::Command => Kind::Command,
                StageKind::Review => Kind::ReviewGroup,
            },
        };
        let guided = matches!(
            kind,
            Kind::ReadAgent | Kind::PrivateWriter | Kind::ToolFreeAgent
        );
        Self {
            job: job.id.clone(),
            run: run.into(),
            owner: owner.into(),
            scope: scope.into(),
            workflow: state
                .and_then(|s| s.source.as_ref())
                .map(|s| s.workflow.clone()),
            stage: state
                .and_then(|s| s.source.as_ref())
                .map(|s| s.step.clone()),
            stage_index: state.map_or(0, |s| s.completed.len()),
            member: None,
            kind,
            output: state
                .map_or(job.output.as_str(), |s| s.output(&job.output))
                .into(),
            model: job.model.clone(),
            provider_profile: job.provider_profile.clone(),
            draft_registered: guided.then(|| state.unwrap().draft.is_some()),
            workspace: state.and_then(|s| s.workspace.as_ref()).map(|w| Workspace {
                id: w.id.clone(),
                head: w.head.clone(),
            }),
        }
    }
    fn member(mut self, member: &crate::child_review::Member) -> Self {
        self.member = Some(member.id.clone());
        self.kind = Kind::FrozenMember;
        self.output = member.output.clone();
        self.model = member.model.clone();
        self.provider_profile = member.provider_profile.clone();
        self.draft_registered = None;
        self
    }
    fn same_target(&self, other: &Self) -> bool {
        self.job == other.job
            && self.workflow == other.workflow
            && self.stage == other.stage
            && self.stage_index == other.stage_index
            && self.member == other.member
            && self.kind == other.kind
    }
    pub(crate) fn prepare(&self, retained: &[Value]) -> Vec<Value> {
        self.draft_registered.map_or_else(
            || retained.to_vec(),
            |registered| crate::child_agent::prepare_phase(retained, &self.output, registered),
        )
    }
}
fn base_boundary(job: &Job, member: bool) -> Boundary {
    match job.agent.as_ref() {
        _ if member => Boundary::FrozenReport,
        None => Boundary::FrozenReport,
        Some(state) if state.pending.is_some() => Boundary::RetainedResponse,
        Some(state) if state.question.is_some() => Boundary::HumanQuestion,
        Some(state) if state.gate().is_some() => Boundary::Approval,
        Some(state)
            if matches!(
                state.kind(),
                crate::child_agent::StageKind::Command | crate::child_agent::StageKind::Review
            ) =>
        {
            Boundary::HostStage
        }
        Some(_) => Boundary::NewRequest,
    }
}
pub(crate) struct Snapshot<'a, 'b> {
    pub job: &'a Job,
    pub run: &'a ChildRun<'b>,
    pub transcript: &'a Transcript,
    pub member: Option<&'a crate::child_review::Member>,
}
/// Exact stage input captured alongside its actor; carries no live authority.
/// Owned transformed values can outlive a local job clone without self-borrows.
pub(crate) struct CapturedInput {
    actor: Actor,
    input: crate::prepared_input::PreparedInput<'static>,
    retained_bytes: usize,
}
impl CapturedInput {
    pub fn actor(&self) -> &Actor {
        &self.actor
    }
    pub fn input(&self) -> &crate::prepared_input::PreparedInput<'static> {
        &self.input
    }
    pub fn check_limit(&self, job: &Job, limit: usize) -> Result<()> {
        crate::child_agent::check_prepared_limit(
            job,
            self.retained_bytes,
            self.input.json().len(),
            limit,
        )
    }
}

impl Engine {
    pub(crate) fn record_child_context(
        &self,
        s: &Session,
        step: &str,
        snapshot: Snapshot<'_, '_>,
    ) -> Result<CapturedInput> {
        let Snapshot {
            job,
            run,
            transcript,
            member,
        } = snapshot;
        if !run.context.is_live() || run.stop.load(std::sync::atomic::Ordering::SeqCst) {
            bail!("Child context scope expired");
        }
        let lease = self
            .store
            .active_project
            .borrow()
            .upgrade()
            .context("No child context execution capability")?;
        self.store.check_project(&lease, s)?;
        let tx = rusqlite::Transaction::new_unchecked(
            &self.store.db,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        let current = self.store.session(&s.id)?;
        let (attempt, _) = self.store.active_attempt(s, step)?;
        let owner = self
            .store
            .steering(s)?
            .context("Missing child context owner")?;
        if current.current_step != step
            || owner.token != run.owner
            || owner.attempt.as_deref() != Some(attempt.as_str())
        {
            bail!("Child context owner/attempt changed");
        }
        let history = self.store.history(s)?;
        let supervisor = crate::continuation::pending_reference(&history, false)?
            .context("Missing child supervisor reference")?;
        let cp = self
            .store
            .pending_continuation(s, false)?
            .context("Missing child supervisor")?;
        let Frame::ParallelReview { jobs, .. } = &cp.frame else {
            bail!("Child provenance requires a supervisor frame");
        };
        let saved = jobs
            .iter()
            .find(|saved| saved.id == job.id)
            .context("Missing child context job")?;
        if saved.report.is_some() || serde_json::to_value(saved)? != serde_json::to_value(job)? {
            bail!("Child context changed before capture");
        }
        let mut actor = Actor::job(
            job,
            run.run,
            run.owner,
            &run.context.origin().scope_id.to_string(),
        );
        let retained = if let Some(member) = member {
            let saved_member = job
                .agent
                .as_ref()
                .and_then(|state| state.review.as_ref())
                .and_then(|g| g.members.iter().find(|m| m.id == member.id))
                .context("Missing child review member")?;
            if serde_json::to_value(saved_member)? != serde_json::to_value(member)?
                || member.report.is_some()
            {
                bail!("Frozen member changed before capture");
            }
            actor = actor.member(member);
            member.messages.as_slice()
        } else {
            job.messages.as_slice()
        };
        let prepared = crate::prepared_input::PreparedInput::owned(actor.prepare(retained))?;
        let unchanged = prepared.values() == retained;
        let original = if unchanged {
            None
        } else {
            Some(crate::prepared_input::PreparedInput::new(retained)?)
        };
        let original = original.as_ref().unwrap_or(&prepared);
        let retained_bytes = original.json().len();
        let projected = transcript.projected(original, &prepared);
        let mut boundary = base_boundary(job, member.is_some());
        if matches!(boundary, Boundary::NewRequest | Boundary::FrozenReport) {
            if !self
                .store
                .reviewer_guidance(s, step, &attempt, &job.id)?
                .is_empty()
            {
                boundary = Boundary::QueuedGuidance;
            } else {
                let digest = prepared.digest();
                let usage = self.store.usage_report(s, crate::usage::Scope::Branch)?;
                if usage.calls.iter().any(|call| {
                    call.attempt.as_deref() == Some(attempt.as_str())
                        && call
                            .actor
                            .as_ref()
                            .is_some_and(|prior| prior.same_target(&actor))
                        && call
                            .context
                            .as_ref()
                            .is_some_and(|context| context.messages_sha256 == digest)
                }) {
                    // A trace response alone is not authority to restore an unprocessed action.
                    boundary = Boundary::Retry;
                }
            }
        }
        let (candidates, protected) = projected.ranges(&boundary);
        let (refs, retained_refs) = if unchanged {
            let refs = crate::conversation_dump::save_prepared_messages(&self.store, &prepared)?;
            (refs.clone(), refs)
        } else {
            let mut groups = crate::conversation_dump::save_prepared_inputs(
                &self.store,
                &[&prepared, original],
            )?
            .into_iter();
            (
                groups.next().context("Missing prepared child references")?,
                groups.next().context("Missing retained child references")?,
            )
        };
        let cutoff = self.store.db.query_row(
            "SELECT coalesce(max(id),0) FROM events WHERE session=?1",
            [&s.id],
            |r| r.get(0),
        )?;
        let plan = Plan {
            schema_version: 2,
            policy: POLICY.into(),
            actor: Some(actor.clone()),
            supervisor: Some(supervisor),
            retained_messages: Some(retained_refs),
            session: s.id.clone(),
            branch: s.active_branch.clone(),
            step: step.into(),
            attempt,
            owner: run.owner.into(),
            event_cutoff: cutoff,
            messages_sha256: prepared.digest().into(),
            messages: refs,
            boundary,
            completed: projected.completed(),
            candidates,
            protected,
        };
        let data = crate::resource_limits::json_bytes(&plan, self.store.limits.blob_bytes)?;
        self.store.event(
            s,
            Some(step),
            "context.child-plan",
            std::str::from_utf8(&data)?,
        )?;
        tx.commit()?;
        Ok(CapturedInput {
            actor,
            input: prepared,
            retained_bytes,
        })
    }
}
pub(crate) fn validate_plan(
    store: &Store,
    plan: &Plan,
    prepared: &[Value],
    history: &[(i64, String, String, String)],
) -> Result<()> {
    let actor = plan.actor.as_ref().context("Missing child actor")?;
    if actor.owner != plan.owner || actor.scope.is_empty() {
        bail!("Invalid child plan actor scope");
    }
    history
        .iter()
        .find_map(|e| {
            if e.2 != "parallel.review-started" || e.0 > plan.event_cutoff {
                return None;
            }
            let value: Value = serde_json::from_str(&e.3).ok()?;
            (value["job"] == actor.job
                && value["run"] == actor.run
                && value["owner"] == actor.owner
                && value["attempt"] == plan.attempt)
                .then_some(e.0)
        })
        .context("Child plan has no matching run/attempt record")?;
    let cp: crate::continuation::Checkpoint =
        serde_json::from_value(crate::conversation_dump::load_message(
            store,
            plan.supervisor
                .as_deref()
                .context("Missing child supervisor reference")?,
        )?)?;
    if !matches!(cp.schema_version, 3..=14 | 16)
        || cp.session != plan.session
        || cp.branch != plan.branch
        || cp.step != plan.step
        || cp.attempt.as_deref() != Some(plan.attempt.as_str())
        || cp.purpose != crate::parallel_review::PURPOSE
    {
        bail!("Child plan supervisor identity mismatch");
    }
    if !history.iter().any(|e| {
        e.0 <= plan.event_cutoff
            && e.2 == "continuation.state"
            && serde_json::from_str::<Value>(&e.3)
                .ok()
                .is_some_and(|v| v["blob"].as_str() == plan.supervisor.as_deref())
    }) {
        bail!("Child supervisor reference is not visible at capture");
    }
    let Frame::ParallelReview { jobs, .. } = &cp.frame else {
        bail!("Invalid child supervisor frame");
    };
    let job = jobs
        .iter()
        .find(|job| job.id == actor.job && job.report.is_none())
        .context("Missing child plan job")?;
    let mut expected = Actor::job(job, &actor.run, &actor.owner, &actor.scope);
    let retained = if let Some(id) = &actor.member {
        let member = job
            .agent
            .as_ref()
            .and_then(|state| state.review.as_ref())
            .and_then(|group| {
                group
                    .members
                    .iter()
                    .find(|m| &m.id == id && m.report.is_none())
            })
            .context("Missing child plan member")?;
        expected = expected.member(member);
        &member.messages
    } else {
        &job.messages
    };
    let required = base_boundary(job, actor.member.is_some());
    if !matches!(required, Boundary::NewRequest | Boundary::FrozenReport)
        && plan.boundary != required
    {
        bail!("Child plan readiness contradicts saved pending/gate state");
    }
    if matches!(required, Boundary::FrozenReport) && matches!(plan.boundary, Boundary::NewRequest) {
        bail!("Frozen report has no compactable tool conversation");
    }
    if expected != *actor {
        bail!("Child plan actor differs from its saved supervisor");
    }
    let refs = plan
        .retained_messages
        .as_ref()
        .context("Missing original retained child messages")?;
    if refs.len() != retained.len() {
        bail!("Child retained message count mismatch");
    }
    let mut budget = crate::resource_limits::Budget::new(store.limits.materialized_bytes);
    for (id, original) in refs.iter().zip(retained) {
        let value = crate::conversation_dump::load_message(store, id)?;
        budget.charge(crate::resource_limits::json_bytes(&value, budget.remaining())?.len())?;
        if value != *original {
            bail!("Child retained source mismatch");
        }
    }
    if actor.prepare(retained) != prepared {
        bail!("Child prepared phase does not match retained evidence");
    }
    if matches!(
        actor.kind,
        Kind::FrozenReport
            | Kind::FrozenMember
            | Kind::ToolFreeAgent
            | Kind::HumanGate
            | Kind::Command
            | Kind::ReviewGroup
    ) && !plan.completed.is_empty()
    {
        bail!("Non-tool child cannot declare completed tool exchanges");
    }
    for span in &plan.completed {
        if span.start >= span.end
            || span.end > retained.len()
            || retained[span.start..span.end] != prepared[span.start..span.end]
        {
            bail!("Child exchange intersects rewritten host context");
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "context_child_tests.rs"]
mod tests;
