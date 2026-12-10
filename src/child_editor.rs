//! Private-copy adapter state. A checkpoint pins the progress head; mismatches
//! refuse replay after an uncertain filesystem/checkpoint publication boundary.
use crate::{
    anchored_fs::Dir,
    child_workspace,
    engine::Engine,
    parallel_review::Job,
    source_snapshot::{self, Input},
    store::{Session, Store},
    tools::{AgentAction, Tools},
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
const MAX_STATE: u64 = 12 * 1024 * 1024;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub source_device: u64,
    pub source_inode: u64,
    pub id: String,
    pub head: String,
}
#[derive(Debug)]
pub struct Uncertain;
impl std::fmt::Display for Uncertain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f,"Private workspace state is uncertain or changed outside the saved boundary. No tool will be replayed; inspect the retained copy and use a fresh attempt/workspace.")
    }
}
impl std::error::Error for Uncertain {}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Progress {
    inputs: BTreeMap<String, Input>,
}

impl Engine {
    pub fn bind_child_workspace(&self, session: &str, child: &str, workspace: &str) -> Result<()> {
        let s = self.store.session(session)?;
        let snapshot = self
            .store
            .reviewer_snapshot(&s)?
            .context("No saved child group")?;
        let index = snapshot
            .jobs()
            .iter()
            .position(|job| job.id == child)
            .context("Unknown child")?;
        if !snapshot.can_continue(index) {
            bail!("Workspace binding requires an idle current unfinished child");
        }
        let cp = &snapshot.checkpoint;
        let mut job = snapshot.jobs()[index].clone();
        let state = job.agent.as_mut().context("Child is not executable")?;
        if !state.writer
            || state.source.is_some()
            || state.workspace.is_some()
            || state.pending.is_some()
            || state.draft.is_some()
            || job.messages.len() != 2
        {
            bail!("Binding requires an unstarted declared inline read/write child without an existing binding");
        }
        self.store
            .with_project_control(&s, "child-workspace-bind", |_| {
                self.validate_continuation(&s, cp)?;
                let receipt = child_workspace::load(&self.store, &s, workspace)?;
                if receipt.child != child
                    || receipt.checkpoint != cp.id
                    || Some(&receipt.attempt) != cp.attempt.as_ref()
                    || receipt.fingerprint != cp.fingerprint
                {
                    bail!(
                        "Workspace was prepared for another child/checkpoint; prepare a fresh copy"
                    );
                }
                let holder = self
                    .store
                    .directory_fd
                    .open_dir(&Path::new("child-workspaces").join(&receipt.directory))?;
                // Exclusive claim prevents a failed or uncertain binding from being
                // mistaken for a pristine reusable workspace on the next attempt.
                let _claim = holder.create_new(Path::new("binding.claim"))?;
                let source = holder.open_dir(Path::new("source"))?;
                let (inputs, excluded) = source_snapshot::capture(&source, None, &self.tools.stop)?;
                if inputs != receipt.inputs || !excluded.is_empty() {
                    bail!("Private copy changed before binding; prepare a fresh workspace");
                }
                let baseline = holder.create_dirs(Path::new("baseline"))?;
                let copied = source_snapshot::capture(&source, Some(&baseline), &self.tools.stop)?;
                if copied.0 != inputs || !copied.1.is_empty() {
                    bail!("Private copy changed during baseline capture");
                }
                self.validate_continuation(&s, cp)?;
                let bytes = serde_json::to_vec(&Progress { inputs })?;
                holder
                    .target(Path::new("progress.json"))?
                    .atomic_write(&bytes)?;
                use std::os::unix::fs::MetadataExt;
                let identity = source.clone_file()?.metadata()?;
                job.agent.as_mut().unwrap().workspace = Some(Binding {
                    id: workspace.into(),
                    head: hash(&bytes),
                    source_device: identity.dev(),
                    source_inode: identity.ino(),
                });
                // Idle controls preserve the original attempt and prepared messages;
                // the live checkpoint builder expects a currently running attempt.
                let mut next = cp.clone();
                next.id = uuid::Uuid::new_v4().to_string();
                let crate::continuation::Frame::ParallelReview { jobs, .. } = &mut next.frame
                else {
                    bail!("Missing child frame");
                };
                jobs[index] = job.clone();
                let tx = self.store.db.unchecked_transaction()?;
                let reference = serde_json::json!({
                    "job": child,
                    "workspace": workspace,
                    "attempt": cp.attempt,
                    "checkpoint": cp.id,
                });
                self.store.event(
                    &s,
                    Some(&cp.step),
                    "parallel.child-workspace-bound",
                    &reference.to_string(),
                )?;
                self.store.save_continuation(&s, &next)?;
                tx.commit()?;
                Ok(())
            })
    }
    pub(crate) fn child_adapter(
        &self,
        s: &Session,
        job: &Job,
        context: crate::approval_context::Context,
        stop: Arc<AtomicBool>,
    ) -> Result<crate::tools::ChildTools> {
        let mut adapter = crate::tools::ChildTools::new(&self.tools, &s.id, context.clone(), stop)?;
        if let Some(binding) = job
            .agent
            .as_ref()
            .and_then(|state| state.workspace.as_ref())
        {
            let receipt = child_workspace::load(&self.store, s, &binding.id)?;
            let origin = context.origin();
            if receipt.child != job.id
                || receipt.attempt != origin.attempt
                || receipt.step != origin.step
                || origin.child.as_deref() != Some(job.id.as_str())
            {
                bail!("Private workspace does not match the live child scope");
            }
            let holder = self
                .store
                .directory_fd
                .open_dir(&Path::new("child-workspaces").join(&receipt.directory))?;
            let root = self
                .store
                .directory
                .join("child-workspaces")
                .join(&receipt.directory)
                .join("source");
            let editor = Editor {
                holder,
                binding: binding.clone(),
            };
            editor.validate(&AtomicBool::new(false))?;
            adapter.bind_editor(editor, root, self.tools.policies.write.clone())?;
        }
        Ok(adapter)
    }
}

