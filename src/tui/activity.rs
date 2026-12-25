//! Recorded activity presentation and evidence inspection.
use super::*;

impl App {
    pub(super) fn inspect_blocker(&mut self) {
        self.attention_return = true;
        if let Some(id) = self
            .workspace
            .as_ref()
            .and_then(|w| w.blocker.as_ref())
            .map(|b| b.event_id)
        {
            if let Some(index) = self.events.iter().position(|e| e.id == id) {
                self.event_index = index;
            }
        }
        self.follow_activity = false;
        self.blocker_card = false;
        self.set_content_view(View::Conversation);
        self.focus = Focus::Detail;
        self.detail_scroll = 0;
    }
    pub(super) fn toggle_verbose(&mut self) {
        self.blocker_card = false;
        self.show_all = !self.show_all;
        self.progress.raw = self.show_all;
        self.progress.inspect_group = false;
        self.diff = None;
        self.detail_scroll = 0;
    }
    pub(super) fn toggle_diff(
        &mut self,
        application: &dyn crate::application::Application,
    ) -> Result<()> {
        if self.diff.is_some() {
            self.diff = None;
            self.detail_scroll = 0;
            return Ok(());
        }
        let event = match self.event() {
            Some(event) if matches!(event.kind.as_str(), "file.changed" | "workspace.restored") => {
                event
            }
            _ => return Ok(()),
        };
        let session = self.session().context("no selected session")?;
        let crate::application::Value::NativeEdit(edit) = Self::read_inspection(
            application,
            session,
            crate::application::Query::NativeEdit { event: event.id },
        )?
        else {
            bail!("Unexpected recorded edit response");
        };
        let mut output = changes::unified(
            &edit.path,
            edit.before.as_deref(),
            edit.after.as_deref().unwrap_or(""),
        );
        if edit.after.is_none() {
            output = output.replacen(&format!("+++ b/{}\n", edit.path), "+++ /dev/null\n", 1);
        }
        self.diff = Some((event.id, output));
        self.follow_activity = false;
        self.blocker_card = false;
        self.focus = Focus::Detail;
        self.detail_scroll = 0;
        Ok(())
    }
    pub(super) fn open_card_artifact(
        &mut self,
        application: &dyn crate::application::Application,
    ) -> Result<()> {
        let Some(event) = self.event().filter(|e| e.kind == "artifact.created") else {
            return Ok(());
        };
        let session = self.session().context("No session selected")?;
        let mut browser =
            crate::tui::artifact_browser::Browser::open(application, session, &event.data)?;
        browser.index = browser
            .versions
            .iter()
            .position(|v| v.event_id == event.id)
            .context("artifact creation event is no longer branch-visible")?;
        browser.reading = true;
        browser.load(application, session);
        self.artifact_browser = Some(browser);
        self.follow_activity = false;
        self.detail_scroll = 0;
        Ok(())
    }
    pub(super) fn card<'a>(
        &'a self,
        event: &EventRow,
    ) -> std::borrow::Cow<'a, crate::activity_cards::Card> {
        if event.kind != "event.invalid" {
            if let Some(card) = self.activity_cards.cards.get(&event.id) {
                return std::borrow::Cow::Borrowed(card);
            }
        }
        std::borrow::Cow::Owned(crate::activity_cards::describe(
            event.id,
            &event.kind,
            &event.data,
            self.activity_cards.tools.get(&event.id),
        ))
    }
    pub(super) fn detail(&self) -> String {
        if self.grouped_activity() && self.progress.inspect_group {
            return self.progress.document();
        }
        if self.partial_history {
            return self.event().map(|e| format!("Limited history view · no workflow conclusion inferred\nEvent #{} · {} · {}\n\n{}",e.id,e.step,e.kind,e.data)).unwrap_or_default();
        }
        if let Some((id, diff)) = &self.diff {
            if self.event().is_some_and(|event| event.id == *id) {
                return diff.clone();
            }
        }
        match self.event() {
            Some(event) if !self.show_all => {
                let card = self.card(event);
                if let Some(title) = self.activity_cards.titles.get(&event.id) {
                    return format!("# {}\n\nModel-authored intent only; no execution or verification established.\n\nRecorded model response #{}\n{}", card.title, title.annotation.model_event, code(&title.response, "yaml"));
                }
                readable(event, &card, self.activity_cards.tools.get(&event.id))
            }
            Some(event) => format!(
                "Event #{}  ·  {}  ·  {}\n\n{}",
                event.id, event.step, event.kind, event.data
            ),
            None if !self.activity_query.is_empty() => {
                "No activity matches this filter. Press F then Esc to clear it.".into()
            }
            None => "No events. Start a workflow from another terminal.".into(),
        }
    }
}

