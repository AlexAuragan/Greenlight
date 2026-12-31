//! Narrow control-record reads within reviewer_snapshot_at's read transaction.
use crate::store::{Session, Store};
use anyhow::{bail, Context, Result};
use rusqlite::params;
use serde_json::Value;

pub(crate) enum Reference {
    Pending,
    Archived,
}
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) enum CommandState {
    Uncertain,
    Saved,
    Failed,
}
pub(crate) struct JobView<'a> {
    pub id: &'a str,
    pub report_saved: bool,
    pub question: Option<&'a crate::child_agent::Question>,
    pub command: Option<CommandState>,
}
impl<'a> From<&'a crate::parallel_review::Job> for JobView<'a> {
    fn from(job: &'a crate::parallel_review::Job) -> Self {
        Self {
            id: &job.id,
            report_saved: job.report.is_some(),
            question: job.agent.as_ref().and_then(|agent| agent.question.as_ref()),
            command: job
                .agent
                .as_ref()
                .and_then(|agent| agent.command.as_ref())
                .map(|command| match &command.result {
                    None => CommandState::Uncertain,
                    Some(result) if result.exit_code == 0 => CommandState::Saved,
                    Some(_) => CommandState::Failed,
                }),
        }
    }
}
pub(crate) struct GroupView<'a> {
    pub id: &'a str,
    pub step: &'a str,
    pub attempt: Option<&'a str>,
    pub jobs: Vec<JobView<'a>>,
}
impl<'a> TryFrom<&'a crate::continuation::Checkpoint> for GroupView<'a> {
    type Error = anyhow::Error;
    fn try_from(checkpoint: &'a crate::continuation::Checkpoint) -> Result<Self> {
        let crate::continuation::Frame::ParallelReview { jobs, .. } = &checkpoint.frame else {
            bail!("Not a reviewer group")
        };
        Ok(Self {
            id: &checkpoint.id,
            step: &checkpoint.step,
            attempt: checkpoint.attempt.as_deref(),
            jobs: jobs.iter().map(JobView::from).collect(),
        })
    }
}
pub(crate) struct Status {
    pub states: Vec<crate::reviewer_state::ReviewerState>,
    pub errors: Vec<Option<String>>,
    pub current: bool,
    pub stoppable: Vec<bool>,
}
impl Store {
    pub(crate) fn reviewer_status(
        &self,
        selected: &Session,
        group: GroupView<'_>,
        pending_id: Option<&str>,
        live: bool,
        full_history: Option<&crate::store::History>,
        through: Option<i64>,
    ) -> Result<Status> {
        let (start,end):(i64,Option<i64>)=self.db.query_row("SELECT start_event,end_event FROM step_attempts WHERE id=?1 AND session=?2 AND branch=?3",params![group.attempt,selected.id,selected.active_branch],|row|Ok((row.get(0)?,row.get(1)?)))?;
        let lineage = self.lineage(&selected.active_branch)?;
        let status_events = if full_history.is_none() {
            Some(self.reviewer_status_events(selected, &lineage, group.step, start, end, through)?)
        } else {
            None
        };
        let history = full_history
            .map(|history| history.as_slice())
            .or(status_events.as_deref())
            .unwrap_or(&[]);
        let owner = self.steering(selected)?;
        let mut stoppable = Vec::new();
        let mut states = Vec::new();
        let mut errors = Vec::new();
        let current = pending_id == Some(group.id) && selected.current_step == group.step;
        for job in &group.jobs {
            let event = history
                .iter()
                .rev()
                .filter(|e| {
                    e.0 >= start
                        && through.is_none_or(|cutoff| e.0 <= cutoff)
                        && end.is_none_or(|end| e.0 <= end)
                        && e.1 == group.step
                        && matches!(
                            e.2.as_str(),
                            "parallel.review-started"
                                | "parallel.child-gate-requested"
                                | "parallel.child-step-completed"
                                | "parallel.review-returned"
                                | "parallel.review-paused"
                                | "parallel.review-cancel-requested"
                        )
                })
                .find_map(|e| {
                    serde_json::from_str::<Value>(&e.3)
                        .ok()
                        .filter(|v| v["job"].as_str() == Some(job.id))
                        .map(|v| (e.2.as_str(), v))
                });
            let state = if job.report_saved {
                crate::reviewer_state::ReviewerStatus::ReportRetained
            } else if let Some(question) = job.question {
                if current
                    && self
                        .child_answer(
                            selected,
                            group.attempt.context("Missing child attempt")?,
                            job.id,
                            &question.id,
                        )?
                        .is_some()
                {
                    crate::reviewer_state::ReviewerStatus::ReplySaved
                } else {
                    crate::reviewer_state::ReviewerStatus::WaitingReply
                }
            } else if let Some(command) = job.command.filter(|_| !live && current) {
                match command {
                    CommandState::Uncertain => {
                        crate::reviewer_state::ReviewerStatus::CommandUncertain
                    }
                    CommandState::Saved => crate::reviewer_state::ReviewerStatus::CommandSaved,
                    CommandState::Failed => crate::reviewer_state::ReviewerStatus::CommandFailed,
                }
            } else {
                match event.as_ref().map(|(kind, _)| *kind) {
                    Some("parallel.review-paused")
                        if event.as_ref().is_some_and(|(_, v)| v["cancelled"] == true) =>
                    {
                        crate::reviewer_state::ReviewerStatus::Stopped
                    }
                    Some("parallel.review-paused") => crate::reviewer_state::ReviewerStatus::Paused,
                    Some("parallel.review-cancel-requested") if live && current => {
                        crate::reviewer_state::ReviewerStatus::Stopping
                    }
                    Some("parallel.review-cancel-requested") => {
                        crate::reviewer_state::ReviewerStatus::UnfinishedBilling
                    }
                    Some("parallel.child-gate-requested") if live && current => {
                        crate::reviewer_state::ReviewerStatus::WaitingHuman
                    }
                    Some("parallel.child-gate-requested") => {
                        crate::reviewer_state::ReviewerStatus::HumanUnfinished
                    }
                    Some("parallel.child-step-completed") if live && current => {
                        crate::reviewer_state::ReviewerStatus::Running
                    }
                    Some("parallel.child-step-completed") => {
                        crate::reviewer_state::ReviewerStatus::Unfinished
                    }
                    Some("parallel.review-started") if live && current => {
                        crate::reviewer_state::ReviewerStatus::Running
                    }
                    Some("parallel.review-started") => {
                        crate::reviewer_state::ReviewerStatus::UnfinishedBilling
                    }
                    _ => crate::reviewer_state::ReviewerStatus::Queued,
                }
            };
            stoppable.push(
                !job.report_saved
                    && job.question.is_none()
                    && live
                    && current
                    && event.as_ref().is_some_and(|(kind, v)| {
                        matches!(
                            *kind,
                            "parallel.review-started"
                                | "parallel.child-gate-requested"
                                | "parallel.child-step-completed"
                        ) && v["run"].as_str().is_some()
                            && owner
                                .as_ref()
                                .is_some_and(|o| v["owner"].as_str() == Some(o.token.as_str()))
                    }),
            );
            let queued = self
                .reviewer_guidance(
                    selected,
                    group.step,
                    group.attempt.context("Missing review attempt")?,
                    job.id,
                )?
                .len();
            states.push(crate::reviewer_state::ReviewerState {
                status: state,
                queued_guidance: queued,
            });
            errors.push(if job.report_saved {
                None
            } else {
                event.and_then(|(_, v)| v["error"].as_str().map(str::to_owned))
            });
        }
        Ok(Status {
            states,
            errors,
            current,
            stoppable,
        })
    }

