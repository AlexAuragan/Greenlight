//! Explicit source-only child workspace preparation. No executor or import authority.
use crate::{
    engine::Engine,
    source_snapshot::{self, Input},
    store::{Session, Store},
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path, sync::atomic::AtomicBool};

const MAX_RECEIPT: u64 = 12 * 1024 * 1024;
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub schema: u32,
    pub id: String,
    pub directory: String,
    pub session: String,
    pub branch: String,
    pub step: String,
    pub attempt: String,
    pub child: String,
    pub checkpoint: String,
    pub fingerprint: String,
    pub owner: String,
    pub inputs: BTreeMap<String, Input>,
    pub excluded: Vec<String>,
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

impl Engine {
    /// User command is the approval to copy the permitted source set, not to
    /// execute project code, expose it to inference or import resulting changes.
    pub fn prepare_child_workspace(&self, session: &str, child: &str) -> Result<Receipt> {
        self.prepare_child_workspace_at(session, child, None)
    }
    pub fn prepare_child_workspace_at(
        &self,
        session: &str,
        child: &str,
        expected: Option<&str>,
    ) -> Result<Receipt> {
        let s = self.store.session(session)?;
        let snapshot = self
            .store
            .reviewer_snapshot(&s)?
            .context("No saved child group")?;
        let selected = snapshot
            .jobs()
            .iter()
            .position(|job| job.id == child)
            .context("Unknown child")?;
        if !snapshot.can_continue(selected) || snapshot.jobs()[selected].agent.is_none() {
            bail!("Workspace preparation requires an idle current unfinished executable child; recover interrupted ownership first");
        }
        let cp = &snapshot.checkpoint;
        if expected.is_some_and(|id| id != cp.id) {
            bail!("Child checkpoint changed; refresh before preparing a copy");
        }

        self.store
            .with_project_control(&s, "child-workspace-prepare", |lease| {
                self.validate_continuation(&s, cp)?;
                if self.tools.stop.load(std::sync::atomic::Ordering::SeqCst) {
                    bail!("Workspace preparation cancelled");
                }
                let runs = self
                    .store
                    .directory_fd
                    .create_dirs(Path::new("child-workspaces"))?;
                let id = uuid::Uuid::new_v4().to_string();
                // No process may be attached to a preparing directory. A crash may
                // leave an orphan without a published receipt, never execution authority.
                let temporary = tempfile::Builder::new()
                    .prefix(&format!("workspace-{id}-"))
                    .tempdir_in(runs.path())?;
                let directory = temporary
                    .path()
                    .file_name()
                    .context("Missing workspace directory")?
                    .to_str()
                    .context("Workspace directory is not UTF-8")?
                    .to_owned();
                let holder = runs.open_dir(Path::new(&directory))?;
                let destination = holder.create_dirs(Path::new("source"))?;
                let source = crate::anchored_fs::Dir::open(&self.root)?;
                let (inputs, excluded) =
                    source_snapshot::capture(&source, Some(&destination), &self.tools.stop)?;
                if inputs != source_snapshot::capture(&source, None, &self.tools.stop)?.0 {
                    bail!("Source changed during workspace capture; no workspace published");
                }
                self.validate_continuation(&s, cp)?;
                self.store.check_project(lease, &s)?;
                if self.tools.stop.load(std::sync::atomic::Ordering::SeqCst) {
                    bail!("Workspace preparation cancelled; no workspace published");
                }
                let receipt = Receipt {
                    schema: 1,
                    id,
                    directory,
                    session: s.id.clone(),
                    branch: s.active_branch.clone(),
                    step: cp.step.clone(),
                    attempt: cp.attempt.clone().context("Missing child attempt")?,
                    child: child.into(),
                    checkpoint: cp.id.clone(),
                    fingerprint: cp.fingerprint.clone(),
                    owner: lease.record.token.clone(),
                    inputs,
                    excluded,
                };
                let body = serde_json::to_vec(&receipt)?;
                if body.len() as u64 > MAX_RECEIPT {
                    bail!("Child workspace receipt exceeds 12 MiB; no workspace published");
                }
                holder
                    .target(Path::new("manifest.json"))?
                    .atomic_write(&body)?;
                destination.sync()?;
                // Retain before publication: a storage/commit error may be ambiguous.
                // An orphan is safer than an event referring to a removed copy.
                let _retained = temporary.keep();
                let reference = serde_json::json!({
                    "id": receipt.id,
                    "directory": receipt.directory,
                    "sha256": digest(&body),
                    "child": child,
                    "checkpoint": cp.id,
                    "attempt": cp.attempt,
                    "profile": "source-only",
                });
                self.store.event(
                    &s,
                    Some(&cp.step),
                    "parallel.child-workspace-prepared",
                    &reference.to_string(),
                )?;
                Ok(receipt)
            })
    }
}

