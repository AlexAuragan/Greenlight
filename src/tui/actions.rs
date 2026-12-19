//! Typed UI commands and their shared shortcut/label definitions.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    ChatHistory,
    ConversationDetails,
    CopyCode,
    CopySelectedCode,
    CloseCode,
    SaveText,
    Inbox,
    InboxOpen,
    InboxEvidence,
    InboxScope,
    RefreshInbox,
    InboxRow(usize),
    RawEvidence,
    RawEvents,
    ExpandProgress,
    ProgressUp,
    ProgressRow(usize),
    CodeRow(usize),
    AnswerPending,
    Workspaces,
    RefreshWorkspaces,
    OpenWorkspace,
    WorkspaceBack,
    PrepareWorkspace,
    BindWorkspace,
    ContinueWorkspace,
    ToggleWorkspaceFile,
    ImportWorkspace,
    DiscardWorkspace,
    WorkspaceStatus,
    ChooseWorkspace,
    ConfirmWorkspace,
    CancelWorkspace,
    WorkspaceRow(usize),

    ContinueGuidance,
    ReviewGuidanceRestart,
    RouteStatus,
    DeliverRoute,
    WithdrawRoute,
    OpenProjectOwner,
    RefreshProject,
    Reviewers,
    RefreshReviewers,
    OpenReviewer,
    DrillAgent,
    InspectAgent,
    ChildConversation,
    RefreshChildConversation,
    RetryReviewer,
    StopReviewer,
    GuideReviewer,
    ReplyChild,
    SendChildReply,
    SendReviewer,
    RetrySaved,
    RetrySavedManager,
    RerunTool,
    McpOutcomes,
    InspectAttention,
    ReviewPermission,
    ReviewProviderRetry,
    ResumeProvider,
    FullDiagnostic,
    ConversationDump,
    RefreshDump,
    SaveDump,
    CopyDump,
    RecordedActivity,
    GiveInstructions,
    AskManager,
    GenerateSummary,
    LatestSummary,
    CancelSummary,
    Conversation,
    SendConversation,
    ReplyClarification,
    RecoverOwner,
    WriteGuidance,
    RestartReview,
    CompareBranches,
    StopManager,
    SendStep,
    SendQuestion,
    SendCommand,
    Commands,
    ManagerReplies,
    Recipient,
    Cancel,
    Continue,
    StartWorkflow,
    ClearGoal,
    BackWorkflow,
    RestoreInstruction,
    Workflow(usize),
    Overview,
    Report,
    ResultEvidence,
    ReviewEdits,
    GroupedReview,
    PreviousGroup,
    NextGroup,
    GroupSteps,
    GroupAttempts,
    PreviousHunk,
    NextHunk,
    FullDiff,
    ExportVerification,
    ExportNativePatch,
    RecordCheckpoint,
    EditArtifact,
    CommentArtifact,
    ArtifactComments,
    Versions,
    Provenance,
    Compare,
    Sessions,
    Compose,
    Details,
    Help,
    More,
    Close,
    Mouse,
    Activity,
    Artifacts,
    Edits,
    New,
    Open,
    ReturnLive,
    Copy,
    CopyQuestion,
    Editor,
    Filter,
    Usage,
    Technical,
    Provider,
    Requests,
    OpenRequest,
    UsageAccounting,
    DetailsBack,
    UsageRequest(usize),
    Reviewer(usize),
    OpenCandidate,
    CloseNavigator,
    ClearSearch,
    NavSearch,
    RetryDiscovery,
    OpenEdit,
    KeepFile,
    KeepAll,
    RevertFile,
    RevertAll,
    ConfirmRevert,
    CancelRevert,
    EditAll,
    ReviewOpen,
    ReviewBack,
    Follow,
    Stop,
    Preview,
    Expand,
    Caret(u16, u16),
    Decision(char),
    Event(i64),
    Artifact(i64),
    Session(usize),
    Edit(usize),
}
impl Action {
    pub(super) fn label(self) -> &'static str {
        if let Some(binding) = BINDINGS.iter().find(|binding| binding.action == self) {
            return binding.label;
        }
        match self {
            Self::ProgressUp => "[Left] Up one level",
            Self::DrillAgent => "[Right] Agent activity",
            Self::OpenReviewer => "[Enter] Chat with agent",
            Self::InspectAttention => "Inspect evidence",
            Self::ConversationDump => "Conversation dump",
            Self::FullDiagnostic => "Full diagnostic",
            Self::RecordedActivity => "Recorded activity",
            Self::GiveInstructions => "Give instructions",
            Self::AskManager => "Ask manager",
            Self::GenerateSummary => "Generate summary (uses model)",
            Self::LatestSummary => "Latest summary",
            Self::CancelSummary => "Stop summary",
            Self::Conversation => "Conversation",
            Self::SendConversation => "Send message",
            Self::ReplyClarification => "Reply to clarification",
            Self::RecoverOwner => "Recover owner",
            Self::WriteGuidance => "Recovery guidance",
            Self::RestartReview => "Restart review",
            Self::CompareBranches => "Compare branches",
            Self::StopManager => "Stop manager retries",
            Self::SendStep => "Send & resume",
            Self::SendQuestion => "Send question",
            Self::SendCommand => "Run command",
            Self::SendReviewer => "[Enter] Queue guidance",
            Self::SendChildReply => "Send reply",
            Self::Commands => "Commands",
            Self::ManagerReplies => "Manager replies",
            Self::Recipient => "Change recipient",
            Self::Cancel => "Cancel",
            Self::Continue => "Continue",
            Self::StartWorkflow => "Start workflow",
            Self::ClearGoal => "Clear draft",
            Self::BackWorkflow => "Back",
            Self::RestoreInstruction => "Restore instructions",
            Self::Compare => "Compare previous",
            Self::OpenCandidate => "Open selected",
            Self::CloseNavigator => "Back",
            Self::ClearSearch => "Clear search",
            Self::RetryDiscovery => "Retry discovery",
            Self::OpenEdit => "Open selected diff",
            Self::KeepFile => "Keep file",
            Self::KeepAll => "Keep all",
            Self::RevertFile => "Preview file revert",
            Self::RevertAll => "Preview all reverts",
            Self::EditAll => "All files",
            Self::ReviewBack => "Back to review",
            Self::Usage => "Usage",
            Self::Technical => "Technical details",
            Self::Provider => "Provider / API key",
            Self::Requests => "Request details",
            Self::OpenRequest => "Open request",
            Self::UsageAccounting => "Full accounting",
            Self::DetailsBack => "Back",
            Self::UsageRequest(_) => "Request",
            Self::Follow => "Follow latest",
            _ => "Select",
        }
    }
}