pub(crate) struct Editor {
    holder: Dir,
    pub binding: Binding,
}
impl Editor {
    pub(crate) fn source(&self) -> Result<Dir> {
        use std::os::unix::fs::MetadataExt;
        let source = self.holder.open_dir(Path::new("source"))?;
        let identity = source.clone_file()?.metadata()?;
        if identity.dev() != self.binding.source_device
            || identity.ino() != self.binding.source_inode
        {
            bail!(Uncertain);
        }
        Ok(source)
    }
    pub(crate) fn validate(&self, stop: &AtomicBool) -> Result<()> {
        let result = (|| -> Result<()> {
            let bytes = self.holder.read(Path::new("progress.json"), MAX_STATE)?;
            if hash(&bytes) != self.binding.head {
                bail!(Uncertain);
            }
            let progress: Progress = serde_json::from_slice(&bytes)?;
            let (inputs, excluded) = source_snapshot::capture(&self.source()?, None, stop)?;
            if inputs != progress.inputs || !excluded.is_empty() {
                bail!(Uncertain);
            }
            Ok(())
        })();
        result.map_err(|error| {
            if error.is::<Uncertain>() {
                error
            } else {
                error.context(Uncertain)
            }
        })
    }
    pub(crate) fn write(
        &mut self,
        tools: &mut Tools,
        action: &AgentAction,
        context: &crate::approval_context::Context,
    ) -> Result<String> {
        self.validate(&tools.stop)?;
        let path = action.path.as_deref().context("write path required")?;
        if !source_snapshot::allowed(Path::new(path)) || path.is_empty() {
            bail!("Private write path is outside the permitted source scope");
        }
        let after = action
            .content
            .as_deref()
            .context("write content required")?;
        if after.len() > 100_000 {
            bail!("Private write exceeds 100KB");
        }
        let source = self.source()?;
        let target = source.target(Path::new(path))?;
        let before = crate::restore::snapshot_target(&target, path)?;
        if let Ok(file) = target.open() {
            use std::os::unix::fs::PermissionsExt;
            if file.metadata()?.permissions().mode() & 0o111 != 0 {
                bail!("Private editor does not support executable-file edits");
            }
        }
        if before.as_ref().is_some_and(|text| text.len() > 100_000) {
            bail!("Private edit preimage exceeds 100KB");
        }
        if before.as_deref() == Some(after) {
            return Ok("unchanged private copy".into());
        }
        let preview = crate::changes::unified(path, before.as_deref(), after);
        tools.permission(
            "write",
            &format!(
                "Private child workspace {} · proposal only · {path}\n{preview}",
                self.binding.id
            ),
        )?;
        self.validate(&tools.stop)?;
        if tools.stop.load(Ordering::SeqCst) || !context.is_live() {
            bail!("Stopped before private write");
        }
        if crate::restore::snapshot_target(&target, path)? != before {
            bail!(Uncertain);
        }
        // From here onward, any failure is an uncertain side effect. Never feed
        // that back as an ordinary tool error and invite a model-driven retry.
        let result = (|| -> Result<String> {
            target.atomic_write(after.as_bytes())?;
            let (inputs, excluded) = source_snapshot::capture(&source, None, &tools.stop)?;
            if !excluded.is_empty() {
                bail!(Uncertain);
            }
            let bytes = serde_json::to_vec(&Progress { inputs })?;
            if bytes.len() as u64 > MAX_STATE {
                bail!("Workspace progress exceeds 12 MiB");
            }
            self.holder
                .target(Path::new("progress.json"))?
                .atomic_write(&bytes)?;
            self.binding.head = hash(&bytes);
            Ok(format!(
                "Private proposal saved: {path}. Live project unchanged; no checks ran."
            ))
        })();
        result.map_err(|error| {
            if error.is::<Uncertain>() {
                error
            } else {
                error.context(Uncertain)
            }
        })
    }
}