pub(super) fn is_chatter(kind: &str) -> bool {
    crate::activity_cards::is_protocol(kind)
}

pub(super) fn conversational_label(kind: &str) -> &str {
    match kind {
        "edits.kept" => "Edits review saved",
        "user.instruction" => "You",
        "activity.title" => "Agent intent (model-authored)",
        "workspace.correlation" => "Workspace hash/journal audit",
        "step.started" => "Step started",
        "attempt.continued" => "Saved request continued",
        "step.completed" => "Step completed",
        "step.blocked" => "Blocked",
        "step.error" => "Error",
        "event.invalid" => "Malformed event",
        "workspace.restore-failed" => "Restore failed",
        "workspace.restore-completed" => "Restore completed",
        "workspace.checkpoint" => "Checkpoint recorded",
        "parallel.review-started" => "Reviewer running",
        "parallel.review-returned" => "Review report retained",
        "parallel.review-paused" => "Reviewer paused",
        "runner.error" => "Worker error",
        "step.deviation" => "Needs attention",
        "verification.failed" => "Verification failed",
        "provider.failure" => "Provider failure",
        "provider.retry" => "Waiting for provider retry (k stops)",
        "provider.retry-stopped" | "provider.retry-cancelled" => "Provider retry stopped",
        "tool.error" => "Tool failed",
        "tool.result" => "Tool output",
        "file.changed" => "Code edit",
        "workspace.restored" => "Restored",
        "permission.decision" => "Approval",
        "artifact.created" => "Artifact",
        "artifact.user-edit" => "User artifact revision",
        "artifact.comment" => "User review comment",
        "branch.forked" => "Restart",
        other => other,
    }
}

pub(super) fn invalid_event_payload(kind: &str, data: &str) -> Option<String> {
    let result: Result<()> = (|| {
        match kind {
            "workspace.manifest.before" | "workspace.manifest.after" => {
                serde_json::from_str::<crate::workspace::Manifest>(data)?;
            }
            "workspace.delta" => {
                serde_json::from_str::<Vec<crate::workspace::FileDifference>>(data)?;
            }
            "context.inputs" | "human.approved" => {
                crate::input_pins::validate_recorded_event(kind, data)?;
            }
            "tool.finished" => {
                serde_json::from_str::<crate::activity_cards::ToolFinished>(data)?;
            }
            "activity.title" => {
                serde_json::from_str::<crate::activity_titles::Annotation>(data)?;
            }
            "workspace.correlation" => {
                serde_json::from_str::<crate::workspace_audit::Audit>(data)?;
            }
            "manager.snapshot" => {
                serde_json::from_str::<crate::manager::Snapshot>(data)?;
            }
            "manager.result" => {
                serde_json::from_str::<crate::manager::Reply>(data)?;
            }
            "manager.message" | "manager.failed" => {
                let value: serde_json::Value = serde_json::from_str(data)?;
                if !value["message_id"].is_string()
                    || (kind == "manager.message" && !value["text"].is_string())
                {
                    bail!("invalid manager record");
                }
            }
            "verification.evidence" => {
                let value: serde_json::Value = serde_json::from_str(data)?;
                if !value["attempt"].is_string()
                    || !value["artifact_events"]
                        .as_array()
                        .is_some_and(|a| a.iter().all(|v| v.is_i64()))
                    || !value["observation_events"]
                        .as_array()
                        .is_some_and(|a| a.iter().all(|v| v.is_i64()))
                {
                    bail!("invalid verification evidence fields");
                }
            }
            "workspace.restore-failed" => {
                let value: serde_json::Value = serde_json::from_str(data)?;
                if !value["error"].is_string()
                    || !value["changed_files"].is_u64()
                    || !value["journaled_files"].is_u64()
                {
                    bail!("invalid restore failure fields");
                }
            }
            _ => {} // Unknown event types remain readable as raw evidence.
        }
        Ok(())
    })();
    result.err().map(|error| format!("{error:#}"))
}

