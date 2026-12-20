//! In-process application port. No widgets, focus state or competing worker.
use crate::{
    store::{AttemptInfo, AttemptWindow, EventLocation, Session, Store},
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Query {
    Attempts,
    AttemptWindow { attempt: String, step: String },
    EventLocation { event: i64 },
}
#[derive(Clone, Debug)]
pub enum Value {
    Attempts(Vec<AttemptInfo>),
    AttemptWindow(Option<AttemptWindow>),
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
    fn query(&self, target: &Target, query: Query) -> Result<Snapshot> {
        // Capture before reads so a concurrent commit invalidates the next
        // generation rather than tagging earlier data as newly current.
        let revision = self.store.data_revision()?;
        let session = self.resolve(target)?;
        let value = match query {
            Query::Attempts => Value::Attempts(self.store.attempts(&session)?),
            Query::AttemptWindow { attempt, step } => {
                if session.current_step != step {
                    bail!("Application target step changed; refresh without retargeting");
                }
                Value::AttemptWindow(self.store.attempt_window(&session, &attempt)?)
            }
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