pub(super) struct Binding {
    pub action: Action,
    pub key: KeyCode,
    pub label: &'static str,
}

macro_rules! binding {
    ($action:ident, $key:literal, $name:literal) => {
        Binding {
            action: Action::$action,
            key: KeyCode::Char($key),
            label: concat!("[", $key, "] ", $name),
        }
    };
}

pub(super) const BINDINGS: &[Binding] = &[
    binding!(ConversationDetails, 'D', "Conversation details"),
    binding!(ChatHistory, 'b', "History"),
    binding!(InspectAgent, 'e', "Agent report / status"),
    binding!(CopyCode, 'c', "Copy code"),
    binding!(SaveText, 'w', "Save text"),
    Binding {
        action: Action::CopySelectedCode,
        key: KeyCode::Enter,
        label: "[Enter] Copy",
    },
    Binding {
        action: Action::CloseCode,
        key: KeyCode::Esc,
        label: "[Esc] Back",
    },
    binding!(RawEvidence, 'z', "Raw evidence"),
    binding!(RawEvents, 'v', "Progress / raw events"),
    Binding {
        action: Action::ExpandProgress,
        key: KeyCode::Char(' '),
        label: "[Space] Expand records",
    },
    binding!(Inbox, '4', "Inbox"),
    binding!(AnswerPending, 'a', "Answer next question"),
    binding!(InboxScope, 'p', "Session / project"),
    binding!(RefreshInbox, 'R', "Refresh Inbox"),
    binding!(InboxEvidence, 'e', "Inspect request"),
    Binding {
        action: Action::InboxOpen,
        key: KeyCode::Enter,
        label: "[Enter] Open request",
    },
    binding!(Workspaces, 'w', "Workspaces"),
    binding!(RefreshWorkspaces, 'R', "Refresh"),
    Binding {
        action: Action::OpenWorkspace,
        key: KeyCode::Enter,
        label: "[Enter] Open",
    },
    Binding {
        action: Action::WorkspaceBack,
        key: KeyCode::Esc,
        label: "[Esc] Back",
    },
    Binding {
        action: Action::ToggleWorkspaceFile,
        key: KeyCode::Char(' '),
        label: "[Space] Select",
    },
    binding!(PrepareWorkspace, 'p', "Prepare copy"),
    binding!(BindWorkspace, 'b', "Bind copy"),
    binding!(ContinueWorkspace, 't', "Continue child"),
    binding!(ImportWorkspace, 'i', "Review import"),
    binding!(DiscardWorkspace, 'x', "Discard copy"),
    binding!(WorkspaceStatus, 'u', "Import status"),
    binding!(ChooseWorkspace, 'o', "Choose this copy"),
    binding!(ConfirmWorkspace, 'y', "Confirm"),
    binding!(CancelWorkspace, 'n', "Cancel"),
    binding!(ContinueGuidance, 'v', "Continue after review"),
    binding!(ReviewGuidanceRestart, 'g', "Review restart"),
    binding!(RouteStatus, 'G', "Instruction delivery"),
    binding!(DeliverRoute, 'g', "Deliver original"),
    binding!(WithdrawRoute, 'w', "Withdraw instruction"),
    binding!(OpenProjectOwner, 'O', "Open owner"),
    binding!(RefreshProject, 'R', "Refresh project"),
    binding!(ResumeProvider, 't', "Continue step"),
    binding!(ReviewProviderRetry, 'a', "Review retry"),
    binding!(ReviewPermission, 'a', "Review permission"),
    binding!(RefreshDump, 'R', "Refresh"),
    binding!(CopyDump, 'C', "Copy full dump"),
    binding!(SaveDump, 'w', "Save full dump"),
    binding!(Overview, 's', "Overview"),
    binding!(Report, 'o', "Read final report"),
    binding!(ResultEvidence, 'e', "Full result"),
    binding!(ReviewEdits, '3', "Review edits"),
    binding!(GroupedReview, 'g', "Grouped review"),
    binding!(PreviousGroup, '[', "Previous group"),
    binding!(NextGroup, ']', "Next group"),
    binding!(GroupSteps, 't', "Group by step"),
    binding!(GroupAttempts, 't', "Group by attempt"),
    binding!(PreviousHunk, '[', "Previous hunk"),
    binding!(NextHunk, ']', "Next hunk"),
    binding!(FullDiff, 'D', "Full file diff"),
    binding!(ExportNativePatch, 'J', "Export native patch"),
    binding!(RecordCheckpoint, 'K', "Record checkpoint"),
    binding!(ExportVerification, 'V', "Export verification evidence"),
    binding!(EditArtifact, 'e', "Edit artifact (new version)"),
    binding!(CommentArtifact, 'N', "Add review comment"),
    binding!(ArtifactComments, 'b', "Review comments"),
    binding!(Versions, 'v', "Versions"),
    binding!(Provenance, 'p', "Version details"),
    binding!(Sessions, 'f', "Sessions"),
    binding!(Compose, 'i', "Compose"),
    binding!(Details, 'c', "Details"),
    binding!(Help, 'h', "Help"),
    binding!(More, '.', "More"),
    binding!(Activity, '1', "Activity"),
    binding!(Artifacts, '2', "Artifacts"),
    binding!(Edits, '3', "Edits"),
    binding!(Copy, 'C', "Copy"),
    binding!(CopyQuestion, 'C', "Copy question"),
    binding!(Editor, 'E', "Editor"),
    binding!(Filter, 'F', "Filter"),
    binding!(New, 'n', "New session"),
    binding!(Preview, 'P', "Toggle preview"),
    binding!(Expand, 'Z', "Expand preview"),
    binding!(Reviewers, 'B', "Agents"),
    binding!(RefreshReviewers, 'R', "Refresh agents"),
    Binding {
        action: Action::OpenReviewer,
        key: KeyCode::Enter,
        label: "[Enter] Chat with agent",
    },
    Binding {
        action: Action::DrillAgent,
        key: KeyCode::Right,
        label: "[Right] Agent activity",
    },
    Binding {
        action: Action::ProgressUp,
        key: KeyCode::Left,
        label: "[Left] Up one level",
    },
    binding!(ChildConversation, 'v', "Full agent transcript"),
    binding!(RefreshChildConversation, 'R', "Refresh child conversation"),
    binding!(GuideReviewer, 'g', "Guide selected reviewer"),
    binding!(ReplyChild, 'r', "Reply to selected child"),
    binding!(StopReviewer, 'x', "Stop selected reviewer"),
    binding!(RetryReviewer, 't', "Retry selected reviewer"),
    binding!(RetrySaved, 't', "Continue saved work"),
    binding!(RetrySavedManager, 'T', "Retry saved manager"),
    binding!(McpOutcomes, 'Y', "MCP outcomes"),
    binding!(RerunTool, 'R', "Run tool again"),
    binding!(Stop, 'k', "Stop"),
    binding!(Mouse, 'M', "Toggle mouse"),
    binding!(ReviewOpen, 'e', "Full evidence"),
    binding!(NavSearch, 'f', "Search"),
    binding!(ConfirmRevert, 'y', "Revert"),
    binding!(CancelRevert, 'n', "Cancel"),
    Binding {
        action: Action::ReturnLive,
        key: KeyCode::Enter,
        label: "[Enter] Live output",
    },
    Binding {
        action: Action::Open,
        key: KeyCode::Enter,
        label: "[Enter] Open selected",
    },
    Binding {
        action: Action::Close,
        key: KeyCode::Esc,
        label: "[Esc] Back",
    },
];

