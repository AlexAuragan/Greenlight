//! Durable addressed questions and literal replies. Replies are inbox data, never authority.
use crate::{
    continuation::Frame,
    engine::Engine,
    parallel_review::{Job, PURPOSE},
    store::{Session, Store},
};
use anyhow::{bail, Context, Result};
use rusqlite::params;
use serde_json::json;
impl Store {
    pub(crate) fn child_answer(
        &self,
        s: &Session,
        attempt: &str,
        job: &str,
        question: &str,
    ) -> Result<Option<(i64, String)>> {
        use rusqlite::OptionalExtension;
        self.db.query_row("SELECT e.id,json_extract(e.data,'$.message') FROM events e WHERE e.session=?1 AND e.branch=?2 AND e.kind='parallel.child-answer' AND json_extract(e.data,'$.attempt')=?3 AND json_extract(e.data,'$.job')=?4 AND json_extract(e.data,'$.question')=?5 AND NOT EXISTS(SELECT 1 FROM events a WHERE a.session=e.session AND a.branch=e.branch AND a.kind='parallel.child-answer-applied' AND json_extract(a.data,'$.event')=e.id) ORDER BY e.id LIMIT 1", params![s.id,s.active_branch,attempt,job,question], |r| Ok((r.get(0)?,r.get(1)?))).optional().map_err(Into::into)
    }
    pub fn answer_child_question(
        &self,
        root: &std::path::Path,
        selected: &Session,
        attempt: &str,
        job: &str,
        question: &str,
        message: &str,
    ) -> Result<()> {
        if message.trim().is_empty() || message.len() > 32_768 {
            bail!("A child reply requires 1..32768 UTF-8 bytes");
        }
        let live =
            self.execution_state(&selected.id)? == crate::session_execution::ExecutionState::Live;
        let queue = || -> Result<()> {
            let tx = rusqlite::Transaction::new_unchecked(
                &self.db,
                rusqlite::TransactionBehavior::Immediate,
            )?;
            let s = self.session(&selected.id)?;
            let cp = self
                .pending_continuation(&s, false)?
                .context("No child question pending")?;
            if !matches!(cp.schema_version, 9..=14 | 16)
                || s.status == "completed"
                || s.active_branch != selected.active_branch
                || cp.branch != s.active_branch
                || cp.session != s.id
                || cp.step != s.current_step
                || cp.purpose != PURPOSE
                || cp.attempt.as_deref() != Some(attempt)
                || self.latest_attempt(&s, &cp.step)?.0 != attempt
            {
                bail!("Child reply target changed; select the current question again");
            }
            if live {
                let owner = self.steering(&s)?.context("No live child owner")?;
                if !owner.accepting
                    || owner.step.as_deref() != Some(cp.step.as_str())
                    || owner.attempt.as_deref() != Some(attempt)
                {
                    bail!("Live owner cannot accept this child reply");
                }
            }
            let Frame::ParallelReview { jobs, .. } = &cp.frame else {
                bail!("Not a child supervisor checkpoint")
            };
            let target = jobs
                .iter()
                .find(|j| j.id == job && j.report.is_none())
                .context("Child completed or unavailable")?;
            let waiting = target
                .agent
                .as_ref()
                .and_then(|state| state.question.as_ref())
                .context("Child is not waiting for a reply")?;
            if waiting.id != question {
                bail!("The child question changed; this draft cannot answer it");
            }
            if self.child_answer(&s, attempt, job, question)?.is_some() {
                bail!("A reply is already saved for this question");
            }
            let mut probe = target.clone();
            probe
                .messages
                .push(json!({"role":"user","content":message}));
            let state = probe.agent.as_mut().unwrap();
            state.question = None;
            state.answers.push(i64::MAX); // Reserve the largest encoded acknowledgement ID.

            let cfg = crate::config::load_config(root)?;
            crate::child_agent::check_limit(&probe, cfg.session.max_conversation_bytes)?;
            self.event(&s, Some(&cp.step), "parallel.child-answer", &json!({"job":job,"attempt":attempt,"question":question,"message":message,"source":"user"}).to_string())?;
            tx.commit()?;
            Ok(())
        };
        if live {
            queue()
        } else {
            self.with_project_control(selected, "child-reply", |_| queue())
        }
    }
}
impl Engine {
    /// A reply and its conversation/checkpoint acknowledgement commit together.
    /// An unanswered question never dispatches, including explicit continuation.
    pub(crate) fn consume_child_answer(
        &self,
        s: &Session,
        step: &str,
        model: &str,
        job: &str,
    ) -> Result<bool> {
        let tx = rusqlite::Transaction::new_unchecked(
            &self.store.db,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        let mut frame = self.frame.borrow().clone();
        let Frame::ParallelReview { jobs, .. } = &mut frame else {
            bail!("Missing child supervisor")
        };
        let target: &mut Job = jobs
            .iter_mut()
            .find(|j| j.id == job && j.report.is_none())
            .context("Missing unfinished child")?;
        let Some(question) = target
            .agent
            .as_ref()
            .and_then(|state| state.question.clone())
        else {
            return Ok(true);
        };
        let attempt = self.store.active_attempt(s, step)?.0;
        let Some((event, text)) = self.store.child_answer(s, &attempt, job, &question.id)? else {
            return Ok(false);
        };
        target.messages.push(json!({"role":"user","content":text}));
        let state = target.agent.as_mut().unwrap();
        state.question = None;
        state.answers.push(event);
        crate::child_agent::check_limit(target, self.cfg.session.max_conversation_bytes)?;
        let original = self.frame.replace(frame);
        let saved = (|| -> Result<()> {
            self.checkpoint(s, step, PURPOSE, model, &[], None)?
                .context("Missing child reply checkpoint")?;
            self.store.event(
                s,
                Some(step),
                "parallel.child-answer-applied",
                &json!({"job":job,"question":question.id,"event":event,"source":"user"})
                    .to_string(),
            )?;
            tx.commit()?;
            Ok(())
        })();
        if saved.is_err() {
            self.frame.replace(original);
        }
        saved?;
        Ok(true)
    }
}
