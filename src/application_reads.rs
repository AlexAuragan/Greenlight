//! Backend projections of recorded child state; no widget or chat formatting.
use super::*;
impl LiveApplication<'_> {
    pub(super) fn read_reviewers(&self, session: &Session) -> Result<Option<Reviewers>> {
        let Some(snapshot) = self.store.reviewer_snapshot(session)? else {
            return Ok(None);
        };
        let jobs = snapshot
            .jobs()
            .iter()
            .enumerate()
            .map(|(index, job)| {
                let status = &snapshot.states[index];
                ReviewerSummary {
                    target: ChildTarget {
                        checkpoint: snapshot.checkpoint.id.clone(),
                        job: job.id.clone(),
                        attempt: snapshot.checkpoint.attempt.clone(),
                        question: job
                            .agent
                            .as_ref()
                            .and_then(|state| state.question.clone())
                            .filter(|_| status == "Waiting for your reply"),
                    },
                    status: status.clone(),
                    report_saved: job.report.is_some(),
                    needs_input: status.contains("Human")
                        || status.starts_with("Reply saved")
                        || status.starts_with("Paused")
                        || status.starts_with("Stopped")
                        || status.starts_with("Unfinished"),
                    error: snapshot.errors[index].clone(),
                }
            })
            .collect();
        Ok(Some(Reviewers {
            current: snapshot.current,
            jobs,
        }))
    }
    pub(super) fn read_child_conversation(
        &self,
        session: &Session,
        request: &ConversationTarget,
    ) -> Result<ChildConversation> {
        let snapshot = self
            .store
            .reviewer_snapshot(session)?
            .context("Child group no longer available")?;
        if !snapshot.current || snapshot.checkpoint.attempt != request.attempt {
            bail!("Child conversation checkpoint changed; refresh without retargeting");
        }
        let (index, job) = snapshot
            .jobs()
            .iter()
            .enumerate()
            .find(|(_, job)| job.id == request.job && job.report.is_none())
            .context("Child is no longer an unfinished current reviewer")?;
        let question = if let Some(id) = &request.question {
            Some(
                job.agent
                    .as_ref()
                    .and_then(|state| state.question.as_ref())
                    .filter(|question| {
                        question.id == *id && snapshot.states[index] == "Waiting for your reply"
                    })
                    .context("Question changed or was answered; refresh without retargeting")?
                    .clone(),
            )
        } else {
            None
        };
        let target = ChildTarget {
            checkpoint: snapshot.checkpoint.id.clone(),
            job: job.id.clone(),
            attempt: snapshot.checkpoint.attempt.clone(),
            question,
        };
        if !request.matches(&target) {
            bail!("Child conversation target changed; refresh without retargeting");
        }
        let history = self.store.history(session)?;
        let window = request
            .attempt
            .as_deref()
            .map(|attempt| self.store.attempt_window(session, attempt))
            .transpose()?
            .flatten();
        let applied = history
            .iter()
            .filter(|event| event.2 == "parallel.child-answer-applied")
            .filter_map(|event| serde_json::from_str::<serde_json::Value>(&event.3).ok())
            .filter_map(|value| value["event"].as_i64())
            .collect::<std::collections::BTreeSet<_>>();
        let mut entries = Vec::new();
        for (id, _, kind, raw) in history.iter() {
            let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
                continue;
            };
            if value["job"] != request.job {
                continue;
            }
            if let Some(attempt) = value["attempt"].as_str() {
                if Some(attempt) != request.attempt.as_deref() {
                    continue;
                }
            } else if window.as_ref().is_none_or(|window| {
                *id < window.start_event || window.next_start_event.is_some_and(|next| *id >= next)
            }) {
                continue;
            }
            let entry = if kind == "parallel.child-question" {
                value["question"]["text"]
                    .as_str()
                    .map(|text| ChatEntry::Question {
                        id: value["question"]["id"].as_str().map(str::to_owned),
                        text: text.into(),
                    })
            } else if kind == "parallel.child-answer" || kind == "parallel.guidance" {
                value["message"].as_str().map(|text| ChatEntry::Human {
                    text: text.into(),
                    delivered: applied.contains(id),
                })
            } else if kind == "parallel.child-tool-requested" {
                Some(ChatEntry::ToolRequest(value["action"].clone()))
            } else if let Some(error) = value["validation_error"].as_str() {
                Some(ChatEntry::ProtocolError(error.into()))
            } else if kind == "parallel.child-turn" {
                value["result"].as_str().map(|text| ChatEntry::ToolResult {
                    text: text.into(),
                    failed: text.starts_with("read failed:") || text.starts_with("write failed:"),
                })
            } else if kind == "parallel.child-response" {
                value["response"]
                    .as_str()
                    .map(|text| ChatEntry::ModelResponse(text.into()))
            } else {
                None
            };
            if let Some(entry) = entry {
                entries.push((*id, entry));
            }
        }
        let error = if target.question.is_none() {
            snapshot.errors[index].clone()
        } else {
            None
        };
        Ok(ChildConversation {
            target,
            entries,
            error,
        })
    }
}
