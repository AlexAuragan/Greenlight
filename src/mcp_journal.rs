//! MCP dispatch ledger. Transport wiring is deliberately separate from durable authority.
use crate::{approval_context::Context as ApprovalContext, store::Store};
use anyhow::{bail, Context, Result};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// No arguments: a reusable grant covers one registered tool across valid inputs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GrantKey {
    pub alias: String,
    pub registration_sha256: String,
    pub definition_sha256: String,
}
impl GrantKey {
    pub fn validate(&self) -> Result<()> {
        crate::mcp::tool_name(&self.alias)?;
        for digest in [&self.registration_sha256, &self.definition_sha256] {
            if digest.len() != 64
                || !digest
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                bail!("Invalid MCP grant fingerprint");
            }
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum State {
    Prepared,
    NotSent,
    Denied,
    Dispatched,
    ResultReceived,
    ToolError,
    OutcomeUnknown,
    Acknowledged,
}
impl State {
    fn allows(self, next: Self) -> bool {
        matches!(
            (self, next),
            (
                Self::Prepared,
                Self::Prepared | Self::NotSent | Self::Denied | Self::Dispatched
            ) | (
                Self::Dispatched,
                Self::ResultReceived | Self::ToolError | Self::OutcomeUnknown
            ) | (Self::OutcomeUnknown | Self::Dispatched, Self::Acknowledged)
        )
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Authorization {
    Pending,
    Once,
    Session,
    Project,
    UserRerun,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Intent {
    pub id: String,
    pub session: String,
    pub branch: String,
    pub step: String,
    pub attempt: String,
    pub tool: GrantKey,
    pub arguments: Value,
    pub arguments_sha256: String,
    pub authorization: Authorization,
    pub state: State,
    pub evidence: Option<Value>,
}
impl Store {
    /// Up to 100 records, unresolved first; execution checks query the entire ledger.
    pub(crate) fn mcp_intents(&self) -> Result<Vec<Intent>> {
        let mut query = self
            .db
            .prepare("SELECT payload FROM mcp_intents ORDER BY state IN ('prepared','dispatched','outcome_unknown') DESC,rowid DESC LIMIT 100")?;
        let rows = query.query_map([], |row| row.get::<_, String>(0))?;
        rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
    }
    pub(crate) fn ensure_no_pending_mcp(&self) -> Result<()> {
        let pending: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM mcp_intents WHERE state IN ('prepared','dispatched','outcome_unknown'))", [], |row| row.get(0))?;
        if pending {
            bail!("Unresolved MCP call: inspect greenlight mcp-outcomes. No automatic replay is safe; check remote effects before explicitly acknowledging an uncertain outcome.");
        }
        Ok(())
    }
    fn mcp_owner(&self, context: &ApprovalContext) -> Result<crate::store::Session> {
        let origin = context.origin();
        if !context.is_live() || origin.child.is_some() {
            bail!("MCP requires a live root execution context");
        }
        let session = self.session(&origin.session)?;
        let lease = self
            .active_project
            .borrow()
            .upgrade()
            .context("No MCP execution owner")?;
        self.check_project(&lease, &session)?;
        if session.active_branch != origin.branch
            || session.current_step != origin.step
            || session.workflow != origin.workflow
            || self.active_attempt(&session, &origin.step)?.0 != origin.attempt
        {
            bail!("MCP execution branch/step/attempt changed");
        }
        Ok(session)
    }
    // Ledger operations never send requests; transport consumes a committed dispatch marker.
    pub(crate) fn prepare_mcp_call(
        &self,
        context: &ApprovalContext,
        tool: GrantKey,
        arguments: Value,
        authorization: Authorization,
    ) -> Result<Intent> {
        tool.validate()?;
        let action: crate::tools::AgentAction = serde_json::from_value(
            json!({"action":"tool", "tool":tool.alias, "arguments":arguments}),
        )?;
        crate::mcp::validate_call(&action)?;
        let session = self.mcp_owner(context)?;
        let tx = rusqlite::Transaction::new_unchecked(
            &self.db,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        self.ensure_no_pending_mcp()?;
        let count: u64 = tx.query_row(
            "SELECT count(*) FROM mcp_intents WHERE session=?1",
            [&session.id],
            |r| r.get(0),
        )?;
        if count >= 100 {
            bail!("MCP session budget exhausted (100 reserved calls across all branches)");
        }
        let origin = context.origin();
        let intent = Intent {
            id: uuid::Uuid::new_v4().to_string(),
            session: origin.session.clone(),
            branch: origin.branch.clone(),
            step: origin.step.clone(),
            attempt: origin.attempt.clone(),
            tool,
            arguments_sha256: format!("{:x}", Sha256::digest(serde_json::to_vec(&arguments)?)),
            arguments,
            authorization,
            state: State::Prepared,
            evidence: None,
        };
        let payload = serde_json::to_string(&intent)?;
        tx.execute("INSERT INTO mcp_intents(id,session,branch,state,payload) VALUES (?1,?2,?3,'prepared',?4)",params![intent.id,intent.session,intent.branch,payload])?;
        self.event(&session, Some(&intent.step), "mcp.intent", &payload)?;
        tx.commit()?;
        Ok(intent)
    }
    pub(crate) fn authorize_mcp_call(
        &self,
        context: &ApprovalContext,
        id: &str,
        authorization: Authorization,
    ) -> Result<()> {
        let session = self.mcp_owner(context)?;
        if matches!(authorization, Authorization::Pending) {
            bail!("MCP authorization is still pending");
        }
        self.update_mcp_intent(id, State::Prepared, None, |intent| {
            if intent.session != session.id
                || intent.branch != session.active_branch
                || intent.step != context.origin().step
                || intent.attempt != context.origin().attempt
                || !matches!(intent.authorization, Authorization::Pending)
            {
                bail!("MCP approval does not match pending intent");
            }
            intent.authorization = authorization;
            Ok(())
        })?;
        Ok(())
    }
    pub(crate) fn transition_mcp_call(
        &self,
        context: &ApprovalContext,
        id: &str,
        next: State,
        evidence: Option<Value>,
    ) -> Result<Intent> {
        let session = self.mcp_owner(context)?;
        self.update_mcp_intent(id, next, evidence, |intent| {
            if intent.session != session.id
                || intent.branch != session.active_branch
                || intent.step != context.origin().step
                || intent.attempt != context.origin().attempt
            {
                bail!("MCP result does not belong to this execution attempt");
            }
            if matches!(next, State::Acknowledged | State::Prepared) {
                bail!("MCP acknowledgement requires explicit user recovery");
            }
            if next == State::Dispatched && matches!(intent.authorization, Authorization::Pending) {
                bail!("MCP approval is still pending");
            }
            Ok(())
        })
    }
    fn update_mcp_intent(
        &self,
        id: &str,
        next: State,
        evidence: Option<Value>,
        check: impl FnOnce(&mut Intent) -> Result<()>,
    ) -> Result<Intent> {
        uuid::Uuid::parse_str(id).context("Invalid MCP intent ID")?;
        if let Some(value) = &evidence {
            crate::resource_limits::json_bytes(value, 32 * 1024)?;
        }
        let tx = rusqlite::Transaction::new_unchecked(
            &self.db,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        let old: String = tx
            .query_row("SELECT payload FROM mcp_intents WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .optional()?
            .context("MCP intent not found")?;
        let mut intent: Intent = serde_json::from_str(&old)?;
        check(&mut intent)?;
        if !intent.state.allows(next) {
            bail!(
                "MCP state transition rejected: {:?} -> {next:?}; no replay or duplicate result",
                intent.state
            );
        }
        intent.state = next;
        intent.evidence = evidence;
        let payload = serde_json::to_string(&intent)?;
        let state = serde_json::to_value(next)?
            .as_str()
            .context("Invalid MCP state")?
            .to_owned();
        tx.execute(
            "UPDATE mcp_intents SET state=?2,payload=?3 WHERE id=?1",
            params![id, state, payload],
        )?;
        let mut session = self.session(&intent.session)?;
        // A reply belongs to the original branch, never whichever branch the UI now selects.
        session.active_branch.clone_from(&intent.branch);
        self.event(
            &session,
            Some(&intent.step),
            &format!("mcp.{state}"),
            &payload,
        )?;
        tx.commit()?;
        Ok(intent)
    }
    pub(crate) fn acknowledge_mcp(&self, id: &str, note: &str) -> Result<()> {
        if note.trim().is_empty() || note.len() > 4096 {
            bail!("MCP recovery requires a nonblank note up to 4096 bytes");
        }
        uuid::Uuid::parse_str(id).context("Invalid MCP intent ID")?;
        let payload: String = self
            .db
            .query_row("SELECT payload FROM mcp_intents WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .optional()?
            .context("MCP intent not found")?;
        let intent: Intent = serde_json::from_str(&payload)?;
        let session = self.session(&intent.session)?;
        self.with_project_control(&session, "mcp-acknowledge", |_| {
            // Prepared is provably unsent: the durable dispatch boundary was never crossed.
            let next = if intent.state == State::Prepared { State::NotSent } else { State::Acknowledged };
            self.update_mcp_intent(id, next, Some(json!({"user_note":note,"remote_outcome_verified_by_greenlight":false,"replayed":false})), |_|Ok(()))?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key() -> GrantKey {
        GrantKey {
            alias: "mcp.issues.lookup".into(),
            registration_sha256: "a".repeat(64),
            definition_sha256: "b".repeat(64),
        }
    }
    fn setup() -> (
        tempfile::TempDir,
        Store,
        crate::store::Session,
        crate::session_execution::ExecutionOwner,
        ApprovalContext,
        crate::approval_context::Guard,
    ) {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "goal", "work").unwrap();
        let owner = store.claim_execution(&session.id, None).unwrap();
        store
            .begin_attempt(&session, "work", "fixture", "fixture")
            .unwrap();
        let (context, guard) = store.approval_context(&session, "work").unwrap();
        (root, store, session, owner, context, guard)
    }
    #[test]
    fn prepared_and_dispatched_crashes_survive_reopen_and_never_implicitly_replay() {
        for dispatched in [false, true] {
            let (root, store, session, owner, context, guard) = setup();
            let intent = store
                .prepare_mcp_call(
                    &context,
                    key(),
                    json!({"issue":"GL-022"}),
                    Authorization::Once,
                )
                .unwrap();
            if dispatched {
                store
                    .transition_mcp_call(&context, &intent.id, State::Dispatched, None)
                    .unwrap();
            }
            // No network sender exists in this slice. Crossing the durable boundary is
            // nevertheless uncertain: it cannot prove the server did not receive a call.
            assert!(store.ensure_no_pending_mcp().is_err());
            assert!(store
                .acknowledge_mcp(&intent.id, "must wait for owner")
                .is_err());
            drop(guard);
            drop(owner);
            drop(store);
            let reopened = Store::open(root.path()).unwrap();
            assert!(reopened.ensure_no_pending_mcp().is_err());
            reopened.recover_session(&session.id).unwrap();
            assert!(reopened.claim_execution(&session.id, None).is_err());
            assert!(reopened.acknowledge_mcp(&intent.id, " ").is_err());
            reopened
                .acknowledge_mcp(
                    &intent.id,
                    "Inspected the remote service; continue without replay",
                )
                .unwrap();
            reopened.ensure_no_pending_mcp().unwrap();
            let saved = reopened.mcp_intents().unwrap().remove(0);
            assert_eq!(
                saved.state,
                if dispatched {
                    State::Acknowledged
                } else {
                    State::NotSent
                }
            );
            assert_eq!(saved.evidence.as_ref().unwrap()["replayed"], false);
            assert_eq!(
                saved.evidence.as_ref().unwrap()["remote_outcome_verified_by_greenlight"],
                false
            );
            assert!(reopened.acknowledge_mcp(&intent.id, "duplicate").is_err());
            assert!(reopened
                .history(&session)
                .unwrap()
                .iter()
                .any(|(_, _, kind, _)| kind
                    == if dispatched {
                        "mcp.acknowledged"
                    } else {
                        "mcp.not_sent"
                    }));
        }
    }
    #[test]
    fn transitions_are_owned_correlated_and_final_results_cannot_be_overwritten() {
        let (_root, store, _session, _owner, context, _guard) = setup();
        let intent = store
            .prepare_mcp_call(
                &context,
                key(),
                json!({"issue":"A"}),
                Authorization::Session,
            )
            .unwrap();
        assert!(store
            .transition_mcp_call(
                &context,
                &intent.id,
                State::ResultReceived,
                Some(json!({"text":"premature"}))
            )
            .is_err());
        let (child, _guard) = context.fork(Some("reviewer")).unwrap();
        assert!(store
            .transition_mcp_call(&child, &intent.id, State::Dispatched, None)
            .is_err());
        assert!(store
            .prepare_mcp_call(&child, key(), json!({}), Authorization::Once)
            .is_err());
        store
            .transition_mcp_call(&context, &intent.id, State::Dispatched, None)
            .unwrap();
        assert!(store
            .transition_mcp_call(&context, &intent.id, State::Dispatched, None)
            .is_err());
        assert!(store
            .transition_mcp_call(&context, &intent.id, State::Acknowledged, None)
            .is_err());
        assert!(store
            .transition_mcp_call(
                &context,
                &uuid::Uuid::new_v4().to_string(),
                State::ResultReceived,
                None
            )
            .is_err());
        assert!(store
            .transition_mcp_call(
                &context,
                &intent.id,
                State::ResultReceived,
                Some(json!("x".repeat(32 * 1024)))
            )
            .is_err());
        let evidence = json!({"text":"captured result", "isError":false});
        store
            .transition_mcp_call(
                &context,
                &intent.id,
                State::ResultReceived,
                Some(evidence.clone()),
            )
            .unwrap();
        assert!(store
            .transition_mcp_call(
                &context,
                &intent.id,
                State::ToolError,
                Some(json!({"text":"late"}))
            )
            .is_err());
        let saved = store.mcp_intents().unwrap().remove(0);
        assert_eq!(saved.evidence, Some(evidence));
        assert_eq!(saved.arguments, intent.arguments);
        assert_eq!(saved.arguments_sha256, intent.arguments_sha256);
        store.ensure_no_pending_mcp().unwrap();
    }
    #[test]
    fn journal_events_and_status_commit_together_and_unknown_results_remain_blocking() {
        let (_root, store, session, _owner, context, _guard) = setup();
        store.db.execute_batch("CREATE TRIGGER reject_mcp BEFORE INSERT ON events WHEN NEW.kind LIKE 'mcp.%' BEGIN SELECT RAISE(ABORT,'fixture event failure'); END;").unwrap();
        assert!(store
            .prepare_mcp_call(&context, key(), json!({}), Authorization::Project)
            .is_err());
        assert!(store.mcp_intents().unwrap().is_empty());
        store.db.execute_batch("DROP TRIGGER reject_mcp;").unwrap();
        let intent = store
            .prepare_mcp_call(&context, key(), json!({}), Authorization::Project)
            .unwrap();
        store.db.execute_batch("CREATE TRIGGER reject_mcp BEFORE INSERT ON events WHEN NEW.kind='mcp.dispatched' BEGIN SELECT RAISE(ABORT,'fixture event failure'); END;").unwrap();
        assert!(store
            .transition_mcp_call(&context, &intent.id, State::Dispatched, None)
            .is_err());
        assert_eq!(store.mcp_intents().unwrap()[0].state, State::Prepared);
        store.db.execute_batch("DROP TRIGGER reject_mcp;").unwrap();
        store
            .transition_mcp_call(&context, &intent.id, State::Dispatched, None)
            .unwrap();
        store
            .transition_mcp_call(
                &context,
                &intent.id,
                State::OutcomeUnknown,
                Some(json!({"error":"connection lost", "incomplete":true})),
            )
            .unwrap();
        assert!(store.ensure_no_pending_mcp().is_err());
        assert!(store
            .transition_mcp_call(&context, &intent.id, State::NotSent, None)
            .is_err());
        let history = store.history(&session).unwrap();
        assert_eq!(
            history
                .iter()
                .filter(|(_, _, kind, _)| kind == "mcp.dispatched")
                .count(),
            1
        );
    }
    #[test]
    fn stale_context_other_store_and_invalid_arguments_never_reserve_a_call() {
        let (root, store, session, _owner, context, guard) = setup();
        let observer = Store::open(root.path()).unwrap();
        assert!(observer
            .prepare_mcp_call(&context, key(), json!({}), Authorization::Once)
            .is_err());
        for arguments in [
            json!(["not an object"]),
            json!({"data":"x".repeat(16*1024)}),
        ] {
            assert!(store
                .prepare_mcp_call(&context, key(), arguments, Authorization::Once)
                .is_err());
        }
        let mut bad = key();
        bad.alias = "shell".into();
        assert!(store
            .prepare_mcp_call(&context, bad, json!({}), Authorization::Once)
            .is_err());
        store
            .begin_attempt(&session, "work", "new-definition", "new-attempt")
            .unwrap();
        assert!(store
            .prepare_mcp_call(&context, key(), json!({}), Authorization::Once)
            .is_err());
        drop(guard);
        let (expired, guard) = store.approval_context(&session, "work").unwrap();
        drop(guard);
        assert!(store
            .prepare_mcp_call(&expired, key(), json!({}), Authorization::Once)
            .is_err());
        assert!(store.mcp_intents().unwrap().is_empty());
        assert!(!store
            .history(&session)
            .unwrap()
            .iter()
            .any(|(_, _, kind, _)| kind == "mcp.intent"));
    }
    #[test]
    fn session_budget_counts_all_branches_and_inspection_prioritizes_pending_calls() {
        let (_root, store, session, _owner, context, _guard) = setup();
        let first = store
            .prepare_mcp_call(&context, key(), json!({}), Authorization::Once)
            .unwrap();
        let mut changed = first.clone();
        // Insert newer completed reservations as fixture setup. Inspection must
        // keep the oldest unresolved record visible despite the 100-row bound.
        changed.state = State::NotSent;
        for _ in 0..100 {
            changed.id = uuid::Uuid::new_v4().to_string();
            store.db.execute("INSERT INTO mcp_intents(id,session,branch,state,payload) VALUES (?1,?2,?3,'not_sent',?4)",params![changed.id,session.id,session.active_branch,serde_json::to_string(&changed).unwrap()]).unwrap();
        }
        let visible = store.mcp_intents().unwrap();
        assert_eq!(visible.len(), 100);
        assert_eq!(visible[0].id, first.id);
        assert!(store.ensure_no_pending_mcp().is_err());
        store
            .transition_mcp_call(&context, &first.id, State::NotSent, None)
            .unwrap();
        assert!(store
            .prepare_mcp_call(&context, key(), json!({}), Authorization::Once)
            .unwrap_err()
            .to_string()
            .contains("budget"));
        store.finish_execution(&session.id, &_owner, None).unwrap();
        drop(_guard);
        drop(_owner);
        let mut branch = store.session(&session.id).unwrap();
        let cutoff = store.history(&branch).unwrap().last().unwrap().0;
        store.fork(&mut branch, cutoff, "work").unwrap();
        let _owner = store.claim_execution(&branch.id, None).unwrap();
        store
            .begin_attempt(&branch, "work", "forked", "forked")
            .unwrap();
        let (context, _guard) = store.approval_context(&branch, "work").unwrap();
        assert!(store
            .prepare_mcp_call(&context, key(), json!({}), Authorization::Once)
            .unwrap_err()
            .to_string()
            .contains("budget"));
    }
}
