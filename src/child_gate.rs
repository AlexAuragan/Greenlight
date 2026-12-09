//! Human decisions bind to one child's frozen report selection, never a sibling's progress.
use crate::{
    approval_prompt::{HumanReview, HumanReviewKind},
    continuation::Frame,
    parallel_review::Job,
    store::{Session, Store},
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Document {
    name: String,
    step: String,
    content: String,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pin {
    pub job: String,
    pub child_step: String,
    session: String,
    branch: String,
    step: String,
    attempt: String,
    pub owner: String,
    pub run: String,
    fingerprint: String,
    state_hash: String,
    question: String,
    documents: Vec<Document>,
}
fn material(job: &Job) -> Result<(String, Vec<Document>)> {
    let state = job.agent.as_ref().context("Missing child state")?;
    state
        .gate()
        .context("Child is not waiting at a human gate")?;
    let packet: Value = serde_json::from_str(
        job.messages
            .get(1)
            .and_then(|m| m["content"].as_str())
            .context("Missing gate context")?,
    )?;
    let question = format!(
        "Goal: {}\n{}\n{}",
        packet["goal"].as_str().unwrap_or_default(),
        packet["task"].as_str().context("Missing gate question")?,
        state.guidance.join("\n")
    );
    let documents = packet["artifacts"]
        .as_array()
        .context("Missing gate inputs")?
        .iter()
        .map(|a| {
            Ok(Document {
                name: a["name"].as_str().context("Missing input name")?.into(),
                step: a["child_step"].as_str().map_or_else(
                    || "parent inputs".to_owned(),
                    |step| format!("{}/{step}", job.id),
                ),
                content: a["content"].as_str().context("Missing input body")?.into(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((question, documents))
}
fn state_hash(job: &Job) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(job)?)))
}
impl Pin {
    fn review(&self, event: i64) -> HumanReview {
        HumanReview {
            kind: HumanReviewKind::ChildCheckpoint,
            session: self.session.clone(),
            branch: self.branch.clone(),
            step: self.step.clone(),
            attempt: self.attempt.clone(),
            manifest: Some(event),
            question: self.question.clone(),
            documents: self
                .documents
                .iter()
                .map(|d| crate::store::Artifact {
                    name: d.name.clone(),
                    content: d.content.clone(),
                    step: d.step.clone(),
                    event_id: event,
                })
                .collect(),
        }
    }
}
impl Store {
    pub(crate) fn prepare_child_gate(
        &self,
        s: &Session,
        step: &str,
        job: &Job,
        run: &str,
    ) -> Result<(i64, HumanReview)> {
        let cp = self
            .pending_continuation(s, false)?
            .context("Missing child checkpoint")?;
        let Frame::ParallelReview { jobs, .. } = &cp.frame else {
            bail!("Missing child supervisor")
        };
        let saved = jobs
            .iter()
            .find(|saved| saved.id == job.id && saved.report.is_none())
            .context("Child is no longer pending")?;
        if state_hash(saved)? != state_hash(job)? {
            bail!("Child changed before review snapshot preparation");
        }
        let owner = self.steering(s)?.context("Missing child owner")?;
        let (question, documents) = material(job)?;
        let pin = Pin {
            job: job.id.clone(),
            child_step: job
                .agent
                .as_ref()
                .unwrap()
                .source
                .as_ref()
                .unwrap()
                .step
                .clone(),
            session: s.id.clone(),
            branch: s.active_branch.clone(),
            step: step.into(),
            attempt: self.active_attempt(s, step)?.0,
            owner: owner.token,
            run: run.into(),
            fingerprint: cp.fingerprint,
            state_hash: state_hash(job)?,
            question,
            documents,
        };
        let event = self.event(
            s,
            Some(step),
            "parallel.child-gate-requested",
            &serde_json::to_string(&pin)?,
        )?;
        Ok((event, pin.review(event)))
    }
    pub(crate) fn checked_child_gate(&self, selected: &Session, event: i64) -> Result<Pin> {
        let s = self.session(&selected.id)?;
        let history = self.history(&s)?;
        let raw = &history
            .iter()
            .find(|e| e.0 == event && e.2 == "parallel.child-gate-requested")
            .context("Child review snapshot unavailable")?
            .3;
        let pin: Pin = serde_json::from_str(raw)?;
        let latest = history
            .iter()
            .rev()
            .filter(|e| {
                matches!(
                    e.2.as_str(),
                    "parallel.review-started"
                        | "parallel.review-paused"
                        | "parallel.review-cancel-requested"
                        | "parallel.child-step-completed"
                        | "parallel.child-gate-requested"
                        | "parallel.child-gate-approved"
                        | "parallel.child-gate-declined"
                )
            })
            .find(|e| {
                serde_json::from_str::<Value>(&e.3)
                    .ok()
                    .is_some_and(|v| v["job"].as_str() == Some(pin.job.as_str()))
            });
        if latest.is_none_or(|e| e.0 != event) {
            bail!("Child review request expired, settled or was replaced");
        }
        let cp = self
            .pending_continuation(&s, false)?
            .context("Child execution no longer pending")?;
        let owner = self.steering(&s)?.context("Child owner unavailable")?;
        if s.active_branch != selected.active_branch
            || s.status != "running"
            || pin.session != s.id
            || pin.branch != s.active_branch
            || pin.step != s.current_step
            || cp.purpose != crate::parallel_review::PURPOSE
            || cp.attempt.as_deref() != Some(&pin.attempt)
            || cp.fingerprint != pin.fingerprint
            || owner.token != pin.owner
            || owner.step.as_deref() != Some(&pin.step)
            || owner.attempt.as_deref() != Some(&pin.attempt)
            || self.active_attempt(&s, &pin.step)?.0 != pin.attempt
        {
            bail!("Child review owner, attempt or prepared execution changed; review again");
        }
        let Frame::ParallelReview { jobs, .. } = &cp.frame else {
            bail!("No child supervisor state")
        };
        let job = jobs
            .iter()
            .find(|j| j.id == pin.job && j.report.is_none())
            .context("Child already completed or replaced")?;
        if state_hash(job)? != pin.state_hash
            || job
                .agent
                .as_ref()
                .and_then(|state| state.gate())
                .map(|gate| gate.id.as_str())
                != Some(&pin.child_step)
        {
            bail!("Child review inputs or step changed; review again");
        }
        let (question, documents) = material(job)?;
        if question != pin.question || documents != pin.documents {
            bail!("Child review snapshot bodies changed");
        }
        Ok(pin)
    }
    pub(crate) fn check_child_review(&self, s: &Session, review: &HumanReview) -> Result<()> {
        let event = review
            .manifest
            .context("Child review snapshot not recorded")?;
        let pin = self.checked_child_gate(s, event)?;
        let expected = pin.review(event);
        if review.kind != HumanReviewKind::ChildCheckpoint
            || review.session != expected.session
            || review.branch != expected.branch
            || review.step != expected.step
            || review.attempt != expected.attempt
        {
            bail!("Displayed child review addresses another execution");
        }
        if review.question != expected.question
            || review.documents.len() != expected.documents.len()
            || review
                .documents
                .iter()
                .zip(&expected.documents)
                .any(|(a, b)| {
                    a.name != b.name
                        || a.step != b.step
                        || a.event_id != b.event_id
                        || a.content != b.content
                })
        {
            bail!("Displayed child review does not match the pinned snapshot");
        }
        Ok(())
    }
}
