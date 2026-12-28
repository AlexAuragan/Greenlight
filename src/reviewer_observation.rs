//! Narrow control-record reads within reviewer_snapshot_at's read transaction.
use crate::store::{Session, Store};
use anyhow::{bail, Context, Result};
use rusqlite::params;

pub(crate) enum Reference {
    Pending,
    Archived,
}
impl Store {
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
