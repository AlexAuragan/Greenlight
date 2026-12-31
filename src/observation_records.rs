//! Bounded indexed read-model records. Marker bodies are intentionally absent;
//! these values must never substitute for native history or executable frames.
use crate::store::{Session, Store};
use anyhow::{bail, Result};
use rusqlite::params;

type Event = (i64, String, String, String);

impl Store {
    /// Capture exact required bodies plus identity/kind-only markers in one
    /// read snapshot. Unrelated bodies cannot consume this observation's budget.
    pub(crate) fn observation_records(
        &self,
        session: &Session,
        bodies: &[&str],
        markers: &[&str],
    ) -> Result<Vec<Event>> {
        let transaction = if self.db.is_autocommit() {
            Some(self.db.unchecked_transaction()?)
        } else {
            None
        };
        let kinds = serde_json::to_string(&bodies.iter().chain(markers).collect::<Vec<_>>())?;
        let bodies = serde_json::to_string(bodies)?;
        let filter =
            "session=?1 AND branch=?2 AND id<=?3 AND kind IN (SELECT value FROM json_each(?4))";
        let body = "CASE WHEN kind IN (SELECT value FROM json_each(?5)) THEN data ELSE '' END";
        let mut budget = crate::resource_limits::Budget::new(self.limits.materialized_bytes);
        let mut events = Vec::new();
        for (branch, cutoff) in self.lineage(&session.active_branch)? {
            let values = params![session.id, branch, cutoff, kinds, bodies];
            // CASE is lazy: marker data is neither returned nor charged as if it
            // were a requested body. Required bodies keep native size checks.
            let (count, bytes, largest): (usize, usize, usize) = self.db.query_row(
                &format!("SELECT count(*),coalesce(sum(octet_length({body})+octet_length(kind)+coalesce(octet_length(step),0)+96),0),coalesce(max(octet_length({body})),0) FROM events WHERE {filter}"),
                values, |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
            if count > self.limits.history_events.saturating_sub(events.len())
                || largest > self.limits.blob_bytes
            {
                bail!(crate::resource_limits::Exceeded("Observation records exceed history_events/blob_bytes; requests are unavailable, not absent.".into()));
            }
            budget.charge(bytes)?;
            let mut query = self.db.prepare(&format!(
                "SELECT id,coalesce(step,''),kind,{body} FROM events WHERE {filter} ORDER BY id"
            ))?;
            events.extend(
                query
                    .query_map(values, |row| {
                        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?,
            );
        }
        if let Some(transaction) = transaction {
            transaction.commit()?;
        }
        Ok(events)
    }

    /// A control fingerprint needs only the newest visible evidence identity,
    /// never the corresponding artifact, tool or model body.
    pub(crate) fn latest_evidence(&self, session: &Session, kinds: &[&str]) -> Result<Option<i64>> {
        let transaction = if self.db.is_autocommit() {
            Some(self.db.unchecked_transaction()?)
        } else {
            None
        };
        let kinds = serde_json::to_string(kinds)?;
        let mut latest = None;
        for (branch, cutoff) in self.lineage(&session.active_branch)? {
            let id: Option<i64> = self.db.query_row(
                "SELECT max(id) FROM events WHERE session=?1 AND branch=?2 AND id<=?3 AND kind IN (SELECT value FROM json_each(?4))",
                params![session.id, branch, cutoff, kinds], |row| row.get(0))?;
            latest = latest.max(id);
        }
        if let Some(transaction) = transaction {
            transaction.commit()?;
        }
        Ok(latest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_records_preserve_exact_bodies_cutoffs_and_transaction_visibility() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let mut session = store.create("demo", "Goal", "work").unwrap();
        let first = store
            .event(&session, Some("work"), "required", "exact UTF-8: café")
            .unwrap();
        let marker = store
            .event(&session, None, "marker", "omitted body")
            .unwrap();
        let parent = session.clone();
        let hidden = store
            .event(&session, None, "required", "parent after cutoff")
            .unwrap();
        store.fork(&mut session, marker, "work").unwrap();
        let child = store.event(&session, None, "required", "child").unwrap();
        store.history_materializations.set(0);
        let selected = store
            .observation_records(&session, &["required"], &["marker"])
            .unwrap();
        assert_eq!(
            selected.iter().map(|e| e.0).collect::<Vec<_>>(),
            vec![first, marker, child]
        );
        assert_eq!(selected[0].3, "exact UTF-8: café");
        assert!(selected[1].3.is_empty());
        assert!(store
            .observation_records(&parent, &["required"], &[])
            .unwrap()
            .iter()
            .any(|e| e.0 == hidden));
        assert_eq!(
            store.latest_evidence(&session, &["required"]).unwrap(),
            Some(child)
        );
        assert_eq!(
            store.latest_evidence(&parent, &["required"]).unwrap(),
            Some(hidden)
        );
        assert_eq!(store.latest_evidence(&session, &["absent"]).unwrap(), None);
        let tx = store.db.unchecked_transaction().unwrap();
        let pending = store
            .event(&session, None, "required", "uncommitted")
            .unwrap();
        assert_eq!(
            store
                .observation_records(&session, &["required"], &[])
                .unwrap()
                .last()
                .unwrap()
                .0,
            pending
        );
        assert_eq!(
            store.latest_evidence(&session, &["required"]).unwrap(),
            Some(pending)
        );
        tx.rollback().unwrap();
        assert_eq!(
            store
                .observation_records(&session, &["required"], &[])
                .unwrap()
                .last()
                .unwrap()
                .0,
            child
        );
        assert_eq!(
            store.latest_evidence(&session, &["required"]).unwrap(),
            Some(child)
        );
        assert_eq!(store.history_materializations.get(), 0);
    }

    #[test]
    fn selected_preflight_excludes_noise_and_marker_bodies_but_refuses_required_overflow() {
        let root = tempfile::tempdir().unwrap();
        let mut store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "Goal", "work").unwrap();
        store
            .event(&session, None, "irrelevant", &"x".repeat(8192))
            .unwrap();
        store
            .event(&session, None, "marker", &"x".repeat(8192))
            .unwrap();
        store.event(&session, None, "required", "exact").unwrap();
        store.limits.blob_bytes = 1024;
        store.limits.materialized_bytes = 2048;
        assert!(store.history(&session).is_err());
        let selected = store
            .observation_records(&session, &["required"], &["marker"])
            .unwrap();
        assert_eq!(selected.len(), 2);
        assert!(selected[0].3.is_empty());
        assert_eq!(selected[1].3, "exact");
        store
            .event(&session, None, "required", &"r".repeat(2048))
            .unwrap();
        assert!(store
            .observation_records(&session, &["required"], &[])
            .unwrap_err()
            .downcast_ref::<crate::resource_limits::Exceeded>()
            .is_some());
        store.limits.blob_bytes = 4096;
        assert!(
            store
                .observation_records(&session, &["required"], &[])
                .is_err(),
            "materialization budget remains independent"
        );
        store.limits.materialized_bytes = 4096;
        assert_eq!(
            store
                .observation_records(&session, &["required"], &[])
                .unwrap()
                .last()
                .unwrap()
                .3
                .len(),
            2048
        );
        store.limits.history_events = 1;
        assert!(
            store
                .observation_records(&session, &["required"], &[])
                .is_err(),
            "required record counts remain bounded"
        );
    }

    #[test]
    fn workspace_and_attention_match_full_records_through_status_and_recovery_changes() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let mut session = store.create("missing-workflow", "Goal", "work").unwrap();
        session.status = "blocked".into();
        store.save(&session).unwrap();
        let attempt = store
            .begin_attempt(
                &session,
                "work",
                "id: work\nprompt: Recorded objective\noutputs: {required: [report.md]}\n",
                "fixture",
            )
            .unwrap();
        let records = [
            ("context.inputs", serde_json::json!({"attempt":attempt,"artifacts":[{"name":"input.md","event_id":12}],"approval_events":[13]}).to_string()),
            ("verification.none", "no checks".into()),
            ("verification.passed", "policy accepted".into()),
            ("continuation.state", r#"{"manager":false,"blob":"saved"}"#.into()),
            ("step.blocked", "provider failed".into()),
            ("provider.failure", serde_json::json!({"purpose":"workflow","call_id":"call","failure":{"kind":"timeout","status":null,"retry_after_seconds":null,"retryable":true,"billing_uncertain":true}}).to_string()),
            ("budget.blocked", serde_json::json!({"purpose":"workflow","reason":"budget"}).to_string()),
            ("model.output", "large model output".into()),
            ("runner.recovered", "Recovered owner".into()),
            ("workspace.restore-failed", serde_json::json!({"error":"restore failed"}).to_string()),
            ("workspace.restore-completed", "restore repaired".into()),
        ];
        let bodies: Vec<_> = crate::workspace_view::BODY_KINDS
            .iter()
            .chain(crate::attention_state::BODY_KINDS)
            .copied()
            .collect();
        let markers: Vec<_> = crate::workspace_view::MARKER_KINDS
            .iter()
            .chain(crate::attention_state::MARKER_KINDS)
            .copied()
            .collect();
        for (kind, body) in records {
            store.event(&session, Some("work"), kind, &body).unwrap();
            let full = store.history(&session).unwrap();
            let selected = store
                .observation_records(&session, &bodies, &markers)
                .unwrap();
            let native =
                crate::workspace_view::SessionWorkspace::load(&store, &session, &full).unwrap();
            let observed =
                crate::workspace_view::SessionWorkspace::load(&store, &session, &selected).unwrap();
            assert_eq!(format!("{native:?}"), format!("{observed:?}"), "{kind}");
            assert_eq!(observed.objective, "Recorded objective");
            assert_eq!(observed.inputs, Some(vec![("input.md".into(), 12)]));
            let classify = |events: &[(i64, String, String, String)]| {
                crate::attention_state::project(&session, &native, events, false, &[]).map(
                    |state| {
                        format!(
                            "{:?}",
                            (
                                state.kind,
                                state.title,
                                state.reason,
                                state.next,
                                state.impact,
                                state.evidence,
                                state.resumable,
                                state.saved_request
                            )
                        )
                    },
                )
            };
            assert_eq!(classify(&full), classify(&selected), "{kind}");
        }
    }
}
