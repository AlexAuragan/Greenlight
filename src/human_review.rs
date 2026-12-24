//! Read-only human-review observations; a successful check is not execution authority.
use super::{HumanReview, HumanReviewKind};
use crate::store::Store;
use anyhow::{bail, Context, Result};
impl Store {
    pub(crate) fn validate_human_review(
        &self,
        r: &HumanReview,
        worker_session: Option<&str>,
    ) -> Result<()> {
        if worker_session != Some(r.session.as_str()) {
            bail!("Review owner unavailable. This viewer cannot approve another worker's request.");
        }
        let s = self.session(&r.session)?;
        if s.active_branch != r.branch || s.current_step != r.step || s.status != "running" {
            bail!("Session, branch or step changed. This review cannot approve the changed run.");
        }
        if self.execution_state(&s.id)? != crate::session_execution::ExecutionState::Live {
            bail!("Execution owner is no longer live. The approval is unavailable.");
        }
        if self.active_attempt(&s, &r.step)?.0 != r.attempt {
            bail!("The attempt changed. Review the current attempt before approving.");
        }
        if r.kind == HumanReviewKind::ChildCheckpoint {
            return self.check_child_review(&s, r);
        }
        if r.kind == HumanReviewKind::Checkpoint {
            let id = r.manifest.context("Pinned-input manifest not recorded")?;
            let raw = self
                .history(&s)?
                .into_iter()
                .find(|e| e.0 == id && e.1 == r.step && e.2 == "context.inputs")
                .context("Pinned-input manifest unavailable")?
                .3;
            let manifest: crate::input_pins::InputManifest = serde_json::from_str(&raw)?;
            if manifest.attempt != r.attempt
                || manifest.artifacts.len() != r.documents.len()
                || manifest.artifacts.iter().any(|v| {
                    !r.documents
                        .iter()
                        .any(|d| d.name == v.name && d.event_id == v.event_id)
                })
            {
                bail!("The recorded input manifest does not match this review.");
            }
        }
        for doc in &r.documents {
            let exact = self.artifact_version(&s, &doc.name, doc.event_id)?;
            if exact.content != doc.content {
                bail!("Recorded document body changed: {}", doc.name);
            }
            if !self
                .artifacts(&s, &doc.step)?
                .iter()
                .any(|a| a.name == doc.name && a.event_id == doc.event_id)
            {
                bail!("A displayed document has a newer version: {}. Decline and review the new inputs.",doc.name);
            }
        }
        Ok(())
    }
}
