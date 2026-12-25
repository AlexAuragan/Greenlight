//! Explicit message recipients, scoped memory drafts and creation presentation.
use super::*;
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash)]
pub(super) enum Mode {
    #[default]
    Step,
    Manager,
    Conversation,
    Command,
    Reviewer,
}
pub(super) type ReviewerTarget = crate::application::ChildTarget;
pub(super) type Scope = (Option<String>, Option<String>, Mode);
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct ChatMessage {
    pub user: bool,
    pub text: String,
    pub status: String,
    #[serde(default)]
    pub kind: String,
}
pub(super) struct CodePicker {
    pub blocks: Vec<String>,
    pub index: usize,
}
#[derive(Default)]
pub(super) struct Composer {
    pub mode: Mode,
    pub reviewer_targets: HashMap<Scope, ReviewerTarget>,
    pub clarification: HashMap<Scope, i64>,
    pub scope: Scope,
    pub explicit: bool,
    pub creation_goal: String,
    pub creation_workflow: String,
    pub last_instruction: Option<(Scope, String)>,
    pub chat: Option<(String, String)>,
    pub code: Option<CodePicker>,
    pub show_history: bool,
    pub chat_state: String,
    pub details_scroll: Option<u16>,
}
impl App {
    pub(super) fn capture_child_chat(
        &mut self,
        application: &dyn crate::application::Application,
        session: &Session,
        target: &ReviewerTarget,
    ) -> Result<()> {
        self.load_child_chat(application, session, target)
    }
    pub(super) fn load_child_chat(
        &mut self,
        application: &dyn crate::application::Application,
        session: &Session,
        target: &ReviewerTarget,
    ) -> Result<()> {
        use crate::application::{ChatEntry, ConversationTarget, Query, Target, Value};
        let scope = Target::from(session);
        let request = ConversationTarget::from(target);
        let (_, value) = application
            .query(&scope, Query::ChildConversation(request.clone()))?
            .unpack(&scope)?;
        let Value::ChildConversation(conversation) = value else {
            bail!("Unexpected application child conversation snapshot");
        };
        if !request.matches(&conversation.target) {
            bail!("Child conversation scope changed; refresh without retargeting");
        }
        let question = conversation.target.question.as_ref();
        let mut messages = Vec::new();
        for (_, entry) in conversation.entries {
            let (user, kind, status, text) = match entry {
                ChatEntry::Question { id, text } => (
                    false,
                    "question",
                    if question.is_some_and(|q| id.as_deref() == Some(q.id.as_str())) {
                        "Awaiting your answer"
                    } else {
                        "Earlier question"
                    },
                    text,
                ),
                ChatEntry::Human { text, delivered } => (
                    true,
                    "message",
                    if delivered {
                        "Delivered · user-supplied evidence"
                    } else {
                        "Saved · awaiting delivery"
                    },
                    text,
                ),
                ChatEntry::ToolRequest(action) => (
                    false,
                    "tool",
                    "Tool request",
                    activity::code(&serde_yaml::to_string(&action).unwrap_or_default(), "yaml"),
                ),
                ChatEntry::ToolResult { text, failed } => (
                    false,
                    if failed { "error" } else { "tool" },
                    if failed {
                        "Tool failed"
                    } else {
                        "Tool / host response"
                    },
                    activity::code(&text, "text"),
                ),
                ChatEntry::ProtocolError(text) => (
                    false,
                    "error",
                    "Response format error · no action executed",
                    text,
                ),
                ChatEntry::ModelResponse(text) => (
                    false,
                    "message",
                    "Agent response · recorded output",
                    activity::code(&text, "yaml"),
                ),
            };
            messages.push(ChatMessage {
                user,
                text,
                status: status.into(),
                kind: kind.into(),
            });
        }
        if let Some(question) = question {
            if messages
                .last()
                .is_none_or(|m| m.user || m.text != question.text)
            {
                messages.push(ChatMessage {
                    user: false,
                    text: question.text.clone(),
                    status: "Awaiting your answer".into(),
                    kind: "question".into(),
                });
            }
        }
        if let Some(error) = conversation.error {
            messages.push(ChatMessage {
                user: false,
                text: error,
                status: "Agent paused · recorded reason".into(),
                kind: "error".into(),
            });
        }
        if messages.is_empty() {
            messages.push(ChatMessage{user:false,text:"No user-facing exchanges recorded for this agent yet. Full technical evidence remains available in the agent transcript.".into(),status:"Agent conversation".into(),kind:"notice".into()});
        }
        let mut omitted = false;
        while messages.len() > 1
            && (messages.len() > 9
                || messages.iter().map(|m| m.text.len()).sum::<usize>() > 64 * 1024)
        {
            messages.remove(0);
            omitted = true;
        }
        if omitted {
            messages.insert(0,ChatMessage{user:false,text:"Earlier records omitted from this preview. Right on the agent opens its activity; the full transcript retains original evidence.".into(),status:"Preview limit".into(),kind:"notice".into()});
        }
        let key = question
            .map(|q| q.id.clone())
            .unwrap_or_else(|| format!("{}:{}", target.job, target.checkpoint));
        self.compose.chat = Some((key, serde_json::to_string(&messages)?));
        self.compose.code = None;
        self.compose.show_history = question.is_none();
        Ok(())
    }
    pub(super) fn return_from_agent_chat(
        &mut self,
        application: &dyn crate::application::Application,
    ) {
        if !self.conversing_with_child() {
            return;
        }
        if let Some((tab, page, child)) = self.location.chat_return.take() {
            if self.session().is_some_and(|s| {
                Some(&s.id) == self.compose.scope.0.as_ref()
                    && Some(&s.active_branch) == self.compose.scope.1.as_ref()
            }) {
                self.location.tab = tab;
                if let Some(page) = page {
                    self.open_run_details(page, application);
                    if let Some(child) = child {
                        if let Some(index) = self
                            .details
                            .reviewers
                            .as_ref()
                            .and_then(|s| s.jobs().iter().position(|j| j.id == child))
                        {
                            self.details.reviewer_index = index;
                            self.refresh_run_details(application);
                        }
                    }
                }
            }
        }
    }
    pub(super) fn opened_child_question(&self) -> Option<(&str, &crate::child_agent::Question)> {
        if self.composer_active() && self.replying_to_child() {
            let target = self.compose.reviewer_targets.get(&self.compose.scope)?;
            Some((&target.job, target.question.as_ref()?))
        } else if self.details.page == Some(details::Page::ReviewerReport) {
            let job = self
                .details
                .reviewers
                .as_ref()?
                .jobs()
                .get(self.details.reviewer_index)?;
            Some((&job.id, job.agent.as_ref()?.question.as_ref()?))
        } else {
            None
        }
    }
    pub(super) fn chat_header_actions(&self) -> Vec<shell::Action> {
        if self.replying_to_child() {
            vec![
                shell::Action::ChatHistory,
                shell::Action::CopyCode,
                shell::Action::SaveText,
                shell::Action::Help,
            ]
        } else {
            vec![
                shell::Action::CopyCode,
                shell::Action::SaveText,
                shell::Action::Help,
            ]
        }
    }
    pub(super) fn conversing_with_child(&self) -> bool {
        self.compose.mode == Mode::Reviewer
            && self
                .compose
                .reviewer_targets
                .contains_key(&self.compose.scope)
    }
    pub(super) fn replying_to_child(&self) -> bool {
        self.compose.mode == Mode::Reviewer
            && self
                .compose
                .reviewer_targets
                .get(&self.compose.scope)
                .is_some_and(|target| target.question.is_some())
    }
    pub(super) fn can_resume_message(&self) -> bool {
        self.runner.is_none()
            && self
                .session()
                .is_some_and(|s| matches!(s.status.as_str(), "ready" | "blocked"))
            && !self.workspace.as_ref().is_some_and(|w| {
                matches!(
                    w.primary,
                    crate::workspace_view::PrimaryAction::RecoverOwner
                        | crate::workspace_view::PrimaryAction::RecoverWrites
                        | crate::workspace_view::PrimaryAction::Observe
                )
            })
    }
    pub(super) fn set_message_mode(&mut self, mode: Mode) {
        if self.compose.mode != mode {
            self.compose.mode = mode;
            self.sync_draft();
        }
        self.compose.explicit = true;
    }
    pub(super) fn choose_recipient(&mut self) {
        let mode = match self.compose.mode {
            Mode::Step if self.manager_enabled => Mode::Conversation,
            Mode::Step => Mode::Manager,
            Mode::Conversation => Mode::Manager,
            Mode::Manager | Mode::Command if self.can_resume_message() => Mode::Step,
            _ if self.manager_enabled => Mode::Conversation,
            _ => Mode::Manager,
        };
        self.set_message_mode(mode);
        self.shell.actions_focus = false;
        self.focus = Focus::Compose;
    }
    pub(super) fn message_limit(&self) -> usize {
        if matches!(self.compose.mode, Mode::Manager | Mode::Conversation) {
            crate::manager::MESSAGE_BYTES
        } else {
            8192
        }
    }
    pub(super) fn send_message(
        &mut self,
        root: &Path,
        application: &dyn crate::application::Application,
    ) {
        self.sync_draft();
        if self.composer.trim().is_empty() {
            self.notice = "Enter a message first; nothing sent.".into();
            return;
        }
        if let Some(selected) = self
            .session()
            .filter(|_| matches!(self.compose.mode, Mode::Command))
        {
            match Self::read_session(application, &crate::application::Target::from(selected)) {
                Ok(current) if current.active_branch == selected.active_branch => {}
                Ok(_) => {
                    self.notice = "Target changed. Review the session/branch/step before sending; draft retained.".into();
                    return;
                }
                Err(e) => {
                    self.notice = format!("Target unavailable: {e:#}. Draft retained.");
                    return;
                }
            }
        }
        match self.compose.mode {
            Mode::Manager | Mode::Conversation => self.start_manager(
                application,
                self.composer.clone(),
                self.compose.mode == Mode::Conversation,
            ),
            Mode::Reviewer => self.submit_child_message(application),
            Mode::Command => {
                if !self.composer.starts_with('/') {
                    self.notice =
                        "Commands begin with /. Choose a message recipient to send ordinary text."
                            .into();
                    return;
                }
                self.submit(root, application)
            }
            Mode::Step => {
                self.resume_instruction(application, self.composer.clone());
            }
        }
    }
    pub(super) fn submit_child_message(
        &mut self,
        application: &dyn crate::application::Application,
    ) {
        use crate::application::{Command, ConversationTarget, Submission, Target};
        let saved = (|| -> Result<_> {
            let selected = self.session().context("No selected session")?;
            if self.compose.scope.0.as_deref() != Some(selected.id.as_str())
                || self.compose.scope.1.as_deref() != Some(selected.active_branch.as_str())
            {
                bail!("Child message scope changed");
            }
            let child = self
                .compose
                .reviewer_targets
                .get(&self.compose.scope)
                .context("Choose Guide or Reply for a child first")?
                .clone();
            let target = Target::from(selected);
            let result = application.submit(Command::ChildMessage {
                target: target.clone(),
                child: ConversationTarget::from(&child),
                text: self.composer.clone(),
            })?;
            Ok((target, child, result))
        })();
        match saved {
            Err(error) => {
                self.notice = format!("Message not saved: {error:#}. Draft retained; refresh children and select Guide or Reply again.");
            }
            Ok((target, child, result)) => {
                let Submission::Saved { continuation } = result else {
                    self.notice = "Unexpected child-message outcome; saved state is uncertain. Inspect before retrying; draft retained.".into();
                    return;
                };
                self.composer.clear();
                self.focus = self.main_focus();
                if child.question.is_none() {
                    self.notice = "Reviewer guidance queued. An in-flight request is unchanged; explicitly continue the reviewer after it pauses. Siblings continue.".into();
                    return;
                }
                self.notice = "Reply saved verbatim. Continue the selected child after any active worker stops.".into();
                if self.runner.is_none() {
                    if let Some(continuation) = continuation {
                        match application
                            .submit(Command::ContinueReviewer {
                                target,
                                checkpoint: continuation.checkpoint,
                                job: continuation.job,
                            })
                            .and_then(Submission::into_worker)
                        {
                            Ok(runner) => {
                                self.runner = Some(runner);
                                self.clear_diagnostic();
                                self.result_open = false;
                                self.notice = "Reply saved; validating and continuing the selected child. Tool permissions remain separate.".into();
                            }
                            Err(error) => {
                                self.notice = format!("Reply saved; continuation did not start: {error:#}. Inspect current state before continuing.");
                            }
                        }
                    }
                }
            }
        }
    }

