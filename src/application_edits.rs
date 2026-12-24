//! Guarded edit decisions. Presentation holds review facts, never executable plans.
use super::*;
use crate::{edit_review::Selection, restore::RestorePlan};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevertReview {
    pub target: Target,
    pub selection: Selection,
    pub checkpoint: i64,
    pub stamp: String,
    pub reverse: String,
}
fn stamp(plan: &RestorePlan, selection: &Selection) -> Result<String> {
    use sha2::{Digest, Sha256};
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&(plan.review_stamp()?, selection))?)
    ))
}
impl LiveApplication<'_> {
    pub(super) fn revert_current(&self, session: &Session, cutoff: Option<i64>) -> Result<()> {
        if self.store.history(session)?.last().map(|event| event.0) != cutoff {
            bail!("Session, branch or history changed since preview. Prepare a fresh preview");
        }
        Ok(())
    }
    pub(super) fn prepare_edit_revert(
        &self,
        session: &Session,
        selection: Selection,
    ) -> Result<RevertReview> {
        let root = self
            .store
            .directory
            .parent()
            .and_then(std::path::Path::parent)
            .context("Application project root unavailable")?;
        let _idle = self.store.lock_idle_session(&session.id)?;
        selection.validate(self.store, session)?;
        let history = self.store.history(session)?;
        let checkpoint = history
            .iter()
            .find(|event| event.2 == "session.started")
            .context("Initial session checkpoint unavailable; cannot safely revert")?
            .0;
        let paths = selection
            .files
            .iter()
            .map(|file| file.path.clone())
            .collect::<Vec<_>>();
        let plan = RestorePlan::prepare_paths(
            root,
            self.store,
            session,
            checkpoint,
            if selection.all { None } else { Some(&paths) },
        )?;
        if plan.is_empty() {
            bail!("Selected recorded edits are already reverted; no files need changing");
        }
        let stamp = stamp(&plan, &selection)?;
        let reverse = plan.preview_text();
        crate::resource_limits::Budget::new(self.store.limits.materialized_bytes)
            .charge(reverse.len())?;
        Ok(RevertReview {
            target: Target::from(session),
            selection,
            checkpoint,
            stamp,
            reverse,
        })
    }
    pub(super) fn confirm_edit_revert(
        &self,
        root: &std::path::Path,
        session: &Session,
        review: RevertReview,
    ) -> Result<()> {
        self.revert_current(session, review.selection.cutoff)?;
        review.selection.validate(self.store, session)?;
        let checkpoint = self
            .store
            .history(session)?
            .iter()
            .find(|event| event.2 == "session.started")
            .context("Initial session checkpoint unavailable")?
            .0;
        if checkpoint != review.checkpoint {
            bail!("Revert checkpoint changed; prepare a fresh preview");
        }
        let paths = review
            .selection
            .files
            .iter()
            .map(|file| file.path.clone())
            .collect::<Vec<_>>();
        let plan = RestorePlan::prepare_paths(
            root,
            self.store,
            session,
            checkpoint,
            if review.selection.all {
                None
            } else {
                Some(&paths)
            },
        )
        .context("Workspace changed since preview; prepare a fresh preview")?;
        if stamp(&plan, &review.selection)? != review.stamp {
            bail!("Restore/history changed since preview; prepare a fresh preview");
        }
        plan.apply_silent(root, self.store, session)
    }
}