#[derive(Clone, Copy)]
pub(super) enum Pane {
    Activity,
    CompactActivity,
    Detail,
}

pub(super) fn draw(
    frame: &mut Frame,
    app: &App,
    workspace: Option<&crate::workspace_view::SessionWorkspace>,
    area: ratatui::layout::Rect,
) {
    if (app.inspector_open || app.focus == Focus::Detail) && area.width >= 100 && !app.blocker_card
    {
        let panes = Layout::horizontal([Constraint::Percentage(33), Constraint::Percentage(67)])
            .split(area);
        draw_content(frame, app, workspace, panes[0], Pane::Activity);
        draw_content(frame, app, workspace, panes[1], Pane::Detail);
    } else {
        draw_content(
            frame,
            app,
            workspace,
            area,
            if app.focus == Focus::Detail || app.inspector_open {
                Pane::Detail
            } else {
                Pane::Activity
            },
        );
    }
}
pub(super) fn draw_content(
    frame: &mut Frame,
    app: &App,
    workspace: Option<&crate::workspace_view::SessionWorkspace>,
    area: ratatui::layout::Rect,
    pane: Pane,
) {
    let show_detail = matches!(pane, Pane::Detail);
    let compact_list = matches!(pane, Pane::CompactActivity);
    if app.blocker_card
        && workspace.is_some_and(|w| {
            w.blocker.is_some()
                || matches!(
                    w.primary,
                    crate::workspace_view::PrimaryAction::RecoverOwner
                        | crate::workspace_view::PrimaryAction::RecoverWrites
                )
        })
    {
        let workspace = workspace.unwrap();
        let mut message = format!("{}\n{}\n\n", workspace.objective, workspace.attempt_label());
        if let Some(blocker) = &workspace.blocker {
            message.push_str(&format!(
                "{}\n\nEvidence: event #{}\n\n",
                blocker.reason, blocker.event_id
            ));
        }
        message.push_str(&format!("Next: {}\n\ne: inspect evidence\nH: activity history\nc: exact context and version references\n",workspace.primary.label()));
        draw_scrolled(
            frame,
            app,
            Paragraph::new(crate::markdown::render(&safe_display(&message)))
                .wrap(Wrap { trim: false })
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .title(" Needs attention — evidence before recovery ")
                        .border_style(Style::default().fg(Color::Yellow)),
                ),
            area,
        );
    } else {
        let right = [ratatui::layout::Rect::default(), area];
        if show_detail {
            let detail = app.detail();
            let title = if app.workflow_live_output().is_some() && app.shell.preview {
                if app.diff.is_some() {
                    " Recorded diff · Enter: live output "
                } else if app
                    .event()
                    .is_some_and(|event| app.activity_cards.tools.contains_key(&event.id))
                {
                    " Tool output · Enter: live output "
                } else {
                    " Activity detail · Enter: live output "
                }
            } else if app.diff.is_some() {
                " Recorded diff · Enter returns "
            } else if app.show_all {
                " Raw evidence · Enter returns "
            } else {
                " Activity card · Enter returns "
            };
            reader::draw_document(
                frame,
                app,
                reader::Document {
                    tag: format!(
                        "activity:{}:{}:{}",
                        app.session()
                            .map(|s| s.active_branch.as_str())
                            .unwrap_or(""),
                        app.event().map(|e| e.id).unwrap_or(0),
                        app.diff.is_some()
                    ),
                    source: &detail,
                    markdown: !app.show_all && app.diff.is_none() && !app.partial_history,
                    headers: app
                        .event()
                        .filter(|event| {
                            !app.show_all
                                && !app.progress.inspect_group
                                && (event.kind.contains("error")
                                    || app.activity_cards.malformed.contains_key(&event.id)
                                    || serde_json::from_str::<serde_json::Value>(&event.data)
                                        .ok()
                                        .is_some_and(|v| v["validation_error"].is_string()))
                        })
                        .map(|_| {
                            vec![
                                Line::styled(
                                    "Recorded error · inspect the exact diagnostic below",
                                    Style::default()
                                        .fg(theme::ERROR)
                                        .add_modifier(Modifier::BOLD),
                                ),
                                Line::default(),
                            ]
                        })
                        .unwrap_or_default(),
                },
                border(title, app.focus == Focus::Detail),
                right[1],
            );
        } else {
            if app.grouped_activity() {
                progress::draw(frame, app, right[1]);
                return;
            }
            let compact = compact_list || right[1].height < 6 || right[1].width < 36;
            let events = app.events.iter().map(|event| {
                if app.show_all {
                    let item = ListItem::new(inline_display(&format!(
                        "#{} {} · {}: {}",
                        event.id,
                        event.step,
                        conversational_label(&event.kind),
                        event.data.lines().next().unwrap_or("")
                    )));
                    return if matches!(
                        event.kind.as_str(),
                        "event.invalid"
                            | "step.error"
                            | "runner.error"
                            | "workspace.restore-failed"
                            | "verification.failed"
                            | "tool.error"
                    ) {
                        item.style(Style::default().fg(theme::ERROR))
                    } else {
                        item
                    };
                }
                let card = app.card(event);
                let color = match card.tone {
                    crate::activity_cards::Tone::Info => Color::Reset,
                    crate::activity_cards::Tone::Good => theme::GOOD,
                    crate::activity_cards::Tone::Attention => Color::Yellow,
                    crate::activity_cards::Tone::Error => theme::ERROR,
                };
                let mut title = Line::default();
                if compact_list && !event.step.is_empty() {
                    title.spans.push(Span::styled(
                        inline_display(&format!("{} · ", event.step)),
                        Style::default().fg(theme::MUTED),
                    ));
                }
                title.spans.push(Span::styled(
                    inline_display(&card.title),
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ));
                let summary = Line::styled(
                    inline_display(&format!("  {} · {}", event.step, card.summary)),
                    Style::default().fg(
                        if matches!(
                            event.kind.as_str(),
                            "user.message" | "manager.message" | "session.started"
                        ) {
                            theme::USER
                        } else {
                            theme::MUTED
                        },
                    ),
                );
                ListItem::new(if compact {
                    vec![title]
                } else {
                    vec![title, summary]
                })
            });
            let list = List::new(events)
                .block(
                    border(
                        if compact_list && app.follow_activity {
                            " Activity · following "
                        } else if compact_list {
                            " Activity · paused "
                        } else if app.show_all && app.follow_activity {
                            " Activity · full · following "
                        } else if app.show_all {
                            " Activity · full · paused · End follows "
                        } else if app.follow_activity {
                            " Cards · following · Enter expands "
                        } else {
                            " Cards · paused · End follows "
                        },
                        app.focus == Focus::Events,
                    )
                    .title_bottom(
                        if compact_list && app.activity_query.is_empty() {
                            format!(" {} records · F filter ", app.events.len())
                        } else {
                            format!(
                                " F filter: {} · {} records ",
                                inline_display(&app.activity_query),
                                app.events.len()
                            )
                        },
                    ),
                )
                .highlight_symbol("▶ ")
                .highlight_style(
                    Style::default()
                        .fg(if app.shell.sessions {
                            theme::MUTED
                        } else {
                            Color::Black
                        })
                        .bg(if app.shell.sessions {
                            theme::PANEL
                        } else {
                            Color::Cyan
                        })
                        .add_modifier(Modifier::BOLD),
                );
            let mut selected = ListState::default();
            if !app.events.is_empty() {
                selected.select(Some(app.event_index));
            }
            frame.render_stateful_widget(list, right[1], &mut selected);
            let row_height = if compact || app.show_all { 1 } else { 2 };
            for index in selected.offset()..app.events.len() {
                let y = area.y + 1 + ((index - selected.offset()) * row_height) as u16;
                if y >= area.bottom().saturating_sub(1) {
                    break;
                }
                app.shell.hit(
                    ratatui::layout::Rect::new(
                        area.x,
                        y,
                        area.width,
                        (row_height as u16).min(area.bottom().saturating_sub(1) - y),
                    ),
                    shell::Action::Event(app.events[index].id),
                );
            }
        }
    }
}

