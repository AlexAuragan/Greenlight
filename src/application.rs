//! In-process application port. No widgets, focus state or competing worker.
use crate::{
    store::{AttemptInfo, EventLocation, Session, Store},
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
    pub status: String,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Query {
    History,
    ExecutionState,
    Workspace,
    Reviewers,
    ChildConversation(ConversationTarget),
    Attempts,
    EventLocation { event: i64 },
}
#[derive(Clone, Debug)]
pub enum Value {
    History(HistoryView),
    ExecutionState(crate::session_execution::ExecutionState),
    Workspace(Box<crate::workspace_view::SessionWorkspace>),
    Reviewers(Option<Reviewers>),
    ChildConversation(Box<ChildConversation>),
    Attempts(Vec<AttemptInfo>),
    EventLocation(EventLocation),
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
    Workspace { target: Target, work: WorkspaceWork },
}
pub trait Application {
    fn sessions(&self) -> Result<SessionCatalog>;
    fn generation(&self) -> Result<(u64, i64)>;
    fn query(&self, target: &Target, query: Query) -> Result<Snapshot>;
    fn submit(&self, command: Command) -> Result<Runner>;
}

pub struct LiveApplication<'a> {
    store: &'a Store,
}
impl<'a> LiveApplication<'a> {
    pub fn new(store: &'a Store) -> Self {
        Self { store }
    }
    fn resolve(&self, target: &Target) -> Result<Session> {
        let session = self.store.session(&target.session)?;
        if session.active_branch != target.branch {
            bail!("Application target branch changed; refresh without retargeting");
        }
        Ok(session)
    }
}
impl Application for LiveApplication<'_> {
    fn generation(&self) -> Result<(u64, i64)> {
        self.store.data_revision()
    }
    fn sessions(&self) -> Result<SessionCatalog> {
        Ok(SessionCatalog {
            sessions: self.store.list()?,
            activity: self.store.session_activity()?,
        })
    }
    fn query(&self, target: &Target, query: Query) -> Result<Snapshot> {
        // Capture before reads so a concurrent commit invalidates the next
        // generation rather than tagging earlier data as newly current.
        let revision = self.store.data_revision()?;
        let session = self.resolve(target)?;
        let value = match query {
            Query::Workspace => {
                Value::Workspace(Box::new(crate::workspace_view::SessionWorkspace::load(
                    self.store,
                    &session,
                    &self.store.history(&session)?,
                )?))
            }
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
            Query::EventLocation { event } => {
                Value::EventLocation(self.store.event_location(&session, event)?)
            }
        };
        Ok(Snapshot {
            target: target.clone(),
            revision,
            value,
        })
    }
    fn submit(&self, command: Command) -> Result<Runner> {
        match command {
            Command::Workspace { target, work } => {
                self.resolve(&target)?;
                let root = self
                    .store
                    .directory
                    .parent()
                    .and_then(std::path::Path::parent)
                    .context("Application project root unavailable")?
                    .to_path_buf();
                // The existing worker rechecks branch/owner/checkpoint/head and
                // native policy after this preflight; this is not authorization.
                Ok(tui_actions::workspace_action(
                    root,
                    target.session,
                    target.branch,
                    work,
                ))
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
