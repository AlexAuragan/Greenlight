//! Shared read-only attention classification; never authorizes recovery.
use crate::provider_failure::{Failure, Kind as ProviderKind};
use crate::store::Session;
// Bodies read by this classifier beyond the workspace projection. In particular,
// model.output is only a supersession marker, never display text or authority.
pub(crate) const BODY_KINDS: &[&str] = &[
    "continuation.state",
    "provider.failure",
    "provider.retry",
    "budget.blocked",
    "model.call-started",
];
pub(crate) const MARKER_KINDS: &[&str] = &[
    "model.output",
    "provider.retry-cancelled",
    "provider.retry-stopped",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    ChangedInputs,
    ChildInput,
    Blocked,
    Provider,
    Owner,
    Writes,
    Restore,
    Recovered,
    Observing,
    Retry,
}
pub(crate) struct State {
    pub kind: Kind,
    pub title: String,
    pub reason: String,
    pub next: &'static str,
    pub impact: &'static str,
    pub evidence: Option<i64>,
    pub resumable: bool,
    pub(crate) saved_request: bool,
}
pub(crate) fn project(
    session: &Session,
    workspace: &crate::workspace_view::SessionWorkspace,
    history: &[(i64, String, String, String)],
    local: bool,
    calls: &[crate::usage::Call],
) -> Option<State> {
    use crate::workspace_view::PrimaryAction as Primary;
    let evidence = workspace.blocker.as_ref().map(|b| b.event_id);
    let reason = workspace
        .blocker
        .as_ref()
        .map(|b| b.reason.clone())
        .unwrap_or_else(|| "No blocking reason recorded. Inspect the available history.".into());
    let mut state = State {
        kind: Kind::Blocked,
        title: "Step needs attention".into(),
        reason,
        next: "Review the evidence before continuing.",
        impact: "Execution is stopped; recorded work remains available.",
        evidence,
        resumable: workspace.primary == Primary::Resume && !local,
        saved_request: crate::continuation::pending_reference(history, false)
            .ok()
            .flatten()
            .is_some(),
    };
    match workspace.primary {
        Primary::RecoverOwner => {
            state.kind = Kind::Owner;
            state.title = "Previous execution needs owner recovery".into();
            state.reason="The execution record has no live owner lock. Recovery checks the lock again and refuses a live owner.".into();
            state.next = "Recover owner, then inspect unfinished writes before continuing.";
            state.impact =
                "Recovery expires unanswered approvals. Saved grants remain. No work is resumed.";
            return Some(state);
        }
        Primary::RecoverWrites => {
            state.kind = Kind::Writes;
            state.title = "An interrupted native write needs reconciliation".into();
            state.reason="The workspace has unresolved native-write records. Do not assume the intended file change was applied or reverted.".into();
            state.next = "Open recovery guidance for the supported CLI recover-writes flow.";
            state.impact =
                "Resume and restart remain unavailable until write recovery is resolved.";
            return Some(state);
        }
        Primary::Observe if !local => {
            state.kind = Kind::Observing;
            state.title = "Observing another process".into();
            state.reason="Another worker owns this session's execution. Activity and saved artifacts can be inspected here.".into();
            state.next = "Use the owning process for decisions and execution control.";
            state.impact = "This viewer cannot approve its tools, resume it or take over its lock.";
            return Some(state);
        }
        _ => {}
    }
    if let Some((id, _, kind, _)) = history.iter().rev().find(|e| {
        matches!(
            e.2.as_str(),
            "workspace.restore-failed" | "workspace.restore-completed"
        )
    }) {
        if kind == "workspace.restore-failed" {
            state.kind = Kind::Restore;
            state.evidence = Some(*id);
            state.title = "Workspace restoration failed".into();
            state.next =
                "Inspect the full failure and workspace before attempting any further changes.";
            state.impact =
                "Some files may already have changed. This is not an all-or-nothing restore.";
            return Some(state);
        }
    }
    let start = history
        .iter()
        .rev()
        .find(|e| e.1 == session.current_step && e.2 == "step.started")
        .map(|e| e.0)
        .unwrap_or(0);
    let current = history
        .iter()
        .filter(|e| e.0 > start && e.1 == session.current_step)
        .collect::<Vec<_>>();
    let provider = current.iter().rev().find_map(|e| {
        if e.2 != "provider.failure" {
            return None;
        }
        let value: serde_json::Value = serde_json::from_str(&e.3).ok()?;
        if matches!(
            value["purpose"].as_str()?,
            "manager" | "summarizer" | crate::context_memory::PURPOSE
        ) {
            return None;
        }
        let failure = serde_json::from_value::<Failure>(value["failure"].clone()).ok()?;
        Some((e.0, value["call_id"].as_str()?.to_owned(), failure))
    });
    let workflow_call = |id: &str| {
        calls.iter().find(|c| c.id == id).is_none_or(|c| {
            !matches!(
                c.purpose.as_str(),
                "manager" | "summarizer" | crate::context_memory::PURPOSE
            )
        })
    };
    let last_control = current.iter().rev().find(|e| {
        (e.2 != "provider.retry"
            || serde_json::from_str::<serde_json::Value>(&e.3)
                .ok()
                .is_some_and(|v| {
                    v["purpose"].as_str().is_some_and(|p| {
                        !matches!(p, "manager" | "summarizer" | crate::context_memory::PURPOSE)
                    })
                }))
            && (e.2 != "model.call-started" || workflow_call(&e.3))
            && matches!(
                e.2.as_str(),
                "provider.retry"
                    | "model.call-started"
                    | "provider.retry-cancelled"
                    | "provider.retry-stopped"
                    | "step.completed"
                    | "step.blocked"
                    | "step.error"
                    | "runner.error"
            )
    });
    if local && session.status == "running" {
        if let Some(event) = last_control.filter(|e| e.2 == "provider.retry") {
            let value = serde_json::from_str::<serde_json::Value>(&event.3).ok()?;
            if value["purpose"].as_str().is_some_and(|p| {
                !matches!(p, "manager" | "summarizer" | crate::context_memory::PURPOSE)
            }) && provider
                .as_ref()
                .is_some_and(|(_, call, _)| Some(call.as_str()) == value["call_id"].as_str())
            {
                state.kind = Kind::Retry;
                state.title = "Waiting for the provider retry".into();
                state.evidence = Some(event.0);
                state.reason = provider.unwrap().2.to_string();
                state.next = "Wait for the bounded retry, or stop future requests.";
                state.impact =
                    "Stop cancels active execution and retry waits. Applied edits remain.";
                return Some(state);
            }
        }
        return None;
    }
    if session.status != "blocked" {
        return None;
    }
    if state.reason.contains(crate::continuation::INPUT_CHANGED) {
        state.kind = Kind::ChangedInputs;
        state.title = "Saved inputs changed".into();
        state.next = "Inspect the changes, then Compose fresh instructions to start a new attempt.";
        state.impact="The saved request cannot resume against changed inputs. Earlier history is retained; new instructions deliberately create a fresh attempt.";
        return Some(state);
    }
    if state.reason == crate::parallel_review::INPUT_PENDING {
        state.kind = Kind::ChildInput;
        state.title = "A child needs your input".into();
        state.next = "B / Reviewers → select the waiting child → r Reply. If a reply is saved, continue that child after the worker stops.";
        state.impact = "Opening Reviewers makes no model request. Replies are addressed to the selected question; they grant no tool permissions.";
        return Some(state);
    }
    if let Some(blocker) = workspace
        .blocker
        .as_ref()
        .and_then(|b| history.iter().find(|e| e.0 == b.event_id))
    {
        if blocker.2 == "runner.recovered" {
            state.kind = Kind::Recovered;
            state.title = "Owner recovered; workflow remains stopped".into();
            state.next = "Review the evidence, then provide instructions when ready.";
            return Some(state);
        }
    }
    if let Some((id, value)) = current
        .iter()
        .rev()
        .filter(|e| e.2 == "budget.blocked")
        .filter_map(|e| {
            serde_json::from_str::<serde_json::Value>(&e.3)
                .ok()
                .map(|v| (e.0, v))
        })
        .find(|(_, v)| {
            v["purpose"].as_str().is_some_and(|p| {
                !matches!(p, "manager" | "summarizer" | crate::context_memory::PURPOSE)
            })
        })
    {
        let superseded = current.iter().any(|e| {
            e.0 > id
                && matches!(
                    e.2.as_str(),
                    "model.call-started" | "model.output" | "step.completed" | "runner.recovered"
                )
        });
        if !superseded {
            state.kind = Kind::Blocked;
            state.title = "Session model budget reached".into();
            state.evidence = Some(id);
            state.reason = value["reason"]
                .as_str()
                .unwrap_or("Budget accounting unavailable")
                .into();
            state.next = if state.saved_request {
                "Review budgets.session, then t / Continue saved work. New worker settings are reloaded."
            } else {
                "Review budgets.session, then resume explicitly. Inspect recorded work first."
            };
            state.impact="The blocked dispatch sent no request. Reservations include all branches, retries and side questions. Changing a budget does not grant tool permission.";
            return Some(state);
        }
    }
    if let Some((id, call, failure)) = provider {
        // A later dispatch, successful output or recovery supersedes an earlier failure.
        let superseded = current.iter().any(|e| {
            e.0 > id
                && (e.2 != "model.call-started" || workflow_call(&e.3))
                && matches!(
                    e.2.as_str(),
                    "model.call-started" | "model.output" | "step.completed" | "runner.recovered"
                )
        });
        if !superseded && !call.is_empty() {
            state.kind = Kind::Provider;
            state.evidence = Some(id);
            state.title = match failure.kind {
                ProviderKind::Credentials => "Provider credentials rejected",
                ProviderKind::Billing => "Provider credit or billing quota exhausted",
                ProviderKind::RateLimit
                    if failure.limit_reason
                        == Some(crate::provider_failure::LimitReason::Capacity) =>
                {
                    "Model busy · shared provider capacity"
                }
                ProviderKind::RateLimit => "Provider rate limit reached",
                ProviderKind::Permission => "Provider access denied",
                ProviderKind::Request => "Provider rejected the request",
                ProviderKind::Unavailable => "Provider service unavailable",
                ProviderKind::Timeout => "Provider request timed out",
                ProviderKind::Connection => "Provider connection failed",
                ProviderKind::Protocol => "Provider response could not be used",
                ProviderKind::Cancelled => "Provider retry cancelled",
                ProviderKind::Unknown => "Provider request failed",
            }
            .into();
            state.reason = failure.to_string();
            state.next = "Fix the provider issue, then t / Continue step. A live retry popup preserves the exact request.";
            state.impact = "Continue step starts a new attempt; earlier tools may run again. Recorded work and branch are retained.";
        }
    }
    if state.saved_request && state.resumable {
        state.next =
            "t / Continue saved work validates the workspace and continues the saved request or unexecuted response.";
        state.impact = "The original attempt is retained; earlier tools/checks are not repeated. Credentials reload on restart. Fresh instructions start a new attempt.";
    }
    Some(state)
}
