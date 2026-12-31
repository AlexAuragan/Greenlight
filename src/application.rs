//! In-process application port. No widgets, focus state or competing worker.
use crate::{
    store::{AttemptInfo, Session, Store},
    tui_actions::{self, Runner, WorkspaceWork},
};
use anyhow::{bail, Context, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub session: String,
    pub branch: String,
}
impl From<&Session> for Target {
    fn from(session: &Session) -> Self {
        Self {
            session: session.id.clone(),
            branch: session.active_branch.clone(),
        }
    }
}
pub type RecordedEvent = (i64, String, String, String);
/// Current viewer settings only; provider credentials are already masked.
#[derive(Clone, Debug)]
pub struct ViewerConfiguration {
    pub model: String,
    pub budgets: crate::model_budget::Config,
    pub model_roles: crate::config::ModelRoles,
    pub provider: crate::provider::ConnectionInfo,
    pub manager_enabled: bool,
}
/// Project-bound observation, not an atomic configuration revision or execution grant.
#[derive(Clone, Debug)]
pub struct ProjectState {
    pub writes: std::result::Result<(), String>,
    pub mcp_pending: bool,
    pub ownership: std::result::Result<Option<crate::project_execution::ProjectConflict>, String>,
    pub configuration: Option<ViewerConfiguration>,
    pub state_directory: std::path::PathBuf,
    pub sandbox_capabilities: String,
}
#[derive(Clone, Debug)]
pub struct SessionCatalog {
    pub sessions: Vec<Session>,
    pub activity: crate::session_picker::Activity,
}
#[derive(Clone, Debug)]
pub enum HistoryView {
    Complete(crate::store::History),
    Preview {
        events: Vec<RecordedEvent>,
        reason: String,
    },
}
#[derive(Clone, Debug)]
pub struct ChildTarget {
    pub checkpoint: String,
    pub job: String,
    pub attempt: Option<String>,
    pub question: Option<crate::child_agent::Question>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConversationTarget {
    pub checkpoint: String,
    pub job: String,
    pub attempt: Option<String>,
    pub question: Option<String>,
}
impl From<&ChildTarget> for ConversationTarget {
    fn from(target: &ChildTarget) -> Self {
        Self {
            checkpoint: target.checkpoint.clone(),
            job: target.job.clone(),
            attempt: target.attempt.clone(),
            question: target.question.as_ref().map(|question| question.id.clone()),
        }
    }
}
impl ConversationTarget {
    pub fn matches(&self, actual: &ChildTarget) -> bool {
        self.job == actual.job && self.attempt == actual.attempt
            && self.question.as_deref() == actual.question.as_ref().map(|question|question.id.as_str())
            // Questions survive sibling checkpoint progress. Guidance retains
            // its exact checkpoint guard, matching the existing native paths.
            && (self.question.is_some() || self.checkpoint == actual.checkpoint)
    }
}
#[derive(Clone, Debug)]
pub struct ReviewerSummary {
    pub target: ChildTarget,
    pub status: crate::reviewer_state::ReviewerState,
    pub report_saved: bool,
    pub needs_input: bool,
    pub error: Option<String>,
}
#[derive(Clone, Debug)]
pub struct Reviewers {
    pub current: bool,
    pub jobs: Vec<ReviewerSummary>,
}
#[derive(Clone, Debug)]
pub enum ChatEntry {
    Question { id: Option<String>, text: String },
    Human { text: String, delivered: bool },
    ToolRequest(serde_json::Value),
    ToolResult { text: String, failed: bool },
    ProtocolError(String),
    ModelResponse(String),
}
#[derive(Clone, Debug)]
pub struct ChildConversation {
    pub target: ChildTarget,
    pub entries: Vec<(i64, ChatEntry)>,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ArtifactDraft {
    pub name: String,
    pub source: i64,
    pub latest: i64,
    pub content: String,
}
#[derive(Clone, Debug)]
pub enum ArtifactChange {
    Revision { latest: i64, content: String },
    Comment { text: String },
}
#[derive(Clone, Debug, PartialEq)]
pub enum Query {
    NativeEdit {
        event: i64,
    },
    Session,
    EventBody {
        event: i64,
    },
    TechnicalEvidence {
        attempt: Option<String>,
    },
    ProviderEvidence {
        request: Option<String>,
    },
    BudgetStatus {
        config: Box<crate::model_budget::Config>,
    },
    LatestSummary,
    CompareBranches,
    ConversationDump,
    ManagerContext,
    InboxChild {
        job: String,
        attempt: Option<String>,
        question: Option<String>,
    },
    WorkspaceCopies,
    WorkspaceProposal {
        workspace: String,
    },
    WorkspaceStatus {
        workspace: String,
    },
    WorkspaceCopyStamp {
        workspace: String,
    },
    RevertPreview {
        selection: Box<crate::edit_review::Selection>,
    },
    RevertCurrent {
        cutoff: Option<i64>,
    },
    ValidateHumanReview {
        review: Box<crate::approval_prompt::HumanReview>,
        worker_session: Option<String>,
    },
    GuidanceHold,
    ManagerClarifications,
    ManagerReply {
        event: i64,
    },
    SummaryResult {
        event: i64,
    },
    ManagerRoutes,
    SavedRequest {
        manager: bool,
    },
    RestartCandidates,
    RestartPreview {
        candidate: crate::tui_actions::RestartCandidate,
    },
    ManagerRestartPreview {
        message: String,
    },
    ArtifactDraft {
        name: String,
        source: i64,
        comment: bool,
    },
    ReviewerInspection,
    ReviewerTranscript {
        capture: ReviewerCapture,
        job: String,
    },
    GroupedEdits,
    Artifacts {
        step: String,
    },
    ArtifactVersions {
        name: String,
    },
    Artifact {
        name: String,
        event: i64,
    },
    ArtifactComments {
        name: String,
        event: i64,
    },
    ArtifactProvenance {
        name: String,
        event: i64,
    },
    NativeEdits,
    Usage,
    History,
    ExecutionState,
    Workspace,
    Reviewers,
    ChildConversation(ConversationTarget),
    Attempts,
}
#[derive(Clone, Debug)]
pub enum Value {
    NativeEdit(crate::store::WorkspaceEdit),
    Session(Session),
    EventBody(String),
    TechnicalEvidence(Box<TechnicalEvidence>),
    ProviderEvidence(Option<Box<ProviderEvidence>>),
    BudgetStatus(String),
    LatestSummary(Option<Box<crate::summarizer::SavedSummary>>),
    CompareBranches(String),
    ConversationDump(Box<crate::conversation_dump::Dump>),
    ManagerContext(Box<crate::manager::Snapshot>),
    InboxChild(Box<InboxChild>),
    WorkspaceCopies(Box<WorkspaceCopies>),
    WorkspaceProposal(Box<crate::child_import::Review>),
    WorkspaceStatus(String),
    WorkspaceCopyStamp(String),
    RevertReview(Box<RevertReview>),
    RevertCurrent,
    HumanReviewValid,
    GuidanceHold(crate::manager_inbox::GuidanceHold),
    ManagerClarifications(Vec<crate::manager::Clarification>),
    ManagerReply(Box<crate::manager::Reply>),
    SummaryResult(Box<crate::summarizer::SavedSummary>),
    ManagerRoutes(Vec<crate::manager_delivery::Route>),
    SavedRequest(Option<crate::continuation::SavedRequest>),
    RestartCandidates(Vec<crate::tui_actions::RestartCandidate>),
    RestartReview(Box<RestartReview>),
    ArtifactDraft(ArtifactDraft),
    ReviewerInspection(Option<Box<ReviewerInspection>>),
    ReviewerTranscript(String),
    GroupedEdits(Box<crate::edit_groups::Review>),
    Artifacts(Vec<crate::store::ArtifactMetadata>),
    ArtifactVersions(Vec<crate::artifact_history::Version>),
    Artifact(crate::store::Artifact),
    ArtifactComments(String),
    ArtifactProvenance(String),
    NativeEdits(crate::edit_review::Snapshot),
    Usage(Box<crate::usage::Report>),
    History(HistoryView),
    ExecutionState(crate::session_execution::ExecutionState),
    Workspace(Box<crate::workspace_view::SessionWorkspace>),
    Reviewers(Option<Reviewers>),
    ChildConversation(Box<ChildConversation>),
    Attempts(Vec<AttemptInfo>),
}
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub target: Target,
    /// Connection-local read generation, not a durable revision or command grant.
    pub revision: (u64, i64),
    pub value: Value,
}
impl Snapshot {
    pub fn unpack(self, expected: &Target) -> Result<((u64, i64), Value)> {
        if self.target != *expected {
            bail!("Application snapshot scope changed; refresh without retargeting");
        }
        Ok((self.revision, self.value))
    }
}
#[derive(Clone, Debug)]
pub enum Command {
    ExportRecorded {
        target: Target,
        kind: RecordedExport,
    },
    RecordCheckpoint {
        target: Target,
        label: String,
    },
    KeepEdits {
        target: Target,
        selection: Box<crate::edit_review::Selection>,
    },
    ConfirmRevert {
        review: Box<RevertReview>,
    },
    AskManager {
        target: Target,
        text: String,
        parent: Option<i64>,
        automatic: bool,
    },
    Summarize {
        target: Target,
    },
    AcceptRoute {
        target: Target,
        event: i64,
    },
    WithdrawRoute {
        target: Target,
        message: String,
    },
    ContinueGuidance {
        target: Target,
        hold: crate::manager_inbox::GuidanceHold,
    },
    RetrySaved {
        target: Target,
        request: crate::continuation::SavedRequest,
    },
    ResumeStep {
        target: Target,
        step: String,
        instruction: String,
    },
    RerunTool {
        target: Target,
        request: i64,
    },
    ConfirmRestart {
        review: RestartReview,
    },
    ContinueRoute {
        target: Target,
        message: String,
    },
    RecoverOwner {
        target: Target,
    },
    StartSession {
        target: Target,
        step: String,
    },
    ReviewArtifact {
        target: Target,
        name: String,
        source: i64,
        change: ArtifactChange,
    },
    StopReviewer {
        target: Target,
        checkpoint: String,
        job: String,
    },
    Workspace {
        target: Target,
        work: WorkspaceWork,
    },
    ChildMessage {
        target: Target,
        child: ConversationTarget,
        text: String,
    },
    ContinueReviewer {
        target: Target,
        checkpoint: String,
        job: String,
    },
}
impl Command {
    pub fn target(&self) -> &Target {
        match self {
            Self::ExportRecorded { target, .. } | Self::RecordCheckpoint { target, .. } => target,
            Self::ConfirmRestart { review } => &review.target,
            Self::ConfirmRevert { review } => &review.target,
            Self::KeepEdits { target, .. } => target,
            Self::AskManager { target, .. }
            | Self::Summarize { target }
            | Self::AcceptRoute { target, .. }
            | Self::WithdrawRoute { target, .. }
            | Self::ContinueGuidance { target, .. }
            | Self::RetrySaved { target, .. }
            | Self::ResumeStep { target, .. }
            | Self::RerunTool { target, .. } => target,
            Self::ContinueRoute { target, .. }
            | Self::RecoverOwner { target }
            | Self::StartSession { target, .. }
            | Self::ReviewArtifact { target, .. }
            | Self::StopReviewer { target, .. }
            | Self::Workspace { target, .. }
            | Self::ChildMessage { target, .. }
            | Self::ContinueReviewer { target, .. } => target,
        }
    }
}
#[derive(Clone, Debug)]
pub struct ReviewerContinuation {
    pub checkpoint: String,
    pub job: String,
}
pub enum Submission {
    Exported {
        path: std::path::PathBuf,
    },
    CheckpointRecorded {
        event: i64,
    },
    EditsKept {
        count: usize,
    },
    EditsReverted,
    ManagerSaved {
        message: String,
        error: String,
    },
    RouteAccepted(crate::manager_delivery::AcceptedRoute),
    DecisionRecorded,
    ManagerWorker(tui_actions::ManagerJob),
    Restarted {
        session: Session,
        route: Option<RestartDelivery>,
    },
    OwnerRecovered {
        message: String,
    },
    ArtifactReviewed {
        changed: bool,
    },
    Worker(Runner),
    Saved {
        continuation: Option<ReviewerContinuation>,
    },
}
impl Submission {
    pub fn into_worker(self) -> Result<Runner> {
        match self {
            Self::Worker(worker) => Ok(worker),
            Self::Exported { .. }
            | Self::CheckpointRecorded { .. }
            | Self::EditsKept { .. }
            | Self::EditsReverted
            | Self::ManagerSaved { .. }
            | Self::RouteAccepted(_)
            | Self::DecisionRecorded
            | Self::ManagerWorker(_)
            | Self::Restarted { .. }
            | Self::OwnerRecovered { .. }
            | Self::ArtifactReviewed { .. }
            | Self::Saved { .. } => {
                bail!("Application command did not start a worker")
            }
        }
    }
}
pub trait Application {
    fn lookup_session(&self, id: &str) -> Result<Session>;
    fn save_text(&self, kind: TextExport, text: &str) -> Result<std::path::PathBuf>;
    fn mcp_report(&self) -> Result<String>;
    fn acknowledge_mcp(&self, intent: &str, note: &str) -> Result<()>;
    fn workflows(&self) -> Result<Vec<crate::session_picker::WorkflowChoice>>;
    fn create_session(&self, workflow: &str, goal: &str) -> Result<Session>;
    fn project(&self) -> Result<ProjectState>;
    fn sessions(&self) -> Result<SessionCatalog>;
    fn generation(&self) -> Result<(u64, i64)>;
    fn pending_interactions(
        &self,
        scope: Option<&Target>,
        cursor: Option<&PendingCursor>,
    ) -> Result<PendingPage>;
    fn query(&self, target: &Target, query: Query) -> Result<Snapshot>;
    fn submit(&self, command: Command) -> Result<Submission>;
}

pub struct LiveApplication<'a> {
    store: &'a Store,
    observations: refresh::Observations,
}
impl<'a> LiveApplication<'a> {
    pub fn new(store: &'a Store) -> Self {
        Self {
            store,
            observations: Default::default(),
        }
    }
    fn resolve(&self, target: &Target) -> Result<Session> {
        let session = self.store.session(&target.session)?;
        if session.active_branch != target.branch {
            bail!("Target changed: session branch changed; refresh without retargeting");
        }
        Ok(session)
    }
}
impl Application for LiveApplication<'_> {
    fn lookup_session(&self, id: &str) -> Result<Session> {
        self.store.session(id)
    }
    fn save_text(&self, kind: TextExport, text: &str) -> Result<std::path::PathBuf> {
        exports::save_text(self.store, kind, text)
    }
    fn mcp_report(&self) -> Result<String> {
        self.store.mcp_report()
    }
    fn acknowledge_mcp(&self, intent: &str, note: &str) -> Result<()> {
        self.store.acknowledge_mcp(intent, note)
    }
    fn workflows(&self) -> Result<Vec<crate::session_picker::WorkflowChoice>> {
        let root = self
            .store
            .directory
            .parent()
            .and_then(std::path::Path::parent)
            .context("Application project root unavailable")?;
        let choices = crate::session_picker::discover_using(root, |id, usage| {
            let observed = self
                .observations
                .workflows
                .borrow_mut()
                .observe(root, id, usage)?;
            Ok((
                observed.definition.title.clone(),
                observed.definition.steps.clone(),
            ))
        });
        self.observations.workflows.borrow_mut().retain(|id| {
            choices
                .as_ref()
                .is_ok_and(|choices| choices.iter().any(|choice| choice.id == id))
        });
        choices
    }

    fn create_session(&self, workflow: &str, goal: &str) -> Result<Session> {
        let root = self
            .store
            .directory
            .parent()
            .and_then(std::path::Path::parent)
            .context("Application project root unavailable")?;
        crate::session_picker::create_session(root, self.store, workflow, goal)
    }
    fn project(&self) -> Result<ProjectState> {
        let mcp_pending = self.store.has_pending_mcp()?;
        let ownership = self
            .store
            .project_status()
            .map_err(|error| format!("{error:#}"));
        let root = self
            .store
            .directory
            .parent()
            .and_then(std::path::Path::parent)
            .context("Application project root unavailable")?;
        let configuration = self.viewer_configuration(root);
        Ok(ProjectState {
            writes: self
                .store
                .ensure_no_pending_writes()
                .map_err(|error| format!("{error:#}")),
            mcp_pending,
            ownership,
            configuration,
            state_directory: self.store.directory.clone(),
            sandbox_capabilities: crate::verification_workspace::capabilities().into(),
        })
    }
    fn generation(&self) -> Result<(u64, i64)> {
        self.store.data_revision()
    }
    fn sessions(&self) -> Result<SessionCatalog> {
        self.session_catalog()
    }
    fn pending_interactions(
        &self,
        scope: Option<&Target>,
        cursor: Option<&PendingCursor>,
    ) -> Result<PendingPage> {
        self.read_pending(scope, cursor)
    }
    fn query(&self, target: &Target, query: Query) -> Result<Snapshot> {
        // Capture before reads so a concurrent commit invalidates the next
        // generation rather than tagging earlier data as newly current.
        let revision = self.store.data_revision()?;
        let session = self.resolve(target)?;
        let value = match query {
            Query::NativeEdit { event } => Value::NativeEdit(
                self.store
                    .workspace_edits(&session)?
                    .into_iter()
                    .find(|edit| edit.event_id == event)
                    .context("Edit snapshots missing for selected event")?,
            ),
            Query::Session => Value::Session(session.clone()),
            Query::EventBody { event } => Value::EventBody(self.store.event_body(&session, event)?),
            Query::TechnicalEvidence { attempt } => Value::TechnicalEvidence(Box::new(
                self.technical_evidence(&session, attempt.as_deref())?,
            )),
            Query::ProviderEvidence { request } => Value::ProviderEvidence(
                self.provider_evidence(&session, request.as_deref())?
                    .map(Box::new),
            ),
            Query::BudgetStatus { config } => {
                config.session.validate()?;
                Value::BudgetStatus(self.store.model_budget_status(&session, &config)?)
            }
            Query::LatestSummary => {
                Value::LatestSummary(self.store.latest_summary(&session)?.map(Box::new))
            }
            Query::CompareBranches => {
                Value::CompareBranches(self.compare_recorded_branches(&session)?)
            }
            Query::ConversationDump => {
                Value::ConversationDump(Box::new(crate::conversation_dump::Dump::load(
                    self.store,
                    &session.id,
                    Some(&session.active_branch),
                    false,
                )?))
            }
            Query::ManagerContext => Value::ManagerContext(Box::new(crate::manager::capture(
                self.inspection_root()?,
                self.store,
                &session.id,
                "preview",
                &[],
            )?)),
            Query::InboxChild {
                job,
                attempt,
                question,
            } => Value::InboxChild(Box::new(self.inbox_child(
                &session,
                &job,
                attempt.as_deref(),
                question.as_deref(),
            )?)),
            Query::WorkspaceCopies => {
                Value::WorkspaceCopies(Box::new(self.workspace_copies(&session)?))
            }
            Query::WorkspaceProposal { workspace } => Value::WorkspaceProposal(Box::new(
                crate::child_import::review(self.store, &session, &workspace)?,
            )),
            Query::WorkspaceStatus { workspace } => Value::WorkspaceStatus(
                crate::child_import::status(self.store, &session, &workspace)?,
            ),
            Query::WorkspaceCopyStamp { workspace } => Value::WorkspaceCopyStamp(
                crate::child_workspace::copy_stamp(self.store, &session, &workspace)?,
            ),
            Query::RevertPreview { selection } => {
                Value::RevertReview(Box::new(self.prepare_edit_revert(&session, *selection)?))
            }
            Query::RevertCurrent { cutoff } => {
                self.revert_current(&session, cutoff)?;
                Value::RevertCurrent
            }
            Query::ValidateHumanReview {
                review,
                worker_session,
            } => {
                if review.session != session.id || review.branch != session.active_branch {
                    bail!("Human review target changed; refresh without retargeting");
                }
                self.store
                    .validate_human_review(&review, worker_session.as_deref())?;
                Value::HumanReviewValid
            }
            Query::GuidanceHold => Value::GuidanceHold(self.store.guidance_hold(&session)?),
            Query::ManagerClarifications => {
                Value::ManagerClarifications(crate::manager::clarifications(self.store, &session)?)
            }
            Query::ManagerRoutes => Value::ManagerRoutes(self.store.manager_routes(&session)?),
            Query::ManagerReply { event } => {
                let history = self.store.history(&session)?;
                let raw = &history
                    .iter()
                    .find(|e| e.0 == event && e.2 == "manager.result")
                    .context("Manager result unavailable on captured branch")?
                    .3;
                Value::ManagerReply(Box::new(serde_json::from_str(raw)?))
            }
            Query::SummaryResult { event } => {
                let history = self.store.history(&session)?;
                let raw = &history
                    .iter()
                    .find(|e| e.0 == event && e.2 == "summary.result")
                    .context("Summary result unavailable on captured branch")?
                    .3;
                Value::SummaryResult(Box::new(serde_json::from_str(raw)?))
            }
            Query::SavedRequest { manager } => {
                Value::SavedRequest(self.store.saved_request(&session, manager)?)
            }
            Query::RestartCandidates => {
                Value::RestartCandidates(self.restart_candidates(&session)?)
            }
            Query::RestartPreview { candidate } => Value::RestartReview(Box::new(
                self.prepare_restart_review(&session, Some(candidate), None)?,
            )),
            Query::ManagerRestartPreview { message } => Value::RestartReview(Box::new(
                self.prepare_restart_review(&session, None, Some(message))?,
            )),
            Query::ArtifactDraft {
                name,
                source,
                comment,
            } => {
                self.store.ensure_project_available()?;
                let latest = self
                    .store
                    .artifact_versions(&session, &name)?
                    .first()
                    .context("No latest artifact version")?
                    .event_id;
                let artifact = self.store.artifact_version(&session, &name, source)?;
                let content = if comment {
                    String::new()
                } else {
                    artifact.content
                };
                if content.len() > crate::artifact_review::EDIT_BYTES {
                    bail!("Artifact exceeds the 1 MiB edit limit")
                }
                Value::ArtifactDraft(ArtifactDraft {
                    name,
                    source,
                    latest,
                    content,
                })
            }
            Query::ReviewerInspection => {
                Value::ReviewerInspection(self.read_reviewer_inspection(&session)?.map(Box::new))
            }
            Query::ReviewerTranscript { capture, job } => {
                Value::ReviewerTranscript(self.read_reviewer_transcript(&session, &capture, &job)?)
            }
            Query::GroupedEdits => {
                Value::GroupedEdits(Box::new(self.store.grouped_edits(&session)?))
            }
            Query::Artifacts { step } => {
                Value::Artifacts(self.store.artifact_metadata(&session, &step)?)
            }
            Query::ArtifactVersions { name } => {
                Value::ArtifactVersions(self.store.artifact_versions(&session, &name)?)
            }
            Query::Artifact { name, event } => {
                Value::Artifact(self.store.artifact_version(&session, &name, event)?)
            }
            Query::ArtifactComments { name, event } => {
                Value::ArtifactComments(self.store.artifact_comments(&session, &name, event)?)
            }
            Query::ArtifactProvenance { name, event } => {
                let version = self
                    .store
                    .artifact_versions(&session, &name)?
                    .into_iter()
                    .find(|version| version.event_id == event)
                    .context("Artifact version no longer visible")?;
                Value::ArtifactProvenance(self.store.artifact_provenance(&session, &version)?)
            }
            Query::NativeEdits => {
                Value::NativeEdits(crate::edit_review::Snapshot::load(self.store, &session)?)
            }
            Query::Usage => Value::Usage(Box::new(
                self.store
                    .usage_report(&session, crate::usage::Scope::Session)?,
            )),
            Query::Workspace => Value::Workspace(Box::new(self.workspace_observation(
                &session,
                &self.store.observation_records(
                    &session,
                    crate::workspace_view::BODY_KINDS,
                    crate::workspace_view::MARKER_KINDS,
                )?,
                revision,
            )?)),
            Query::ExecutionState => {
                Value::ExecutionState(self.store.execution_state(&session.id)?)
            }
            Query::History => Value::History(match self.store.history(&session) {
                Ok(history) => HistoryView::Complete(history),
                Err(error)
                    if error
                        .downcast_ref::<crate::resource_limits::Exceeded>()
                        .is_some() =>
                {
                    HistoryView::Preview {
                        events: self.store.history_previews(&session)?,
                        reason: format!("{error:#}"),
                    }
                }
                Err(error) => return Err(error),
            }),
            Query::Reviewers => Value::Reviewers(self.read_reviewers(&session)?),
            Query::ChildConversation(request) => Value::ChildConversation(Box::new(
                self.read_child_conversation(&session, &request)?,
            )),
            Query::Attempts => Value::Attempts(self.store.attempts(&session)?),
        };
        Ok(Snapshot {
            target: target.clone(),
            revision,
            value,
        })
    }
    fn submit(&self, command: Command) -> Result<Submission> {
        let target = command.target().clone();
        let session = self.resolve(&target)?;
        let root = self
            .store
            .directory
            .parent()
            .and_then(std::path::Path::parent)
            .context("Application project root unavailable")?
            .to_path_buf();
        match command {
            Command::ExportRecorded { kind, .. } => {
                let path = match kind {
                    RecordedExport::NativePatch => self.store.save_native_patch(&session, None)?,
                    RecordedExport::Verification => {
                        self.store.save_verification_export(&session)?
                    }
                };
                Ok(Submission::Exported { path })
            }
            Command::RecordCheckpoint { label, .. } => Ok(Submission::CheckpointRecorded {
                event: self.store.record_git_checkpoint(&root, &session, &label)?,
            }),
            Command::KeepEdits { selection, .. } => Ok(Submission::EditsKept {
                count: crate::edit_review::keep(&root, self.store, &session, &selection)?,
            }),
            Command::ConfirmRevert { review } => {
                self.confirm_edit_revert(&root, &session, *review)?;
                Ok(Submission::EditsReverted)
            }
            Command::AskManager {
                text,
                parent,
                automatic,
                ..
            } => {
                let saved =
                    crate::manager::save_clarification_scoped(self.store, &session, &text, parent)?;
                if automatic {
                    let metadata = serde_json::json!({
                        "message_id": saved.message_id,
                        "note": "User submitted a Conversation message; host may accept a validated forward. Restore confirmation and permissions remain separate."
                    });
                    if let Err(error) = self.store.event(
                        &saved.session,
                        None,
                        "manager.routing-requested",
                        &metadata.to_string(),
                    ) {
                        return Ok(Submission::ManagerSaved {
                            message: saved.message_id,
                            error: format!("Routing intent could not be recorded: {error:#}. No inference started"),
                        });
                    }
                }
                Ok(Submission::ManagerWorker(tui_actions::ask_manager(
                    root, saved, automatic,
                )))
            }
            Command::Summarize { .. } => Ok(Submission::ManagerWorker(tui_actions::summarize(
                root, session,
            ))),
            Command::AcceptRoute { event, .. } => Ok(Submission::RouteAccepted(
                self.store
                    .accept_manager_route_scoped(&root, &session, event)?,
            )),
            Command::WithdrawRoute { message, .. } => {
                self.store
                    .withdraw_manager_route_scoped(&session, &message)?;
                Ok(Submission::DecisionRecorded)
            }
            Command::ContinueGuidance { hold, .. } => {
                if session.current_step != hold.step {
                    bail!("Guidance step changed; refresh before continuing")
                }
                self.store
                    .continue_after_guidance_scoped(&root, &session, &hold)?;
                Ok(Submission::DecisionRecorded)
            }
            Command::RetrySaved { request, .. } => {
                self.store.captured_continuation(&session, &request)?;
                if request.manager {
                    Ok(Submission::ManagerWorker(tui_actions::retry_saved_manager(
                        root, session, request,
                    )))
                } else {
                    self.store.ensure_project_available()?;
                    if self.store.execution_state(&session.id)?
                        != crate::session_execution::ExecutionState::Idle
                    {
                        bail!("Recover the interrupted owner before retrying the saved request")
                    }
                    Ok(Submission::Worker(tui_actions::retry_saved(
                        root, session.id, request,
                    )))
                }
            }
            Command::ResumeStep {
                target,
                step,
                instruction,
            } => {
                self.store.ensure_project_available()?;
                self.store.ensure_no_pending_writes()?;
                if !matches!(session.status.as_str(), "ready" | "blocked") {
                    bail!("Session is {}; resume requires ready/blocked state. Recover or review a restart first.", session.status)
                }
                if session.current_step != step {
                    bail!("Target changed: session step changed; review the target before resuming")
                }
                let preflight = self.store.lock_idle_session(&session.id)?;
                drop(preflight);
                Ok(Submission::Worker(tui_actions::resume_selected(
                    root,
                    target.session,
                    target.branch,
                    step,
                    instruction,
                )))
            }
            Command::RerunTool { target, request } => {
                if self.store.execution_state(&session.id)?
                    != crate::session_execution::ExecutionState::Idle
                {
                    bail!("Stop or recover the session before rerunning a tool")
                }
                self.store.ensure_project_available()?;
                self.store.ensure_no_pending_writes()?;
                self.store.ensure_no_pending_mcp()?;
                self.store.rerun_request(&session, request)?;
                Ok(Submission::Worker(tui_actions::rerun(
                    root,
                    target.session,
                    target.branch,
                    request,
                )))
            }
            Command::ConfirmRestart { review } => self.confirm_restart_review(session, review),
            Command::ContinueRoute { message, .. } => {
                self.store.ensure_project_available()?;
                Ok(Submission::Worker(tui_actions::resume_route(
                    root, session.id, message,
                )))
            }
            Command::RecoverOwner { .. } => Ok(Submission::OwnerRecovered {
                message: self.store.recover_selected_session(&session)?,
            }),
            Command::StartSession { target, step } => {
                if session.status != "ready" || session.current_step != step {
                    bail!(
                        "Session is {}; starting requires the newly created ready state",
                        session.status
                    )
                }
                self.store.ensure_project_available()?;
                self.store.ensure_no_pending_writes()?;
                Ok(Submission::Worker(tui_actions::start_created(
                    root,
                    target.session,
                    target.branch,
                    step,
                )))
            }
            Command::ReviewArtifact {
                name,
                source,
                change,
                ..
            } => {
                let changed = match change {
                    ArtifactChange::Revision { latest, content } => self
                        .store
                        .edit_artifact(&session, &name, source, latest, &content)?,
                    ArtifactChange::Comment { text } => self
                        .store
                        .comment_artifact(&session, &name, source, &text)?,
                };
                Ok(Submission::ArtifactReviewed { changed })
            }
            Command::StopReviewer {
                checkpoint, job, ..
            } => {
                self.store
                    .request_reviewer_stop(&session, &checkpoint, &job)?;
                Ok(Submission::Saved { continuation: None })
            }
            Command::Workspace { target, work } => Ok(Submission::Worker(
                tui_actions::workspace_action(root, target.session, target.branch, work),
            )),
            Command::ContinueReviewer {
                target,
                checkpoint,
                job,
            } => {
                self.store.ensure_project_available()?;
                Ok(Submission::Worker(tui_actions::resume_reviewer(
                    root,
                    target.session,
                    checkpoint,
                    job,
                )))
            }
            Command::ChildMessage { child, text, .. } => {
                if let Some(question) = &child.question {
                    self.store.answer_child_question(
                        &root,
                        &session,
                        child.attempt.as_deref().context("Missing child attempt")?,
                        &child.job,
                        question,
                        &text,
                    )?;
                } else {
                    self.store.queue_reviewer_guidance(
                        &root,
                        &session,
                        &child.checkpoint,
                        &child.job,
                        &text,
                    )?;
                }
                // Saving succeeded. Subsequent observation can only affect the
                // continuation hint, never turn persisted input into a failure.
                let continuation = if child.question.is_some()
                    && self.store.ensure_project_available().is_ok()
                {
                    self.store
                        .pending_continuation(&session, false)
                        .ok()
                        .flatten()
                        .filter(|checkpoint| {
                            if checkpoint.attempt != child.attempt
                                || checkpoint.branch != target.branch
                            {
                                return false;
                            }
                            let crate::continuation::Frame::ParallelReview { jobs, .. } =
                                &checkpoint.frame
                            else {
                                return false;
                            };
                            jobs.iter().any(|job| {
                                job.id == child.job
                                    && job
                                        .agent
                                        .as_ref()
                                        .and_then(|state| state.question.as_ref())
                                        .is_some_and(|question| {
                                            Some(question.id.as_str()) == child.question.as_deref()
                                        })
                            })
                        })
                        .map(|checkpoint| ReviewerContinuation {
                            checkpoint: checkpoint.id,
                            job: child.job,
                        })
                } else {
                    None
                };
                Ok(Submission::Saved { continuation })
            }
        }
    }
}

#[cfg(test)]
#[path = "application_fixture.rs"]
pub(crate) mod fixture;
#[cfg(test)]
#[path = "application_tests.rs"]
mod tests;

#[path = "application_reads.rs"]
mod reads;

#[path = "application_inspectors.rs"]
mod inspectors;
pub use inspectors::*;

#[path = "application_restart.rs"]
mod restart;
pub use restart::{RestartDelivery, RestartReview};

#[path = "application_edits.rs"]
mod edits;
pub use edits::RevertReview;

#[path = "application_inspections.rs"]
mod inspections;
pub use inspections::*;

#[path = "application_exports.rs"]
mod exports;
pub use exports::{RecordedExport, TextExport};

#[path = "application_pending.rs"]
mod pending;
pub use pending::*;

#[path = "application_refresh.rs"]
mod refresh;