    pub(super) fn resume_instruction(
        &mut self,
        application: &dyn crate::application::Application,
        instruction: String,
    ) {
        self.submit_step_resume(application, instruction);
    }
    pub(super) fn submit_step_resume(
        &mut self,
        application: &dyn crate::application::Application,
        instruction: String,
    ) {
        use crate::application::{Command, Target};
        let result = (|| -> Result<_> {
            if self.runner.is_some() {
                bail!("A workflow worker is already active; this draft was not sent.")
            }
            let selected = self.session().context("Choose a session first")?;
            application
                .submit(Command::ResumeStep {
                    target: Target::from(selected),
                    step: selected.current_step.clone(),
                    instruction: instruction.clone(),
                })?
                .into_worker()
        })();
        match result {
            Ok(worker) => {
                self.compose.last_instruction = Some((self.compose.scope.clone(), instruction));
                self.runner = Some(worker);
                self.composer.clear();
                self.focus = self.main_focus();
                self.notice =
                    "Starting step with your instructions. Approvals remain separate.".into();
            }
            Err(error) => self.notice = format!("Not sent: {error:#}. Draft retained."),
        }
    }
    pub(super) fn restore_instruction(&mut self) {
        if let Some((scope, text)) = &self.compose.last_instruction {
            if *scope != self.compose.scope {
                self.notice =
                    "Last instruction belongs to another session, branch or recipient.".into();
                return;
            }
            if !self.composer.is_empty() {
                self.notice =
                    "Current draft retained; clear it before restoring the previous instruction."
                        .into();
                return;
            }
            self.composer = text.clone();
            self.focus_composer();
            self.notice = "Previous instructions restored for review; nothing resent.".into();
        }
    }
    pub(super) fn remember_creation(&mut self) {
        if let Some(form) = &self.new_session {
            if let Some(goal) = &form.goal {
                self.compose.creation_goal = goal.clone();
            }
            if let Some(choice) = form.workflows.get(form.cursor) {
                self.compose.creation_workflow = choice.id.clone();
            }
        }
    }
    pub(super) fn new_form(
        &mut self,
        application: &dyn crate::application::Application,
    ) -> Result<()> {
        let mut form = super::creation::Form {
            workflows: application.workflows()?,
            ..Default::default()
        };
        if let Some(index) = form
            .workflows
            .iter()
            .position(|w| w.id == self.compose.creation_workflow)
        {
            form.cursor = index;
            if !self.compose.creation_goal.is_empty() {
                form.goal = Some(self.compose.creation_goal.clone());
            }
        }
        self.new_session = Some(form);
        self.shell.actions_focus = false;
        Ok(())
    }
}
pub(super) fn draw_composer(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    if area.height == 0 {
        return;
    }
    if app.compose.code.is_some() {
        draw_code_picker(frame, app, area);
        return;
    }
    if app.conversing_with_child() {
        draw_child_reply(frame, app, area);
        return;
    }
    let title = match app.compose.mode {
        Mode::Step => "Resume step with instructions",
        Mode::Manager | Mode::Conversation if app.manager_job.is_some() => {
            "Manager answering · draft retained"
        }
        Mode::Manager | Mode::Conversation
            if app.compose.clarification.contains_key(&app.compose.scope) =>
        {
            "Reply to manager clarification"
        }
        Mode::Manager => "Ask manager",
        Mode::Conversation => "Conversation",
        Mode::Command => "Commands",
        Mode::Reviewer if app.replying_to_child() => "Reply to selected child",
        Mode::Reviewer => "Guide selected reviewer",
    };
    let description = match app.compose.mode {
        Mode::Step if !app.can_resume_message() => {
            "Step delivery is unavailable; recover/restart or choose the manager."
        }
        Mode::Step => "Send & resume starts this step; tool approvals remain separate.",
        Mode::Conversation => {
            "Manager answers or delivers your original to a step; restarts require confirmation."
        }
        Mode::Manager => {
            "Read-only answer or route proposal; no workflow instruction is delivered."
        }
        Mode::Reviewer if app.replying_to_child() => "Literal reply to the selected saved question. An idle child resumes; tool permissions stay separate.",
        Mode::Reviewer => "Queued for one reviewer; in-flight work finishes, then pauses for explicit continuation.",
        Mode::Command => {
            "Explicit slash commands. Message modes treat slash-prefixed text literally."
        }
    };
    let block = Block::default()
        .padding(ratatui::widgets::Padding::horizontal(1))
        .style(Style::default().bg(theme::PANEL));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(if area.height >= 8 { 1 } else { 0 }),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .split(inner);
    frame.render_widget(
        Paragraph::new(title).style(Style::default().add_modifier(Modifier::BOLD)),
        rows[0],
    );
    let recipient = match app.compose.mode {
        Mode::Step => "workflow step",
        Mode::Manager => "manager (read-only)",
        Mode::Conversation => "manager → workflow routing",
        Mode::Command => "Greenlight controls",
        Mode::Reviewer => app
            .compose
            .reviewer_targets
            .get(&app.compose.scope)
            .map(|target| target.job.as_str())
            .unwrap_or("Choose a reviewer"),
    };
    let target = app
        .session()
        .map(|s| format!("To: {recipient} · {} / {}", s.workflow, s.current_step))
        .unwrap_or_else(|| "No selected session; choose one before sending.".into());
    frame.render_widget(
        Paragraph::new(super::view::fit(&target, rows[1].width as usize))
            .style(Style::default().fg(theme::MUTED)),
        rows[1],
    );
    frame.render_widget(
        Paragraph::new(super::view::fit(description, rows[2].width as usize))
            .style(Style::default().fg(theme::MUTED)),
        rows[2],
    );
    app.composer_editor.draw(
        frame,
        &app.composer,
        "Type here…",
        rows[3],
        app.composer_active() && !app.shell.actions_focus,
    );
    frame.render_widget(
        Paragraph::new(super::view::fit(
            "Enter sends · Alt+Enter newline · Esc keeps draft",
            rows[4].width as usize,
        ))
        .style(Style::default().fg(theme::MUTED)),
        rows[4],
    );
}
/// Shared full question reader; the original body remains the copy/export source.
pub(super) fn draw_child_question(
    frame: &mut Frame,
    app: &App,
    area: ratatui::layout::Rect,
    child: &str,
    question: &crate::child_agent::Question,
    status: &str,
) {
    let history = app.composer_active()
        && app.compose.show_history
        && app
            .compose
            .chat
            .as_ref()
            .is_some_and(|(id, _)| id == &question.id);
    reader::draw_document(
        frame,
        app,
        reader::Document {
            tag: format!(
                "{}:{}",
                if app.composer_active()
                    && app.compose.show_history
                    && app
                        .compose
                        .chat
                        .as_ref()
                        .is_some_and(|(id, _)| id == &question.id)
                {
                    "chat"
                } else {
                    "child-question"
                },
                question.id
            ),
            source: if app.composer_active() && app.compose.show_history {
                app.compose
                    .chat
                    .as_ref()
                    .filter(|(id, _)| id == &question.id)
                    .map(|(_, body)| body.as_str())
                    .unwrap_or(&question.text)
            } else {
                &question.text
            },
            markdown: true,
            headers: if history {
                Vec::new()
            } else if app.composer_active() {
                vec![Line::styled(
                    format!("[A] Assistant · {} agent", super::safe_display(child)),
                    Style::default()
                        .fg(theme::TEXT)
                        .add_modifier(Modifier::BOLD),
                )]
            } else {
                vec![
                    Line::styled(
                        format!("[A] Assistant · {}", super::safe_display(child)),
                        Style::default()
                            .fg(theme::TEXT)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Line::styled(status.to_owned(), Style::default().fg(theme::ATTENTION)),
                    Line::default(),
                ]
            },
        },
        Block::default()
            .borders(Borders::ALL)
            .border_type(ratatui::widgets::BorderType::Rounded)
            .border_style(Style::default().fg(theme::BORDER))
            .title(if history {
                " Conversation history · PgUp/PgDn scroll "
            } else {
                " Question · PgUp/PgDn scroll "
            }),
        area,
    );
}
pub(super) fn draw_code_picker(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    if let Some(picker) = &app.compose.code {
        let rows = Layout::vertical([
            Constraint::Length(2),
            Constraint::Length((picker.blocks.len() as u16).min(5)),
            Constraint::Min(1),
        ])
        .split(area);
        frame.render_widget(
            Paragraph::new(
                "Copy code · ↑/↓ chooses the exact marked block\nCopying/saving never executes it.",
            ),
            rows[0],
        );
        let items = picker
            .blocks
            .iter()
            .enumerate()
            .map(|(i, b)| {
                ListItem::new(format!(
                    "{} · {}",
                    i + 1,
                    super::view::fit(
                        b.lines().next().unwrap_or(""),
                        area.width.saturating_sub(6) as usize
                    )
                ))
            })
            .collect::<Vec<_>>();
        let mut state = ListState::default().with_selected(Some(picker.index));
        frame.render_stateful_widget(
            List::new(items)
                .highlight_symbol("› ")
                .highlight_style(Style::default().fg(theme::FOCUS)),
            rows[1],
            &mut state,
        );
        let offset = state.offset();
        for row in 0..rows[1].height as usize {
            let index = offset + row;
            if index < picker.blocks.len() {
                app.shell.hit(
                    ratatui::layout::Rect::new(rows[1].x, rows[1].y + row as u16, rows[1].width, 1),
                    shell::Action::CodeRow(index),
                );
            }
        }
        let text = picker
            .blocks
            .get(picker.index)
            .map(|s| s.as_str())
            .unwrap_or("");
        reader::draw_document(
            frame,
            app,
            reader::Document {
                tag: format!("code-picker:{}", picker.index),
                source: text,
                markdown: false,
                headers: Vec::new(),
            },
            Block::bordered().title(" Exact code / command text "),
            rows[2],
        );
    }
}
fn draw_child_reply(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let Some(target) = app.compose.reviewer_targets.get(&app.compose.scope) else {
        return;
    };
    let question = target.question.as_ref();
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length((area.height / 3).clamp(3, 10)),
        Constraint::Length(if app.viewport.1 < 18 { 0 } else { 1 }),
    ])
    .split(area);
    let controls = app.chat_header_actions();
    let controls_width = controls
        .iter()
        .map(|action| action.label().len() as u16 + 2)
        .sum::<u16>()
        .min(area.width);
    let heading =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(controls_width)]).split(rows[0]);
    frame.render_widget(
        Paragraph::new(if app.replying_to_child() {
            "Reply to this agent"
        } else {
            "Send guidance to this agent"
        })
        .style(Style::default().fg(theme::MUTED)),
        heading[0],
    );
    let tools = Layout::horizontal(
        controls
            .iter()
            .map(|_| Constraint::Ratio(1, controls.len() as u32)),
    )
    .split(heading[1]);
    for (index, action) in app.chat_header_actions().into_iter().enumerate() {
        shell::button(
            frame,
            app,
            tools[index],
            action,
            app.shell.actions_focus && app.shell.action_index == app.footer_actions().len() + index,
        );
    }
    if let Some(question) = question {
        draw_child_question(
            frame,
            app,
            rows[1],
            &target.job,
            question,
            "Answering this agent's captured question",
        );
    } else if let Some((key, text)) = &app.compose.chat {
        reader::draw_document(
            frame,
            app,
            reader::Document {
                tag: format!("chat:{key}"),
                source: text,
                markdown: true,
                headers: Vec::new(),
            },
            Block::bordered()
                .border_type(ratatui::widgets::BorderType::Rounded)
                .title(" Conversation · PgUp/PgDn scroll "),
            rows[1],
        );
    }
    let draft = Block::default()
        .borders(Borders::ALL)
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(if app.shell.actions_focus {
            theme::BORDER
        } else {
            theme::FOCUS
        }))
        .title(Line::styled(
            " [U] You · Draft ",
            Style::default().fg(theme::USER),
        ));
    let input = draft.inner(rows[2]);
    frame.render_widget(draft, rows[2]);
    app.composer_editor.draw(
        frame,
        &app.composer,
        "Type your reply…",
        input,
        app.composer_active() && !app.shell.actions_focus,
    );
    frame.render_widget(
        Paragraph::new("Enter sends · Alt+Enter newline · PgUp/PgDn question · Esc keeps draft")
            .style(Style::default().fg(theme::MUTED)),
        rows[3],
    );
}
pub(super) fn draw_creation(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let Some(form) = &app.new_session else { return };
    let inner = ratatui::layout::Rect::new(
        area.x + 1,
        area.y,
        area.width.saturating_sub(2),
        area.height,
    );
    if let Some(goal) = &form.goal {
        let rows = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(2),
            Constraint::Min(2),
            Constraint::Length(2),
        ])
        .split(inner);
        frame.render_widget(
            Paragraph::new("New session · Describe the goal")
                .style(Style::default().add_modifier(Modifier::BOLD)),
            rows[0],
        );
        let title = form
            .workflows
            .get(form.cursor)
            .map(|w| w.title.as_str())
            .unwrap_or("Workflow unavailable");
        frame.render_widget(
            Paragraph::new(super::view::fit(
                &format!("Workflow: {title}"),
                rows[1].width as usize,
            ))
            .style(Style::default().fg(theme::MUTED)),
            rows[1],
        );
        frame.render_widget(
            Block::default().style(Style::default().bg(theme::PANEL)),
            rows[2],
        );
        let edit = ratatui::layout::Rect::new(
            rows[2].x + 1,
            rows[2].y,
            rows[2].width.saturating_sub(2),
            rows[2].height,
        );
        app.goal_editor.draw(
            frame,
            goal,
            "What should this workflow achieve?",
            edit,
            !app.help && !app.shell.actions_focus,
        );
        frame.render_widget(Paragraph::new(form.error.as_deref().unwrap_or("Start creates a session and launches its first step.\nEnter starts · Alt+Enter newline · Back changes workflow")).style(Style::default().fg(if form.error.is_some(){theme::ERROR}else{theme::MUTED})).wrap(Wrap{trim:false}),rows[3]);
    } else {
        let rows = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(1),
            Constraint::Length(3),
        ])
        .split(inner);
        frame.render_widget(
            Paragraph::new("New session · Choose workflow")
                .style(Style::default().add_modifier(Modifier::BOLD)),
            rows[0],
        );
        let items = form.workflows.iter().map(|w| {
            ListItem::new(vec![
                Line::from(w.title.clone()),
                Line::styled(
                    if w.error.is_some() {
                        if w.child_only {
                            "Reusable child definition · choose its parent".into()
                        } else {
                            "Unavailable · inspect configuration".into()
                        }
                    } else {
                        w.summary.clone()
                    },
                    Style::default().fg(if w.error.is_some() {
                        theme::ERROR
                    } else {
                        theme::MUTED
                    }),
                ),
            ])
        });
        let mut state = ListState::default();
        if !form.workflows.is_empty() {
            state.select(Some(form.cursor));
        }
        frame.render_stateful_widget(
            List::new(items)
                .highlight_symbol("▸ ")
                .highlight_style(Style::default().bg(theme::PANEL)),
            rows[1],
            &mut state,
        );
        for index in state.offset()..form.workflows.len() {
            let y = rows[1].y + ((index - state.offset()) * 2) as u16;
            if y >= rows[1].bottom() {
                break;
            }
            app.shell.hit(
                ratatui::layout::Rect::new(
                    rows[1].x,
                    y,
                    rows[1].width,
                    2.min(rows[1].bottom() - y),
                ),
                shell::Action::Workflow(index),
            );
        }
        let hint = form
            .error
            .as_deref()
            .unwrap_or(if form.workflows.is_empty() {
                "No workflows found. Check this project's workflow configuration."
            } else {
                "Select a workflow, then Continue. Nothing starts while browsing."
            });
        frame.render_widget(
            Paragraph::new(safe_display(hint))
                .style(Style::default().fg(if form.error.is_some() {
                    theme::ERROR
                } else {
                    theme::MUTED
                }))
                .wrap(Wrap { trim: false }),
            rows[2],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        io::{Read, Write},
        net::TcpListener,
    };
    fn setup() -> (tempfile::TempDir, Store, Session, App) {
        let root = tempfile::tempdir().unwrap();
        crate::project::init(root.path()).unwrap();
        let folder = root.path().join(".greenlight/workflows/demo");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("workflow.yaml"),
            "id: demo\ntitle: Local fixture\nstart: work\nsteps: [work]\n",
        )
        .unwrap();
        fs::write(
            folder.join("work.md"),
            "---\nid: work\nverification:\n  type: none\n---\nWork on the local fixture.\n",
        )
        .unwrap();
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "Fixture goal", "work").unwrap();
        let mut app = App::new(Some(&session.id));
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        (root, store, session, app)
    }
    fn server(root: &Path) -> (std::thread::JoinHandle<()>, String) {
        server_replies(root, "answer", 1)
    }
    fn server_replies(
        root: &Path,
        action: &'static str,
        requests: usize,
    ) -> (std::thread::JoinHandle<()>, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let env = format!("GREENLIGHT_COMPOSE_TEST_{}", uuid::Uuid::new_v4().simple());
        std::env::set_var(&env, "local-fixture");
        fs::write(root.join(".greenlight/config.yaml"),format!("provider:\n  model: fixture\n  base_url: http://{address}/v1\n  api_key_env: {env}\nmanager:\n  enabled: true\n")).unwrap();
        let handle = std::thread::spawn(move || {
            for _ in 0..requests {
                let deadline = Instant::now() + Duration::from_secs(5);
                let mut socket = loop {
                    match listener.accept() {
                        Ok((s, _)) => break s,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(Instant::now() < deadline, "No local request received");
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(e) => panic!("{e}"),
                    }
                };
                socket
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut bytes = Vec::new();
                let mut buf = [0; 2048];
                let request: serde_json::Value = loop {
                    let n = socket.read(&mut buf).unwrap();
                    assert!(n > 0);
                    bytes.extend_from_slice(&buf[..n]);
                    if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&bytes[..end]).to_lowercase();
                        let length = head
                            .lines()
                            .find_map(|l| {
                                l.strip_prefix("content-length:")
                                    .and_then(|n| n.trim().parse::<usize>().ok())
                            })
                            .unwrap();
                        if bytes.len() >= end + 4 + length {
                            break serde_json::from_slice(&bytes[end + 4..end + 4 + length])
                                .unwrap();
                        }
                    }
                };
                let input = request["messages"][1]["content"]
                    .as_str()
                    .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok());
                let content = if request["messages"][0]["content"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("Summarize the supplied"))
                {
                    serde_json::json!({"text":"Recorded progress remains unverified.","citations":["workflow:demo"]}).to_string()
                } else if let Some(input) = input.filter(|v| v.get("message_id").is_some()) {
                    let mut reply = serde_json::json!({"schema_version":1,"message_id":input["message_id"],"snapshot_id":input["evidence"]["snapshot_id"],"action":action,"content":"Fixture manager reply.","citations":["workflow:demo"]});
                    if action == "forward" {
                        reply["step_id"] = serde_json::json!("work");
                    }
                    reply.to_string()
                } else {
                    "action: finish\nsummary: Local step complete".into()
                };
                let body=serde_json::json!({"choices":[{"message":{"content":content}}],"usage":{"prompt_tokens":12,"completion_tokens":8,"prompt_tokens_details":{"cached_tokens":0}}}).to_string();
                write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }
        });
        (handle, env)
    }
    fn wait(app: &mut App, application: &dyn crate::application::Application) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.runner.is_some() || app.manager_job.is_some() {
            app.tick(application);
            assert!(Instant::now() < deadline, "{}", app.notice);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    fn explicit_step_bypasses_manager_and_slash_prefixed_logs_are_verbatim() {
        let (root, store, session, mut app) = setup();
        let (http, env) = server(root.path());
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        assert!(app.manager_enabled);
        app.set_message_mode(Mode::Step);
        app.focus_composer();
        let instruction = "  /recover\nThese are literal logs, not a command.  \n";
        app.composer = instruction.into();
        app.send_message(
            root.path(),
            &crate::application::LiveApplication::new(&store),
        );
        assert!(app.runner.is_some());
        assert!(app.manager_job.is_none());
        wait(&mut app, &crate::application::LiveApplication::new(&store));
        http.join().unwrap();
        std::env::remove_var(env);
        let session = store.session(&session.id).unwrap();
        assert_eq!(session.status, "completed");
        let history = store.history(&session).unwrap();
        assert!(history
            .iter()
            .any(|e| e.2 == "user.instruction" && e.3 == instruction));
        assert!(!history
            .iter()
            .any(|e| e.2 == "manager.message" || e.2 == "runner.recovered"));
    }
    #[test]
    fn manager_question_is_literal_and_does_not_resume_workflow() {
        let (root, store, session, mut app) = setup();
        let (http, env) = server(root.path());
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        app.set_message_mode(Mode::Manager);
        app.focus_composer();
        app.composer = "/resume\nExplain these logs; don't execute them.".into();
        let original = app.composer.clone();
        app.send_message(
            root.path(),
            &crate::application::LiveApplication::new(&store),
        );
        assert!(app.manager_job.is_some());
        assert!(app.runner.is_none());
        wait(&mut app, &crate::application::LiveApplication::new(&store));
        http.join().unwrap();
        std::env::remove_var(env);
        assert_eq!(store.session(&session.id).unwrap().status, "ready");
        let history = store.history(&session).unwrap();
        assert!(history.iter().any(|e| e.2 == "manager.result"));
        assert!(history.iter().any(|e| e.2 == "manager.message"
            && serde_json::from_str::<serde_json::Value>(&e.3).unwrap()["text"] == original));
        assert!(!history.iter().any(|e| e.2 == "runner.started"));
    }
    #[test]
    fn drafts_are_separate_by_recipient_and_branch() {
        let (root, store, mut session, mut app) = setup();
        let original_branch = session.active_branch.clone();
        app.set_message_mode(Mode::Step);
        app.composer = "Step instructions".into();
        app.set_message_mode(Mode::Manager);
        assert!(app.composer.is_empty());
        app.composer = "Manager question".into();
        app.set_message_mode(Mode::Step);
        assert_eq!(app.composer, "Step instructions");
        let event = store.history(&session).unwrap()[0].0;
        store.fork(&mut session, event, "work").unwrap();
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        assert!(app.composer.is_empty());
        app.composer = "Other branch".into();
        store
            .switch_branch(&mut session, &original_branch, "work")
            .unwrap();
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        assert_eq!(app.composer, "Step instructions");
        app.set_message_mode(Mode::Manager);
        assert_eq!(app.composer, "Manager question");
        assert!(store
            .history(&session)
            .unwrap()
            .iter()
            .all(|e| e.2 != "manager.message"));
        drop(root);
    }
    #[test]
    fn failed_preflight_preserves_draft_and_stale_target_cannot_receive_it() {
        let (root, store, mut session, mut app) = setup();
        app.set_message_mode(Mode::Step);
        app.composer = "Keep my instructions".into();
        let event = store.history(&session).unwrap()[0].0;
        store.fork(&mut session, event, "work").unwrap();
        app.send_message(
            root.path(),
            &crate::application::LiveApplication::new(&store),
        );
        assert!(app.notice.contains("Target changed"));
        assert_eq!(app.composer, "Keep my instructions");
        assert!(app.runner.is_none());
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        app.set_message_mode(Mode::Step);
        app.composer = "Never overwrite".into();
        let owner = store.claim_execution(&session.id, None).unwrap();
        app.send_message(
            root.path(),
            &crate::application::LiveApplication::new(&store),
        );
        assert!(app.runner.is_none());
        assert_eq!(app.composer, "Never overwrite");
        drop(owner);
    }
    #[test]
    fn editor_tab_reaches_recipient_and_help_without_submitting() {
        let (root, store, _session, mut app) = setup();
        app.set_message_mode(Mode::Step);
        app.focus_composer();
        app.composer = "Unsent log".into();
        app.on_key(
            KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE),
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert_eq!(app.composer, "Unsent logh");
        app.on_key(
            KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE),
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert!(app.shell.actions_focus);
        assert!(app.runner.is_none());
        let actions = app.shell_actions();
        let help = actions
            .iter()
            .position(|a| *a == shell::Action::Help)
            .unwrap();
        for _ in 0..help {
            app.on_key(
                KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE),
                root.path(),
                &crate::application::LiveApplication::new(&store),
            )
            .unwrap();
        }
        app.on_key(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert!(app.help);
        app.on_key(
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert_eq!(app.focus, Focus::Compose);
        assert_eq!(app.composer, "Unsent logh");
        app.activate(
            shell::Action::Recipient,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert_eq!(app.compose.mode, Mode::Manager);
        assert!(app.composer.is_empty());
        assert!(app.runner.is_none());
        assert!(app.manager_job.is_none());
    }
    #[test]
    fn creation_back_cancel_and_reopen_keep_goal_without_creating_session() {
        let root = tempfile::tempdir().unwrap();
        crate::project::init(root.path()).unwrap();
        let store = Store::open(root.path()).unwrap();
        let mut app = App::new(None);
        app.new_form(&crate::application::LiveApplication::new(&store))
            .unwrap();
        app.on_key(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        app.new_session.as_mut().unwrap().goal = Some("Retained creation goal".into());
        app.activate(
            shell::Action::BackWorkflow,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert!(app.new_session.as_ref().unwrap().goal.is_none());
        app.activate(
            shell::Action::Continue,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert_eq!(
            app.new_session.as_ref().unwrap().goal.as_deref(),
            Some("Retained creation goal")
        );
        app.activate(
            shell::Action::Cancel,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert!(app.new_session.is_none());
        assert!(store.list().unwrap().is_empty());
        app.new_form(&crate::application::LiveApplication::new(&store))
            .unwrap();
        assert_eq!(
            app.new_session.as_ref().unwrap().goal.as_deref(),
            Some("Retained creation goal")
        );
        app.new_session.as_mut().unwrap().goal = Some("  ".into());
        app.activate(
            shell::Action::StartWorkflow,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert!(app.new_session.as_ref().unwrap().error.is_some());
        assert!(store.list().unwrap().is_empty());
        app.activate(
            shell::Action::ClearGoal,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        app.activate(
            shell::Action::Cancel,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        app.new_form(&crate::application::LiveApplication::new(&store))
            .unwrap();
        assert!(app.new_session.as_ref().unwrap().goal.is_none());
    }
    #[test]
    fn default_conversation_answers_without_starting_a_worker() {
        let (root, store, session, mut app) = setup();
        let (http, env) = server(root.path());
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        app.focus_composer();
        assert_eq!(app.compose.mode, Mode::Conversation);
        app.composer = "  Where are we? — é\n ".into();
        app.send_message(
            root.path(),
            &crate::application::LiveApplication::new(&store),
        );
        wait(&mut app, &crate::application::LiveApplication::new(&store));
        http.join().unwrap();
        std::env::remove_var(env);
        assert_eq!(store.session(&session.id).unwrap().status, "ready");
        assert!(store.manager_routes(&session).unwrap().is_empty());
        assert!(app.inspector_open);
        assert_eq!(app.event().unwrap().kind, "manager.result");
    }
    #[test]
    fn default_conversation_delivers_a_forward_but_explicit_question_does_not() {
        for automatic in [false, true] {
            let (root, store, session, mut app) = setup();
            let (http, env) = server_replies(root.path(), "forward", if automatic { 2 } else { 1 });
            app.refresh(&crate::application::LiveApplication::new(&store))
                .unwrap();
            if !automatic {
                app.set_message_mode(Mode::Manager);
            }
            app.focus_composer();
            let original = "  Try threads — déjà\nKeep spacing.  ";
            app.composer = original.into();
            app.send_message(
                root.path(),
                &crate::application::LiveApplication::new(&store),
            );
            wait(&mut app, &crate::application::LiveApplication::new(&store));
            http.join().unwrap();
            std::env::remove_var(env);
            let state = store.session(&session.id).unwrap();
            let routes = store.manager_routes(&state).unwrap();
            if automatic {
                assert_eq!(state.status, "completed", "{}", app.notice);
                assert_eq!(routes.len(), 1);
                assert_eq!(routes[0].original, original);
                assert_eq!(routes[0].state, "included_in_request");
                assert_eq!(store.attempts(&state).unwrap().len(), 1);
            } else {
                assert_eq!(state.status, "ready");
                assert!(routes.is_empty());
            }
        }
    }
    #[test]
    fn default_clarification_reply_preserves_the_original_and_can_route() {
        let (root, store, session, mut app) = setup();
        let (http, env) = server_replies(root.path(), "clarify", 1);
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        app.focus_composer();
        let original = "Optimize this — é\n ";
        app.composer = original.into();
        app.send_message(
            root.path(),
            &crate::application::LiveApplication::new(&store),
        );
        wait(&mut app, &crate::application::LiveApplication::new(&store));
        http.join().unwrap();
        std::env::remove_var(env);
        assert!(app
            .footer_actions()
            .contains(&shell::Action::ReplyClarification));
        app.activate(
            shell::Action::ReplyClarification,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert_eq!(app.compose.mode, Mode::Conversation);
        let (http, env) = server_replies(root.path(), "forward", 2);
        app.composer = "Use threads".into();
        app.send_message(
            root.path(),
            &crate::application::LiveApplication::new(&store),
        );
        wait(&mut app, &crate::application::LiveApplication::new(&store));
        http.join().unwrap();
        std::env::remove_var(env);
        let routes = store
            .manager_routes(&store.session(&session.id).unwrap())
            .unwrap();
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].original, "Use threads");
        assert_eq!(routes[0].clarification_thread[0]["text"], original);
        assert_eq!(routes[0].state, "included_in_request");
    }
    #[test]
    fn disabling_default_manager_keeps_the_step_recipient_and_explicit_modes_available() {
        let (_root, _store, _session, mut app) = setup();
        assert!(!app.manager_enabled);
        app.focus_composer();
        assert_eq!(app.compose.mode, Mode::Step);
        app.set_message_mode(Mode::Manager);
        app.focus_composer();
        assert_eq!(app.compose.mode, Mode::Manager);
        assert!(app.runner.is_none());
        assert!(app.manager_job.is_none());
    }
    #[test]
    fn optional_summary_runs_beside_an_owner_and_does_not_dismiss_its_approval() {
        let (root, store, session, mut app) = setup();
        let (http, env) = server(root.path());
        let owner = store.claim_execution(&session.id, None).unwrap();
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        app.approval = Some(ApprovalPrompt {
            origin: None,
            live: Default::default(),
            request_id: uuid::Uuid::new_v4(),
            review: None,
            command: None,
            content: "Existing human gate".into(),
            mode: ApprovalMode::Human,
        });
        app.start_summary(&crate::application::LiveApplication::new(&store))
            .unwrap();
        assert!(app.summary_running());
        assert!(app.runner.is_none());
        assert!(app.more_actions().contains(&shell::Action::CancelSummary));
        wait(&mut app, &crate::application::LiveApplication::new(&store));
        http.join().unwrap();
        std::env::remove_var(env);
        assert!(app.approval.is_some());
        assert!(app.context_detail.is_none());
        assert_eq!(store.session(&session.id).unwrap().status, "running");
        assert!(store
            .latest_summary(&store.session(&session.id).unwrap())
            .unwrap()
            .is_some());
        assert_eq!(
            store
                .usage_report(&session, crate::usage::Scope::Session)
                .unwrap()
                .calls
                .len(),
            1
        );
        app.approval = None;
        app.activate(
            shell::Action::LatestSummary,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert!(app
            .context_detail
            .as_ref()
            .unwrap()
            .contains("Model-authored summary"));
        store.finish_execution(&session.id, &owner, None).unwrap();
    }
    #[test]
    fn child_reply_composer_uses_exact_question_preserves_stale_draft_and_never_routes_commands() {
        let (root, store, s, mut app, _received, owner) = crate::tui::checkpoint::tests::fixture();
        let question_text = format!(
            "Run this command:\n\n```sh\npython3 -m unittest -v\n```\n\n{}\nLAST QUESTION LINE",
            (0..24)
                .map(|i| format!("Question context line {i:02}\n"))
                .collect::<String>()
        );
        let render = |app: &App, width, height| {
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| view::draw(frame, app)).unwrap();
            let buffer = terminal.backend().buffer();
            (0..height)
                .map(|y| {
                    (0..width)
                        .map(|x| buffer[(x, y)].symbol())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let attempt = store.active_attempt(&s, &s.current_step).unwrap().0;
        let job = crate::parallel_review::Job {
            provider_profile: None,
            id: "reader".into(),
            output: "report.md".into(),
            model: "fixture".into(),
            messages: vec![
                serde_json::json!({"role":"system","content":crate::child_agent::SYSTEM}),
                serde_json::json!({"role":"user","content":"original child context"}),
            ],
            report: None,
            agent: Some(crate::child_agent::State {
                question: Some(crate::child_agent::Question {
                    id: "question-one".into(),
                    text: question_text.clone(),
                }),
                ..Default::default()
            }),
        };
        let mut cp = crate::continuation::Checkpoint {
            schema_version: 9,
            id: "saved-question".into(),
            session: s.id.clone(),
            branch: s.active_branch.clone(),
            step: s.current_step.clone(),
            attempt: Some(attempt),
            purpose: crate::parallel_review::PURPOSE.into(),
            model: "fixture".into(),
            messages: vec![],
            interaction: None,
            frame: crate::continuation::Frame::ParallelReview {
                baseline: "synthetic".into(),
                jobs: vec![job],
            },
            checks: vec![],
            fingerprint: "synthetic".into(),
            cooldown_until: None,
        };
        store.save_continuation(&s, &cp).unwrap();
        // Questions are advertised while the owner is still live, but a human
        // decision owns input and cannot be bypassed by opening the notification.
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        assert_eq!(app.questions.pending.len(), 1);
        assert!(app.notice.contains("needs your answer"));
        app.activate(
            shell::Action::AnswerPending,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert!(!app.composer_active());
        assert!(app.approval.is_some());
        store.finish_execution(&s.id, &owner, None).unwrap();
        drop(owner);
        app.approval = None;
        let fake_worker = app.runner.take();
        let mut blocked = store.session(&s.id).unwrap();
        blocked.status = "blocked".into();
        store.save(&blocked).unwrap();
        store
            .event(
                &blocked,
                Some(&blocked.current_step),
                "step.blocked",
                crate::parallel_review::INPUT_PENDING,
            )
            .unwrap();
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        app.blocker_card = true;
        assert_eq!(
            app.attention.as_ref().unwrap().kind,
            attention::Kind::ChildInput
        );
        assert_eq!(app.questions.pending.len(), 1);
        assert!(app.footer_actions().contains(&shell::Action::AnswerPending));
        assert!(!app.footer_actions().contains(&shell::Action::RetrySaved));
        let notice = app.notice.clone();
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        assert_eq!(app.notice, notice); // No repeated notification or focus stealing.
        assert!(!app.composer_active());
        // Reproduce the user's attention/diagnostic More menu, then use its
        // displayed uppercase shortcut without a navigation/dispatch side effect.
        app.diagnostic = Some("Child input is pending".into());
        app.diagnostic_attention = true;
        app.shell.more = true;
        assert!(app.more_actions().contains(&shell::Action::Reviewers));
        for (kind, body) in [
            (
                "parallel.child-question",
                serde_json::json!({"job":"reader","attempt":cp.attempt,"question":{"id":"earlier","text":"Can you check the tests?"}}),
            ),
            (
                "parallel.child-answer",
                serde_json::json!({"job":"reader","attempt":cp.attempt,"message":"Earlier tests passed locally."}),
            ),
            (
                "parallel.child-question",
                serde_json::json!({"job":"sibling","attempt":cp.attempt,"question":{"id":"other","text":"SIBLING MUST NOT LEAK"}}),
            ),
            (
                "parallel.child-question",
                serde_json::json!({"job":"reader","attempt":cp.attempt,"question":{"id":"question-one","text":question_text}}),
            ),
        ] {
            store
                .event(
                    &blocked,
                    Some(&blocked.current_step),
                    kind,
                    &body.to_string(),
                )
                .unwrap();
        }
        let before = store.history(&blocked).unwrap().len();
        app.on_key(
            KeyEvent::new(KeyCode::Char('B'), KeyModifiers::NONE),
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert_eq!(app.details.page, Some(details::Page::Reviewers));
        assert!(app.diagnostic.is_none());
        assert!(!app.shell.more);
        assert!(app.runner.is_none());
        assert_eq!(store.history(&blocked).unwrap().len(), before);
        app.runner = fake_worker;
        assert!(app.details.actions().contains(&shell::Action::OpenReviewer));
        // A read-only question reader still exists for explicit evidence inspection.
        app.open_run_details(
            details::Page::ReviewerReport,
            &crate::application::LiveApplication::new(&store),
        );
        let reader = render(&app, 80, 24);
        assert!(reader.contains("[A] Assistant"));
        assert!(!reader.contains("Question ID:"));
        assert_eq!(app.export_snapshot().unwrap().text, question_text);
        app.back_run_details(&crate::application::LiveApplication::new(&store));
        app.activate(
            shell::Action::Inbox,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert_eq!(app.inbox.pending_count(), 1);
        assert!(app
            .inbox
            .item()
            .unwrap()
            .body
            .contains("python3 -m unittest"));
        for (w, h) in [(80, 24), (120, 40), (40, 14)] {
            crate::tui::presentation_tests::screen(&mut app, w, h, "inbox-question");
        }
        app.activate(
            shell::Action::InboxOpen,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert!(app.composer_active());
        assert!(app.diagnostic.is_none());
        app.close_surface(&crate::application::LiveApplication::new(&store))
            .unwrap();
        // Enter/click on an unanswered child goes directly to its reply modal.
        app.open_run_details(
            details::Page::Reviewers,
            &crate::application::LiveApplication::new(&store),
        );
        app.activate(
            shell::Action::OpenReviewer,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert!(app.replying_to_child());
        assert!(app
            .footer_actions()
            .contains(&shell::Action::SendChildReply));
        for (w, h) in [(80, 24), (120, 40), (40, 14)] {
            crate::tui::presentation_tests::screen(&mut app, w, h, "child-conversation");
        }
        let messages: Vec<ChatMessage> =
            serde_json::from_str(&app.compose.chat.as_ref().unwrap().1).unwrap();
        assert!(messages.iter().any(|m| m.user
            && m.text == "Earlier tests passed locally."
            && m.status.starts_with("Saved")));
        assert!(!messages
            .iter()
            .any(|m| m.text.contains("SIBLING MUST NOT LEAK")));
        app.activate(
            shell::Action::ChatHistory,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        for (w, h) in [(80, 24), (120, 40), (40, 14)] {
            crate::tui::presentation_tests::screen(&mut app, w, h, "child-message-history");
        }
        app.activate(
            shell::Action::ChatHistory,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        app.activate(
            shell::Action::CopyCode,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert_eq!(
            app.compose.code.as_ref().unwrap().blocks,
            vec!["python3 -m unittest -v\n"]
        );
        for (w, h) in [(80, 24), (120, 40), (40, 14)] {
            crate::tui::presentation_tests::screen(&mut app, w, h, "child-code-copy");
        }
        app.activate(
            shell::Action::CloseCode,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        app.composer = "Keep this unsent draft".into();
        let before_dismiss = store.history(&blocked).unwrap().len();
        // Help closes independently; it neither sends nor dismisses the reply.
        app.activate(
            shell::Action::Help,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        app.on_key(
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert!(!app.help);
        assert!(app.composer_active());
        app.shell.actions_focus = true;
        app.on_key(
            KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert!(!app.composer_active());
        assert_eq!(app.questions.pending.len(), 1);
        assert_eq!(app.composer, "Keep this unsent draft");
        assert_eq!(store.history(&blocked).unwrap().len(), before_dismiss);
        app.on_key(
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE),
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert!(app.composer_active());
        assert_eq!(app.composer, "Keep this unsent draft");
        app.composer = "  /restart is literal\nnext line\n".into();
        assert!(app.footer_actions().contains(&shell::Action::CopyQuestion));
        assert_eq!(app.export_snapshot().unwrap().text, question_text);
        let screen = render(&app, 80, 24);
        assert!(screen.contains("[A] Assistant"));
        assert!(screen.contains("[U] You · Draft"));
        assert!(screen.contains("Conversation · Esc postpones"));
        assert!(screen.contains("python3 -m unittest -v"));
        assert!(screen.contains("Copy question"));
        for _ in 0..8 {
            app.on_key(
                KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE),
                root.path(),
                &crate::application::LiveApplication::new(&store),
            )
            .unwrap();
            let _ = render(&app, 80, 24);
        }
        assert!(render(&app, 80, 24).contains("LAST QUESTION LINE"));
        app.detail_scroll = u16::MAX;
        assert!(render(&app, 40, 14).contains("LAST QUESTION LINE"));
        assert_eq!(app.composer, "  /restart is literal\nnext line\n");
        assert_eq!(app.export_snapshot().unwrap().text, question_text);
        if let Some(directory) = std::env::var_os("GREENLIGHT_TUI_SNAPSHOTS") {
            let path = PathBuf::from(directory);
            fs::create_dir_all(&path).unwrap();
            app.detail_scroll = 0;
            fs::write(path.join("child-reply-80x24.txt"), render(&app, 80, 24)).unwrap();
            fs::write(path.join("child-reply-120x40.txt"), render(&app, 120, 40)).unwrap();
        }
        app.send_message(
            root.path(),
            &crate::application::LiveApplication::new(&store),
        ); // Fake GUI runner prevents auto-dispatch.
        assert!(app.composer.is_empty());
        let s = store.session(&s.id).unwrap();
        let event = store
            .history(&s)
            .unwrap()
            .into_iter()
            .rev()
            .find(|e| e.2 == "parallel.child-answer")
            .unwrap();
        let body: serde_json::Value = serde_json::from_str(&event.3).unwrap();
        assert_eq!(body["message"], "  /restart is literal\nnext line\n");
        if let crate::continuation::Frame::ParallelReview { jobs, .. } = &mut cp.frame {
            jobs[0]
                .agent
                .as_mut()
                .unwrap()
                .question
                .as_mut()
                .unwrap()
                .id = "question-two".into();
        }
        cp.id = "new-question".into();
        store.save_continuation(&s, &cp).unwrap();
        app.composer = "Keep this draft".into();
        app.send_message(
            root.path(),
            &crate::application::LiveApplication::new(&store),
        );
        assert_eq!(app.composer, "Keep this draft");
        assert!(app.notice.contains("question changed"));
        assert_eq!(
            store
                .history(&s)
                .unwrap()
                .iter()
                .filter(|e| e.2 == "parallel.child-answer")
                .count(),
            2
        );
        assert!(!store
            .history(&s)
            .unwrap()
            .iter()
            .any(|e| e.2 == "user.instruction"));
        let captured = app.compose.reviewer_targets[&app.compose.scope]
            .question
            .as_ref()
            .unwrap()
            .id
            .clone();
        let previous_focus = app.focus;
        if let crate::continuation::Frame::ParallelReview { jobs, .. } = &mut cp.frame {
            let mut sibling = jobs[0].clone();
            sibling.id = "sibling".into();
            sibling.output = "sibling.md".into();
            sibling
                .agent
                .as_mut()
                .unwrap()
                .question
                .as_mut()
                .unwrap()
                .id = "sibling-question".into();
            jobs.push(sibling);
        }
        cp.id = "two-waiting-children".into();
        store.save_continuation(&s, &cp).unwrap();
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        assert_eq!(app.questions.pending.len(), 2);
        assert_eq!(app.focus, previous_focus);
        assert_eq!(app.composer, "Keep this draft");
        assert_eq!(
            app.compose.reviewer_targets[&app.compose.scope]
                .question
                .as_ref()
                .unwrap()
                .id,
            captured
        );
        store
            .answer_child_question(
                root.path(),
                &s,
                cp.attempt.as_deref().unwrap(),
                "reader",
                "question-two",
                "No additional checks",
            )
            .unwrap();
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        assert_eq!(app.questions.pending.len(), 1);
        assert_eq!(app.questions.pending[0].job, "sibling"); // A saved reply is not another unanswered question.
        store.close_continuation(&s, false).unwrap();
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        assert!(app.questions.pending.is_empty()); // Retained historical questions are not live notifications.
        app.requested_session = Some("missing-session".into());
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        assert!(app.questions.pending.is_empty());
    }
}

#[cfg(test)]
mod application_read_tests {
    use super::*;
    #[test]
    fn application_decisions_keep_drafts_and_distinguish_saved_from_continuation_failure() {
        use crate::application::{
            fixture::FakeApplication, ChildTarget, Command, ReviewerContinuation, Submission,
        };
        let session = Session {
            id: "fixture".into(),
            workflow: "review".into(),
            goal: "Review".into(),
            active_branch: "branch".into(),
            current_step: "review".into(),
            status: "blocked".into(),
        };
        let mut app = App::new(Some(&session.id));
        app.sessions = vec![session.clone()];
        app.compose.mode = Mode::Reviewer;
        app.compose.scope = (
            Some(session.id.clone()),
            Some(session.active_branch.clone()),
            Mode::Reviewer,
        );
        app.compose.reviewer_targets.insert(
            app.compose.scope.clone(),
            ChildTarget {
                checkpoint: "old-checkpoint".into(),
                job: "reader".into(),
                attempt: Some("attempt".into()),
                question: Some(crate::child_agent::Question {
                    id: "question".into(),
                    text: "Evidence?".into(),
                }),
            },
        );
        let literal = "  /restart is literal\nkeep this  ";
        app.composer = literal.into();
        let fake = FakeApplication::default();
        fake.outcomes
            .borrow_mut()
            .push_back(Err("question expired".into()));
        app.submit_child_message(&fake);
        assert_eq!(app.composer, literal);
        assert!(app.notice.contains("Draft retained"));
        fake.outcomes.borrow_mut().push_back(Ok(Submission::Saved {
            continuation: Some(ReviewerContinuation {
                checkpoint: "new-checkpoint".into(),
                job: "reader".into(),
            }),
        }));
        fake.outcomes
            .borrow_mut()
            .push_back(Err("continuation scope changed".into()));
        app.submit_child_message(&fake);
        assert!(app.composer.is_empty());
        assert!(app.runner.is_none());
        assert!(app
            .notice
            .contains("Reply saved; continuation did not start"));
        let commands = fake.commands.borrow();
        assert_eq!(commands.len(), 3);
        for command in &commands[..2] {
            let Command::ChildMessage { child, text, .. } = command else {
                panic!("child message")
            };
            assert_eq!(text, literal);
            assert_eq!(child.question.as_deref(), Some("question"));
            assert_eq!(child.attempt.as_deref(), Some("attempt"));
        }
        assert!(
            matches!(&commands[2], Command::ContinueReviewer { checkpoint, job, .. } if checkpoint == "new-checkpoint" && job == "reader")
        );
        drop(commands);
        app.compose
            .reviewer_targets
            .get_mut(&app.compose.scope)
            .unwrap()
            .question = None;
        app.composer = "literal guidance".into();
        app.submit_child_message(&fake);
        assert!(app.composer.is_empty());
        assert!(app.notice.contains("guidance queued"));
        assert_eq!(fake.commands.borrow().len(), 4);
        assert!(fake.workers.borrow().is_empty());
    }

    #[test]
    fn application_reads_chat_renders_neutral_entries_and_refuses_a_changed_question() {
        use crate::application::{
            fixture::FakeApplication, ChatEntry, ChildConversation, ChildTarget, Snapshot, Target,
            Value,
        };
        let session = Session {
            id: "fixture".into(),
            workflow: "review".into(),
            goal: "Review".into(),
            active_branch: "branch".into(),
            current_step: "review".into(),
            status: "blocked".into(),
        };
        let target = ChildTarget {
            checkpoint: "checkpoint".into(),
            job: "correctness".into(),
            attempt: Some("attempt".into()),
            question: Some(crate::child_agent::Question {
                id: "question-a".into(),
                text: "Run `cargo test` and paste evidence".into(),
            }),
        };
        let fake = FakeApplication::default();
        let mut app = App::new(Some(&session.id));
        app.composer = "unsent draft".into();
        fake.responses.borrow_mut().push_back(Ok(Snapshot {
            target: Target::from(&session),
            revision: (1, 1),
            value: Value::ChildConversation(Box::new(ChildConversation {
                target: target.clone(),
                error: None,
                entries: vec![
                    (
                        1,
                        ChatEntry::Human {
                            text: "literal user reply".into(),
                            delivered: true,
                        },
                    ),
                    (
                        2,
                        ChatEntry::ProtocolError("Invalid action; no tool executed".into()),
                    ),
                    (
                        3,
                        ChatEntry::ToolResult {
                            text: "read failed: missing file".into(),
                            failed: true,
                        },
                    ),
                ],
            })),
        }));
        app.load_child_chat(&fake, &session, &target).unwrap();
        let original = app.compose.chat.clone();
        let messages: Vec<ChatMessage> =
            serde_json::from_str(&original.as_ref().unwrap().1).unwrap();
        assert_eq!(
            messages.last().unwrap().text,
            target.question.as_ref().unwrap().text
        );
        assert_eq!(messages.last().unwrap().kind, "question");
        assert!(messages
            .iter()
            .any(|message| message.user && message.status.starts_with("Delivered")));
        assert!(messages
            .iter()
            .any(|message| message.status == "Tool failed"));
        let mut changed = target.clone();
        changed.question.as_mut().unwrap().id = "question-b".into();
        fake.responses.borrow_mut().push_back(Ok(Snapshot {
            target: Target::from(&session),
            revision: (1, 2),
            value: Value::ChildConversation(Box::new(ChildConversation {
                target: changed,
                entries: vec![],
                error: None,
            })),
        }));
        assert!(app.load_child_chat(&fake, &session, &target).is_err());
        assert_eq!(app.compose.chat, original);
        assert_eq!(app.composer, "unsent draft");
        assert!(fake.commands.borrow().is_empty());
    }
}

#[cfg(test)]
mod application_resume_tests {
    use super::*;
    use crate::application::{fixture::FakeApplication, Command, Target};
    #[test]
    fn application_resume_and_rerun_preserve_drafts_and_capture_exact_command_targets() {
        let session = Session {
            id: "fixture".into(),
            workflow: "demo".into(),
            goal: "Goal".into(),
            active_branch: "branch".into(),
            current_step: "work".into(),
            status: "blocked".into(),
        };
        let fake = FakeApplication::default();
        let mut app = App::new(Some(&session.id));
        app.sessions = vec![session.clone()];
        app.compose.scope = (
            Some(session.id.clone()),
            Some(session.active_branch.clone()),
            Mode::Step,
        );
        let literal = "  /restart is literal guidance\nkeep whitespace  ";
        app.composer = literal.into();
        *fake.submit_error.borrow_mut() = Some("target changed".into());
        app.submit_step_resume(&fake, literal.into());
        assert_eq!(app.composer, literal);
        assert!(app.runner.is_none());
        assert!(app.compose.last_instruction.is_none());
        *fake.submit_error.borrow_mut() = None;
        app.submit_step_resume(&fake, literal.into());
        assert!(app.runner.is_some());
        assert!(app.composer.is_empty());
        assert_eq!(app.compose.last_instruction.as_ref().unwrap().1, literal);
        assert!(fake.commands.borrow().iter().all(|command| matches!(command, Command::ResumeStep { target, step, instruction } if target == &Target::from(&session) && step == "work" && instruction == literal)));
        app.composer = "next unsent draft".into();
        let count = fake.commands.borrow().len();
        app.submit_step_resume(&fake, app.composer.clone());
        assert_eq!(fake.commands.borrow().len(), count);
        assert_eq!(app.composer, "next unsent draft");
        app.runner = None; // Deterministic fixture completion; no real worker exists.
        app.events = vec![std::sync::Arc::new(EventRow {
            id: 77,
            step: "earlier".into(),
            kind: "tool.request".into(),
            data: "exact recorded args".into(),
        })];
        app.result_open = true;
        app.shell.more = true;
        *fake.submit_error.borrow_mut() = Some("request not visible".into());
        assert!(app.submit_selected_tool_rerun(&fake).is_err());
        assert!(app.result_open && app.shell.more);
        assert_eq!(app.selected_tool_request(), Some(77));
        *fake.submit_error.borrow_mut() = None;
        app.submit_selected_tool_rerun(&fake).unwrap();
        assert!(app.runner.as_ref().unwrap().tool_rerun);
        assert!(!app.result_open && !app.shell.more);
        assert!(
            matches!(fake.commands.borrow().last().unwrap(), Command::RerunTool { target, request: 77 } if target == &Target::from(&session))
        );
        assert_eq!(app.composer, "next unsent draft");
        let count = fake.commands.borrow().len();
        app.submit_selected_tool_rerun(&fake).unwrap();
        assert_eq!(fake.commands.borrow().len(), count);
    }
}
