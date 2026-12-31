//! Advisory root-context plans. These records never replace messages or authorize replay.
use crate::{
    conversation_dump,
    store::{Session, Store},
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

const RECENT_EXCHANGES: usize = 2;
const POLICY: &str = "root-advisory:closed-tool-exchanges:keep-last-2:v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Boundary {
    NewRequest,
    Retry,
    RetainedResponse,
    HumanQuestion,
    Approval,
    RunningTool,
    QueuedGuidance,
    UncertainCleanup,
    StaleOwner,
    FrozenReport,
    HostStage,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<crate::context_child::Actor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retained_messages: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supervisor: Option<String>,
    pub schema_version: u32,
    pub policy: String,
    pub session: String,
    pub branch: String,
    pub step: String,
    pub attempt: String,
    pub owner: String,
    pub event_cutoff: i64,
    pub messages_sha256: String,
    pub messages: Vec<String>,
    pub boundary: Boundary,
    pub completed: Vec<Span>,
    pub candidates: Vec<Span>,
    pub protected: Vec<Span>,
}

/// The host labels completed exchanges. Unknown/restored/human messages stay protected.
#[derive(Clone, Default)]
pub struct Transcript {
    hashes: Vec<String>,
    completed: Vec<Span>,
}
impl Transcript {
    /// A mutation/withdrawal invalidates old indices. Extensions remain unclassified.
    pub fn observe(&mut self, messages: &[Value]) -> Result<bool> {
        let hashes = messages
            .iter()
            .map(|message| {
                Ok(format!(
                    "{:x}",
                    Sha256::digest(serde_json::to_vec(message)?)
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(self.observe_hashes(hashes))
    }
    pub(crate) fn observe_prepared(
        &mut self,
        input: &crate::prepared_input::PreparedInput<'_>,
    ) -> bool {
        self.observe_hashes(
            input
                .encoded_messages()
                .map(|(_, id)| id.to_owned())
                .collect(),
        )
    }
    fn observe_hashes(&mut self, hashes: Vec<String>) -> bool {
        let changed = self.hashes != hashes;
        if !hashes.starts_with(&self.hashes) {
            self.completed.clear();
        }
        self.hashes = hashes;
        changed
    }
    /// Only call after a synchronous host action/result or repair chain has closed.
    pub fn complete(&mut self, messages: &[Value], start: usize) -> Result<()> {
        if start >= messages.len()
            || messages[start].get("role").and_then(Value::as_str) != Some("assistant")
            || self.completed.last().is_some_and(|span| span.end > start)
        {
            bail!("Invalid completed context exchange");
        }
        self.observe(messages)?;
        self.completed.push(Span {
            start,
            end: messages.len(),
        });
        Ok(())
    }
    /// Host phase changes are permitted only outside labelled completed exchanges.
    pub(crate) fn projected(
        &self,
        retained: &crate::prepared_input::PreparedInput<'_>,
        prepared: &crate::prepared_input::PreparedInput<'_>,
    ) -> Self {
        let mut next = self.clone();
        next.observe_prepared(retained);
        let original = next.hashes.clone();
        let completed = next.completed.clone();
        next.observe_prepared(prepared);
        if prepared.values().len() >= retained.values().len()
            && completed.iter().all(|span| {
                original.get(span.start..span.end) == next.hashes.get(span.start..span.end)
            })
        {
            next.completed = completed;
        }
        next
    }
    pub(crate) fn completed(&self) -> Vec<Span> {
        self.completed.clone()
    }
    pub(crate) fn ranges(&self, boundary: &Boundary) -> (Vec<Span>, Vec<Span>) {
        let mut candidates: Vec<Span> = Vec::new();
        if *boundary == Boundary::NewRequest {
            for span in self
                .completed
                .iter()
                .take(self.completed.len().saturating_sub(RECENT_EXCHANGES))
            {
                // Never combine across an intervening protected human/unknown message.
                if candidates
                    .last()
                    .is_some_and(|previous| previous.end != span.start)
                {
                    break;
                }
                candidates.push(span.clone());
            }
        }
        let mut protected = Vec::new();
        let mut cursor = 0;
        for span in &candidates {
            if cursor < span.start {
                protected.push(Span {
                    start: cursor,
                    end: span.start,
                });
            }
            cursor = span.end;
        }
        if cursor < self.hashes.len() {
            protected.push(Span {
                start: cursor,
                end: self.hashes.len(),
            });
        }
        (candidates, protected)
    }
}
impl Store {
    /// Immutable diagnostic publication under the existing execution capability.
    /// No active projection/checkpoint is changed. Old binaries may ignore this event.
    #[cfg(test)]
    pub(crate) fn record_context_plan(
        &self,
        s: &Session,
        step: &str,
        messages: &[Value],
        transcript: &mut Transcript,
    ) -> Result<i64> {
        self.record_prepared_context_plan(
            s,
            step,
            &crate::prepared_input::PreparedInput::new(messages)?,
            transcript,
        )
    }
    pub(crate) fn record_prepared_context_plan(
        &self,
        s: &Session,
        step: &str,
        input: &crate::prepared_input::PreparedInput<'_>,
        transcript: &mut Transcript,
    ) -> Result<i64> {
        let lease = self
            .active_project
            .borrow()
            .upgrade()
            .context("No context planning execution capability")?;
        self.check_project(&lease, s)?;
        self.ensure_no_pending_writes()?;
        crate::sandbox_job::ensure_clean(&self.directory_fd)?;
        let tx = rusqlite::Transaction::new_unchecked(
            &self.db,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        self.check_project(&lease, s)?;
        let current = self.session(&s.id)?;
        if current.active_branch != s.active_branch
            || current.current_step != step
            || current.workflow != s.workflow
            || current.goal != s.goal
        {
            bail!("Context planning scope changed");
        }
        let (attempt, _) = self.active_attempt(s, step)?;
        let boundary = if self
            .manager_routes(s)?
            .iter()
            .any(|route| route.step == step && route.state == "queued")
        {
            Boundary::QueuedGuidance
        } else {
            Boundary::NewRequest
        };
        transcript.observe_prepared(input);
        let (candidates, protected) = transcript.ranges(&boundary);
        let event_cutoff = self.db.query_row(
            "SELECT coalesce(max(id),0) FROM events WHERE session=?1",
            [&s.id],
            |row| row.get(0),
        )?;
        let refs = conversation_dump::save_prepared_messages(self, input)?;
        let plan = Plan {
            actor: None,
            retained_messages: None,
            supervisor: None,
            schema_version: 1,
            policy: POLICY.into(),
            session: s.id.clone(),
            branch: s.active_branch.clone(),
            step: step.into(),
            attempt,
            owner: lease.record.token.clone(),
            event_cutoff,
            messages_sha256: input.digest().into(),
            messages: refs,
            completed: transcript.completed.clone(),
            boundary,
            candidates,
            protected,
        };
        let bytes = crate::resource_limits::json_bytes(&plan, self.limits.blob_bytes)?;
        let event = self.event(s, Some(step), "context.plan", std::str::from_utf8(&bytes)?)?;
        tx.commit()?;
        Ok(event)
    }
}

impl Store {
    /// Historical inspection only. Exact event selection never substitutes another plan.
    pub(crate) fn context_plan(&self, s: &Session, event: Option<i64>) -> Result<Plan> {
        self.context_plan_from_history(s, event, &self.history(s)?)
    }
    pub(crate) fn context_plan_from_history(
        &self,
        s: &Session,
        event: Option<i64>,
        history: &[(i64, String, String, String)],
    ) -> Result<Plan> {
        let entry = history
            .iter()
            .rev()
            .find(|entry| {
                matches!(entry.2.as_str(), "context.plan" | "context.child-plan")
                    && event.is_none_or(|id| id == entry.0)
            })
            .context("No matching branch-visible context plan")?;
        let plan: Plan = serde_json::from_str(&entry.3)?;
        let branch: String = self.db.query_row(
            "SELECT branch FROM events WHERE id=?1 AND session=?2",
            rusqlite::params![entry.0, s.id],
            |row| row.get(0),
        )?;
        let policy_valid = if plan.actor.is_some() {
            plan.schema_version == 2
                && plan.policy == crate::context_child::POLICY
                && entry.2 == "context.child-plan"
        } else {
            plan.schema_version == 1
                && plan.policy == POLICY
                && entry.2 == "context.plan"
                && plan.retained_messages.is_none()
                && plan.supervisor.is_none()
        };
        if !policy_valid
            || plan.session != s.id
            || plan.branch != branch
            || plan.step != entry.1
            || plan.event_cutoff >= entry.0
        {
            bail!("Invalid or unsupported context plan identity/version");
        }
        let start: i64 = self.db.query_row("SELECT start_event FROM step_attempts WHERE id=?1 AND session=?2 AND branch=?3 AND step=?4",
            rusqlite::params![plan.attempt,plan.session,plan.branch,plan.step], |row| row.get(0))?;
        if start > plan.event_cutoff {
            bail!("Context plan predates its attempt");
        }
        let owner_recorded: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM events WHERE session=?1 AND branch=?2 AND kind='runner.started' AND data=?3 AND id<=?4)",
            rusqlite::params![plan.session,plan.branch,plan.owner,plan.event_cutoff], |row| row.get(0))?;
        if !owner_recorded {
            bail!("Context plan owner has no matching execution record");
        }
        let mut budget = crate::resource_limits::Budget::new(self.limits.materialized_bytes);
        let mut messages = Vec::new();
        for id in &plan.messages {
            let message = conversation_dump::load_message(self, id)?;
            budget
                .charge(crate::resource_limits::json_bytes(&message, budget.remaining())?.len())?;
            messages.push(message);
        }
        if plan.messages_sha256 != format!("{:x}", Sha256::digest(serde_json::to_vec(&messages)?)) {
            bail!("Context plan input digest mismatch");
        }
        if plan.actor.is_some() {
            crate::context_child::validate_plan(self, &plan, &messages, history)?;
        }
        let mut end = 0;
        for span in &plan.completed {
            if span.start < end
                || span.start >= span.end
                || span.end > messages.len()
                || messages[span.start].get("role").and_then(Value::as_str) != Some("assistant")
            {
                bail!("Invalid context plan exchange ranges");
            }
            end = span.end;
        }
        let transcript = Transcript {
            hashes: plan.messages.clone(),
            completed: plan.completed.clone(),
        };
        let (candidates, protected) = transcript.ranges(&plan.boundary);
        if candidates != plan.candidates || protected != plan.protected {
            bail!("Context plan policy/protected coverage mismatch");
        }
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine::Engine, provider::Script};
    use serde_json::json;
    use std::{
        fs,
        sync::{Arc, Mutex},
    };
    fn messages() -> Vec<Value> {
        vec![
            json!({"role":"system","content":"Rules"}),
            json!({"role":"user","content":"Literal human constraints"}),
        ]
    }
    fn exchange(transcript: &mut Transcript, messages: &mut Vec<Value>) {
        let start = messages.len();
        messages.push(json!({"role":"assistant","content":"tool action"}));
        messages.push(json!({"role":"user","content":"Tool result, not a human message"}));
        transcript.complete(messages, start).unwrap();
    }
    #[test]
    fn typed_exchanges_keep_humans_tail_and_every_unsafe_boundary_protected() {
        let mut transcript = Transcript::default();
        let mut messages = messages();
        transcript.observe(&messages).unwrap();
        for _ in 0..4 {
            exchange(&mut transcript, &mut messages);
        }
        let (candidates, protected) = transcript.ranges(&Boundary::NewRequest);
        assert_eq!(
            candidates,
            vec![Span { start: 2, end: 4 }, Span { start: 4, end: 6 }]
        );
        assert_eq!(
            protected,
            vec![Span { start: 0, end: 2 }, Span { start: 6, end: 10 }]
        );
        for boundary in [
            Boundary::Retry,
            Boundary::RetainedResponse,
            Boundary::HumanQuestion,
            Boundary::Approval,
            Boundary::RunningTool,
            Boundary::QueuedGuidance,
            Boundary::UncertainCleanup,
            Boundary::StaleOwner,
        ] {
            let (candidates, protected) = transcript.ranges(&boundary);
            assert!(candidates.is_empty());
            assert_eq!(
                protected,
                vec![Span {
                    start: 0,
                    end: messages.len()
                }]
            );
        }
        messages.push(json!({"role":"user","content":"New literal guidance"}));
        transcript.observe(&messages).unwrap();
        for _ in 0..3 {
            exchange(&mut transcript, &mut messages);
        }
        let (candidates, protected) = transcript.ranges(&Boundary::NewRequest);
        assert_eq!(candidates.last().unwrap().end, 10); // never cross the human at index 10
        assert!(protected
            .iter()
            .any(|span| span.start <= 10 && span.end > 10));
        messages.remove(2); // withdrawn or edited context invalidates prior indices
        transcript.observe(&messages).unwrap();
        assert!(transcript.ranges(&Boundary::NewRequest).0.is_empty());
        let mut reopened = Transcript::default();
        reopened.observe(&messages).unwrap();
        assert!(reopened.ranges(&Boundary::NewRequest).0.is_empty());
    }
    fn fixture(responses: Vec<String>) -> (tempfile::TempDir, Engine, Session, Arc<Mutex<Script>>) {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("workflows/demo")).unwrap();
        fs::write(root.path().join("greenlight.yaml"),"provider:\n  model: fixture\n  auth: none\n  base_url: http://127.0.0.1:9/v1\npermissions:\n  read: allow\n").unwrap();
        fs::write(
            root.path().join("workflows/demo/workflow.yaml"),
            "id: demo\ntitle: Plan\nstart: work\nsteps: [work]\n",
        )
        .unwrap();
        fs::write(root.path().join("workflows/demo/work.md"),"---\nid: work\ntools: [read]\nverification: {type: none}\n---\nRead fixture honestly\n").unwrap();
        fs::write(root.path().join("fixture.txt"), "evidence").unwrap();
        let mut engine = Engine::open(root.path()).unwrap();
        let script = Arc::new(Mutex::new(Script {
            responses: responses.into_iter().map(Ok).collect(),
            ..Default::default()
        }));
        engine.provider.script = Some(script.clone());
        let session = engine
            .store
            .create("demo", "Keep the user's exact goal", "work")
            .unwrap();
        (root, engine, session, script)
    }
    fn read() -> String {
        "action: tool\ntool: read\npath: fixture.txt".into()
    }
    fn finish() -> String {
        "action: finish\nsummary: done".into()
    }
    #[tokio::test]
    async fn root_plan_reopens_with_exact_sources_and_dump_links_without_changing_requests() {
        let (root, mut engine, s, script) = fixture(vec![read(), read(), read(), read(), finish()]);
        engine.run(&s.id, None, None).await.unwrap();
        let session = engine.store.session(&s.id).unwrap();
        let history = engine.store.history(&session).unwrap();
        let event = history
            .iter()
            .rev()
            .find(|e| e.2 == "context.plan")
            .unwrap()
            .0;
        let store = Store::open(root.path()).unwrap();
        let plan = store.context_plan(&session, Some(event)).unwrap();
        assert_eq!(
            plan.candidates,
            vec![Span { start: 2, end: 4 }, Span { start: 4, end: 6 }]
        );
        let exact = plan
            .messages
            .iter()
            .map(|id| conversation_dump::load_message(&store, id).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(exact, script.lock().unwrap().requests[4]);
        assert_eq!(script.lock().unwrap().requests.len(), 5);
        let dump = crate::conversation_dump::Dump::load(&store, &s.id, None, false).unwrap();
        assert!(plan
            .messages
            .iter()
            .all(|id| dump.messages.contains_key(id)));
        assert!(dump.events.iter().any(|e| e.id == event));
        assert!(store.context_plan(&session, Some(event + 10000)).is_err());
        assert!(store
            .pending_continuation(&session, false)
            .unwrap()
            .is_none());
        assert!(crate::activity_cards::is_protocol("context.plan"));
        let first = history.iter().find(|e| e.2 == "context.plan").unwrap().0;
        let mut forked = session.clone();
        store.fork(&mut forked, first, "work").unwrap();
        assert!(store.context_plan(&forked, Some(event)).is_err());
        assert!(store.context_plan(&forked, Some(first)).is_ok());
    }
    #[tokio::test]
    async fn repair_chain_stays_together_and_unanswered_request_has_no_new_candidates() {
        let (_root, mut engine, s, _) = fixture(vec![
            "this is not an action".into(),
            read(),
            read(),
            read(),
            finish(),
        ]);
        engine.run(&s.id, None, None).await.unwrap();
        let session = engine.store.session(&s.id).unwrap();
        let plan = engine.store.context_plan(&session, None).unwrap();
        assert_eq!(plan.candidates, vec![Span { start: 2, end: 6 }]);
        let history = engine.store.history(&session).unwrap();
        let before_repair = history
            .iter()
            .filter(|e| e.2 == "context.plan")
            .nth(1)
            .unwrap()
            .0;
        assert!(engine
            .store
            .context_plan(&session, Some(before_repair))
            .unwrap()
            .candidates
            .is_empty());
    }
    #[tokio::test]
    async fn foreign_branch_tampered_ranges_and_missing_source_are_refused() {
        let (root, mut engine, s, _) = fixture(vec![read(), read(), read(), finish()]);
        engine.run(&s.id, None, None).await.unwrap();
        let session = engine.store.session(&s.id).unwrap();
        let history = engine.store.history(&session).unwrap();
        let event = history
            .iter()
            .rev()
            .find(|e| e.2 == "context.plan")
            .unwrap();
        let original = event.3.clone();
        let mut malformed: Value = serde_json::from_str(&original).unwrap();
        malformed["candidates"] = json!([{"start":0,"end":usize::MAX}]);
        engine
            .store
            .db
            .execute(
                "UPDATE events SET data=?1 WHERE id=?2",
                rusqlite::params![malformed.to_string(), event.0],
            )
            .unwrap();
        let reopened = Store::open(root.path()).unwrap();
        assert!(reopened.context_plan(&session, Some(event.0)).is_err());
        engine
            .store
            .db
            .execute(
                "UPDATE events SET data=?1 WHERE id=?2",
                rusqlite::params![original, event.0],
            )
            .unwrap();
        let valid = Store::open(root.path())
            .unwrap()
            .context_plan(&session, Some(event.0))
            .unwrap();
        let other = engine.store.create("demo", "other", "work").unwrap();
        assert!(valid.session != other.id);
        assert!(engine.store.context_plan(&other, Some(event.0)).is_err());
        fs::remove_file(
            engine
                .store
                .directory
                .join("blobs")
                .join(format!("trace-{}.json", valid.messages[0])),
        )
        .unwrap();
        assert!(Store::open(root.path())
            .unwrap()
            .context_plan(&session, Some(event.0))
            .is_err());
    }
    #[tokio::test]
    async fn artifact_drafts_and_their_repair_chains_remain_protected() {
        let (_root, mut engine, s, _) = fixture(vec![
            read(),
            "bad response".into(),
            "action: artifact\nname: draft.md\ncontent: active draft evidence".into(),
            read(),
            read(),
            read(),
            finish(),
        ]);
        engine.run(&s.id, None, None).await.unwrap();
        let plan = engine
            .store
            .context_plan(&engine.store.session(&s.id).unwrap(), None)
            .unwrap();
        assert_eq!(plan.candidates, vec![Span { start: 2, end: 4 }]);
        assert!(plan
            .protected
            .iter()
            .any(|span| span.start <= 4 && span.end >= 8));
    }
    #[tokio::test]
    async fn prepared_plan_reuse_still_verifies_blobs_and_live_publication_authority() {
        let (_root, engine, session, script) = fixture(vec![finish()]);
        let owner = engine.store.claim_execution(&session.id, None).unwrap();
        engine
            .store
            .begin_attempt(&session, "work", "fixture", "fixture")
            .unwrap();
        let values = messages();
        let input = crate::prepared_input::PreparedInput::new(&values).unwrap();
        let mut transcript = Transcript::default();
        let event = engine
            .store
            .record_prepared_context_plan(&session, "work", &input, &mut transcript)
            .unwrap();
        let plan = engine.store.context_plan(&session, Some(event)).unwrap();
        assert_eq!(plan.messages_sha256, input.digest());
        assert_eq!(
            plan.messages,
            input
                .encoded_messages()
                .map(|(_, id)| id.to_owned())
                .collect::<Vec<_>>()
        );
        fs::write(
            engine
                .store
                .directory
                .join("blobs")
                .join(format!("trace-{}.json", plan.messages[0])),
            "{}",
        )
        .unwrap();
        let error = engine
            .model_call_request(
                &session,
                "work",
                "coding",
                "fixture",
                crate::engine::ModelRequest {
                    actor: None,
                    input: crate::prepared_input::Input::Prepared(&input),
                    interaction: None,
                },
            )
            .await
            .unwrap_err();
        assert!(format!("{error:#}").contains("request not sent"));
        assert!(script.lock().unwrap().requests.is_empty());
        assert!(!engine
            .store
            .history(&session)
            .unwrap()
            .iter()
            .any(|e| e.2 == "model.request"));
        engine
            .store
            .finish_execution(&session.id, &owner, None)
            .unwrap();
        assert!(
            engine
                .store
                .record_prepared_context_plan(&session, "work", &input, &mut transcript)
                .is_err(),
            "prepared bytes do not grant publication authority"
        );
    }

    #[tokio::test]
    async fn saved_request_values_override_a_different_prepared_caller_input() {
        let (_root, engine, session, script) = fixture(vec!["returned saved input".into()]);
        let _owner = engine.store.claim_execution(&session.id, None).unwrap();
        engine
            .store
            .begin_attempt(&session, "work", "fixture", "fixture")
            .unwrap();
        let saved = messages();
        *engine.frame.borrow_mut() = crate::continuation::Frame::Coding {
            messages: saved.clone(),
            response: None,
            projection: None,
        };
        let checkpoint = engine
            .checkpoint(&session, "work", "coding", "fixture", &saved, None)
            .unwrap()
            .unwrap();
        *engine.continuation.borrow_mut() = Some(checkpoint);
        let wrong =
            vec![json!({"role":"user","content":"Caller replacement must never be dispatched"})];
        let input = crate::prepared_input::PreparedInput::new(&wrong).unwrap();
        let result = engine
            .model_call_request(
                &session,
                "work",
                "coding",
                "fixture",
                crate::engine::ModelRequest {
                    actor: None,
                    input: crate::prepared_input::Input::Prepared(&input),
                    interaction: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(result, "returned saved input");
        assert_eq!(script.lock().unwrap().requests, vec![saved]);
        assert!(engine
            .store
            .pending_continuation(&session, false)
            .unwrap()
            .is_none());
    }
}

#[cfg(test)]
mod publication_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn failed_publication_is_atomic_and_stale_owner_cannot_publish() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let s = store.create("demo", "goal", "work").unwrap();
        let owner = store.claim_execution(&s.id, None).unwrap();
        store
            .begin_attempt(&s, "work", "fixture", "fixture")
            .unwrap();
        let mut transcript = Transcript::default();
        let messages = vec![json!({"role":"system","content":"original"})];
        let before = store.history(&s).unwrap().len();
        store.db.execute_batch("CREATE TEMP TRIGGER fail_plan BEFORE INSERT ON events WHEN NEW.kind='context.plan' BEGIN SELECT RAISE(FAIL,'fixture publication failure'); END;").unwrap();
        assert!(store
            .record_context_plan(&s, "work", &messages, &mut transcript)
            .is_err());
        assert_eq!(store.history(&s).unwrap().len(), before);
        assert!(store.context_plan(&s, None).is_err());
        store.db.execute_batch("DROP TRIGGER fail_plan").unwrap();
        store
            .record_context_plan(&s, "work", &messages, &mut transcript)
            .unwrap();
        assert_eq!(store.context_plan(&s, None).unwrap().messages.len(), 1);
        store.finish_execution(&s.id, &owner, None).unwrap();
        assert!(store
            .record_context_plan(&s, "work", &messages, &mut transcript)
            .is_err());
        assert!(store.pending_continuation(&s, false).unwrap().is_none());
    }
}