impl Action {
    pub(super) fn matches_key(self, key: KeyCode) -> bool {
        BINDINGS
            .iter()
            .any(|binding| binding.action == self && binding.key == key)
            || self == Self::Help && key == KeyCode::Char('?')
    }
    pub(super) fn for_key(key: KeyCode, available: &[Self]) -> Option<Self> {
        available
            .iter()
            .copied()
            .find(|action| action.matches_key(key))
    }
}

impl App {
    pub(super) fn submit_new_session(&mut self, root: &Path, store: &Store) -> Result<()> {
        if self.new_session.is_none() {
            return Ok(());
        }
        let form = self.new_session.as_mut().unwrap();
        if form.goal.is_none() {
            if let Some(choice) = form.workflows.get(form.cursor) {
                if let Some(error) = &choice.error {
                    form.error = Some(error.clone());
                } else {
                    form.goal = Some(self.compose.creation_goal.clone());
                    self.goal_editor.reset();
                    form.error = None;
                }
            }
        } else {
            match form.create(root, store) {
                Ok(session) => {
                    self.new_session = None;
                    self.session_query.clear();
                    self.requested_session = Some(session.id.clone());
                    self.diagnostic = None;
                    self.context_detail = None;
                    self.details.close();
                    self.refresh(store)?;
                    self.focus = Focus::Events;
                    let project_busy = match store.ensure_project_available() {
                        Ok(()) => None,
                        Err(error) => Some(format!("Created; not started — {error:#}")),
                    };
                    if project_busy.is_none() {
                        self.runner = Some(tui_actions::resume(
                            root.to_path_buf(),
                            session.id,
                            String::new(),
                        ));
                    }
                    self.set_content_view(View::Conversation);
                    self.follow_activity = true;
                    self.activity_query.clear();
                    self.compose.creation_goal.clear();
                    self.compose.creation_workflow.clear();
                    self.notice = project_busy.unwrap_or_else(|| "Starting workflow. Model output and approval requests will appear here.".into());
                }
                Err(error) => form.error = Some(format!("Cannot create session: {error:#}")),
            }
        }
        Ok(())
    }

