//! Remaining read-only inspection projections; no inference or execution fallback.
use super::*;
#[derive(Clone, Debug)]
pub struct TechnicalEvidence {
    pub definition: Option<(i64, String)>,
    pub call: Option<crate::usage::Call>,
}
#[derive(Clone, Debug)]
pub struct ProviderEvidence {
    pub call: String,
    pub failure: crate::provider_failure::Failure,
}
#[derive(Clone, Debug)]
pub struct InboxChild {
    pub snapshot: ReviewerInspection,
    pub index: usize,
}
impl LiveApplication<'_> {
    pub(super) fn inspection_root(&self) -> Result<&std::path::Path> {
        self.store
            .directory
            .parent()
            .and_then(std::path::Path::parent)
            .context("Application project root unavailable")
    }
    pub(super) fn technical_evidence(
        &self,
        session: &Session,
        expected: Option<&str>,
    ) -> Result<TechnicalEvidence> {
        let history = self.store.history(session)?;
        let workspace =
            crate::workspace_view::SessionWorkspace::load(self.store, session, &history)?;
        if workspace
            .attempt
            .as_ref()
            .map(|attempt| attempt.id.as_str())
            != expected
        {
            bail!("Recorded attempt changed; refresh without substituting evidence");
        }
        let definition = workspace
            .attempt
            .as_ref()
            .and_then(|attempt| {
                history
                    .iter()
                    .find(|e| e.0 == attempt.definition_event && e.2 == "step.definition")
            })
            .map(|e| (e.0, e.3.clone()));
        let report = self
            .store
            .usage_report(session, crate::usage::Scope::Session)?;
        let call = report.calls.into_iter().rev().find(|call| {
            call.created_event
                .is_some_and(|id| history.iter().any(|e| e.0 == id))
                && call.step == session.current_step
                && call.purpose != "manager"
                && expected.is_some()
                && call.attempt.as_deref() == expected
        });
        Ok(TechnicalEvidence { definition, call })
    }
    pub(super) fn provider_evidence(
        &self,
        session: &Session,
        request: Option<&str>,
    ) -> Result<Option<ProviderEvidence>> {
        let mut scope = session.clone();
        if let Some(request) = request {
            let report = self
                .store
                .usage_report(session, crate::usage::Scope::Session)?;
            let call = report
                .calls
                .iter()
                .find(|call| call.id == request)
                .context("Selected request unavailable; no other request substituted")?;
            scope.active_branch = call.branch.clone();
        }
        let history = self.store.history(&scope)?;
        for event in history.iter().rev().filter(|e| e.2 == "provider.failure") {
            let value: serde_json::Value = serde_json::from_str(&event.3)?;
            if request.is_some_and(|request| value["call_id"].as_str() != Some(request)) {
                continue;
            }
            return Ok(Some(ProviderEvidence {
                call: value["call_id"].as_str().unwrap_or("unknown").into(),
                failure: serde_json::from_value(value["failure"].clone())?,
            }));
        }
        Ok(None)
    }
    pub(super) fn compare_recorded_branches(&self, session: &Session) -> Result<String> {
        let branches = self.store.branches(&session.id)?;
        if branches.len() > self.store.limits.history_events {
            bail!("Branch count exceeds configured history limit");
        }
        let mut report = String::from("Compare recorded branches against the selected branch. No files or session state are changed.\n\n");
        for branch in branches
            .iter()
            .filter(|branch| branch.id != session.active_branch)
        {
            report.push_str(&tui_actions::compare_branches(
                self.store,
                session,
                &session.active_branch,
                &branch.id,
            )?);
            report.push('\n');
            crate::resource_limits::Budget::new(self.store.limits.materialized_bytes)
                .charge(report.len())?;
        }
        if branches.len() < 2 {
            report.push_str("No other branches recorded for this session.");
        }
        Ok(report)
    }
    pub(super) fn inbox_child(
        &self,
        session: &Session,
        job: &str,
        attempt: Option<&str>,
        question: Option<&str>,
    ) -> Result<InboxChild> {
        let snapshot = self
            .read_reviewer_inspection(session)?
            .context("No current child group")?;
        if !snapshot.current || snapshot.checkpoint.attempt.as_deref() != attempt {
            bail!("Child attempt changed; refresh Inbox");
        }
        let index = snapshot
            .jobs()
            .iter()
            .position(|child| child.id == job)
            .context("Child unavailable")?;
        if let Some(question) = question {
            if snapshot.states[index] != "Waiting for your reply"
                || snapshot.jobs()[index]
                    .agent
                    .as_ref()
                    .and_then(|state| state.question.as_ref())
                    .is_none_or(|current| current.id != question)
            {
                bail!("Question changed or answered; refresh Inbox");
            }
        }
        Ok(InboxChild { snapshot, index })
    }
}
#[derive(Clone, Debug)]
pub struct WorkspaceCopy {
    pub id: String,
    pub child: String,
    pub step: String,
    pub created: String,
    pub bound: bool,
    pub unavailable: Option<String>,
    pub discarded: bool,
    pub bind: bool,
    pub continuation: Option<String>,
}
#[derive(Clone, Debug)]
pub struct WorkspaceCopies {
    pub checkpoint: Option<String>,
    pub rows: Vec<WorkspaceCopy>,
}
impl LiveApplication<'_> {
    pub(super) fn workspace_copies(&self, s: &Session) -> Result<WorkspaceCopies> {
        use std::collections::BTreeSet;
        let snapshot = self.read_reviewer_inspection(s)?;
        let history = self.store.history(s)?;
        let mut rows = Vec::new();
        let mut seen = BTreeSet::new();
        for event in history
            .iter()
            .rev()
            .filter(|e| e.2 == "parallel.child-workspace-prepared")
        {
            let value: serde_json::Value = serde_json::from_str(&event.3)?;
            let Some(id) = value["id"].as_str() else {
                continue;
            };
            if !seen.insert(id.to_owned()) {
                continue;
            }
            let location = self.store.event_location(s, event.0)?;
            if location.branch != s.active_branch {
                continue;
            }
            let timestamp = location.timestamp;
            let ordinal = history
                .iter()
                .filter(|prior| {
                    prior.0 <= event.0 && prior.2 == "parallel.child-workspace-prepared"
                })
                .filter_map(|prior| serde_json::from_str::<serde_json::Value>(&prior.3).ok())
                .filter(|prior| {
                    prior["child"] == value["child"] && prior["attempt"] == value["attempt"]
                })
                .count();
            let created = format!(
                "copy {ordinal} · {}Z",
                timestamp.get(5..19).unwrap_or(&timestamp)
            );
            let discarded = history.iter().any(|e| {
                e.2 == "parallel.child-workspace-discarded"
                    && serde_json::from_str::<serde_json::Value>(&e.3)
                        .ok()
                        .is_some_and(|v| v["id"] == id)
            });
            let accounted = history.iter().any(|e| {
                e.2 == "file.write-origin"
                    && serde_json::from_str::<serde_json::Value>(&e.3)
                        .ok()
                        .is_some_and(|v| v["origin"]["workspace"] == id)
            });
            if discarded && !accounted {
                continue;
            }
            let receipt = match crate::child_workspace::load(self.store, s, id) {
                Ok(receipt) => receipt,
                Err(error) => {
                    rows.push(WorkspaceCopy {
                        id: id.into(),
                        child: value["child"].as_str().unwrap_or("Unknown child").into(),
                        step: event.1.clone(),
                        created,
                        bound: false,
                        bind: false,
                        continuation: None,
                        discarded,
                        unavailable: (!discarded).then(|| format!("{error:#}")),
                    });
                    continue;
                }
            };
            let bound = history.iter().any(|e| {
                e.2 == "parallel.child-workspace-bound"
                    && serde_json::from_str::<serde_json::Value>(&e.3)
                        .ok()
                        .is_some_and(|v| v["workspace"] == id)
            });
            let current = snapshot.as_ref().and_then(|snapshot| {
                snapshot
                    .jobs()
                    .iter()
                    .position(|job| job.id == receipt.child)
                    .map(|index| (snapshot, index))
            });
            let bind = current.is_some_and(|(snap, index)| {
                snap.can_continue(index)
                    && snap.checkpoint.id == receipt.checkpoint
                    && snap.jobs()[index]
                        .agent
                        .as_ref()
                        .is_some_and(|state| state.writer && state.workspace.is_none())
            });
            let continuation = current
                .filter(|(snap, index)| {
                    snap.can_continue(*index)
                        && snap.jobs()[*index]
                            .agent
                            .as_ref()
                            .and_then(|state| state.workspace.as_ref())
                            .is_some_and(|bound| bound == id)
                })
                .map(|(snap, _)| snap.checkpoint.id.clone());
            rows.push(WorkspaceCopy {
                id: id.into(),
                child: receipt.child,
                step: receipt.step,
                created,
                bound,
                unavailable: None,
                discarded: false,
                bind,
                continuation,
            });
        }
        Ok(WorkspaceCopies {
            checkpoint: snapshot
                .as_ref()
                .map(|snapshot| snapshot.checkpoint.id.clone()),
            rows,
        })
    }
}
