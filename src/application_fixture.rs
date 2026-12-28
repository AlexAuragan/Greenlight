//! Deterministic test adapter: values and channel endpoints only, no Store.
use super::*;
use std::{cell::RefCell, collections::VecDeque, sync::mpsc};
#[derive(Default)]
pub(crate) struct FakeApplication {
    pub lookups: RefCell<Vec<String>>,
    pub looked_up: RefCell<VecDeque<std::result::Result<Session, String>>>,
    pub text_exports: RefCell<Vec<(TextExport, String)>>,
    pub saved_text: RefCell<VecDeque<std::result::Result<std::path::PathBuf, String>>>,
    pub workflow_catalogs:
        RefCell<VecDeque<std::result::Result<Vec<crate::session_picker::WorkflowChoice>, String>>>,
    pub workflow_reads: std::cell::Cell<usize>,
    pub creations: RefCell<Vec<(String, String)>>,
    pub created: RefCell<VecDeque<std::result::Result<Session, String>>>,
    pub mcp_reports: RefCell<VecDeque<std::result::Result<String, String>>>,
    pub mcp_notes: RefCell<Vec<(String, String)>>,
    pub mcp_error: RefCell<Option<String>>,
    pub generation: std::cell::Cell<(u64, i64)>,
    pub projects: RefCell<VecDeque<std::result::Result<ProjectState, String>>>,
    pub project_reads: std::cell::Cell<usize>,
    pub catalogs: RefCell<VecDeque<std::result::Result<SessionCatalog, String>>>,
    pub pending_value: RefCell<Option<PendingPage>>,
    pub pending_pages: RefCell<VecDeque<std::result::Result<PendingPage, String>>>,
    pub pending_reads: RefCell<Vec<(Option<Target>, Option<PendingCursor>)>>,
    pub queries: RefCell<Vec<(Target, Query)>>,
    pub responses: RefCell<VecDeque<std::result::Result<Snapshot, String>>>,
    /// Repeatable, explicitly keyed read fixtures; queued responses override these.
    pub values: RefCell<Vec<(Target, Query, Value)>>,
    pub commands: RefCell<Vec<Command>>,
    pub outcomes: RefCell<VecDeque<std::result::Result<Submission, String>>>,
    pub submit_error: RefCell<Option<String>>,
    pub workers: RefCell<Vec<FakeWorker>>,
    pub manager_workers: RefCell<Vec<mpsc::Sender<std::result::Result<i64, String>>>>,
}
pub(crate) struct FakeWorker {
    pub finished: mpsc::Sender<std::result::Result<(), tui_actions::RunnerError>>,
    _prompts: mpsc::Sender<crate::approval_prompt::ApprovalPrompt>,
    _answers: mpsc::Receiver<crate::approval_prompt::ApprovalReply>,
}
impl Application for FakeApplication {
    fn lookup_session(&self, id: &str) -> Result<Session> {
        self.lookups.borrow_mut().push(id.into());
        self.looked_up
            .borrow_mut()
            .pop_front()
            .context("No fixture session lookup")?
            .map_err(anyhow::Error::msg)
    }
    fn save_text(&self, kind: TextExport, text: &str) -> Result<std::path::PathBuf> {
        self.text_exports.borrow_mut().push((kind, text.into()));
        self.saved_text
            .borrow_mut()
            .pop_front()
            .context("No fixture text-save outcome")?
            .map_err(anyhow::Error::msg)
    }
    fn mcp_report(&self) -> Result<String> {
        self.mcp_reports
            .borrow_mut()
            .pop_front()
            .context("No fixture MCP report")?
            .map_err(anyhow::Error::msg)
    }
    fn acknowledge_mcp(&self, intent: &str, note: &str) -> Result<()> {
        self.mcp_notes
            .borrow_mut()
            .push((intent.into(), note.into()));
        if let Some(error) = self.mcp_error.borrow().as_ref() {
            bail!("{error}")
        }
        Ok(())
    }
    fn workflows(&self) -> Result<Vec<crate::session_picker::WorkflowChoice>> {
        self.workflow_reads.set(self.workflow_reads.get() + 1);
        self.workflow_catalogs
            .borrow_mut()
            .pop_front()
            .context("No fixture workflow catalog")?
            .map_err(anyhow::Error::msg)
    }
    fn create_session(&self, workflow: &str, goal: &str) -> Result<Session> {
        self.creations
            .borrow_mut()
            .push((workflow.into(), goal.into()));
        self.created
            .borrow_mut()
            .pop_front()
            .context("No fixture created session")?
            .map_err(anyhow::Error::msg)
    }
    fn project(&self) -> Result<ProjectState> {
        self.project_reads.set(self.project_reads.get() + 1);
        self.projects
            .borrow_mut()
            .pop_front()
            .context("No fixture project snapshot")?
            .map_err(anyhow::Error::msg)
    }
    fn generation(&self) -> Result<(u64, i64)> {
        Ok(self.generation.get())
    }
    fn sessions(&self) -> Result<SessionCatalog> {
        self.catalogs
            .borrow_mut()
            .pop_front()
            .context("No fixture session catalog")?
            .map_err(anyhow::Error::msg)
    }
    fn pending_interactions(
        &self,
        scope: Option<&Target>,
        cursor: Option<&PendingCursor>,
    ) -> Result<PendingPage> {
        self.pending_reads
            .borrow_mut()
            .push((scope.cloned(), cursor.cloned()));
        self.pending_pages
            .borrow_mut()
            .pop_front()
            .or_else(|| self.pending_value.borrow().clone().map(Ok))
            .unwrap_or_else(|| {
                Ok(PendingPage {
                    rows: vec![],
                    next: None,
                    revision: self.generation.get(),
                    scanned: 0,
                    incomplete: false,
                    covers_scope: true,
                })
            })
            .map_err(anyhow::Error::msg)
    }
    fn query(&self, target: &Target, query: Query) -> Result<Snapshot> {
        self.queries
            .borrow_mut()
            .push((target.clone(), query.clone()));
        if let Some(response) = self.responses.borrow_mut().pop_front() {
            return response.map_err(anyhow::Error::msg);
        }
        let values = self.values.borrow();
        let value = values
            .iter()
            .find(|(scope, key, _)| scope == target && key == &query)
            .with_context(|| format!("No fixture query response: {query:?}"))?;
        Ok(Snapshot {
            target: target.clone(),
            revision: self.generation.get(),
            value: value.2.clone(),
        })
    }