    pub(super) fn open_selection(&mut self, root: &Path, store: &Store) -> Result<()> {
        if self.permission_popup_visible() {
            return Ok(());
        }
        if self.human_review().is_some() {
            self.checkpoint_open(store);
        } else if self.new_session.is_some() {
            self.submit_new_session(root, store)?;
        } else if self.searching {
            self.searching = false;
            self.refresh(store)?;
        } else if self.details.page == Some(details::Page::Requests) {
            if self.details.selected_call().is_some() {
                self.open_run_details(details::Page::Request, store);
            }
        } else if let Some(browser) = &mut self.artifact_browser {
            browser.reading = !browser.reading;
            self.detail_scroll = 0;
        } else if self.result_open && self.view == View::Conversation {
            self.result_open = false;
            self.focus = Focus::Events;
            self.detail_scroll = 0;
        } else if self.view == View::Edits {
            self.shell.actions_focus = true;
            self.shell.action_index = 0;
        } else if self.blocker_card
            && self.view == View::Conversation
            && self.focus == Focus::Events
        {
            self.inspect_blocker();
        } else if self.focus == Focus::Detail {
            self.focus_left();
        } else if self.view == View::Conversation && self.grouped_activity() {
            self.open_progress_selection(root, store)?;
        } else if self.focus == Focus::Sessions {
            self.open_candidate(store)?;
        } else {
            self.inspector_open = true;
            self.focus = Focus::Detail;
            self.follow_activity = false;
        }
        Ok(())
    }

