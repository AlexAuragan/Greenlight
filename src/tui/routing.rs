//! Keyboard precedence and modal input routing.
use super::*;

impl App {
    pub(super) fn on_key(
        &mut self,
        key: KeyEvent,
        root: &Path,
        application: &dyn crate::application::Application,
    ) -> Result<bool> {
        // A key drawn for an expired prompt must not act on its successor/workspace.
        if self.approval.as_ref().is_some_and(|p| !p.live.is_pending()) {
            self.tick(application);
            return Ok(false);
        }
        self.remember_reading();
        let overlay = self.reading_overlay();
        self.reading.modal = overlay;
        let result = self.route_key(key, root, application);
        if key.code == KeyCode::Esc
            && self.location.tab == location::Tab::Inbox
            && self.details.page.is_none()
            && !self.composer_active()
            && !self.approval_visible()
            && self.diagnostic.is_none()
            && self.context_detail.is_none()
            && !self.help
            && !self.shell.more
        {
            self.open_run_details(details::Page::Inbox, application);
        }
        self.reading.modal = false;
        if overlay && !self.reading_overlay() {
            self.restore_reading();
        }
        if self.partial_history
            && self.inspector_open
            && self.view == View::Conversation
            && !self.reading_overlay()
        {
            if let Err(error) = self.load_selected_event(application) {
                self.raise_diagnostic(format!("Exact event unavailable: {error:#}"));
            }
        }
        self.load_selected_artifact(application);
        self.remember_reading();
        result
    }
    fn route_key(
        &mut self,
        key: KeyEvent,
        root: &Path,
        application: &dyn crate::application::Application,
    ) -> Result<bool> {
        if !matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
            return Ok(false);
        }
        // One Enter press performs one navigation/submission action.
        if key.code == KeyCode::Enter && key.kind == KeyEventKind::Repeat {
            return Ok(false);
        }