/// The host event authenticates the receipt; private files alone are not authority.
pub fn load(store: &Store, s: &Session, id: &str) -> Result<Receipt> {
    uuid::Uuid::parse_str(id).context("Invalid workspace id")?;
    if store.session(&s.id)?.active_branch != s.active_branch {
        bail!("Branch changed; refresh workspace inspection");
    }
    let history = store.history(s)?;
    let event = history
        .iter()
        .rev()
        .find(|e| {
            e.2 == "parallel.child-workspace-prepared"
                && serde_json::from_str::<serde_json::Value>(&e.3)
                    .ok()
                    .is_some_and(|v| v["id"] == id)
        })
        .context("Workspace is not published on this session/branch")?;
    if history.iter().any(|e| {
        e.0 > event.0
            && e.2 == "parallel.child-workspace-discarded"
            && serde_json::from_str::<serde_json::Value>(&e.3)
                .ok()
                .is_some_and(|v| v["id"] == id)
    }) {
        bail!("Workspace was discarded; retained provenance is read-only history");
    }
    let reference: serde_json::Value = serde_json::from_str(&event.3)?;
    let directory = reference["directory"]
        .as_str()
        .context("Missing workspace directory")?;
    if !directory.starts_with(&format!("workspace-{id}-"))
        || directory.len() > 100
        || !directory
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        bail!("Unsafe workspace directory reference");
    }
    let holder = store
        .directory_fd
        .open_dir(&Path::new("child-workspaces").join(directory))?;
    let body = holder.read(Path::new("manifest.json"), MAX_RECEIPT)?;
    if reference["sha256"] != digest(&body) {
        bail!("Workspace receipt changed; refusing untrusted provenance");
    }
    let receipt: Receipt = serde_json::from_slice(&body)?;
    if receipt.schema != 1
        || reference["profile"] != "source-only"
        || receipt.id != id
        || receipt.directory != directory
        || receipt.session != s.id
        || receipt.branch != s.active_branch
        || reference["child"] != receipt.child
        || reference["checkpoint"] != receipt.checkpoint
        || reference["attempt"] != receipt.attempt
    {
        bail!("Workspace scope does not match its published provenance");
    }
    Ok(receipt)
}

pub fn inspect(store: &Store, s: &Session, id: &str) -> Result<String> {
    let receipt = load(store, s, id)?;
    let holder = store
        .directory_fd
        .open_dir(&Path::new("child-workspaces").join(&receipt.directory))?;
    let current = source_snapshot::capture(
        &holder.open_dir(Path::new("source"))?,
        None,
        &AtomicBool::new(false),
    );
    let condition = match current {
        Ok((inputs, _)) if inputs == receipt.inputs => "matches captured baseline".to_owned(),
        Ok(_) => "changed since capture; no changes imported or verified".into(),
        Err(error) => format!("cannot inspect safely: {:?}", format!("{error:#}")),
    };
    let bound = store.history(s)?.iter().any(|event| {
        event.2 == "parallel.child-workspace-bound"
            && serde_json::from_str::<serde_json::Value>(&event.3)
                .ok()
                .is_some_and(|value| value["workspace"] == id)
    });
    let profile = if bound {
        "bound private proposals"
    } else {
        "source-only staging"
    };
    let authority = if bound {
        "Native child tools may have changed this copy; inspect its conversation and child-workspace-diff. No live imports or checks are implied."
    } else {
        "Preparation grants no execution, write or live-import authority; no child tools have used this unbound copy."
    };
    Ok(format!("Child workspace {} · {profile}\nChild: {} · step: {}\nSession: {} · branch: {}\nAttempt: {} · checkpoint: {}\nInputs: {} files · {} exclusions\nCopy: {condition}\nSource directory: {:?}\n{authority}\n", receipt.id, receipt.child, receipt.step, receipt.session, receipt.branch, receipt.attempt, receipt.checkpoint, receipt.inputs.len(), receipt.excluded.len(), store.directory.join("child-workspaces").join(&receipt.directory).join("source")))
}

pub fn discard(store: &Store, s: &Session, id: &str) -> Result<()> {
    discard_at(store, s, id, None)
}
pub fn discard_at(store: &Store, s: &Session, id: &str, expected: Option<&str>) -> Result<()> {
    store.with_project_control(s, "child-workspace-discard", |_| {
        crate::sandbox_job::ensure_clean(&store.directory_fd)?;
        let receipt = load(store, s, id)?;
        if let Some(expected) = expected {
            if copy_stamp(store, s, id)? != expected {
                bail!("Private copy changed since discard review; refresh before trying again");
            }
        }

        let runs = store.directory_fd.open_dir(Path::new("child-workspaces"))?;
        // Invalidate use before removal. A failed removal retains a tombstone;
        // report the error rather than resurrecting an uncertain directory.
        store.event(
            s,
            Some(&receipt.step),
            "parallel.child-workspace-discarded",
            &serde_json::json!({"id":id,"child":receipt.child,"directory":receipt.directory})
                .to_string(),
        )?;
        std::fs::remove_dir_all(runs.path().join(&receipt.directory))
            .context("Workspace invalidated but removal failed; inspect retained files manually")?;
        Ok(())
    })
}

/// A destructive UI confirmation pins actual private-copy bytes and identity,
/// including permitted manual changes, rather than merely the older proposal head.
pub fn copy_stamp(store: &Store, s: &Session, id: &str) -> Result<String> {
    use std::os::unix::fs::MetadataExt;
    let receipt = load(store, s, id)?;
    let holder = store
        .directory_fd
        .open_dir(&Path::new("child-workspaces").join(&receipt.directory))?;
    let source = holder.open_dir(Path::new("source"))?;
    let identity = source.clone_file()?.metadata()?;
    let capture = source_snapshot::capture(&source, None, &AtomicBool::new(false))?;
    if !capture.1.is_empty() {
        bail!(
            "Private copy contains excluded paths; inspect it manually before explicit CLI discard"
        );
    }

    Ok(digest(&serde_json::to_vec(&(
        identity.dev(),
        identity.ino(),
        capture,
    ))?))
}
