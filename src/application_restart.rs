//! Restart review facts and guarded confirmation. No restore plan is accepted from presentation.
use super::*;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestartDelivery {
    pub message: String,
    pub original: String,
    pub fingerprint: String,
    pub route_stamp: String,
}
#[derive(Clone, Debug)]
pub struct RestartReview {
    pub target: Target,
    pub candidate: tui_actions::RestartCandidate,
    pub stamp: String,
    pub route: Option<RestartDelivery>,
    pub preview: String,
}
fn route_stamp(route: &crate::manager_delivery::Route) -> Result<String> {
    use sha2::{Digest, Sha256};
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(route)?)))
}
fn review_stamp(
    plan: &crate::restore::RestorePlan,
    candidate: &tui_actions::RestartCandidate,
) -> Result<String> {
    use sha2::{Digest, Sha256};
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&(
            plan.review_stamp()?,
            &candidate.step,
            candidate.prior_event
        ))?)
    ))
}
impl LiveApplication<'_> {
    fn restart_root(&self) -> Result<&std::path::Path> {
        self.store
            .directory
            .parent()
            .and_then(std::path::Path::parent)
            .context("Application project root unavailable")
    }
    pub(super) fn restart_candidates(
        &self,
        session: &Session,
    ) -> Result<Vec<tui_actions::RestartCandidate>> {
        tui_actions::candidates_for_session(self.restart_root()?, self.store, session)
    }
    pub(super) fn prepare_restart_review(
        &self,
        session: &Session,
        candidate: Option<tui_actions::RestartCandidate>,
        message: Option<String>,
    ) -> Result<RestartReview> {
        let root = self.restart_root()?;
        let (candidate, plan, route) = if let Some(message) = message {
            let review = self
                .store
                .prepare_manager_restart(root, &session.id, &message)?;
            let route = RestartDelivery {
                message: review.route.message_id.clone(),
                original: review.route.original.clone(),
                fingerprint: review.fingerprint,
                route_stamp: route_stamp(&review.route)?,
            };
            (review.candidate, review.plan, Some(route))
        } else {
            let candidate = candidate.context("No restart candidate selected")?;
            let plan = crate::restore::RestorePlan::prepare(
                root,
                self.store,
                session,
                candidate.prior_event,
            )?;
            (candidate, plan, None)
        };
        let stamp = review_stamp(&plan, &candidate)?;
        let mut preview = plan.preview_text();
        if route.is_none() {
            let warnings = (|| -> Result<String> {
                let history = self.store.history(session)?;
                let mut text = String::from("\nLive workspace differences since its last recorded scan (not automatically restored):\n");
                if let Some((event, _, before)) = crate::workspace::latest(&history)? {
                    let current = crate::workspace::scan(root)?;
                    let changes = crate::workspace::differences(&before, &current);
                    text.push_str(&format!(
                        "Compared with scan #{event}; {} changed path(s).\n",
                        changes.len()
                    ));
                    for change in changes {
                        text.push_str(&format!(
                            "{} · {}\n",
                            change.change,
                            change.path.escape_debug()
                        ));
                    }
                    text.push_str(&format!("Omitted paths: recorded {} · current {}. Excluded files are outside coverage.\n", before.skipped.len(), current.skipped.len()));
                } else {
                    text.push_str("No recorded scan: shell/manual/untracked differences cannot be assessed.\n");
                }
                crate::resource_limits::Budget::new(self.store.limits.materialized_bytes)
                    .charge(text.len())?;
                Ok(text)
            })();
            match warnings { Ok(text) => preview.push_str(&text), Err(error) => preview.push_str(&format!("\nLive workspace inspection unavailable: {error:#}. Review manual/untracked changes separately.\n")) }
        }
        crate::resource_limits::Budget::new(self.store.limits.materialized_bytes)
            .charge(preview.len())?;
        Ok(RestartReview {
            target: Target::from(session),
            candidate,
            stamp,
            route,
            preview,
        })
    }
    pub(super) fn confirm_restart_review(
        &self,
        mut session: Session,
        review: RestartReview,
    ) -> Result<Submission> {
        if session.status == "running" {
            bail!("Stop execution before confirming restart")
        }
        let root = self.restart_root()?;
        let route = if let Some(target) = review.route {
            let fresh = self
                .store
                .prepare_manager_restart(root, &session.id, &target.message)?;
            if fresh.candidate != review.candidate
                || review_stamp(&fresh.plan, &fresh.candidate)? != review.stamp
                || fresh.fingerprint != target.fingerprint
                || route_stamp(&fresh.route)? != target.route_stamp
                || fresh.route.original != target.original
            {
                bail!("Guided restart changed since preview; review again before confirming")
            }
            let rebound = self
                .store
                .confirm_manager_restart(root, &mut session, fresh, false)?;
            Some(RestartDelivery {
                message: rebound.message_id,
                original: rebound.original,
                fingerprint: target.fingerprint,
                route_stamp: target.route_stamp,
            })
        } else {
            let plan = crate::restore::RestorePlan::prepare(
                root,
                self.store,
                &session,
                review.candidate.prior_event,
            )?;
            if review_stamp(&plan, &review.candidate)? != review.stamp {
                bail!("Restore/history changed since preview; prepare a fresh preview")
            }
            self.store.restore_and_fork(
                root,
                &mut session,
                plan,
                review.candidate.prior_event,
                &review.candidate.step,
                false,
            )?;
            None
        };
        Ok(Submission::Restarted { session, route })
    }
}