        self.sync_draft();
        // Help owns input above every decision; no keys fall through to a prompt.
        if self.decision_layer() == actions::DecisionLayer::Help {
            match key.code {
                KeyCode::Esc | KeyCode::Char('h' | '?') => self.close_surface(application)?,
                KeyCode::Char('M') => {
                    return self.activate(shell::Action::Mouse, root, application)
                }
                KeyCode::Char('C') => self.start_copy(),
                KeyCode::Tab | KeyCode::BackTab => {
                    if self.shell.help_actions {
                        self.shell.help_action_index = 1 - self.shell.help_action_index;
                    } else {
                        self.shell.help_actions = true;
                        self.shell.help_action_index =
                            if key.code == KeyCode::BackTab { 1 } else { 0 };
                    }
                }
                KeyCode::Left | KeyCode::Right if self.shell.help_actions => {
                    self.shell.help_action_index = 1 - self.shell.help_action_index
                }
                KeyCode::Enter if self.shell.help_actions => {
                    if self.shell.help_action_index == 0 {
                        self.help = false;
                        self.detail_scroll = self.shell.help_scroll;
                    } else {
                        self.shell.mouse = !self.shell.mouse;
                    }
                }
                KeyCode::Down => self.scroll_detail(1),
                KeyCode::Up => self.scroll_detail(-1),
                KeyCode::PageDown => self.scroll_detail(8),
                KeyCode::PageUp => self.scroll_detail(-8),
                KeyCode::Home => self.detail_scroll = 0,
                KeyCode::End => self.detail_scroll = u16::MAX,
                _ => {}
            }
            return Ok(false);
        }
        // Permission popups own input before workspace shortcuts or text editors.
        // Esc only hides the layer: no answer is sent to the waiting worker.
        if self.decision_layer() == actions::DecisionLayer::Permission {
            match key.code {
                KeyCode::Esc => self.close_surface(application)?,
                KeyCode::Char(choice)
                    if key.kind == KeyEventKind::Press
                        && !self.too_small()
                        && !key
                            .modifiers
                            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                        && self
                            .approval
                            .as_ref()
                            .is_some_and(|p| p.mode.accepts(choice.to_ascii_lowercase())) =>
                {
                    self.deliver_checked_approval(choice.to_ascii_lowercase(), application)?;
                }
                KeyCode::Down | KeyCode::PageDown => {
                    self.scroll_detail(if key.code == KeyCode::PageDown { 8 } else { 1 })
                }
                KeyCode::Up | KeyCode::PageUp => {
                    self.scroll_detail(if key.code == KeyCode::PageUp { -8 } else { -1 })
                }
                KeyCode::Home => self.detail_scroll = 0,
                KeyCode::End => self.detail_scroll = u16::MAX,
                _ => {}
            }
            return Ok(false);
        }
        if self.decision_layer() == actions::DecisionLayer::WorkspaceConfirm {
            let action = match key.code {
                KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right => {
                    let actions = self.footer_actions();
                    let reverse = matches!(key.code, KeyCode::BackTab | KeyCode::Left);
                    self.shell.action_index = if self.shell.actions_focus {
                        (self.shell.action_index + if reverse { actions.len() - 1 } else { 1 })
                            % actions.len()
                    } else if reverse {
                        actions.len() - 1
                    } else {
                        0
                    };
                    self.shell.actions_focus = true;
                    None
                }
                KeyCode::Esc | KeyCode::Char('n') => Some(shell::Action::CancelWorkspace),
                KeyCode::Char('h' | '?') => Some(shell::Action::Help),
                KeyCode::Char('o') if key.kind == KeyEventKind::Press => {
                    Some(shell::Action::ChooseWorkspace)
                }
                KeyCode::Char('y')
                    if key.kind == KeyEventKind::Press
                        && !self.too_small()
                        && !key
                            .modifiers
                            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    Some(shell::Action::ConfirmWorkspace)
                }
                KeyCode::Down | KeyCode::PageDown => {
                    self.scroll_detail(if key.code == KeyCode::PageDown { 8 } else { 1 });
                    None
                }
                KeyCode::Up | KeyCode::PageUp => {
                    self.scroll_detail(if key.code == KeyCode::PageUp { -8 } else { -1 });
                    None
                }
                _ => None,
            };
            if let Some(action) = action {
                return self.activate(action, root, application);
            }
            return Ok(false);
        }
        if self.details.page == Some(details::Page::Workspaces)
            && !self.approval_visible()
            && self.diagnostic.is_none()
            && !self.shell.more
        {
            if key.code == KeyCode::Esc {
                return self.activate(shell::Action::WorkspaceBack, root, application);
            }
            if matches!(key.code, KeyCode::Char(_))
                && key.kind == KeyEventKind::Press
                && !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            {
                if let Some(action) = shell::Action::for_key(
                    key.code,
                    &self.child_workspaces.actions(self.runner.is_some()),
                ) {
                    return self.activate(action, root, application);
                }
            }

            if !self.shell.actions_focus
                && self.child_workspaces.reader.is_some()
                && key.code == KeyCode::Enter
            {
                return self.activate(shell::Action::WorkspaceBack, root, application);
            }
            if !self.shell.actions_focus && self.child_workspaces.reader.is_none() {
                match key.code {
                    KeyCode::Up | KeyCode::Down => {
                        let state = &mut self.child_workspaces;
                        let delta = if key.code == KeyCode::Up { -1 } else { 1 };
                        if let Some(review) = &state.review {
                            state.file = move_index(state.file, delta, review.files.len());
                        } else {
                            state.index = move_index(state.index, delta, state.rows.len());
                            state.error = None;
                        }
                        state.revision = state.revision.wrapping_add(1);
                        return Ok(false);
                    }
                    KeyCode::Enter => {
                        return self.activate(shell::Action::OpenWorkspace, root, application)
                    }
                    _ => {}
                }
            }
        }
        if self.composer_active()
            && self.conversing_with_child()
            && !self.shell.more
            && self.decision_layer() == actions::DecisionLayer::Workspace
        {
            match key.code {
                KeyCode::PageUp => {
                    self.scroll_detail(-8);
                    return Ok(false);
                }
                KeyCode::PageDown => {
                    self.scroll_detail(8);
                    return Ok(false);
                }
                _ => {}
            }
        }
        if self.compose.code.is_some() && self.decision_layer() == actions::DecisionLayer::Workspace
        {
            match key.code {
                KeyCode::Esc => return self.activate(shell::Action::CloseCode, root, application),
                KeyCode::Up | KeyCode::Down if !self.shell.actions_focus => {
                    let picker = self.compose.code.as_mut().unwrap();
                    picker.index = move_index(
                        picker.index,
                        if key.code == KeyCode::Up { -1 } else { 1 },
                        picker.blocks.len(),
                    );
                    self.detail_scroll = 0;
                    return Ok(false);
                }
                KeyCode::Enter if !self.shell.actions_focus => {
                    return self.activate(shell::Action::CopySelectedCode, root, application)
                }
                KeyCode::Char('h' | '?') => {
                    return self.activate(shell::Action::Help, root, application)
                }
                KeyCode::Tab | KeyCode::BackTab => {}
                _ if !self.shell.actions_focus => return Ok(false),
                _ => {}
            }
        }
        if matches!(key.code, KeyCode::Char('4' | 'a'))
            && (key.code != KeyCode::Char('a')
                || (self.approval.is_none() && !self.questions.pending.is_empty()))
            && key.kind == KeyEventKind::Press
            && !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            && !self.composer_active()
            && !self.searching
            && !self.activity_filtering
            && self.new_session.is_none()
            && self.decision_layer() == actions::DecisionLayer::Workspace
        {
            return self.activate(
                if key.code == KeyCode::Char('a') {
                    shell::Action::AnswerPending
                } else {
                    shell::Action::Inbox
                },
                root,
                application,
            );
        }
        if self.grouped_activity()
            && self.view == View::Conversation
            && self.focus == Focus::Events
            && !self.blocking_surface()
            && !self.composer_active()
            && !self.shell.actions_focus
        {
            if key.code == KeyCode::Right {
                self.drill_progress();
                return Ok(false);
            }
            if matches!(key.code, KeyCode::Left | KeyCode::Esc) && !self.progress.zoom.is_empty() {
                self.progress_up();
                return Ok(false);
            }
        }
        if self.grouped_activity()
            && self.view == View::Conversation
            && self.focus == Focus::Events
            && !self.blocking_surface()
            && !self.composer_active()
            && !self.shell.actions_focus
            && key.code == KeyCode::Char(' ')
        {
            return self.activate(shell::Action::ExpandProgress, root, application);
        }
        if self.details.page == Some(details::Page::Inbox)
            && self.context_detail.is_none()
            && !self.shell.more
            && self.decision_layer() == actions::DecisionLayer::Workspace
            && !self.shell.actions_focus
        {
            match key.code {
                KeyCode::Up | KeyCode::Down => {
                    let index = move_index(
                        self.inbox.index().unwrap_or(0),
                        if key.code == KeyCode::Up { -1 } else { 1 },
                        self.inbox.rows.len(),
                    );
                    self.inbox.selected = self.inbox.rows.get(index).map(|r| r.id.clone());
                    return Ok(false);
                }
                KeyCode::Enter => {
                    return self.activate(shell::Action::InboxOpen, root, application)
                }
                KeyCode::Char('>') => {
                    return self.activate(shell::Action::InboxNext, root, application)
                }
                KeyCode::Char('<') => {
                    return self.activate(shell::Action::InboxPrevious, root, application)
                }
                KeyCode::Char('p') => {
                    return self.activate(shell::Action::InboxScope, root, application)
                }
                KeyCode::Char('e') => {
                    return self.activate(shell::Action::InboxEvidence, root, application)
                }
                KeyCode::Char('R') => {
                    return self.activate(shell::Action::RefreshInbox, root, application)
                }
                _ => {}
            }
        }
        if key.code == KeyCode::Char('D')
            && !self.composer_active()
            && !self.blocking_surface()
            && self.focus == Focus::Detail
            && self.conversation_detail_target().is_some()
        {
            return self.activate(shell::Action::ConversationDetails, root, application);
        }
        let typing = self.composer_active()
            || self.searching
            || self.activity_filtering
            || self.new_session.as_ref().is_some_and(|f| f.goal.is_some());
        if !typing
            && key.code == KeyCode::Char('k')
            && key.kind == KeyEventKind::Press
            && !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            && self.decision_layer() == actions::DecisionLayer::Workspace
        {
            return self.activate(shell::Action::Stop, root, application);
        }
        if (self.searching
            || self.activity_filtering
            || self.new_session.is_some()
            || self.composer_active()
            || self.compose.code.is_some())
            && (matches!(key.code, KeyCode::Tab | KeyCode::BackTab) || self.shell.actions_focus)
        {
            let actions = self.shell_actions();
            match key.code {
                KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right => {
                    let reverse = matches!(key.code, KeyCode::BackTab | KeyCode::Left);
                    if self.shell.actions_focus {
                        self.shell.action_index = (self.shell.action_index
                            + if reverse { actions.len() - 1 } else { 1 })
                            % actions.len();
                    } else {
                        self.shell.actions_focus = true;
                        self.shell.action_index = if reverse { actions.len() - 1 } else { 0 };
                    }
                }
                KeyCode::Esc if self.conversing_with_child() => {
                    self.shell.actions_focus = false;
                    self.close_surface(application)?;
                }
                KeyCode::Esc => {
                    self.shell.actions_focus = false;
                    if self.diagnostic_attention {
                        self.clear_diagnostic();
                    }
                }
                KeyCode::Char(_) if self.shell.actions_focus && self.conversing_with_child() => {
                    if let Some(action) = shell::Action::for_key(key.code, &actions) {
                        return self.activate(action, root, application);
                    }
                }
                KeyCode::Enter => {
                    if let Some(action) = actions.get(self.shell.action_index).copied() {
                        self.shell.actions_focus = false;
                        return self.activate(action, root, application);
                    }
                }
                _ => {}
            }
            return Ok(false);
        }
        if !typing
            && !self.shell.more
            && self.view == View::Conversation
            && self.details.page.is_none()
            && self.decision_layer() == actions::DecisionLayer::Workspace
            && key.code == KeyCode::Char('z')
        {
            return self.activate(shell::Action::RawEvidence, root, application);
        }
        if !typing
            && !self.shell.more
            && matches!(key.code, KeyCode::Char(_))
            && key.kind == KeyEventKind::Press
            && !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            let mut active = self.footer_actions();
            if self.details.page.is_none()
                && self.result_open
                && self.view == View::Conversation
                && self.diagnostic.is_none()
                && self.artifact_browser.is_none()
            {
                active.push(shell::Action::Workspaces);
            }
            if let Some(action) = shell::Action::for_key(key.code, &active) {
                return self.activate(action, root, application);
            }
        }
        if !typing && shell::Action::Help.matches_key(key.code) {
            self.open_help();
            return Ok(false);
        }
        if !typing
            && !self.shell.more
            && self.new_session.is_none()
            && self.decision_layer() == actions::DecisionLayer::Workspace
            && key.kind == KeyEventKind::Press
            && !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            if key.code == KeyCode::Char('T') && self.saved_manager_request {
                return self.activate(shell::Action::RetrySavedManager, root, application);
            }
            if key.code == KeyCode::Char('t') && self.saved_workflow_request {
                return self.activate(shell::Action::RetrySaved, root, application);
            }
        }
        if self.shell.more && self.details.page.is_none() && self.diagnostic.is_none() {
            let action = match key.code {
                KeyCode::Char('1') => Some(shell::Action::Activity),
                KeyCode::Char('2') => Some(shell::Action::Artifacts),
                KeyCode::Char('3') => Some(shell::Action::Edits),
                _ => None,
            };
            if let Some(action) = action {
                return self.activate(action, root, application);
            }
        }
        if self.shell.more {
            let actions = self.more_actions();
            if key.kind == KeyEventKind::Press
                && !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                && matches!(key.code, KeyCode::Char(_))
            {
                if let Some(action) = shell::Action::for_key(key.code, &actions) {
                    return self.activate(action, root, application);
                }
            }
            match key.code {
                KeyCode::Esc => self.shell.more = false,
                KeyCode::Down | KeyCode::Tab => {
                    self.shell.menu_index = (self.shell.menu_index + 1) % actions.len()
                }
                KeyCode::Up | KeyCode::BackTab => {
                    self.shell.menu_index =
                        (self.shell.menu_index + actions.len() - 1) % actions.len()
                }
                KeyCode::Enter => {
                    let action = actions[self.shell.menu_index.min(actions.len() - 1)];
                    self.shell.more = false;
                    return self.activate(action, root, application);
                }
                _ => {}
            }
            return Ok(false);
        }
        if self.shell.sessions && !self.approval_visible() && self.new_session.is_none() {
            let actions = self.shell_actions();
            match key.code {
                KeyCode::Esc if self.shell.actions_focus => self.shell.actions_focus = false,
                KeyCode::Esc => self.close_navigator(),
                KeyCode::Tab | KeyCode::BackTab => {
                    if self.shell.actions_focus {
                        self.shell.action_index = (self.shell.action_index
                            + if key.code == KeyCode::BackTab {
                                actions.len() - 1
                            } else {
                                1
                            })
                            % actions.len();
                    } else {
                        self.shell.actions_focus = true;
                        self.shell.action_index = if key.code == KeyCode::BackTab {
                            actions.len() - 1
                        } else {
                            0
                        };
                    }
                }
                KeyCode::Enter if self.shell.actions_focus => {
                    if let Some(action) = actions.get(self.shell.action_index).copied() {
                        return self.activate(action, root, application);
                    }
                }
                KeyCode::Left | KeyCode::Right if self.shell.actions_focus => {
                    self.shell.action_index = (self.shell.action_index
                        + if key.code == KeyCode::Left {
                            actions.len() - 1
                        } else {
                            1
                        })
                        % actions.len();
                }
                _ if self.shell.actions_focus => {}
                KeyCode::Char('q') if !self.searching => {
                    if self.runner.is_none() && self.manager_job.is_none() {
                        return Ok(true);
                    }
                    self.notice =
                        "Worker or manager is active; stop or wait before exiting.".into();
                }
                KeyCode::Enter => self.open_candidate(application)?,
                KeyCode::PageDown => self.navigation.select(5),
                KeyCode::PageUp => self.navigation.select(-5),
                KeyCode::Left if !self.searching => self.close_navigator(),
                KeyCode::Char('i') if !self.searching => {
                    self.close_navigator();
                    self.focus_composer();
                }
                KeyCode::Down => self.navigation.select(1),
                KeyCode::Up => self.navigation.select(-1),
                KeyCode::Home if !self.searching => self.navigation.select(isize::MIN),
                KeyCode::End if !self.searching => self.navigation.select(isize::MAX),
                KeyCode::Char('f') if !self.searching => {
                    self.searching = true;
                    self.session_editor.reset();
                }
                KeyCode::Char('n') if !self.searching => {
                    return self.activate(shell::Action::New, root, application);
                }
                _ if self.searching => {
                    self.session_editor
                        .key(&mut self.session_query, key, false, 256);
                    self.refresh(application)?;
                }
                _ => {}
            }
            return Ok(false);
        }
        if !typing
            && self.view == View::Edits
            && !self.blocking_surface()
            && !self.shell.actions_focus
        {
            if let Some(action) = shell::Action::for_key(
                key.code,
                &[
                    shell::Action::GroupedReview,
                    shell::Action::PreviousHunk,
                    shell::Action::NextHunk,
                    shell::Action::FullDiff,
                ],
            ) {
                return self.activate(action, root, application);
            }
        }
        if !typing
            && self.view == View::Edits
            && !self.blocking_surface()
            && !self.shell.actions_focus
            && self.focus != Focus::Sessions
        {
            match key.code {
                KeyCode::Tab | KeyCode::BackTab => {
                    self.edits.cycle(key.code == KeyCode::BackTab);
                    self.focus = if self.edits.overview {
                        Focus::Artifacts
                    } else {
                        Focus::Detail
                    };
                    self.detail_scroll = 0;
                    return Ok(false);
                }
                KeyCode::Enter => {
                    self.shell.actions_focus = true;
                    self.shell.action_index = 0;
                    return Ok(false);
                }
                _ => {}
            }
        }
        if !typing
            && (!self.blocking_surface()
                || (self.navigation.error.is_some() || self.navigation.load_error.is_some())
                    && !self.approval_visible()
                || self.details.page.is_some()
                    && !self.approval_visible()
                    && self.diagnostic.is_none()
                || self.diagnostic.is_some()
                    && !self.approval_visible()
                    && self.context_detail.is_none()
                || self.artifact_browser.is_some()
                    && !self.approval_visible()
                    && self.diagnostic.is_none()
                    && self.context_detail.is_none())
        {
            if matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
                let actions = self.shell_actions();
                if !actions.is_empty() {
                    if !self.shell.actions_focus {
                        self.shell.action_index = if key.code == KeyCode::BackTab {
                            actions.len() - 1
                        } else {
                            0
                        };
                    } else {
                        self.shell.action_index = (self.shell.action_index
                            + if key.code == KeyCode::BackTab {
                                actions.len() - 1
                            } else {
                                1
                            })
                            % actions.len();
                    }
                    self.shell.actions_focus = true;
                }
                return Ok(false);
            }
            if self.shell.actions_focus {
                match key.code {
                    KeyCode::Esc => {
                        self.shell.actions_focus = false;
                        if self.diagnostic_attention {
                            self.clear_diagnostic();
                        }
                    }
                    KeyCode::Left => {
                        self.shell.action_index = self.shell.action_index.saturating_sub(1)
                    }
                    KeyCode::Right => {
                        self.shell.action_index =
                            (self.shell.action_index + 1) % self.shell_actions().len()
                    }
                    KeyCode::Enter => {
                        if let Some(action) =
                            self.shell_actions().get(self.shell.action_index).copied()
                        {
                            self.shell.actions_focus = false;
                            return self.activate(action, root, application);
                        }
                    }
                    KeyCode::Char(_) => {
                        self.shell.actions_focus = false;
                        return self.route_key(key, root, application);
                    }
                    _ => {}
                }
                return Ok(false);
            }
        }

        if self.decision_layer() == actions::DecisionLayer::HumanEvidence {
            match key.code {
                KeyCode::Esc => self.checkpoint_back(application),
                KeyCode::Char('C') => self.start_copy(),
                KeyCode::Down => self.scroll_detail(1),
                KeyCode::Up => self.scroll_detail(-1),
                KeyCode::PageDown => self.scroll_detail(8),
                KeyCode::PageUp => self.scroll_detail(-8),
                KeyCode::Home => self.detail_scroll = 0,
                KeyCode::End => self.detail_scroll = u16::MAX,
                _ => {}
            }
            return Ok(false);
        }
        if self.too_small() {
            if key.code == KeyCode::Esc && self.approval_visible() {
                self.deliver_checked_approval('n', application)?;
            }
            if key.code == KeyCode::Esc && self.edits.pending.is_some() {
                self.edits.pending = None;
                self.notice = "Revert cancelled; no files changed.".into();
            }
            return Ok(key.code == KeyCode::Char('q')
                && self.runner.is_none()
                && self.manager_job.is_none());
        }
        if let Some(mode) = self
            .approval
            .as_ref()
            .filter(|_| self.approval_visible())
            .map(|request| request.mode)
        {
            if key.kind != KeyEventKind::Press {
                return Ok(false);
            }
            if self.human_review().is_some() {
                match key.code {
                    KeyCode::Tab | KeyCode::Right => {
                        self.checkpoint_select(1);
                        return Ok(false);
                    }
                    KeyCode::BackTab | KeyCode::Left => {
                        self.checkpoint_select(-1);
                        return Ok(false);
                    }
                    KeyCode::Enter | KeyCode::Char('e') => {
                        self.checkpoint_open(application);
                        return Ok(false);
                    }
                    _ => {}
                }
            }
            match key.code {
                KeyCode::Char(choice)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                        && mode.accepts(choice.to_ascii_lowercase()) =>
                {
                    self.deliver_checked_approval(choice.to_ascii_lowercase(), application)?;
                }
                KeyCode::Esc => self.deliver_checked_approval('n', application)?,
                // Enter is intentionally inert. Approval must be an explicit
                // choice, never an accidental confirmation of a default.
                KeyCode::Enter => {}
                KeyCode::PageDown => self.scroll_detail(8),
                KeyCode::PageUp => self.scroll_detail(-8),
                KeyCode::Home => self.detail_scroll = 0,
                KeyCode::End => self.detail_scroll = u16::MAX,
                KeyCode::Down => self.scroll_detail(1),
                KeyCode::Up => self.scroll_detail(-1),
                _ => {}
            }
            return Ok(false);
        }

        if self.activity_filtering {
            match key.code {
                KeyCode::Esc => {
                    self.activity_query.clear();
                    self.commit_activity_filter();
                    self.activity_filtering = false;
                }
                KeyCode::Enter => {
                    self.commit_activity_filter();
                    self.activity_filtering = false;
                }
                _ => self
                    .filter_editor
                    .key(&mut self.activity_query, key, false, 256),
            }
            self.filter_activity();
            return Ok(false);
        }
        if key.kind == KeyEventKind::Press
            && !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            && (self.focus != Focus::Compose || self.reading_overlay())
            && !self.searching
            && self.new_session.is_none()
        {
            match key.code {
                KeyCode::Char('C') => return self.activate(shell::Action::Copy, root, application),
                KeyCode::Char('E') => {
                    return self.activate(shell::Action::Editor, root, application)
                }
                _ => {}
            }
        }
        if self.edits.pending.is_some() {
            match key.code {
                KeyCode::Char('y')
                    if key.kind == KeyEventKind::Press
                        && !key
                            .modifiers
                            .intersects(KeyModifiers::ALT | KeyModifiers::CONTROL) =>
                {
                    self.confirm_revert(application)
                }
                KeyCode::Char('n') | KeyCode::Esc if key.kind == KeyEventKind::Press => {
                    self.edits.pending = None;
                    self.detail_scroll = 0;
                    self.notice = "Revert cancelled; no files changed.".into();
                }
                KeyCode::Up => self.scroll_detail(-1),
                KeyCode::Down => self.scroll_detail(1),
                KeyCode::PageUp => self.scroll_detail(-8),
                KeyCode::PageDown => self.scroll_detail(8),
                KeyCode::Home => self.detail_scroll = 0,
                KeyCode::End => self.detail_scroll = u16::MAX,
                _ => {}
            }
            return Ok(false);
        }
        if (self.view == View::Artifacts || self.artifact_browser.is_some())
            && !typing
            && !self.shell.actions_focus
            && key.kind == KeyEventKind::Press
        {
            if let Some(action) = shell::Action::for_key(
                key.code,
                &[
                    shell::Action::EditArtifact,
                    shell::Action::CommentArtifact,
                    shell::Action::ArtifactComments,
                ],
            ) {
                return self.activate(action, root, application);
            }
        }
        if self.artifact_browser.is_some()
            && key.code == KeyCode::Char('s')
            && self.session().is_some_and(|s| s.status == "completed")
        {
            return self.activate(shell::Action::Overview, root, application);
        }
        if self.artifact_browser.is_some() {
            if key.kind != KeyEventKind::Press
                && matches!(
                    key.code,
                    KeyCode::Enter | KeyCode::Char('d') | KeyCode::Char('p') | KeyCode::Char('m')
                )
            {
                return Ok(false);
            }
            let mut browser = self.artifact_browser.take().unwrap();
            let session = self.session().cloned().context("No session selected")?;
            match key.code {
                KeyCode::Esc => {
                    self.detail_scroll = 0;
                    return Ok(false);
                }
                KeyCode::Left => {
                    browser.reading = false;
                    self.detail_scroll = 0;
                }
                KeyCode::Enter if browser.reading => {
                    browser.reading = false;
                    self.detail_scroll = 0;
                }
                KeyCode::Enter | KeyCode::Right => {
                    browser.reading = true;
                    self.detail_scroll = 0;
                }
                KeyCode::Char('d') => {
                    browser.mode = crate::tui::artifact_browser::Mode::Diff;
                    browser.load(application, &session);
                    browser.reading = true;
                    self.detail_scroll = 0;
                }
                KeyCode::Char('p') => {
                    browser.mode = crate::tui::artifact_browser::Mode::Provenance;
                    browser.load(application, &session);
                    browser.reading = true;
                    self.detail_scroll = 0;
                }
                KeyCode::Char('m') => {
                    browser.mode = crate::tui::artifact_browser::Mode::Content;
                    self.render_markdown = !self.render_markdown;
                    browser.load(application, &session);
                    self.detail_scroll = 0;
                }
                KeyCode::Char('o') => {
                    browser.mode = crate::tui::artifact_browser::Mode::Content;
                    browser.load(application, &session);
                    browser.reading = true;
                    self.detail_scroll = 0;
                }
                KeyCode::Down if browser.reading => self.scroll_detail(1),
                KeyCode::Up if browser.reading => self.scroll_detail(-1),
                KeyCode::PageDown if browser.reading => self.scroll_detail(8),
                KeyCode::PageUp if browser.reading => self.scroll_detail(-8),
                KeyCode::Home if browser.reading => self.detail_scroll = 0,
                KeyCode::End if browser.reading => self.detail_scroll = u16::MAX,
                KeyCode::Down => {
                    browser.index = move_index(browser.index, 1, browser.versions.len());
                    browser.load(application, &session);
                    self.detail_scroll = 0;
                }
                KeyCode::Up => {
                    browser.index = move_index(browser.index, -1, browser.versions.len());
                    browser.load(application, &session);
                    self.detail_scroll = 0;
                }
                _ => {}
            }
            self.artifact_browser = Some(browser);
            return Ok(false);
        }
        if self.details.page.is_some() && !self.approval_visible() && self.diagnostic.is_none() {
            if matches!(
                self.details.page,
                Some(details::Page::ReviewerReport | details::Page::ChildConversation)
            ) && key.code == KeyCode::Char('r')
            {
                return self.activate(shell::Action::ReplyChild, root, application);
            }
            if self.details.page == Some(details::Page::ChildConversation)
                && key.code == KeyCode::Char('R')
            {
                return self.activate(shell::Action::RefreshChildConversation, root, application);
            }
            if self.details.page == Some(details::Page::ReviewerReport)
                && key.code == KeyCode::Char('v')
            {
                return self.activate(shell::Action::ChildConversation, root, application);
            }
            if self.details.page == Some(details::Page::Reviewers) {
                match key.code {
                    KeyCode::Up | KeyCode::Down => {
                        if key.code == KeyCode::Up {
                            self.details.reviewer_index =
                                self.details.reviewer_index.saturating_sub(1);
                        } else {
                            self.details.reviewer_index =
                                self.details.reviewer_index.saturating_add(1);
                        }
                        self.refresh_run_details(application);
                        return Ok(false);
                    }
                    KeyCode::Right => {
                        return self.activate(shell::Action::DrillAgent, root, application)
                    }
                    KeyCode::Char('e') => {
                        return self.activate(shell::Action::InspectAgent, root, application)
                    }
                    KeyCode::Enter => {
                        return self.activate(shell::Action::OpenReviewer, root, application);
                    }
                    KeyCode::Char('R') => {
                        return self.activate(shell::Action::RefreshReviewers, root, application);
                    }
                    KeyCode::Char('x') => {
                        return self.activate(shell::Action::StopReviewer, root, application);
                    }
                    KeyCode::Char('v') => {
                        return self.activate(shell::Action::ChildConversation, root, application)
                    }
                    KeyCode::Char('r') => {
                        return self.activate(shell::Action::ReplyChild, root, application)
                    }
                    KeyCode::Char('g') => {
                        return self.activate(shell::Action::GuideReviewer, root, application)
                    }
                    KeyCode::Char('t') => {
                        return self.activate(shell::Action::RetryReviewer, root, application);
                    }
                    _ => {}
                }
            }
            if self.details.page == Some(details::Page::ReviewerReport)
                && key.code == KeyCode::Enter
            {
                return self.activate(shell::Action::OpenReviewer, root, application);
            }
            match key.code {
                KeyCode::Esc => self.back_run_details(application),
                KeyCode::Char('R') if self.details.page == Some(details::Page::Conversation) => {
                    self.reload_conversation_dump(application)
                }
                KeyCode::Char('w') if self.details.page == Some(details::Page::Conversation) => {
                    self.save_conversation_dump(application)
                }
                KeyCode::Char('C') => self.start_copy(),
                KeyCode::Char('E') => self.request_editor(),
                KeyCode::Down if self.details.page == Some(details::Page::Requests) => {
                    self.move_usage_request(1, application)
                }
                KeyCode::Up if self.details.page == Some(details::Page::Requests) => {
                    self.move_usage_request(-1, application)
                }
                KeyCode::PageDown if self.details.page == Some(details::Page::Requests) => {
                    self.move_usage_request(8, application)
                }
                KeyCode::PageUp if self.details.page == Some(details::Page::Requests) => {
                    self.move_usage_request(-8, application)
                }
                KeyCode::Home if self.details.page == Some(details::Page::Requests) => {
                    self.move_usage_request(isize::MIN, application)
                }
                KeyCode::End if self.details.page == Some(details::Page::Requests) => {
                    self.move_usage_request(isize::MAX, application)
                }
                KeyCode::Enter if self.details.page == Some(details::Page::Requests) => {
                    if self.details.selected_call().is_some() {
                        self.open_run_details(details::Page::Request, application);
                    }
                }
                KeyCode::Down => self.scroll_detail(1),
                KeyCode::Up => self.scroll_detail(-1),
                KeyCode::PageDown => self.scroll_detail(8),
                KeyCode::PageUp => self.scroll_detail(-8),
                KeyCode::Home => self.detail_scroll = 0,
                KeyCode::End => self.detail_scroll = u16::MAX,
                KeyCode::Char('q') if self.runner.is_none() && self.manager_job.is_none() => {
                    return Ok(true)
                }
                _ => {}
            }
            return Ok(false);
        }
        if self.result_open
            && self.view == View::Conversation
            && self.focus != Focus::Compose
            && !self.searching
            && self.new_session.is_none()
            && self.diagnostic.is_none()
            && self.context_detail.is_none()
            && self.restart_review.is_none()
            && self.restart_choices.is_empty()
        {
            match key.code {
                KeyCode::Char('o')
                    if self
                        .result_overview
                        .as_ref()
                        .is_some_and(|r| r.report.is_some()) =>
                {
                    return self.activate(shell::Action::Report, root, application)
                }
                KeyCode::Char('e')
                    if self
                        .result_overview
                        .as_ref()
                        .is_none_or(|r| r.report.is_none()) =>
                {
                    return self.activate(shell::Action::ResultEvidence, root, application)
                }
                KeyCode::Enter if self.focus != Focus::Sessions => {
                    self.result_open = false;
                    self.focus = Focus::Events;
                    self.detail_scroll = 0;
                    return Ok(false);
                }
                KeyCode::Esc | KeyCode::Char('H') => {
                    self.result_open = false;
                    self.focus = Focus::Events;
                    self.detail_scroll = 0;
                    return Ok(false);
                }
                KeyCode::Up if self.focus != Focus::Sessions => {
                    self.scroll_detail(-1);
                    return Ok(false);
                }
                KeyCode::Down if self.focus != Focus::Sessions => {
                    self.scroll_detail(1);
                    return Ok(false);
                }
                KeyCode::PageUp if self.focus != Focus::Sessions => {
                    self.scroll_detail(-8);
                    return Ok(false);
                }
                KeyCode::PageDown if self.focus != Focus::Sessions => {
                    self.scroll_detail(8);
                    return Ok(false);
                }
                KeyCode::Home if self.focus != Focus::Sessions => {
                    self.detail_scroll = 0;
                    return Ok(false);
                }
                KeyCode::End if self.focus != Focus::Sessions => {
                    self.detail_scroll = u16::MAX;
                    return Ok(false);
                }
                _ => {}
            }
        }
        let scrolling = self.approval_visible()
            || self.diagnostic.is_some()
            || self.context_detail.is_some()
            || self.restart_review.is_some()
            || self.focus == Focus::Detail
            || (self.blocker_card && self.focus == Focus::Events);
        if scrolling
            && self.new_session.is_none()
            && !self.searching
            && self.focus != Focus::Compose
        {
            match key.code {
                KeyCode::PageDown => {
                    self.scroll_detail(8);
                    return Ok(false);
                }
                KeyCode::PageUp => {
                    self.scroll_detail(-8);
                    return Ok(false);
                }
                KeyCode::Home => {
                    self.detail_scroll = 0;
                    return Ok(false);
                }
                KeyCode::End => {
                    self.detail_scroll = u16::MAX;
                    return Ok(false);
                }
                _ => {}
            }
        }
        if self.new_session.is_some() {
            if key.kind != KeyEventKind::Press
                && !matches!(
                    key.code,
                    KeyCode::Char(_)
                        | KeyCode::Backspace
                        | KeyCode::Delete
                        | KeyCode::Left
                        | KeyCode::Right
                        | KeyCode::Up
                        | KeyCode::Down
                )
            {
                return Ok(false);
            }
            match key.code {
                KeyCode::Esc => {
                    self.remember_creation();
                    self.new_session = None;
                    self.notice = "New session cancelled.".into();
                }
                KeyCode::Enter
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT) =>
                {
                    self.submit_new_session(application)?;
                }
                KeyCode::Down if self.new_session.as_ref().unwrap().goal.is_none() => {
                    let form = self.new_session.as_mut().unwrap();
                    form.cursor = move_index(form.cursor, 1, form.workflows.len());
                    form.error = None;
                }
                KeyCode::Up if self.new_session.as_ref().unwrap().goal.is_none() => {
                    let form = self.new_session.as_mut().unwrap();
                    form.cursor = move_index(form.cursor, -1, form.workflows.len());
                    form.error = None;
                }
                _ => {
                    if let Some(goal) = self.new_session.as_mut().unwrap().goal.as_mut() {
                        self.goal_editor.key(goal, key, true, 8192);
                    }
                }
            }
            return Ok(false);
        }
        if self.searching {
            match key.code {
                KeyCode::Esc => {
                    self.searching = false;
                    self.session_query.clear();
                }
                KeyCode::Enter => {
                    self.searching = false;
                }
                KeyCode::Down => self.navigate(1),
                KeyCode::Up => self.navigate(-1),
                _ => self
                    .session_editor
                    .key(&mut self.session_query, key, false, 256),
            }
            self.refresh(application)?;
            return Ok(false);
        }

        if self.diagnostic.is_some() || self.context_detail.is_some() {
            match key.code {
                KeyCode::Char('Y') => {
                    self.activate(shell::Action::McpOutcomes, root, application)?;
                }
                KeyCode::Esc => self.close_surface(application)?,
                KeyCode::Down => self.scroll_detail(1),
                KeyCode::Up => self.scroll_detail(-1),
                KeyCode::Char('q') if self.runner.is_none() && self.manager_job.is_none() => {
                    return Ok(true)
                }
                _ => {}
            }
            return Ok(false);
        }

        if self.restart_review.is_some() {
            match key.code {
                KeyCode::Char('y') => self.confirm_restart(application),
                KeyCode::Esc | KeyCode::Char('n') => {
                    self.restart_review = None;
                    self.restart_choices.clear();
                    self.notice = "Restart cancelled; no files modified.".into();
                }
                KeyCode::Down => self.scroll_detail(1),
                KeyCode::Up => self.scroll_detail(-1),
                _ => {}
            }
            return Ok(false);
        }

        if !self.restart_choices.is_empty() {
            match key.code {
                KeyCode::Esc => {
                    self.restart_choices.clear();
                    self.notice = "Restart selection cancelled.".into();
                }
                KeyCode::Down => {
                    self.restart_cursor =
                        move_index(self.restart_cursor, 1, self.restart_choices.len());
                }
                KeyCode::Up => {
                    self.restart_cursor =
                        move_index(self.restart_cursor, -1, self.restart_choices.len());
                }
                KeyCode::Enter => self.prepare_restart(application),
                _ => {}
            }
            return Ok(false);
        }

        if self.focus == Focus::Compose {
            match key.code {
                KeyCode::Tab => {
                    self.focus = self.focus_before_compose;
                    self.shell.actions_focus = true;
                    self.shell.action_index = 0;
                }
                KeyCode::Esc => {
                    self.focus = self.focus_before_compose;
                    self.return_from_agent_chat(application);
                }
                KeyCode::Enter
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::SHIFT | KeyModifiers::ALT) =>
                {
                    self.send_message(root, application)
                }
                _ => {
                    let limit = self.message_limit();
                    self.composer_editor
                        .key(&mut self.composer, key, true, limit)
                }
            }
            return Ok(false);
        }

        if self.project_attention() && !self.reading_overlay() {
            if let Some(action) = shell::Action::for_key(
                key.code,
                &[
                    shell::Action::OpenProjectOwner,
                    shell::Action::RefreshProject,
                ],
            ) {
                return self.activate(action, root, application);
            }
        }
        if !self.reading_overlay() {
            let route_actions = self
                .footer_actions()
                .into_iter()
                .filter(|a| {
                    matches!(
                        a,
                        shell::Action::DeliverRoute
                            | shell::Action::WithdrawRoute
                            | shell::Action::ContinueGuidance
                            | shell::Action::ReviewGuidanceRestart
                    )
                })
                .collect::<Vec<_>>();
            if let Some(action) = shell::Action::for_key(key.code, &route_actions) {
                return self.activate(action, root, application);
            }
        }
        let workspace_actions = [
            shell::Action::ExportVerification,
            shell::Action::Reviewers,
            shell::Action::Workspaces,
            shell::Action::ExportNativePatch,
            shell::Action::RecordCheckpoint,
            shell::Action::RouteStatus,
            shell::Action::Preview,
            shell::Action::Expand,
            shell::Action::New,
            shell::Action::Sessions,
            shell::Action::Filter,
            shell::Action::Details,
            shell::Action::Activity,
            shell::Action::Artifacts,
            shell::Action::Edits,
            shell::Action::Overview,
            shell::Action::Open,
            shell::Action::Compose,
        ];
        if let Some(action) = shell::Action::for_key(key.code, &workspace_actions)
            .filter(|action| *action != shell::Action::Filter || self.view == View::Conversation)
        {
            return self.activate(action, root, application);
        }
        match key.code {
            KeyCode::Char('?') => self.open_help(),
            KeyCode::Char('o') if self.view == View::Conversation => {
                self.open_card_artifact(application)?
            }
            KeyCode::Char('e') if self.workspace.as_ref().is_some_and(|w| w.blocker.is_some()) => {
                self.inspect_blocker()
            }
            KeyCode::Char('H') => {
                self.attention_return = false;
                self.result_open = false;
                self.blocker_card = false;
                self.set_content_view(View::Conversation);
                self.focus = Focus::Events;
            }
            KeyCode::Char('b') => {
                self.blocker_card = true;
                self.set_content_view(View::Conversation);
                self.focus = Focus::Events;
            }
            KeyCode::Char('r') => self.open_restart(application),
            KeyCode::Char('q') if self.runner.is_none() && self.manager_job.is_none() => {
                return Ok(true)
            }
            KeyCode::Char('q') => self.notice = if self.manager_job.is_some() {
                "Manager request active; wait for its result. /cancel-manager stops future retries."
            } else if self.runner.as_ref().is_some_and(|worker|worker.workspace_outcome.is_some()) {
                "Workspace action active; wait for recorded results. k stops before the next import file."
            } else {
                "Agent running; wait for its result before exiting."
            }
            .into(),
            KeyCode::Tab | KeyCode::Right => {
                self.shell.actions_focus = true;
                self.shell.action_index = 0;
            }
            KeyCode::Esc | KeyCode::Left => self.focus_left(),
            KeyCode::Char('u') if self.view == View::Edits => {
                self.prepare_revert(application, false)
            }
            KeyCode::Char('U') if self.view == View::Edits => {
                self.prepare_revert(application, true)
            }
            KeyCode::Char('m') if self.view == View::Artifacts => {
                self.render_markdown = !self.render_markdown;
                self.detail_scroll = 0;
            }
            KeyCode::Char('/') => {
                self.set_message_mode(compose::Mode::Command);
                self.focus_composer();
                if self.composer.is_empty() {
                    self.composer.push('/');
                }
            }
            KeyCode::Down => {
                if self.focus == Focus::Detail
                    || (self.blocker_card
                        && self.view == View::Conversation
                        && self.focus == Focus::Events)
                {
                    self.scroll_detail(1);
                } else {
                    self.navigate(1);
                }
            }
            KeyCode::Up => {
                if self.focus == Focus::Detail
                    || (self.blocker_card
                        && self.view == View::Conversation
                        && self.focus == Focus::Events)
                {
                    self.scroll_detail(-1);
                } else {
                    self.navigate(-1);
                }
            }
            KeyCode::Char('g') | KeyCode::Home => {
                if self.focus == Focus::Detail {
                    self.detail_scroll = 0;
                } else {
                    self.select_end(false);
                }
            }
            KeyCode::Char('G') | KeyCode::End => {
                if self.focus != Focus::Detail {
                    self.select_end(true);
                }
            }
            KeyCode::Char('v') if self.view == View::Artifacts => {
                let name = self.artifact().map(|a| a.name.clone()).or_else(|| {
                    self.events
                        .iter()
                        .rev()
                        .find(|e| e.kind == "artifact.created")
                        .map(|e| e.data.clone())
                });
                if let (Some(session), Some(name)) = (self.session(), name) {
                    match crate::tui::artifact_browser::Browser::open(application, session, &name) {
                        Ok(browser) => {
                            self.artifact_browser = Some(browser);
                            self.detail_scroll = 0;
                        }
                        Err(error) => {
                            self.raise_diagnostic(format!("Version history unavailable: {error:#}"))
                        }
                    }
                } else {
                    self.notice = "No artifact selected.".into();
                }
            }
            KeyCode::Char('v') if self.view == View::Conversation => self.toggle_verbose(),
            KeyCode::Char('d') if self.view == View::Conversation => self.toggle_diff(application)?,
            _ => {}
        }
        Ok(false)
    }
}
