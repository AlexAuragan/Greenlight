//! Shared CLI/TUI formatting of owned workspace observations. No storage or policy.
use crate::tui_actions::RestartCandidate;
use crate::workspace_view::{PrimaryAction, SessionWorkspace, StepState};

impl StepState {
    pub fn marker(self) -> &'static str {
        match self {
            Self::Pending => "·",
            Self::Ready => "▷",
            Self::Running => "▶",
            Self::Completed => "✓",
            Self::Blocked => "!",
            Self::Interrupted => "×",
            Self::Deviated => "↻",
            Self::Partial => "?",
        }
    }
}
impl PrimaryAction {
    pub fn label(self) -> &'static str {
        match self {
            Self::Observe => "Observe active run/control; approvals stay with its owner",
            Self::Resume => "i: give instructions and resume · r: restart",
            Self::RecoverOwner => "/recover: recover interrupted owner before resuming",
            Self::RecoverWrites => "CLI recover-writes: reconcile interrupted writes first",
            Self::Review => "s: result · 2: artifacts · 3: edits/revert · h: activity",
            Self::Inspect => "e: inspect evidence before deciding how to continue",
        }
    }
}
impl SessionWorkspace {
    pub fn attempt_label(&self) -> String {
        if self.next_attempt {
            format!("next attempt {}", self.attempt_number)
        } else if let Some(a) = &self.attempt {
            format!(
                "attempt {} · {}",
                self.attempt_number,
                a.id.chars().take(8).collect::<String>()
            )
        } else {
            "attempt ID not recorded (legacy history)".into()
        }
    }
    pub fn stepper(&self, current: &str, width: usize) -> String {
        if self.steps.is_empty() {
            return String::new();
        }
        let labels: Vec<_> = self
            .steps
            .iter()
            .map(|s| format!("{} {}", s.state.marker(), s.id))
            .collect();
        let all = labels.join("  ");
        if unicode_width::UnicodeWidthStr::width(all.as_str()) <= width {
            return all;
        }
        let current = self.steps.iter().position(|s| s.id == current).unwrap_or(0);
        let mut left = current;
        let mut right = current + 1;
        let render = |left: usize, right: usize| {
            format!(
                "{}{}{}",
                if left > 0 { "… " } else { "" },
                labels[left..right].join("  "),
                if right < labels.len() { " …" } else { "" }
            )
        };
        while left > 0 || right < labels.len() {
            let (l, r) = if left > 0 && (right == labels.len() || current - left <= right - current)
            {
                (left - 1, right)
            } else {
                (left, right + 1)
            };
            if unicode_width::UnicodeWidthStr::width(render(l, r).as_str()) > width {
                break;
            }
            left = l;
            right = r;
        }
        render(left, right)
    }
    pub fn context(&self) -> String {
        let mut out = format!(
            "Goal: {}\n{}\nContext: {}\nObjective: {}\nRequired outputs: {}\nVerification: {}\n",
            self.goal,
            self.attempt_label(),
            self.context_source,
            self.objective,
            self.outputs
                .as_ref()
                .map(|v| if v.is_empty() {
                    "none declared".into()
                } else {
                    v.join(", ")
                })
                .unwrap_or_else(|| "unavailable".into()),
            self.verification
        );
        if let Some(a) = &self.attempt {
            out.push_str(&format!(
                "Latest attempt ID: {}\nDefinition event: #{}\n",
                a.id, a.definition_event
            ));
        }
        match &self.inputs {
            Some(inputs) => {
                out.push_str("Pinned inputs:\n");
                for (name, id) in inputs {
                    out.push_str(&format!("  {name} — event #{id}\n"));
                }
                if inputs.is_empty() {
                    out.push_str("  none selected\n");
                }
            }
            None => out.push_str("Pinned inputs: not recorded/selected for this attempt\n"),
        }
        if !self.approval_events.is_empty() {
            out.push_str(&format!("Approval events: {:?}\n", self.approval_events));
        }
        if let Some(blocker) = &self.blocker {
            out.push_str(&format!(
                "\nBlocker — evidence #{}:\n{}\n",
                blocker.event_id, blocker.reason
            ));
        }
        if let Some(warning) = &self.warning {
            out.push_str(&format!("\n{warning}\n"));
        }
        out.push_str(&format!("\nNext: {}\n", self.primary.label()));
        out
    }
    pub fn step_summary(&self) -> String {
        self.steps
            .iter()
            .map(|s| {
                format!(
                    "{} {} ({} recorded attempts)",
                    s.state.marker(),
                    s.id,
                    s.attempts
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub fn restart_label(choices: &[RestartCandidate], index: usize) -> String {
    let choice = &choices[index];
    let ordinal = choices[..=index]
        .iter()
        .filter(|c| c.step == choice.step)
        .count();
    format!(
        "{} · run {} · checkpoint #{}",
        choice.step.escape_debug(),
        ordinal,
        choice.prior_event
    )
}

impl crate::manager_delivery::Route {
    pub fn display(&self) -> String {
        let mut text=format!("{} → {} · {}\nOriginal message: {}\nBranch: {}\n{}",self.message_id,self.step,self.state,self.original,self.branch,
            match self.state.as_str() {
                "queued" => "Reserved for the next matching attempt on this branch; no request has included it yet.",
                "included_in_request" => "Included in a persisted coding request. This does not prove provider acceptance or completed work.",
                "restart_proposed" => "This target requires restart review. Inspect the existing restart/restore flow; nothing was restarted or delivered.",
                "withdrawn" => "Withdrawn before request inclusion; original evidence retained.",
                _ => "Delivery needs review; no automatic replay. Inspect the original and create a fresh routing decision.",
            });
        text.push_str(&format!(
            "\nAttempt: {}\nFirst prepared call: {}",
            self.attempt.as_deref().unwrap_or("not bound"),
            self.call.as_deref().unwrap_or("not included")
        ));
        if !self.clarification_thread.is_empty() {
            text.push_str(&format!(
                "\nLinked original request / clarification context:\n{}",
                serde_json::to_string_pretty(&self.clarification_thread).unwrap_or_default()
            ));
        }
        crate::text_preview::raw(&text)
            .lines()
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl crate::manager::Reply {
    pub fn display(&self) -> String {
        let mut text = format!(
            "Manager · {} · as of {}\n\n{}\n",
            self.status,
            self.captured_at,
            self.decision.content()
        );
        if let crate::manager::Decision::Forward { step_id, .. } = &self.decision {
            text.push_str(&format!("\nProposed destination: {step_id}. Use the explicit Deliver original action for idle routing, or inspect the guarded restart proposal for an already visited target. Original message {} is retained; this answer alone did not resume, queue or restart work.\n",self.decision.message_id()));
        }
        if self.snapshot_changed {
            text.push_str("\nPipeline/workflow state changed during inference. This answer is a snapshot interpretation; any proposed route needs review.\n");
        }
        text.push_str("\nCited captured sources (may be truncated; no further files were read):\n");
        for source in &self.sources {
            text.push_str(&format!(
                "\n{} · {} · captured-text SHA-256 {}{}\n{}\n",
                source.source_id,
                source.origin,
                source.sha256_captured_text,
                if source.truncated {
                    " · truncated"
                } else {
                    ""
                },
                source.body
            ));
        }
        crate::text_preview::raw(&text)
            .lines()
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl crate::summarizer::SavedSummary {
    pub fn display(&self) -> String {
        let mut text=format!("Model-authored summary · {}\nAs of {} · branch {} · through event #{}\nThis is a snapshot, not a verification verdict.\n\n{}\n\nRecorded sources:\n",self.snapshot.model,self.snapshot.captured_at,self.snapshot.session.active_branch,self.snapshot.event_cutoff,self.summary.text);
        for citation in &self.summary.citations {
            if let Some(source) = self
                .snapshot
                .sources
                .iter()
                .find(|s| &s.source_id == citation)
            {
                text.push_str(&format!(
                    "\n{} · {}\n{}\n",
                    citation, source.origin, source.body
                ));
            }
        }
        crate::text_preview::raw(&text)
            .lines()
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace_view::StepProgress;

    #[test]
    fn workspace_formatting_needs_only_owned_observations() {
        let mut workspace = SessionWorkspace {
            goal: "Inspect the project".into(),
            steps: vec![],
            attempt: None,
            attempt_number: 1,
            next_attempt: false,
            objective: "Review evidence".into(),
            outputs: Some(vec!["report.md".into()]),
            context_source: "fixture".into(),
            inputs: Some(vec![]),
            approval_events: vec![],
            verification: "not run".into(),
            blocker: None,
            primary: PrimaryAction::Inspect,
            warning: None,
        };
        assert_eq!(workspace.stepper("missing", 0), "");
        workspace.steps = vec![
            StepProgress {
                id: "investigate".into(),
                state: StepState::Completed,
                attempts: 1,
            },
            StepProgress {
                id: "review".into(),
                state: StepState::Running,
                attempts: 2,
            },
            StepProgress {
                id: "report".into(),
                state: StepState::Pending,
                attempts: 0,
            },
        ];
        assert_eq!(
            workspace.stepper("review", 80),
            "✓ investigate  ▶ review  · report"
        );
        assert_eq!(workspace.stepper("review", 12), "… ▶ review …");
        assert!(workspace.context().contains("Required outputs: report.md"));
        assert!(workspace.context().contains("Verification: not run"));
        assert!(workspace
            .step_summary()
            .contains("▶ review (2 recorded attempts)"));
    }
}