pub fn diff(store: &Store, s: &Session, id: &str) -> Result<String> {
    let receipt = child_workspace::load(store, s, id)?;
    let holder = store
        .directory_fd
        .open_dir(&Path::new("child-workspaces").join(&receipt.directory))?;
    let baseline = holder
        .open_dir(Path::new("baseline"))
        .context("Workspace is not bound")?;
    let (original, excluded) = source_snapshot::capture(&baseline, None, &AtomicBool::new(false))?;
    if original != receipt.inputs || !excluded.is_empty() {
        bail!("Retained baseline changed; diff refused");
    }
    let source = holder.open_dir(Path::new("source"))?;
    let (current, excluded) = source_snapshot::capture(&source, None, &AtomicBool::new(false))?;
    if !excluded.is_empty() {
        bail!("Private copy contains excluded paths; inspect manually");
    }
    let paths: BTreeSet<_> = original.keys().chain(current.keys()).collect();
    let mut output = String::from("Current private-copy proposals (may include manual edits); no live imports or verification.\n");
    let mut budget = crate::resource_limits::Budget::new(4 * 1024 * 1024);
    for path in paths {
        if original.get(path) == current.get(path) {
            continue;
        }
        let before = original
            .get(path)
            .map(|_| baseline.read_string(Path::new(path), 100_000))
            .transpose();
        let after = source.read_string(Path::new(path), 100_000);
        let text = match (before,after) {
            (Ok(before), Ok(after)) if current.get(path).is_some_and(|i|!i.executable) && original.get(path).is_none_or(|i|!i.executable) => crate::changes::unified(path, before.as_deref(), &after),
            _ => format!("Unsupported deleted, binary, executable or oversized change: {:?}; manual review required.\n",path),
        };
        budget.charge(text.len())?;
        output.push_str(&text);
    }
    Ok(crate::approval_prompt::visible_terminal_text(&output))
}