/// Typed user-facing evidence; full transport/event records remain a separate action.
pub(super) fn readable(
    event: &EventRow,
    card: &crate::activity_cards::Card,
    tool: Option<&crate::activity_cards::ToolEvidence>,
) -> String {
    let mut text = format!("# {}\n\n**Stage:** {}\n\n", card.title, event.step);
    if let Some(tool) = tool {
        text.push_str(&format!(
            "**Tool:** {}\n\n## Request\n{}\n## Recorded result\n{}",
            tool.metadata.tool,
            code(&tool.request, "yaml"),
            code(&event.data, "text")
        ));
        text.push_str(&format!(
            "\nRecorded request #{} · Recorded output #{}\n",
            tool.metadata.request_event, tool.metadata.outcome_event
        ));
        return text;
    }
    if event.kind.starts_with("mcp.") {
        if let Ok(intent) = serde_json::from_str::<crate::mcp_journal::Intent>(&event.data) {
            return format!("{text}{}\nOpen [Y] MCP outcomes to inspect recovery instructions and project-wide pending calls.",intent.display());
        }
    }
    if event.kind == "manager.result" {
        if let Ok(reply) = serde_json::from_str::<crate::manager::Reply>(&event.data) {
            return format!("{text}{}", reply.display());
        }
    }
    if event.kind == "workspace.correlation" {
        if let Ok(audit) = serde_json::from_str::<crate::workspace_audit::Audit>(&event.data) {
            return format!("{text}{}", audit.display());
        }
    }
    let value = serde_json::from_str::<serde_json::Value>(&event.data).ok();
    if let Some(v) = value.as_ref().filter(|v| v.is_object()) {
        for (key, label) in [
            ("job", "Child"),
            ("child_step", "Child stage"),
            ("next_step", "Next stage"),
            ("path", "File"),
            ("tool", "Tool"),
            ("exit_code", "Exit status"),
        ] {
            if let Some(field) = v.get(key).filter(|v| !v.is_null()) {
                let field = field
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| field.to_string());
                text.push_str(&format!("**{label}:** {}\n\n", super::safe_display(&field)));
            }
        }
        if let Some(question) = v
            .get("question")
            .and_then(|q| q.get("text"))
            .and_then(|s| s.as_str())
        {
            text.push_str(&format!("## Assistant question\n\n{question}\n\nOpen Inbox to reply to its captured identity.\n"));
        } else if let Some(error) = v.get("validation_error").and_then(|s| s.as_str()) {
            text.push_str(&format!("## Response rejected\n{}\nNo rejected action was executed. Raw evidence retains the original response.",code(error,"text")));
        } else if let Some(failure) = v.get("failure").and_then(|v| {
            serde_json::from_value::<crate::provider_failure::Failure>(v.clone()).ok()
        }) {
            text.push_str(&format!("## Provider failure\n\n{failure}\n\nOpen Provider / Request details for the exact bounded diagnostic."));
        } else {
            let mut shown = false;
            for key in [
                "text", "message", "summary", "reason", "error", "result", "output", "response",
                "note",
            ] {
                if let Some(body) = v.get(key).and_then(|v| v.as_str()) {
                    text.push_str(&format!(
                        "## {}\n\n{}\n",
                        key.replace('_', " "),
                        if matches!(key, "response" | "output" | "error" | "result") {
                            code(body, "text")
                        } else {
                            super::safe_display(body)
                        }
                    ));
                    shown = true;
                }
            }
            if !shown {
                text.push_str(&format!(
                    "{}\n\nAdditional technical fields are available in Raw evidence.",
                    card.summary
                ));
            }
        }
    } else {
        text.push_str(&super::safe_display(&event.data));
    }
    if event.kind == "activity.title" {
        text.push_str("\n\nAgent intent only; this does not establish execution or verification.");
    }
    text.push_str("\n\nRaw evidence preserves the full original record.");
    text
}
pub(super) fn code(body: &str, language: &str) -> String {
    let width = body
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or(0)
        .max(2)
        + 1;
    let fence = "`".repeat(width);
    format!("{fence}{language}\n{body}\n{fence}\n")
}