    pub(super) fn close_surface(&mut self, store: &Store) -> Result<()> {
        if self.help {
            self.help = false;
            self.refresh_checkpoint(store);
            self.detail_scroll = self.shell.help_scroll;
        } else if self.permission_popup_visible() {
            self.dismiss_permission();
        } else if self.human_review().is_some() && self.checkpoint.reading {
            self.checkpoint_back(store);
        } else if self.approval_visible() {
            self.deliver_checked_approval('n', store)?;
        } else if self.shell.more {
            self.shell.more = false;
        } else if self.new_session.is_some() {
            self.remember_creation();
            self.new_session = None;
            self.notice = "New session cancelled.".into();
        } else if self.searching {
            self.searching = false;
            self.session_query.clear();
            self.refresh(store)?;
        } else if self.activity_filtering {
            self.activity_query.clear();
            self.commit_activity_filter();
            self.activity_filtering = false;
            self.filter_activity();
        } else if self.edits.pending.is_some() {
            self.edits.pending = None;
            self.detail_scroll = 0;
            self.notice = "Revert cancelled; no files changed.".into();
        } else if self.artifact_browser.is_some() {
            self.artifact_browser = None;
            self.detail_scroll = 0;
        } else if self.diagnostic.is_some() || self.context_detail.is_some() {
            self.clear_diagnostic();
            if self.details.page != Some(details::Page::Workspaces) {
                self.details.close();
            }
            let previous_scroll = self.compose.details_scroll.take();
            let returning_to_chat = self
                .context_detail
                .as_ref()
                .is_some_and(|text| text.starts_with("Conversation details ·"))
                && self.focus == Focus::Compose
                && self.conversing_with_child();
            self.context_detail = None;
            self.detail_scroll = if returning_to_chat {
                previous_scroll.unwrap_or(0)
            } else {
                0
            };
        } else if self.details.page == Some(details::Page::Workspaces) {
            self.workspace_back(store);
        } else if self.details.page.is_some() {
            self.back_run_details(store);
        } else if self.restart_plan.is_some() || !self.restart_choices.is_empty() {
            self.restart_plan = None;
            self.restart_route = None;
            self.restart_choices.clear();
            self.notice = "Restart cancelled; no files modified.".into();
        } else if self.focus == Focus::Compose {
            self.focus = self.focus_before_compose;
            self.return_from_agent_chat(store);
        } else if self.result_open && self.view == View::Conversation {
            self.result_open = false;
            self.focus = Focus::Events;
            self.detail_scroll = 0;
        } else {
            self.focus_left();
        }
        Ok(())
    }
}

/// Input ownership for decisions; Help never forwards a key to the layer below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DecisionLayer {
    Help,
    Permission,
    HumanEvidence,
    HumanChoice,
    Revert,
    WorkspaceConfirm,
    Workspace,
}

