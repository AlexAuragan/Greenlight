//! Derived, non-executable checkpoint summaries. Native commands never consume these.
use crate::{
    continuation::{Checkpoint, Frame},
    reviewer_observation::{CommandState, GroupView, JobView, Reference, Status},
    store::{Session, Store},
};
use anyhow::{bail, Context, Result};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Header {
    checkpoint_schema: u32,
    pub id: String,
    session: String,
    branch: String,
    pub step: String,
    pub attempt: Option<String>,
    purpose: String,
}
impl From<&Checkpoint> for Header {
    fn from(cp: &Checkpoint) -> Self {
        Self {
            checkpoint_schema: cp.schema_version,
            id: cp.id.clone(),
            session: cp.session.clone(),
            branch: cp.branch.clone(),
            step: cp.step.clone(),
            attempt: cp.attempt.clone(),
            purpose: cp.purpose.clone(),
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Job {
    pub id: String,
    pub report_saved: bool,
    pub question: Option<crate::child_agent::Question>,
    command: Option<CommandState>,
}
impl From<&crate::parallel_review::Job> for Job {
    fn from(job: &crate::parallel_review::Job) -> Self {
        let view = JobView::from(job);
        Self {
            id: view.id.into(),
            report_saved: view.report_saved,
            question: view.question.cloned(),
            command: view.command,
        }
    }
}
impl Job {
    fn view(&self) -> JobView<'_> {
        JobView {
            id: &self.id,
            report_saved: self.report_saved,
            question: self.question.as_ref(),
            command: self.command,
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum FrameSummary {
    Other,
    Review { projected: bool, jobs: Vec<Job> },
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Summary {
    version: u32,
    source: String,
    header: Header,
    frame: FrameSummary,
}
pub(crate) struct Overview {
    pub header: Header,
    pub jobs: Vec<Job>,
    pub status: Status,
}
impl Store {
    pub(crate) fn save_checkpoint_summary(
        &self,
        checkpoint: &Checkpoint,
        source: &str,
    ) -> Result<()> {
        let limit = self.limits.materialized_bytes.min(self.limits.blob_bytes);
        // Preflight borrowed fields before cloning question text. An oversized
        // optimization is omitted; it must not block native checkpoint publication.
        let mut budget = crate::resource_limits::Budget::new(limit);
        let bytes = checkpoint.id.len()
            + checkpoint.session.len()
            + checkpoint.branch.len()
            + checkpoint.step.len()
            + checkpoint.attempt.as_ref().map_or(0, String::len)
            + checkpoint.purpose.len()
            + source.len()
            + 256;
        if budget.charge(bytes).is_err() {
            return Ok(());
        }
        if let Frame::ParallelReview { jobs, .. } = &checkpoint.frame {
            for job in jobs {
                let view = JobView::from(job);
                let bytes = view.id.len()
                    + view
                        .question
                        .map_or(0, |question| question.id.len() + question.text.len())
                    + 128;
                if budget.charge(bytes).is_err() {
                    return Ok(());
                }
            }
        }
        let frame = match &checkpoint.frame {
            Frame::ParallelReview { jobs, .. } => FrameSummary::Review {
                projected: crate::context_child_projection::has_links(&checkpoint.frame),
                jobs: jobs.iter().map(Job::from).collect(),
            },
            _ => FrameSummary::Other,
        };
        let summary = Summary {
            version: 1,
            source: source.into(),
            header: Header::from(checkpoint),
            frame,
        };
        let payload = match crate::resource_limits::json_bytes(&summary, limit) {
            Ok(payload) => String::from_utf8(payload)?,
            Err(error)
                if error
                    .downcast_ref::<crate::resource_limits::Exceeded>()
                    .is_some() =>
            {
                return Ok(())
            }
            Err(error) => return Err(error),
        };
        let digest = format!("{:x}", Sha256::digest(payload.as_bytes()));
        self.db.execute("INSERT INTO checkpoint_summaries(source,payload,digest) VALUES(?1,?2,?3) ON CONFLICT(source) DO UPDATE SET payload=excluded.payload,digest=excluded.digest",params![source,payload,digest])?;
        Ok(())
    }
    fn checkpoint_summary(&self, source: &str) -> Result<Option<Summary>> {
        let lengths: Option<(usize,usize)> = self
            .db
            .query_row(
                "SELECT octet_length(payload),octet_length(digest) FROM checkpoint_summaries WHERE source=?1",
                [source],
                |row| Ok((row.get(0)?,row.get(1)?)),
            )
            .optional()?;
        let Some((bytes, digest_bytes)) = lengths else {
            return Ok(None);
        };
        if digest_bytes != 64 {
            bail!("Invalid checkpoint summary checksum length");
        }
        // Missing/unsupported/over-budget derived data uses the native reader.
        if bytes > self.limits.materialized_bytes.min(self.limits.blob_bytes) {
            return Ok(None);
        }
        let (payload, digest): (String, String) = self.db.query_row(
            "SELECT payload,digest FROM checkpoint_summaries WHERE source=?1",
            [source],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if format!("{:x}", Sha256::digest(payload.as_bytes())) != digest {
            bail!("Checkpoint summary checksum mismatch");
        }
        let value: serde_json::Value =
            serde_json::from_str(&payload).context("Invalid checkpoint summary")?;
        if value["version"].as_u64() != Some(1) {
            return Ok(None);
        }
        let summary: Summary =
            serde_json::from_value(value).context("Invalid checkpoint summary")?;
        if summary.source != source {
            bail!("Checkpoint summary source mismatch");
        }
        if !matches!(summary.header.checkpoint_schema, 1..=16) {
            return Ok(None);
        }
        Ok(Some(summary))
    }
    fn native_reviewer_overview(&self, session: &Session) -> Result<Option<Overview>> {
        let Some(snapshot) = self.reviewer_snapshot(session)? else {
            return Ok(None);
        };
        Ok(Some(Overview {
            header: Header::from(&snapshot.checkpoint),
            jobs: snapshot.jobs().iter().map(Job::from).collect(),
            status: Status {
                states: snapshot.states,
                errors: snapshot.errors,
                current: snapshot.current,
                stoppable: snapshot.stoppable,
            },
        }))
    }
    pub(crate) fn reviewer_overview(&self, selected: &Session) -> Result<Option<Overview>> {
        let execution = self.execution_state(&selected.id)?;
        let tx = self.db.unchecked_transaction()?;
        let current = self.session(&selected.id)?;
        if current.active_branch != selected.active_branch {
            bail!("Branch changed; refresh reviewers");
        }
        let lineage = self.lineage(&current.active_branch)?;
        let pending = self.reviewer_reference(&current, &lineage, None, Reference::Pending)?;
        // This is a discardable index. Missing, damaged or unreadable derived
        // data is never interpreted as an absent request; native reads decide.
        let mut pending_id = None;
        let mut selected_summary = None;
        if let Some(source) = pending {
            let Some(summary) = self.checkpoint_summary(&source).ok().flatten() else {
                drop(tx);
                return self.native_reviewer_overview(selected);
            };
            if matches!(
                summary.frame,
                FrameSummary::Review {
                    projected: true,
                    ..
                }
            ) {
                drop(tx);
                return self.native_reviewer_overview(selected);
            };
            // Verify original bytes on every observation, including non-review
            // pending checkpoints. Derived rows cannot mask missing/corrupt sources.
            crate::conversation_dump::verified_bytes(self, &source)?;
            pending_id = Some(summary.header.id.clone());
            if matches!(summary.frame, FrameSummary::Review { .. }) {
                selected_summary = Some(summary);
            }
        }
        let summary = if let Some(summary) = selected_summary {
            summary
        } else {
            let Some(source) =
                self.reviewer_reference(&current, &lineage, None, Reference::Archived)?
            else {
                return Ok(None);
            };
            let Some(summary) = self.checkpoint_summary(&source).ok().flatten() else {
                drop(tx);
                return self.native_reviewer_overview(selected);
            };
            if matches!(
                summary.frame,
                FrameSummary::Review {
                    projected: true,
                    ..
                }
            ) {
                drop(tx);
                return self.native_reviewer_overview(selected);
            };
            crate::conversation_dump::verified_bytes(self, &source)?;
            summary
        };
        let Summary { header, frame, .. } = summary;
        let FrameSummary::Review {
            projected: false,
            jobs,
        } = frame
        else {
            bail!("Review summary is not a native group")
        };
        if !matches!(header.checkpoint_schema, 3..=14)
            || header.session != current.id
            || header.branch != current.active_branch
            || header.purpose != crate::parallel_review::PURPOSE
        {
            bail!("Review summary identity mismatch");
        }
        let group = GroupView {
            id: &header.id,
            step: &header.step,
            attempt: header.attempt.as_deref(),
            jobs: jobs.iter().map(Job::view).collect(),
        };
        let live = execution == crate::session_execution::ExecutionState::Live
            && current.status == "running";
        let status =
            self.reviewer_status(&current, group, pending_id.as_deref(), live, None, None)?;
        tx.commit()?;
        Ok(Some(Overview {
            header,
            jobs,
            status,
        }))
    }
}
