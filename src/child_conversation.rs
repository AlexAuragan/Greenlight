//! Read-only, bounded child transcripts. Never infer execution from returned model text.
use crate::{
    parallel_review::Snapshot,
    resource_limits::Text,
    store::{Session, Store},
};
use anyhow::{bail, Context, Result};
use rusqlite::{params, OptionalExtension};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

fn messages(out: &mut Text, messages: &[Value], offset: usize) -> Result<()> {
    for (index, message) in messages.iter().enumerate() {
        out.push_str(&format!(
            "\n--- Message {} · recorded role: {} ---\n",
            index + offset + 1,
            message["role"].as_str().unwrap_or("unknown")
        ));
        if let Some(content) = message["content"].as_str() {
            out.push_str(content);
        } else {
            out.push_str(&serde_json::to_string_pretty(message)?);
        }
        if message
            .as_object()
            .is_some_and(|object| object.keys().any(|key| key != "role" && key != "content"))
        {
            out.push_str("\nComplete recorded message metadata:\n");
            out.push_str(&serde_json::to_string_pretty(message)?);
        }
        out.push_str("\n");
    }
    Ok(())
}
fn reviews(out: &mut Text, group: &crate::child_review::Group) -> Result<()> {
    out.push_str(&format!(
        "\nFrozen review group · {} of {} reports retained · no reviewer tools\n",
        group
            .members
            .iter()
            .filter(|member| member.report.is_some())
            .count(),
        group.members.len()
    ));
    for member in &group.members {
        out.push_str(&format!(
            "\n### Reviewer {} · stage {} · output {} · model {}\n",
            member.id, member.stage, member.output, member.model
        ));
        messages(out, &member.messages, 0)?;
        if let Some(error) = &member.error {
            out.push_str("Recorded reviewer error:\n");
            out.push_str(error);
            out.push_str("\n");
        }
        out.push_str(if member.report.is_some() {
            "Report retained in the recorded assistant message above.\n"
        } else {
            "No confirmed report; prepared messages remain unchanged.\n"
        });
    }
    Ok(())
}
impl Store {
    pub fn child_conversation(
        &self,
        selected: &Session,
        snapshot: &Snapshot,
        index: usize,
    ) -> Result<String> {
        let cp = &snapshot.checkpoint;
        if cp.session != selected.id
            || cp.branch != selected.active_branch
            || cp.purpose != crate::parallel_review::PURPOSE
        {
            bail!("Child conversation belongs to another session, branch or execution phase");
        }
        let job = snapshot.jobs().get(index).context("No selected child")?;
        let attempt = cp
            .attempt
            .as_deref()
            .context("Child attempt identity unavailable; inspect the session dump instead")?;
        let tx = if self.db.is_autocommit() {
            Some(self.db.unchecked_transaction()?)
        } else {
            None
        };
        let (start, _end): (i64, Option<i64>) = self.db.query_row("SELECT start_event,end_event FROM step_attempts WHERE id=?1 AND session=?2 AND branch=?3 AND step=?4", params![attempt,selected.id,selected.active_branch,cp.step], |r| Ok((r.get(0)?,r.get(1)?)))?;
        let next: Option<i64> = self.db.query_row("SELECT min(start_event) FROM step_attempts WHERE session=?1 AND branch=?2 AND step=?3 AND start_event>?4", params![selected.id,selected.active_branch,cp.step,start], |r| r.get(0))?;
        // A paused attempt can have an end marker before its reply/guidance
        // inbox events. Its next attempt, not that pause marker, bounds reading.
        let cutoff = snapshot
            .captured_through
            .min(next.map_or(i64::MAX, |event| event - 1));
        let history: Vec<_> = self
            .history(selected)?
            .into_iter()
            .filter(|e| e.0 >= start && e.0 <= cutoff && e.1 == cp.step)
            .collect();
        let mut out = Text::new(self.limits.export_bytes);
        out.push_str(&format!("Child conversation · {}\nSession: {}\nBranch: {}\nParent step: {}\nAttempt: {}\nCaptured through event #{}\n\nRead-only captured evidence; Refresh is explicit. Returned text does not establish tool execution or verification.\nOnly returned model text is available; private reasoning and in-flight output are not reconstructed.\nRole=user includes host tool output and literal user replies; scoped events below retain their origin.\n", job.id, cp.session, cp.branch, cp.step, attempt, cutoff));
        if let Some(state) = &job.agent {
            for completed in &state.completed {
                out.push_str(&format!("\n## Completed child step · {}\n", completed.step));
                if let Some(definition) = state.source.as_ref().and_then(|source| {
                    source
                        .steps
                        .iter()
                        .find(|stage| stage.id == completed.step)?
                        .definition
                        .as_ref()
                }) {
                    out.push_str(&format!(
                        "Nested definition: {} / {} · local output {} → {}\n",
                        definition.workflow, definition.step, definition.output, completed.output
                    ));
                }
                if let Some(decision) = completed.human_approval {
                    out.push_str(&format!(
                        "Human gate · decision event #{decision} · no model request\n"
                    ));
                } else if let Some(group) = &completed.review {
                    out.push_str(
                        "Host review-group barrier · this context is not itself a model request.\n",
                    );
                    reviews(&mut out, group)?;
                } else if let Some(run) = &completed.command {
                    out.push_str(&format!("Declared sandbox command · request {} · no model request\nCommand: {}\nExit code: {:?}\n",run.request,run.command,run.result.as_ref().map(|result|result.exit_code)));
                } else {
                    out.push_str(&format!(
                        "Model: {}\nLocal report: {}\n",
                        completed.model, completed.output
                    ));
                }
                messages(&mut out, &completed.messages, 0)?;
                out.push_str("\nRecorded step result:\n");
                out.push_str(&completed.content);
                out.push_str("\n");
            }
        }
        out.push_str(&format!(
            "\n## Current saved conversation\nModel: {}\n",
            job.model
        ));
        if let Some(source) = job.agent.as_ref().and_then(|state| state.source.as_ref()) {
            out.push_str(&format!(
                "Definition: {} · child step {} · local output {}\n",
                source.workflow, source.step, source.output
            ));
        }
        if job
            .agent
            .as_ref()
            .is_some_and(|state| state.gate().is_some())
        {
            out.push_str(
                "Host human gate: the saved context below is not a provider request.
",
            );
        }
        if let Some(state) = job
            .agent
            .as_ref()
            .filter(|state| state.kind() == crate::child_agent::StageKind::Command)
        {
            out.push_str("Host command stage: saved context is not a provider request.\n");
            if let Some(run) = &state.command {
                out.push_str(&format!(
                    "Command request: {}\nCommand: {}\n",
                    run.request, run.command
                ));
                if let Some(result) = &run.result {
                    out.push_str(&format!(
                        "Confirmed exit code: {}\n{}\n",
                        result.exit_code, result.output
                    ));
                } else {
                    out.push_str("UNCERTAIN: intent recorded without a confirmed result. It will not be replayed.\n");
                }
            }
        }
        messages(&mut out, &job.messages, 0)?;
        if let Some(state) = &job.agent {
            if let Some(group) = &state.review {
                reviews(&mut out, group)?;
            }
            if let Some(raw) = &state.pending {
                out.push_str(
                    "\n## Saved response pending host processing · not proof of execution\n",
                );
                out.push_str(raw);
                out.push_str("\n");
            }
            if let Some(draft) = &state.draft {
                out.push_str("\n## Current child draft · not published to parent\n");
                out.push_str(draft);
                out.push_str("\n");
            }
            if let Some(question) = &state.question {
                out.push_str("\n## Saved question awaiting reply delivery\n");
                out.push_str(&question.text);
                out.push_str("\n");
            }
        }
        if let Some(report) = &job.report {
            out.push_str("\n## Retained final report · model-authored advice\n");
            out.push_str(report);
            out.push_str("\n");
        }
        if let Some(error) = snapshot.errors.get(index).and_then(|e| e.as_deref()) {
            out.push_str("\n## Recorded child diagnostic\n");
            out.push_str(error);
            out.push_str("\n");
        }
        let mut calls = BTreeSet::new();
        let mut diagnostics = Vec::new();
        // Request identity comes from the immutable prepared context, and its
        // ledger attempt must agree. Event adjacency alone cannot assign a call.
        for event in history.iter().filter(|e| e.2 == "model.request") {
            let value: Value = match serde_json::from_str(&event.3) {
                Ok(value) => value,
                Err(_) => {
                    diagnostics.push(format!(
                        "Request event #{} is malformed; attribution unavailable",
                        event.0
                    ));
                    continue;
                }
            };
            if value["purpose"] != crate::parallel_review::PURPOSE {
                continue;
            }
            let Some(call) = value["call_id"].as_str() else {
                continue;
            };
            let ledger: Option<Option<String>> = self.db.query_row(
                "SELECT json_extract(payload,'$.attempt') FROM model_calls WHERE id=?1 AND session=?2 AND branch=?3",
                params![call, selected.id, selected.active_branch], |r| r.get(0)).optional()?;
            let Some(ledger_attempt) = ledger else {
                diagnostics.push(format!(
                    "Request event #{} has no ledger scope; attribution unavailable",
                    event.0
                ));
                continue;
            };
            if ledger_attempt.as_deref() != Some(attempt) {
                continue;
            }
            let Some(reference) = value["messages"].get(1).and_then(|v| v.as_str()) else {
                continue;
            };
            let packet = match crate::conversation_dump::load_message(self, reference) {
                Ok(message) => message["content"]
                    .as_str()
                    .and_then(|text| serde_json::from_str::<Value>(text).ok()),
                Err(error) => {
                    diagnostics.push(format!(
                        "Request event #{} context unavailable: {error:#}",
                        event.0
                    ));
                    continue;
                }
            };
            if packet
                .as_ref()
                .and_then(|packet| packet["review_job"].as_str())
                == Some(job.id.as_str())
            {
                calls.insert(call.to_owned());
            }
        }
        out.push_str("\n## Recorded dispatches and scoped events\nProvider diagnostics are shown as retained at capture; missing payloads are not backfilled.\n");
        let mut applied = BTreeSet::new();
        let mut queued = BTreeMap::new();
        for event in &history {
            let value: Value = match serde_json::from_str(&event.3) {
                Ok(value) => value,
                Err(_) => continue,
            };
            let scoped =
                event.2.starts_with("parallel.") && value["job"].as_str() == Some(job.id.as_str());
            let call = value["call_id"].as_str();
            let dispatch = matches!(
                event.2.as_str(),
                "model.request" | "model.response" | "provider.failure" | "provider.retry"
            ) && call.is_some_and(|call| calls.contains(call));
            if !scoped && !dispatch {
                continue;
            }
            out.push_str(&format!("\n--- Event #{} · {} ---\n", event.0, event.2));
            out.push_str(&event.3);
            out.push_str("\n");
            if event.2 == "model.request" {
                out.push_str(
                    "Exact prepared inputs for this dispatch · original recorded message order:\n",
                );
                if let Some(references) = value["messages"].as_array() {
                    for (index, reference) in references.iter().enumerate() {
                        match reference
                            .as_str()
                            .context("Invalid input message reference")
                            .and_then(|reference| {
                                crate::conversation_dump::load_message(self, reference)
                            }) {
                            Ok(message) => messages(&mut out, &[message], index)?,
                            Err(error) => {
                                out.push_str(&format!("Prepared input unavailable: {error:#}\n"))
                            }
                        }
                    }
                } else {
                    out.push_str("Prepared input references unavailable; current saved context is not substituted.\n");
                }
            }
            if event.2 == "model.response" {
                if let Some(reference) = value["message"].as_str() {
                    match crate::conversation_dump::load_message(self, reference) {
                        Ok(message) => {
                            out.push_str("Returned model text · not proof of execution:\n");
                            messages(&mut out, &[message], 0)?;
                        }
                        Err(error) => {
                            out.push_str(&format!("Returned payload unavailable: {error:#}\n"));
                        }
                    }
                } else {
                    out.push_str("No returned model text recorded for this dispatch.\n");
                }
            }
            if matches!(
                event.2.as_str(),
                "parallel.child-answer" | "parallel.review-guidance"
            ) {
                if let Some(text) = value["message"].as_str() {
                    queued.insert(event.0, (event.2.as_str(), text.to_owned()));
                }
            }
            if matches!(
                event.2.as_str(),
                "parallel.child-answer-applied" | "parallel.review-guidance-applied"
            ) {
                if let Some(id) = value["event"].as_i64() {
                    applied.insert(id);
                }
            }
        }
        for (event, (kind, text)) in queued.iter().filter(|(event, _)| !applied.contains(event)) {
            out.push_str(&format!(
                "\n## Queued input · NOT YET DELIVERED · {kind} · event #{event}\n"
            ));
            out.push_str(text);
            out.push_str("\n");
        }
        if calls.is_empty() {
            out.push_str("\nNo attributable dispatch trace at this capture boundary. Saved messages/reports above remain available.\n");
        }
        for diagnostic in diagnostics {
            out.push_str(&format!("\nTrace limitation: {diagnostic}\n"));
        }
        let result = out.finish()?;
        if let Some(tx) = tx {
            tx.commit()?;
        }
        Ok(result)
    }
}