    pub(crate) fn reviewer_reference(
        &self,
        session: &Session,
        lineage: &[(String, i64)],
        through: Option<i64>,
        reference: Reference,
    ) -> Result<Option<String>> {
        let kind = match reference {
            Reference::Pending => "continuation.state",
            Reference::Archived => "parallel.review-snapshot",
        };
        let mut budget = crate::resource_limits::Budget::new(self.limits.materialized_bytes);
        let mut count = 0;
        // Match history's reverse traversal, including ancestor fork boundaries.
        for (branch, limit) in lineage.iter().rev() {
            let mut query = self.db.prepare("SELECT id,octet_length(data) FROM events WHERE session=?1 AND branch=?2 AND kind=?3 AND id<=?4 ORDER BY id DESC")?;
            let mut rows = query.query(params![
                session.id,
                branch,
                kind,
                (*limit).min(through.unwrap_or(i64::MAX))
            ])?;
            while let Some(row) = rows.next()? {
                let id: i64 = row.get(0)?;
                let bytes: usize = row.get(1)?;
                count += 1;
                if count > self.limits.history_events || bytes > self.limits.blob_bytes {
                    return Err(crate::resource_limits::Exceeded("Reviewer reference search exceeds history_events/blob_bytes; requests remain unavailable, not absent.".into()).into());
                }
                budget.charge(bytes + 96)?;
                let data: String = self.db.query_row(
                    "SELECT data FROM events WHERE id=?1 AND session=?2 AND branch=?3",
                    params![id, session.id, branch],
                    |row| row.get(0),
                )?;
                match reference {
                    Reference::Pending => {
                        let (manager, blob) = crate::continuation::parse_reference(&data)?;
                        if !manager {
                            return Ok(blob);
                        }
                    }
                    Reference::Archived => {
                        let value: serde_json::Value = serde_json::from_str(&data)?;
                        return Ok(Some(
                            value["blob"]
                                .as_str()
                                .context("Missing review snapshot reference")?
                                .into(),
                        ));
                    }
                }
            }
        }
        Ok(None)
    }
    pub(crate) fn reviewer_status_events(
        &self,
        session: &Session,
        lineage: &[(String, i64)],
        step: &str,
        start: i64,
        end: Option<i64>,
        through: Option<i64>,
    ) -> Result<Vec<(i64, String, String, String)>> {
        let mut result = Vec::new();
        let mut budget = crate::resource_limits::Budget::new(self.limits.materialized_bytes);
        for (branch, limit) in lineage {
            let cutoff = (*limit)
                .min(through.unwrap_or(i64::MAX))
                .min(end.unwrap_or(i64::MAX));
            // Preflight relevant records before fetching any payload. Unrelated
            // model/tool/artifact bodies cannot make a control list unavailable.
            let filter = "session=?1 AND branch=?2 AND coalesce(step,'')=?3 AND id>=?4 AND id<=?5 AND kind IN ('parallel.review-started','parallel.child-gate-requested','parallel.child-step-completed','parallel.review-returned','parallel.review-paused','parallel.review-cancel-requested')";
            let values = params![session.id, branch, step, start, cutoff];
            let (count,bytes,largest):(usize,usize,usize) = self.db.query_row(&format!("SELECT count(*),coalesce(sum(octet_length(data)+octet_length(kind)+coalesce(octet_length(step),0)+96),0),coalesce(max(octet_length(data)),0) FROM events WHERE {filter}"),values,|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?)))?;
            if count > self.limits.history_events.saturating_sub(result.len())
                || largest > self.limits.blob_bytes
            {
                bail!(crate::resource_limits::Exceeded("Reviewer status records exceed history_events/blob_bytes; no partial status was inferred.".into()));
            }
            budget.charge(bytes)?;
            let mut query = self.db.prepare(&format!(
                "SELECT id,coalesce(step,''),kind,data FROM events WHERE {filter} ORDER BY id"
            ))?;
            let rows = query.query_map(values, |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })?;
            result.extend(rows.collect::<rusqlite::Result<Vec<_>>>()?);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn reference(store: &Store, session: &Session) -> Result<Option<String>> {
        let tx = store.db.unchecked_transaction()?;
        let result = store.reviewer_reference(
            session,
            &store.lineage(&session.active_branch)?,
            None,
            Reference::Pending,
        );
        tx.commit()?;
        result
    }
    #[test]
    fn reference_search_matches_history_parser_and_stops_at_the_matching_clear() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "References", "review").unwrap();
        for data in [
            r#"{"manager":false,"blob":"first"}"#,
            r#"{"manager":true,"blob":"side"}"#,
            r#"{"manager":false,"blob":null}"#,
            r#"{"manager":true,"blob":null}"#,
        ] {
            store
                .event(&session, None, "continuation.state", data)
                .unwrap();
            assert_eq!(
                reference(&store, &session).unwrap(),
                crate::continuation::pending_reference(&store.history(&session).unwrap(), false)
                    .unwrap()
            );
        }
        store
            .event(&session, None, "continuation.state", r#"{"manager":true}"#)
            .unwrap();
        assert!(
            reference(&store, &session).is_err(),
            "A malformed skipped-manager record still fails closed"
        );
    }
    #[test]
    fn reference_search_checks_limits_before_payloads_and_does_not_read_old_records() {
        let root = tempfile::tempdir().unwrap();
        let mut store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "References", "review").unwrap();
        store
            .event(&session, None, "continuation.state", &"x".repeat(4096))
            .unwrap();
        store
            .event(
                &session,
                None,
                "continuation.state",
                r#"{"manager":false,"blob":"latest"}"#,
            )
            .unwrap();
        store.limits.blob_bytes = 128;
        assert_eq!(
            reference(&store, &session).unwrap().as_deref(),
            Some("latest")
        );
        store
            .event(
                &session,
                None,
                "continuation.state",
                r#"{"manager":true,"blob":"side"}"#,
            )
            .unwrap();
        store.limits.history_events = 1;
        assert!(reference(&store, &session)
            .unwrap_err()
            .downcast_ref::<crate::resource_limits::Exceeded>()
            .is_some());
        store.limits.history_events = 100;
        store
            .event(&session, None, "continuation.state", &"x".repeat(4096))
            .unwrap();
        assert!(reference(&store, &session)
            .unwrap_err()
            .downcast_ref::<crate::resource_limits::Exceeded>()
            .is_some());
        assert_eq!(store.history_materializations.get(), 0);
    }
    #[test]
    fn status_reads_are_attempt_step_and_cutoff_scoped_with_no_partial_overflow() {
        let root = tempfile::tempdir().unwrap();
        let mut store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "Status", "review").unwrap();
        store
            .event(
                &session,
                Some("review"),
                "parallel.review-paused",
                &"x".repeat(4096),
            )
            .unwrap();
        let first = store
            .event(
                &session,
                Some("review"),
                "parallel.review-started",
                r#"{"job":"left"}"#,
            )
            .unwrap();
        store
            .event(
                &session,
                Some("elsewhere"),
                "parallel.review-paused",
                &"x".repeat(4096),
            )
            .unwrap();
        store
            .event(&session, Some("review"), "tool.output", &"x".repeat(4096))
            .unwrap();
        let last = store
            .event(
                &session,
                Some("review"),
                "parallel.review-paused",
                r#"{"job":"left","error":"paused"}"#,
            )
            .unwrap();
        store
            .event(
                &session,
                Some("review"),
                "parallel.review-paused",
                &"x".repeat(4096),
            )
            .unwrap();
        store.limits.materialized_bytes = 1024;
        store.limits.blob_bytes = 128;
        let lineage = store.lineage(&session.active_branch).unwrap();
        let tx = store.db.unchecked_transaction().unwrap();
        let events = store
            .reviewer_status_events(&session, &lineage, "review", first, Some(last), None)
            .unwrap();
        assert_eq!(
            events.iter().map(|event| event.0).collect::<Vec<_>>(),
            vec![first, last]
        );
        assert_eq!(
            store
                .reviewer_status_events(
                    &session,
                    &lineage,
                    "review",
                    first,
                    Some(last),
                    Some(first)
                )
                .unwrap()
                .len(),
            1
        );
        assert!(store
            .reviewer_status_events(&session, &lineage, "review", first, None, None)
            .unwrap_err()
            .downcast_ref::<crate::resource_limits::Exceeded>()
            .is_some());
        tx.commit().unwrap();
        assert_eq!(store.history_materializations.get(), 0);
    }
}