impl App {
    pub(super) fn decision_layer(&self) -> DecisionLayer {
        if self.help {
            DecisionLayer::Help
        } else if self.permission_popup_visible() {
            DecisionLayer::Permission
        } else if self.approval_visible() {
            if self.human_review().is_some() && self.checkpoint.reading {
                DecisionLayer::HumanEvidence
            } else {
                DecisionLayer::HumanChoice
            }
        } else if self.child_workspaces.pending.is_some()
            && self.details.page == Some(details::Page::Workspaces)
        {
            DecisionLayer::WorkspaceConfirm
        } else if self.edits.pending.is_some() {
            DecisionLayer::Revert
        } else {
            DecisionLayer::Workspace
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_keys_and_direct_commands_have_the_same_effects() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "goal", "work").unwrap();
        for action in [
            Action::Activity,
            Action::Artifacts,
            Action::Edits,
            Action::Details,
            Action::Compose,
            Action::Preview,
            Action::Expand,
            Action::New,
            Action::Sessions,
            Action::Filter,
        ] {
            let binding = BINDINGS
                .iter()
                .find(|binding| binding.action == action)
                .unwrap();
            let mut keyboard = App::new(Some(&session.id));
            let mut button = App::new(Some(&session.id));
            keyboard.refresh(&store).unwrap();
            button.refresh(&store).unwrap();
            keyboard
                .on_key(
                    KeyEvent::new(binding.key, KeyModifiers::NONE),
                    root.path(),
                    &store,
                )
                .unwrap();
            button.activate(action, root.path(), &store).unwrap();
            assert_eq!(
                (keyboard.view, keyboard.focus, keyboard.details.page),
                (button.view, button.focus, button.details.page),
                "{action:?}"
            );
            assert_eq!(
                (
                    keyboard.shell.preview,
                    keyboard.shell.expanded,
                    keyboard.new_session.is_some()
                ),
                (
                    button.shell.preview,
                    button.shell.expanded,
                    button.new_session.is_some()
                ),
                "{action:?}"
            );
            assert_eq!(keyboard.diagnostic, button.diagnostic, "{action:?}");
        }
    }

    #[test]
    fn help_owns_commands_above_a_pending_decision() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let mut app = App::new(None);
        app.approval = Some(ApprovalPrompt {
            origin: None,
            live: Default::default(),
            request_id: uuid::Uuid::new_v4(),
            review: None,
            content: "fixture".into(),
            mode: ApprovalMode::Tool,
            command: None,
        });
        assert_eq!(app.decision_layer(), DecisionLayer::Permission);
        app.activate(Action::Help, root.path(), &store).unwrap();
        assert!(!app.help);
        app.dismiss_permission();
        app.activate(Action::Help, root.path(), &store).unwrap();
        assert_eq!(app.decision_layer(), DecisionLayer::Help);
        app.activate(Action::Decision('y'), root.path(), &store)
            .unwrap();
        app.activate(Action::Compose, root.path(), &store).unwrap();
        assert!(app.approval.is_some());
        assert_ne!(app.focus, Focus::Compose);
        app.activate(Action::Close, root.path(), &store).unwrap();
        assert_eq!(app.decision_layer(), DecisionLayer::Workspace);
        assert!(app.approval_hidden);
        app.reopen_permission();
        assert_eq!(app.decision_layer(), DecisionLayer::Permission);
    }
    #[test]
    fn closing_filter_by_button_restores_the_same_rows_as_escape() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "goal", "work").unwrap();
        let mut keyboard = App::new(Some(&session.id));
        let mut button = App::new(Some(&session.id));
        for app in [&mut keyboard, &mut button] {
            app.refresh(&store).unwrap();
            app.activity_query = "no matching event".into();
            app.activity_filtering = true;
            app.filter_activity();
            assert!(app.events.is_empty());
        }
        keyboard
            .on_key(
                KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
                root.path(),
                &store,
            )
            .unwrap();
        button.activate(Action::Close, root.path(), &store).unwrap();
        assert!(!button.activity_filtering);
        assert!(button.activity_query.is_empty());
        assert!(!button.events.is_empty());
        assert_eq!(button.events.len(), keyboard.events.len());
    }
}
