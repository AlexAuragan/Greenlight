//! Durable, addressed reviewer guidance; never edits a dispatched request.
use crate::{
    continuation::Frame,
    parallel_review::PURPOSE,
    store::{Session, Store},
};
use anyhow::{bail, Context, Result};
use rusqlite::params;
use serde_json::json;

impl Store {
    pub(crate) fn reviewer_guidance(
        &self,
        s: &Session,
        step: &str,
        attempt: &str,
        job: &str,
    ) -> Result<Vec<(i64, String)>> {
        let mut query = self.db.prepare("SELECT e.id,json_extract(e.data,'$.message') FROM events e WHERE e.session=?1 AND e.branch=?2 AND e.step=?3 AND e.kind='parallel.review-guidance' AND json_extract(e.data,'$.attempt')=?4 AND json_extract(e.data,'$.job')=?5 AND NOT EXISTS(SELECT 1 FROM events a WHERE a.session=e.session AND a.branch=e.branch AND a.kind='parallel.review-guidance-applied' AND json_extract(a.data,'$.event')=e.id) ORDER BY e.id")?;
        let rows = query.query_map(params![s.id, s.active_branch, step, attempt, job], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }
    pub fn queue_reviewer_guidance(
        &self,
        root: &std::path::Path,
        selected: &Session,
        checkpoint: &str,
        job: &str,
        message: &str,
    ) -> Result<()> {
        if message.trim().is_empty() || message.len() > 8192 {
            bail!("Reviewer guidance requires 1..8192 bytes");
        }
        let live =
            self.execution_state(&selected.id)? == crate::session_execution::ExecutionState::Live;
        let queue = || -> Result<()> {
            let tx = rusqlite::Transaction::new_unchecked(
                &self.db,
                rusqlite::TransactionBehavior::Immediate,
            )?;
            let current = self.session(&selected.id)?;
            let mut cp = self
                .pending_continuation(&current, false)?
                .context("No pending reviewer group")?;
            if !matches!(cp.schema_version, 3..=14 | 16)
                || current.active_branch != selected.active_branch
                || cp.branch != current.active_branch
                || cp.session != current.id
                || cp.step != current.current_step
                || cp.id != checkpoint
                || cp.purpose != PURPOSE
                || self.latest_attempt(&current, &cp.step)?.0 != cp.attempt.as_deref().unwrap_or("")
            {
                bail!("Reviewer target changed; refresh before sending guidance");
            }
            if live {
                let owner = self
                    .steering(&current)?
                    .context("No guidance-aware live owner")?;
                if cp.schema_version < 4
                    || !owner.accepting
                    || owner.step.as_deref() != Some(&cp.step)
                    || owner.attempt != cp.attempt
                {
                    bail!("Live owner cannot accept reviewer guidance; stop and continue with this version first");
                }
            }
            let Frame::ParallelReview { jobs, .. } = &cp.frame else {
                bail!("Saved phase is not a reviewer group")
            };
            let target = jobs
                .iter()
                .find(|j| j.id == job && j.report.is_none())
                .context(
                    "Reviewer missing or report already retained; guidance cannot replace it",
                )?;
            let count:i64=self.db.query_row("SELECT count(*) FROM events WHERE session=?1 AND branch=?2 AND step=?3 AND kind='parallel.review-guidance' AND json_extract(data,'$.attempt')=?4",params![current.id,current.active_branch,cp.step,cp.attempt],|r|r.get(0))?;
            if count >= 8 {
                bail!("At most eight guidance messages per review-group attempt");
            }
            let cfg = crate::config::load_config(root)?;
            let queued = self.reviewer_guidance(
                &current,
                &cp.step,
                cp.attempt.as_deref().context("Missing attempt")?,
                job,
            )?;
            let mut messages = target.messages.clone();
            messages.push(json!({"role":"assistant","content":"x".repeat(cfg.session.max_artifact_bytes.min(cfg.session.max_conversation_bytes))}));
            for (_, text) in queued {
                messages.push(json!({"role":"user","content":text}));
            }
            messages.push(json!({"role":"user","content":message}));
            if serde_json::to_vec(&messages)?.len().saturating_add(1024)
                > cfg.session.max_conversation_bytes
            {
                bail!("Not enough conversation budget for guidance and a retained response; use a fresh attempt");
            }
            self.event(&current,Some(&cp.step),"parallel.review-guidance",&json!({"job":job,"attempt":cp.attempt,"message":message,"source":"user","note":"Queued for this reviewer only; current request unchanged"}).to_string())?;
            // Older binaries must refuse a group with pending control intents.
            cp.schema_version = cp.schema_version.max(4);
            self.save_continuation(&current, &cp)?;
            tx.commit()?;
            Ok(())
        };
        if live {
            queue()
        } else {
            self.with_project_control(selected, "reviewer-guidance", |_| queue())
        }
    }
}
