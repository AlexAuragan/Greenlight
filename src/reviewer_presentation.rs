//! Shared CLI/TUI labels for neutral reviewer state.
use crate::reviewer_state::{ReviewerState, ReviewerStatus};
impl std::fmt::Display for ReviewerState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self.status {
            ReviewerStatus::ReportRetained => "Report retained",
            ReviewerStatus::ReplySaved => "Reply saved · continue child",
            ReviewerStatus::WaitingReply => "Waiting for your reply",
            ReviewerStatus::CommandUncertain => "Command outcome uncertain · replay refused",
            ReviewerStatus::CommandSaved => "Command result saved · continue child",
            ReviewerStatus::CommandFailed => "Command failed · continue to retry",
            ReviewerStatus::Stopped => "Stopped locally · unfinished",
            ReviewerStatus::Paused => "Paused",
            ReviewerStatus::Stopping => "Stopping · completion/billing uncertain",
            ReviewerStatus::UnfinishedBilling => "Unfinished · remote billing may be uncertain",
            ReviewerStatus::WaitingHuman => "Waiting for human decision",
            ReviewerStatus::HumanUnfinished => "Human decision unfinished",
            ReviewerStatus::Running => "Running",
            ReviewerStatus::Unfinished => "Unfinished",
            ReviewerStatus::Queued => "Queued",
        })?;
        if self.queued_guidance > 0 {
            write!(formatter, " · {} guidance queued", self.queued_guidance)?;
        }
        Ok(())
    }
}

impl crate::application::ReviewerInspection {
    pub fn display(&self, selected: usize, report: bool) -> String {
        self.display_with_limit(selected, report, self.materialized_limit)
            .unwrap_or_else(|error| format!("Reviewer evidence unavailable: {error:#}"))
    }
    pub fn display_with_limit(
        &self,
        selected: usize,
        report: bool,
        limit: usize,
    ) -> anyhow::Result<String> {
        let mut out = crate::resource_limits::Text::new(limit);
        out.push_fmt(format_args!(
            "Reviewers · {}\n{}\nReports are model-authored advice, not verification.\n\n",
            self.checkpoint.step,
            if self.current {
                "Saved group · retry requires idle ownership and unchanged context"
            } else {
                "Retained group · read-only; reviewer retry unavailable"
            }
        ));
        if report {
            if let Some(job) = self.jobs().get(selected) {
                use crate::application::CommandObservation;
                if let Some(profile) = job.details.profile {
                    out.push_str(match profile {
                        crate::child_agent::StageKind::Agent if job.agent.as_ref().is_some_and(|agent| agent.writer) => "Current profile: private copy read/write proposals; no live imports\n\n",
                        crate::child_agent::StageKind::Agent => "Current profile: native project read only\n\n",
                        crate::child_agent::StageKind::ToolFreeAgent => "Current profile: no tools · supplied evidence and user replies only\n\n",
                        crate::child_agent::StageKind::Command => "Current profile: declared sandbox command · no model tools\n\n",
                        crate::child_agent::StageKind::Review => "Current profile: independent frozen reviewers · no tools\n\n",
                        crate::child_agent::StageKind::Human => "Current profile: human gate · no model request or tools\n\n",
                    });
                }
                if let Some(command) = &job.details.declared_command {
                    out.push_fmt(format_args!("Declared command: {command}\n\n"));
                }
                if let Some(members) = &job.details.review {
                    out.push_fmt(format_args!(
                        "Review group: {} of {} reports saved\n",
                        members.iter().filter(|member| member.report_saved).count(),
                        members.len()
                    ));
                    for member in members {
                        out.push_fmt(format_args!(
                            "  {} · {} · model {}\n",
                            member.id,
                            if member.report_saved {
                                "Report retained"
                            } else if member.failed {
                                "Paused"
                            } else {
                                "Prepared"
                            },
                            member.model
                        ));
                    }
                    out.push_str(
                        "[v] Child conversation shows every prepared request and saved report.\n\n",
                    );
                }
                if let Some(command) = &job.details.command {
                    match command {
                        CommandObservation::Returned {exit_code, output} => out.push_fmt(format_args!("Confirmed command exit: {exit_code}\n{output}\n\n")),
                        CommandObservation::Uncertain => out.push_str("Command outcome uncertain. Replay is refused; inspect recorded evidence and sandbox recovery, then start a fresh attempt after resolving uncertainty.\n\n"),
                    }
                }
                if let Some(definition) = &job.details.definition {
                    out.push_fmt(format_args!(
                        "Nested definition: {} / {} · local output {}\n\n",
                        definition.workflow, definition.step, definition.output
                    ));
                }
                if let Some(source) = &job.details.source {
                    out.push_fmt(format_args!(
                        "Definition: {} · step {} · {} → {}\n\n",
                        source.workflow, source.step, source.output, job.output
                    ));
                }
                if let Some((completed, total)) = job.details.progress {
                    out.push_fmt(format_args!(
                        "Child progress: {completed} of {total} steps completed\n\n"
                    ));
                }
                if let Some(question) = job.agent.as_ref().and_then(|state| state.question.as_ref())
                {
                    let action = if !self.current {
                        "Historical question · read-only"
                    } else if self.states[selected].status
                        == crate::reviewer_state::ReviewerStatus::ReplySaved
                    {
                        "[t] Continue selected child when the active worker stops; a reply is saved."
                    } else {
                        "[r] Reply to this child · literal text, not tool permission."
                    };
                    out.push_fmt(format_args!(
                        "{} · {}\n\n{}\n\nQuestion ID: {}\n{action}\n",
                        job.id, self.states[selected], question.text, question.id
                    ));
                    return out.finish();
                }
                out.push_fmt(format_args!(
                    "{} · {}\nModel: {}\nOutput: {}\n\n{}",
                    job.id,
                    self.states[selected],
                    job.model,
                    job.output,
                    job.report
                        .as_deref()
                        .or(self.errors[selected].as_deref())
                        .unwrap_or("No retained report yet.")
                ));
            }
        } else {
            for (i, job) in self.jobs().iter().enumerate() {
                out.push_fmt(format_args!(
                    "{} {} · {}\n    {} · {}",
                    if selected == i { "›" } else { " " },
                    job.id,
                    self.states[i],
                    job.model,
                    job.output,
                ));
                if let Some(stage) = job.agent.as_ref().and_then(|state| state.stage.as_ref()) {
                    out.push_fmt(format_args!(" · step {stage}"));
                }
                out.push_str("\n");
                if let Some(error) = &self.errors[i] {
                    out.push_fmt(format_args!(
                        "    {}\n",
                        &error[..error
                            .char_indices()
                            .nth(240)
                            .map_or(error.len(), |(offset, _)| offset)]
                    ));
                }
            }
            out.push_str("\nArrows select · Enter reads a retained report · Refresh updates this snapshot.\nRetry selected runs one unfinished reviewer; earlier reports remain saved.\nStop active execution before retrying. No report is applied as code.\n");
        }
        out.finish()
    }
}

impl crate::parallel_review::Snapshot {
    pub fn display_with_limit(
        &self,
        selected: usize,
        report: bool,
        limit: usize,
    ) -> anyhow::Result<String> {
        crate::application::reviewer_inspection(self, limit)?
            .display_with_limit(selected, report, limit)
    }
    #[cfg(test)]
    pub fn display(&self, selected: usize, report: bool) -> String {
        self.display_with_limit(
            selected,
            report,
            crate::resource_limits::Limits::default().materialized_bytes,
        )
        .unwrap()
    }
}