pub(crate) struct ProposedEdit {
    pub path: String,
    pub before: Option<String>,
    pub after: String,
}
pub(crate) struct Proposals {
    pub receipt: child_workspace::Receipt,
    pub binding: Binding,
    pub workspace_run: Option<String>,
    pub edits: Vec<ProposedEdit>,
}
/// Only confirmed checkpoint-pinned proposals are eligible for live import.
/// The separate display diff intentionally also permits reviewing manual edits.
pub(crate) fn proposals(store: &Store, s: &Session, job: &Job) -> Result<Proposals> {
    let state = job.agent.as_ref().context("Child is not executable")?;
    if !state.writer {
        bail!("Import requires a declared writer with confirmed workspace progress");
    }
    let binding = state
        .workspace
        .as_ref()
        .context("Writer has no bound copy")?
        .clone();
    let receipt = child_workspace::load(store, s, &binding.id)?;
    if receipt.child != job.id {
        bail!("Workspace belongs to another child");
    }
    let holder = store
        .directory_fd
        .open_dir(&Path::new("child-workspaces").join(&receipt.directory))?;
    let editor = Editor {
        holder,
        binding: binding.clone(),
    };
    editor.validate(&AtomicBool::new(false))?;
    let baseline = editor.holder.open_dir(Path::new("baseline"))?;
    let (original, excluded) = source_snapshot::capture(&baseline, None, &AtomicBool::new(false))?;
    if original != receipt.inputs || !excluded.is_empty() {
        bail!("Retained baseline changed; import refused");
    }
    let bytes = editor.holder.read(Path::new("progress.json"), MAX_STATE)?;
    if hash(&bytes) != binding.head {
        bail!(Uncertain);
    }
    let current: Progress = serde_json::from_slice(&bytes)?;
    let source = editor.source()?;
    let paths: BTreeSet<_> = original.keys().chain(current.inputs.keys()).collect();
    let mut budget = crate::resource_limits::Budget::new(4 * 1024 * 1024);
    let mut edits = Vec::new();
    for path in paths {
        if original.get(path) == current.inputs.get(path) {
            continue;
        }
        if !source_snapshot::allowed(Path::new(path))
            || original.get(path).is_some_and(|i| i.executable)
            || current.inputs.get(path).is_none_or(|i| i.executable)
        {
            bail!(
                "Unsupported deleted/executable/private proposal {:?}; import refused",
                path
            );
        }
        let before = original
            .get(path)
            .map(|input| -> Result<String> {
                let text = baseline.read_string(Path::new(path), 100_000)?;
                if hash(text.as_bytes()) != input.hash {
                    bail!("Baseline changed during proposal capture");
                }
                Ok(text)
            })
            .transpose()?;
        let after = source.read_string(Path::new(path), 100_000)?;
        if hash(after.as_bytes()) != current.inputs[path].hash {
            bail!(Uncertain);
        }
        budget.charge(path.len() + before.as_ref().map_or(0, |v| v.len()) + after.len())?;
        edits.push(ProposedEdit {
            path: path.clone(),
            before,
            after,
        });
    }
    editor.validate(&AtomicBool::new(false))?;
    let workspace_run = store
        .history(s)?
        .iter()
        .rev()
        .filter(|e| e.2 == "parallel.child-turn")
        .filter_map(|e| serde_json::from_str::<serde_json::Value>(&e.3).ok())
        .find(|value| {
            value["job"] == job.id
                && value["workspace"]["id"] == binding.id
                && value["workspace"]["head"] == binding.head
                && value["result"]
                    .as_str()
                    .is_some_and(|v| v.starts_with("write returned:\nPrivate proposal saved:"))
        })
        .and_then(|value| value["run"].as_str().map(str::to_owned));
    if !edits.is_empty() && workspace_run.is_none() {
        bail!("No confirmed writer run attests this proposal head");
    }
    Ok(Proposals {
        receipt,
        binding,
        workspace_run,
        edits,
    })
}