    fn submit(&self, command: Command) -> Result<Submission> {
        let export = matches!(&command, Command::ExportRecorded { .. });
        let checkpoint = matches!(&command, Command::RecordCheckpoint { .. });
        let keep_count = match &command {
            Command::KeepEdits { selection, .. } => Some(selection.files.len()),
            _ => None,
        };
        let revert = matches!(&command, Command::ConfirmRevert { .. });
        let session_id = command.target().session.clone();
        let branch = command.target().branch.clone();
        let automatic = matches!(
            &command,
            Command::AskManager {
                automatic: true,
                ..
            }
        );
        let summary = matches!(&command, Command::Summarize { .. });
        let manager_start = matches!(
            &command,
            Command::AskManager { .. } | Command::Summarize { .. }
        );
        let decision = matches!(
            &command,
            Command::WithdrawRoute { .. } | Command::ContinueGuidance { .. }
        );
        let manager_retry =
            matches!(&command, Command::RetrySaved { request, .. } if request.manager);
        let tool_rerun = matches!(&command, Command::RerunTool { .. });
        let workspace = matches!(&command, Command::Workspace { .. });
        let recovery = matches!(&command, Command::RecoverOwner { .. });
        let artifact_review = matches!(&command, Command::ReviewArtifact { .. });
        let message = matches!(
            &command,
            Command::ChildMessage { .. } | Command::StopReviewer { .. }
        );
        self.commands.borrow_mut().push(command);
        if let Some(outcome) = self.outcomes.borrow_mut().pop_front() {
            return outcome.map_err(anyhow::Error::msg);
        }
        if let Some(error) = self.submit_error.borrow().as_ref() {
            bail!("{error}");
        }
        if export {
            return Ok(Submission::Exported {
                path: "/fixture/export".into(),
            });
        }
        if checkpoint {
            return Ok(Submission::CheckpointRecorded { event: 42 });
        }
        if let Some(count) = keep_count {
            return Ok(Submission::EditsKept { count });
        }
        if revert {
            return Ok(Submission::EditsReverted);
        }
        if decision {
            return Ok(Submission::DecisionRecorded);
        }
        if manager_retry || manager_start {
            let (sent, finished) = mpsc::channel();
            self.manager_workers.borrow_mut().push(sent);
            return Ok(Submission::ManagerWorker(tui_actions::ManagerJob {
                session: session_id,
                branch,
                finished,

                automatic,
                summary,
                cancel: Default::default(),
            }));
        }
        if recovery {
            return Ok(Submission::OwnerRecovered {
                message: "Owner recovered; no work resumed".into(),
            });
        }
        if artifact_review {
            return Ok(Submission::ArtifactReviewed { changed: true });
        }
        if message {
            return Ok(Submission::Saved { continuation: None });
        }
        let (prompt_tx, prompts) = mpsc::channel();
        let (finished_tx, finished) = mpsc::channel();
        let (answers, answer_rx) = mpsc::channel();
        self.workers.borrow_mut().push(FakeWorker {
            finished: finished_tx,
            _prompts: prompt_tx,
            _answers: answer_rx,
        });
        Ok(Submission::Worker(Runner {
            workspace_outcome: workspace.then(Default::default),
            tool_rerun,
            live: None,
            cancel_retry: Some(Default::default()),
            session_id: Some(session_id),
            prompts,
            finished,
            answers,
        }))
    }
}
