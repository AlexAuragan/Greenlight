//! Durable provider-call checkpoints. Never persist credentials or unanswered approvals.
use crate::{
    engine::{Engine, Outcome},
    store::{Session, Store},
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub(crate) const INPUT_CHANGED:&str="Workspace, workflow or recorded inputs changed since this request. Saved messages retained; start a fresh attempt instead.";

#[derive(Clone, Default, Serialize, Deserialize)]
pub enum Frame {
    #[default]
    None,
    Coding {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        projection: Option<String>,
        messages: Vec<Value>,
        response: Option<(String, i64)>,
    },
    Verify {
        summary: String,
    },
    Deviation {
        outcome: Outcome,
    },
    ParallelReview {
        baseline: String,
        jobs: Vec<crate::parallel_review::Job>,
    },
    Manager,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    pub schema_version: u32,
    pub id: String,
    pub session: String,
    pub branch: String,
    pub step: String,
    pub attempt: Option<String>,
    pub purpose: String,
    pub model: String,
    pub messages: Vec<Value>,
    pub interaction: Option<(String, String)>,
    pub frame: Frame,
    pub checks: Vec<Result<(), String>>,
    pub fingerprint: String,
    pub cooldown_until: Option<chrono::DateTime<chrono::Utc>>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    manager: bool,
    blob: Option<String>,
}
pub(crate) fn parse_reference(data: &str) -> Result<(bool, Option<String>)> {
    let value: Value = serde_json::from_str(data)?;
    if value.get("blob").is_none() {
        bail!("Saved continuation reference is missing its blob field");
    }
    let reference: Reference = serde_json::from_value(value)?;
    Ok((reference.manager, reference.blob))
}
pub fn pending_reference(
    history: &[(i64, String, String, String)],
    manager: bool,
) -> Result<Option<String>> {
    for event in history
        .iter()
        .rev()
        .filter(|event| event.2 == "continuation.state")
    {
        let (is_manager, blob) = parse_reference(&event.3)?;
        if is_manager == manager {
            return Ok(blob);
        }
    }
    Ok(None)
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedRequest {
    pub session: String,
    pub branch: String,
    pub step: String,
    pub attempt: Option<String>,
    pub checkpoint: String,
    pub purpose: String,
    pub manager: bool,
    pub reference: String,
}
impl Store {
    pub(crate) fn saved_request(
        &self,
        session: &Session,
        manager: bool,
    ) -> Result<Option<SavedRequest>> {
        let Some(reference) = pending_reference(&self.history(session)?, manager)? else {
            return Ok(None);
        };
        let checkpoint: Checkpoint =
            serde_json::from_value(crate::conversation_dump::load_message(self, &reference)?)?;
        if checkpoint.session != session.id
            || checkpoint.branch != session.active_branch
            || (checkpoint.purpose == "manager") != manager
        {
            bail!("Saved request scope changed; no replacement selected");
        }
        Ok(Some(SavedRequest {
            session: checkpoint.session,
            branch: checkpoint.branch,
            step: checkpoint.step,
            attempt: checkpoint.attempt,
            checkpoint: checkpoint.id,
            purpose: checkpoint.purpose,
            manager,
            reference,
        }))
    }
    pub(crate) fn captured_continuation(
        &self,
        session: &Session,
        expected: &SavedRequest,
    ) -> Result<Checkpoint> {
        if self.saved_request(session, expected.manager)?.as_ref() != Some(expected) {
            bail!("Saved checkpoint changed; refresh without retrying a replacement")
        }
        let checkpoint: Checkpoint = serde_json::from_value(
            crate::conversation_dump::load_message(self, &expected.reference)?,
        )?;
        Ok(checkpoint)
    }
    pub(crate) fn manager_lock(&self, id: &str) -> Result<crate::locks::LockGuard> {
        let name = format!(
            "manager-continuation-{:x}.lock",
            Sha256::digest(id.as_bytes())
        );
        let file = self.directory_fd.lock_file(std::path::Path::new(&name))?;
        crate::locks::LockGuard::acquire(file)
            .context("A manager request is already running for this session")
    }
    pub fn pending_continuation(&self, s: &Session, manager: bool) -> Result<Option<Checkpoint>> {
        pending_reference(&self.history(s)?, manager)?
            .map(|id| {
                serde_json::from_value(crate::conversation_dump::load_message(self, &id)?)
                    .context("Invalid saved continuation")
            })
            .transpose()
    }
    pub fn save_continuation(&self, s: &Session, cp: &Checkpoint) -> Result<()> {
        let blob = crate::conversation_dump::save_message(self, &serde_json::to_value(cp)?)?;
        let grouped = matches!(&cp.frame, Frame::ParallelReview { .. });
        let projected = matches!(
            &cp.frame,
            Frame::Coding {
                projection: Some(_),
                ..
            }
        );
        let mut tx = if (grouped || projected) && self.db.is_autocommit() {
            Some(self.db.unchecked_transaction()?)
        } else {
            None
        };
        self.link_context_projection(s, cp)?;
        self.link_child_projections(s, cp)?;
        // Ordinary validation retains its existing read/cache behavior. Publish
        // the derived row and its authoritative event in one transaction.
        if tx.is_none() && self.db.is_autocommit() {
            tx = Some(self.db.unchecked_transaction()?);
        }
        self.save_checkpoint_summary(cp, &blob)?;
        self.event(
            s,
            Some(&cp.step),
            "continuation.state",
            &serde_json::to_string(&Reference {
                manager: cp.purpose == "manager",
                blob: Some(blob.clone()),
            })?,
        )?;
        if grouped {
            // Archived readers retain this reference after the active slot
            // closes; future trace pruning must follow it as well.
            self.event(
                s,
                Some(&cp.step),
                "parallel.review-snapshot",
                &serde_json::json!({"blob":blob}).to_string(),
            )?;
        }
        if let Some(tx) = tx {
            tx.commit()?;
        }
        Ok(())
    }
    pub fn close_continuation(&self, s: &Session, manager: bool) -> Result<()> {
        self.event(
            s,
            None,
            "continuation.state",
            &serde_json::to_string(&Reference {
                manager,
                blob: None,
            })?,
        )?;
        Ok(())
    }
}
/// The checkpoint schema describes execution frames; this prefix versions input identity.
/// Legacy hashes retain their exact serialization and raw configuration-file coverage.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FingerprintVersion {
    Legacy,
    BudgetNormalized,
}
impl FingerprintVersion {
    fn of(reference: &str) -> Result<Self> {
        let (version, digest) = match reference.strip_prefix("v2:") {
            Some(digest) => (Self::BudgetNormalized, digest),
            None => (Self::Legacy, reference),
        };
        if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            bail!("Unsupported saved input fingerprint; checkpoint retained");
        }
        Ok(version)
    }
}
impl Engine {
    pub(crate) fn continuation_fingerprint(&self, s: &Session) -> Result<String> {
        let workflow = crate::config::load_workflow(&self.root, &s.workflow)?;
        self.continuation_fingerprint_for(s, &workflow)
    }
    pub(crate) fn continuation_fingerprint_for(
        &self,
        s: &Session,
        workflow: &crate::config::LoadedWorkflow,
    ) -> Result<String> {
        self.fingerprint_from_scan(
            s,
            workflow,
            crate::workspace::scan(&self.root)?,
            FingerprintVersion::BudgetNormalized,
        )
    }
    /// Recompute using the identity contract of an already captured checkpoint/candidate.
    pub(crate) fn continuation_fingerprint_like(
        &self,
        s: &Session,
        reference: &str,
    ) -> Result<String> {
        let version = FingerprintVersion::of(reference)?;
        let workflow = crate::config::load_workflow(&self.root, &s.workflow)?;
        self.fingerprint_from_scan(s, &workflow, crate::workspace::scan(&self.root)?, version)
    }
    fn fingerprint_from_scan(
        &self,
        s: &Session,
        workflow: &crate::config::LoadedWorkflow,
        mut scan: crate::workspace::Manifest,
        version: FingerprintVersion,
    ) -> Result<String> {
        if version == FingerprintVersion::BudgetNormalized {
            // Normalize only the selected, model-private control file. Every other
            // project/config path keeps its original source hash and presence check.
            let path = crate::paths::config_path(&self.root)?;
            let relative = path
                .strip_prefix(&self.root)?
                .to_str()
                .context("Configuration path is not UTF-8")?;
            let digest = scan
                .files
                .get_mut(relative)
                .context("Selected configuration is absent from the workspace scan")?;
            // Re-read disk configuration even in a live worker: self.cfg is frozen.
            // A permission/model/etc. edit must still invalidate its saved request.
            let mut observed = crate::config::load_config(&self.root).context(INPUT_CHANGED)?;
            observed.budgets = Default::default();
            // Config serialization omits the pre-selection default provider.
            // Its non-budget settings must stay bound even with a named profile active.
            let bytes = serde_json::to_vec(&(&observed, &observed.original_provider))?;
            *digest = crate::workspace::FileDigest {
                size: bytes.len() as u64,
                sha256: format!("{:x}", Sha256::digest(&bytes)),
            };
        }
        let controls: Vec<_> = self
            .store
            .history(s)?
            .into_iter()
            .filter(|e| {
                matches!(
                    e.2.as_str(),
                    "verification.human"
                        | "verification.command"
                        | "verification.workspace"
                        | "verification.diagnostic"
                        | "verification.imported"
                        | "dependency.prepared"
                        | "dependency.cleared"
                        | "artifact.created"
                        | "human.approved"
                        | "human.declined"
                        | "file.changed"
                        | "workspace.restored"
                        | "tool.rerun"
                        | "step.completed"
                        | "branch.forked"
                        | "manager.restart-authorized"
                        | "manager.progress-resumed"
                )
            })
            .collect();
        let mut definitions: Vec<_> = workflow.steps.values().collect();
        definitions.sort_by(|a, b| a.id.cmp(&b.id));
        // Budget changes authorize dispatch capacity, not different prepared messages.
        let mut checkpoint_config = self.cfg.clone();
        checkpoint_config.budgets = Default::default();
        let mut bytes = serde_json::to_vec(&(
            s.workflow.as_str(),
            s.current_step.as_str(),
            s.goal.as_str(),
            scan.files,
            controls,
            &definitions,
            &self.cfg.provider.base_url,
            self.cfg.provider.max_tokens,
            &checkpoint_config,
            crate::agent_protocol::SYSTEM,
            crate::manager::system_prompt(),
        ))?;
        if definitions
            .iter()
            .any(|step| step.kind == "parallel_review")
        {
            bytes.extend_from_slice(crate::parallel_review::SYSTEM.as_bytes());
            if definitions.iter().any(|step| {
                step.review
                    .as_ref()
                    .is_some_and(|review| review.tasks.iter().any(|task| task.agent.is_some()))
            }) {
                bytes.extend_from_slice(crate::child_agent::SYSTEM.as_bytes());
                if definitions
                    .iter()
                    .filter_map(|step| step.review.as_ref())
                    .flat_map(|review| &review.tasks)
                    .any(|task| {
                        task.agent
                            .as_ref()
                            .is_some_and(|spec| spec.tools == ["read", "write"])
                    })
                {
                    bytes.extend_from_slice(crate::child_agent::WRITER_SYSTEM.as_bytes());
                }

                if definitions
                    .iter()
                    .filter_map(|step| step.review.as_ref())
                    .flat_map(|review| &review.tasks)
                    .filter_map(|task| task.agent.as_ref()?.resolved.as_ref())
                    .any(|source| {
                        source
                            .steps
                            .iter()
                            .any(|stage| stage.kind == crate::child_agent::StageKind::ToolFreeAgent)
                    })
                {
                    bytes.extend_from_slice(crate::child_agent::TOOL_FREE_SYSTEM.as_bytes());
                }
            }
        }
        if !self.cfg.provider_roles.is_empty()
            || !crate::provider_routes::snapshot(&workflow.steps)
                .profiles
                .is_empty()
        {
            bytes.extend_from_slice(&serde_json::to_vec(&self.cfg.original_provider)?);
        }
        let plans: Vec<_> = definitions
            .iter()
            .filter_map(|step| step.review.as_ref())
            .flat_map(|review| &review.tasks)
            .filter_map(|task| task.agent.as_ref()?.resolved.as_ref())
            .filter(|source| !source.steps.is_empty())
            .collect();
        if !plans.is_empty() {
            bytes.extend_from_slice(&serde_json::to_vec(&plans)?);
        }
        let digest = format!("{:x}", Sha256::digest(bytes));
        Ok(match version {
            FingerprintVersion::Legacy => digest,
            FingerprintVersion::BudgetNormalized => format!("v2:{digest}"),
        })
    }
    /// Save only at a confirmed coding boundary, never an unfinished tool.
    pub(crate) fn checkpoint_interrupted_coding(
        &self,
        s: &Session,
        step: &str,
        model: &str,
        messages: &[Value],
        response: Option<(String, i64)>,
    ) -> Result<()> {
        self.store.ensure_no_pending_writes()?;
        crate::sandbox_job::ensure_clean(&self.store.directory_fd)?;
        let projection = match &*self.frame.borrow() {
            Frame::Coding { projection, .. } => projection.clone(),
            _ => None,
        };
        *self.frame.borrow_mut() = Frame::Coding {
            projection,
            messages: messages.to_vec(),
            response,
        };
        self.checkpoint(s, step, "coding", model, messages, None)?;
        Ok(())
    }
    pub(crate) fn checkpoint(
        &self,
        s: &Session,
        step: &str,
        purpose: &str,
        model: &str,
        messages: &[Value],
        interaction: Option<(&str, &str)>,
    ) -> Result<Option<Checkpoint>> {
        let frame = if purpose == "manager" && interaction.is_some() {
            Frame::Manager
        } else {
            self.frame.borrow().clone()
        };
        if matches!(frame, Frame::None) {
            return Ok(None);
        }
        let previous = if purpose == "parallel-review" {
            self.store
                .pending_continuation(s, false)?
                .filter(|cp| cp.purpose == purpose)
        } else {
            None
        };
        let fingerprint = match &frame {
            Frame::ParallelReview { baseline, .. } => baseline.clone(),
            Frame::Coding {
                projection: Some(id),
                ..
            } => {
                let candidate = self.store.context_memory(s, id)?;
                self.continuation_fingerprint_like(s, &candidate.fingerprint)?
            }
            _ => self.continuation_fingerprint(s)?,
        };
        let cp = Checkpoint {
            // Older binaries must refuse new execution frames instead of
            // replaying them with obsolete continuation semantics.
            schema_version: if purpose == "parallel-review" {
                if crate::context_child_projection::has_links(&frame) {
                    16
                } else if matches!(&frame, Frame::ParallelReview { jobs, .. } if jobs.iter().any(|job| job.agent.as_ref().is_some_and(|state| state.writer)))
                {
                    14
                } else if matches!(&frame, Frame::ParallelReview { jobs, .. } if jobs.iter().any(|job| job.agent.as_ref().and_then(|agent| agent.source.as_ref()).is_some_and(|source| source.steps.iter().any(|stage| stage.review.is_some()))))
                {
                    13
                } else if matches!(&frame, Frame::ParallelReview { jobs, .. } if jobs.iter().any(|job| job.agent.as_ref().and_then(|agent| agent.source.as_ref()).is_some_and(|source| source.steps.iter().any(|stage| stage.definition.is_some()))))
                {
                    12
                } else if matches!(&frame, Frame::ParallelReview { jobs, .. } if jobs.iter().any(|job| job.agent.as_ref().and_then(|agent| agent.source.as_ref()).is_some_and(|source| source.steps.iter().any(|stage| stage.kind == crate::child_agent::StageKind::Command))))
                {
                    11
                } else if matches!(&frame, Frame::ParallelReview { jobs, .. } if jobs.iter().any(|job| job.agent.as_ref().and_then(|agent| agent.source.as_ref()).is_some_and(|source| source.steps.iter().any(|stage| stage.kind == crate::child_agent::StageKind::ToolFreeAgent))))
                {
                    10
                } else if matches!(&frame, Frame::ParallelReview { jobs, .. } if jobs.iter().any(|job| job.agent.as_ref().is_some_and(|agent| agent.question.is_some() || !agent.answers.is_empty())))
                {
                    9
                } else if matches!(&frame, Frame::ParallelReview { jobs, .. } if jobs.iter().any(|job| job.agent.as_ref().and_then(|agent| agent.source.as_ref()).is_some_and(|source| source.steps.iter().any(|stage| stage.kind == crate::child_agent::StageKind::Human))))
                {
                    8
                } else if matches!(&frame, Frame::ParallelReview { jobs, .. } if jobs.iter().any(|job| job.agent.as_ref().and_then(|agent| agent.source.as_ref()).is_some_and(|source| !source.steps.is_empty())))
                {
                    7
                } else if matches!(&frame, Frame::ParallelReview { jobs, .. } if jobs.iter().any(|job| job.agent.as_ref().is_some_and(|agent| agent.source.is_some())))
                {
                    6
                } else if matches!(&frame, Frame::ParallelReview { jobs, .. } if jobs.iter().any(|job| job.agent.is_some()))
                {
                    5
                } else {
                    4
                }
            } else if matches!(
                &frame,
                Frame::Coding {
                    projection: Some(_),
                    ..
                }
            ) {
                15
            } else if purpose == "coding"
                && matches!(
                    &frame,
                    Frame::Coding {
                        response: Some(_),
                        ..
                    }
                )
            {
                2
            } else {
                1
            },
            id: uuid::Uuid::new_v4().to_string(),
            session: s.id.clone(),
            branch: s.active_branch.clone(),
            step: step.into(),
            attempt: self.store.active_attempt(s, step).ok().map(|a| a.0),
            purpose: purpose.into(),
            model: model.into(),
            messages: messages.to_vec(),
            interaction: interaction.map(|(a, b)| (a.into(), b.into())),
            frame,
            checks: self.checks.borrow().clone(),
            fingerprint,
            cooldown_until: previous.and_then(|cp| cp.cooldown_until),
        };
        self.store.save_continuation(s, &cp)?;
        Ok(Some(cp))
    }
    pub(crate) fn validate_continuation(&self, s: &Session, cp: &Checkpoint) -> Result<()> {
        if !matches!(cp.schema_version, 1..=16) {
            bail!("Unsupported saved continuation version; checkpoint retained");
        }
        if let Some((id, _)) = self.store.validate_projected_checkpoint(s, cp)? {
            if !self.store.history(s)?.iter().any(|e| {
                e.2 == "context.projection-linked"
                    && serde_json::from_str::<Value>(&e.3)
                        .ok()
                        .is_some_and(|v| v["blob"] == id)
            }) {
                bail!("Projected checkpoint has no committed activation link");
            }
        }
        self.store.validate_child_projections(s, cp, true)?;
        let current = self.store.session(&s.id)?;
        if current.active_branch != s.active_branch
            || current.current_step != s.current_step
            || current.workflow != s.workflow
            || current.goal != s.goal
        {
            bail!("Session changed; refresh before retrying the saved request");
        }
        self.store.ensure_no_pending_writes()?;
        if self
            .store
            .pending_continuation(s, cp.purpose == "manager")?
            .as_ref()
            .map(|saved| saved.id.as_str())
            != Some(cp.id.as_str())
        {
            bail!("Saved request was replaced or completed; refresh before retrying");
        }
        let version = FingerprintVersion::of(&cp.fingerprint)?;
        let scan = crate::workspace::scan(&self.root)?;
        if !scan.skipped.is_empty() {
            bail!("Workspace scan omitted files; saved request cannot safely continue. Start a fresh attempt.");
        }
        if cp.session != s.id
            || cp.branch != s.active_branch
            || cp.step != s.current_step
            || cp.fingerprint
                != self.fingerprint_from_scan(
                    s,
                    &crate::config::load_workflow(&self.root, &s.workflow)?,
                    scan,
                    version,
                )?
        {
            if version == FingerprintVersion::Legacy {
                bail!("{INPUT_CHANGED} This legacy checkpoint also binds raw configuration-file bytes; even budget-only file edits require the original configuration or an explicit fresh attempt.");
            }
            bail!(INPUT_CHANGED);
        }
        if cp.purpose != "manager"
            && cp.attempt.as_deref()
                != self
                    .store
                    .latest_attempt(s, &cp.step)
                    .ok()
                    .map(|a| a.0)
                    .as_deref()
        {
            bail!("The original attempt is no longer current; saved request cannot continue");
        }
        Ok(())
    }
    pub(crate) fn validate_pending_retry(&self, s: &Session, purpose: &str) -> Result<()> {
        // Summaries have frozen evidence, no executable continuation, and must not
        // consume or validate an unrelated paused workflow request.
        if matches!(purpose, "summarizer" | crate::context_memory::PURPOSE) {
            return Ok(());
        }
        if let Some(cp) = self.store.pending_continuation(s, purpose == "manager")? {
            if cp.purpose != purpose {
                bail!("Saved request phase changed before retry");
            }
            self.validate_continuation(s, &cp)?;
        }
        Ok(())
    }
    pub(crate) fn checkpoint_failure(
        &self,
        s: &Session,
        purpose: &str,
        failure: &crate::provider_failure::Failure,
    ) -> Result<()> {
        if let Some(mut cp) = self
            .store
            .pending_continuation(s, purpose == "manager")?
            .filter(|cp| cp.purpose == purpose)
        {
            let cooldown = failure.retry_after_seconds.map(|seconds| {
                chrono::Duration::try_seconds(seconds.min(i64::MAX as u64) as i64)
                    .and_then(|delay| chrono::Utc::now().checked_add_signed(delay))
                    .unwrap_or(chrono::DateTime::<chrono::Utc>::MAX_UTC)
            });
            cp.cooldown_until = if purpose == "parallel-review" {
                cp.cooldown_until.max(cooldown)
            } else {
                cooldown
            };
            self.store.save_continuation(s, &cp)?;
        }
        Ok(())
    }
    pub(crate) async fn resume_manager_captured(
        &self,
        id: &str,
        expected: &SavedRequest,
    ) -> Result<crate::manager::Reply> {
        if !expected.manager {
            bail!("Expected a saved manager request")
        }
        let s = self.store.session(id)?;
        let _lock = self.store.manager_lock(id)?;
        let cp = self.store.captured_continuation(&s, expected)?;
        self.validate_continuation(&s, &cp)?;
        let payload: Value = serde_json::from_str(
            cp.messages
                .get(1)
                .and_then(|message| message["content"].as_str())
                .context("Missing saved manager input")?,
        )?;
        let saved = crate::manager::SavedMessage {
            message_id: cp
                .interaction
                .as_ref()
                .context("Missing saved manager identity")?
                .0
                .clone(),
            session: s,
            text: payload["text"]
                .as_str()
                .context("Missing original manager message")?
                .into(),
        };
        *self.continuation.borrow_mut() = Some(cp);
        self.manager_exchange(&saved.session, &saved.message_id, &saved.text, &[])
            .await
    }
    pub(crate) async fn resume_saved_captured(
        &mut self,
        id: &str,
        expected: &SavedRequest,
    ) -> Result<()> {
        if expected.manager {
            bail!("Expected a saved workflow request")
        }
        let session = self.store.session(id)?;
        let checkpoint = self.store.captured_continuation(&session, expected)?;
        let owner = self.store.claim_saved_execution(id, expected)?;
        *self.frame.borrow_mut() = checkpoint.frame.clone();
        *self.checks.borrow_mut() = checkpoint.checks.clone();
        *self.continuation.borrow_mut() = Some(checkpoint);
        self.run_claimed(id, None, None, owner).await
    }
    pub async fn resume_saved(&mut self, id: &str) -> Result<()> {
        let s = self.store.session(id)?;
        let cp = self
            .store
            .pending_continuation(&s, false)?
            .context("No saved workflow request")?;
        // run_owned validates the checkpoint after claiming project/session ownership.

        *self.frame.borrow_mut() = cp.frame.clone();
        *self.checks.borrow_mut() = cp.checks.clone();
        *self.continuation.borrow_mut() = Some(cp);
        self.run(id, None, None).await
    }
}

#[cfg(test)]
#[path = "continuation_identity_tests.rs"]
mod identity_tests;
