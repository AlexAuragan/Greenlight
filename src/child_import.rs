//! Explicit user imports. Check all selected proposals first, then journal each
//! file independently. Completed journal intents, not a trailing summary, attest imports.
use crate::{
    child_editor::{self, Proposals},
    engine::Engine,
    store::{Session, Store},
    write_journal::{ChildImportOrigin, NativeEdit},
};
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::{collections::BTreeSet, path::Path};

fn proposal_set(store: &Store, s: &Session, id: &str) -> Result<Vec<Proposals>> {
    let target = crate::child_workspace::load(store, s, id)?;
    let history = store.history(s)?;
    // Use the most recent saved state of this retained group, not whichever
    // unrelated group happens to be latest in a later pipeline step.
    let mut selected_checkpoint = None;
    for event in history
        .iter()
        .rev()
        .filter(|e| e.2 == "parallel.review-snapshot" && e.1 == target.step)
    {
        let reference: serde_json::Value = serde_json::from_str(&event.3)?;
        let blob = reference["blob"]
            .as_str()
            .context("Missing child snapshot blob")?;
        let checkpoint: crate::continuation::Checkpoint =
            serde_json::from_value(crate::conversation_dump::load_message(store, blob)?)?;
        if checkpoint.attempt.as_deref() == Some(&target.attempt) && checkpoint.step == target.step
        {
            selected_checkpoint = Some(checkpoint);
            break;
        }
    }
    let checkpoint = selected_checkpoint.context("No retained group for this workspace attempt")?;
    if !matches!(checkpoint.schema_version, 14 | 16)
        || checkpoint.session != s.id
        || checkpoint.branch != s.active_branch
        || checkpoint.purpose != crate::parallel_review::PURPOSE
    {
        bail!("Workspace group identity/version changed; import refused");
    }
    store.validate_child_projections(s, &checkpoint, true)?;
    let crate::continuation::Frame::ParallelReview { jobs, .. } = &checkpoint.frame else {
        bail!("Workspace snapshot is not a child group");
    };
    let mut copies = Vec::new();
    for job in jobs {
        let Some(binding) = job
            .agent
            .as_ref()
            .and_then(|state| state.workspace.as_ref())
        else {
            continue;
        };
        let discarded = history.iter().any(|e| {
            e.2 == "parallel.child-workspace-discarded"
                && serde_json::from_str::<serde_json::Value>(&e.3)
                    .ok()
                    .is_some_and(|v| v["id"] == binding.id)
        });
        if discarded && binding.id != id {
            continue;
        }
        let proposal = child_editor::proposals(store, s, job).with_context(|| {
            format!(
                "Cannot establish proposal state for child {}; import/conflict comparison refused",
                job.id
            )
        })?;
        if proposal.receipt.attempt != target.attempt
            || proposal.receipt.step != checkpoint.step
            || proposal.receipt.fingerprint != checkpoint.fingerprint
        {
            bail!("Workspace belongs to another attempt");
        }
        copies.push(proposal);
    }
    if !copies.iter().any(|p| p.binding.id == id) {
        bail!("Workspace is not selected by its latest retained child group");
    }
    Ok(copies)
}
fn competing<'a>(copies: &'a [Proposals], selected: &Proposals, path: &str) -> Vec<&'a Proposals> {
    let Some(edit) = selected.edits.iter().find(|e| e.path == path) else {
        return Vec::new();
    };
    copies
        .iter()
        .filter(|peer| {
            peer.binding.id != selected.binding.id
                && peer.edits.iter().any(|other| {
                    other.path == path && (other.before != edit.before || other.after != edit.after)
                })
        })
        .collect()
}

#[derive(Deserialize)]
struct OriginRecord {
    intent: String,
    path: String,
    origin: ChildImportOrigin,
}
struct JournalImport {
    record: OriginRecord,
    status: String,
}
fn records(store: &Store, s: &Session, id: &str) -> Result<Vec<JournalImport>> {
    let mut records = Vec::new();
    for event in store
        .history(s)?
        .iter()
        .filter(|e| e.2 == "file.write-origin")
    {
        let record: OriginRecord = serde_json::from_str(&event.3)?;
        if record.origin.workspace != id {
            continue;
        }
        let (session, branch, path, status): (String, String, String, String) =
            store.db.query_row(
                "SELECT session,branch,path,status FROM write_intents WHERE id=?1",
                [&record.intent],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )?;
        if session != s.id
            || branch != s.active_branch
            || path != record.path
            || !matches!(status.as_str(), "pending" | "completed" | "cancelled")
        {
            bail!("Import origin and journal intent disagree");
        }
        records.push(JournalImport { record, status });
    }
    Ok(records)
}
fn completed(store: &Store, s: &Session, id: &str) -> Result<BTreeSet<String>> {
    let records = records(store, s, id)?;
    if records.iter().any(|entry| entry.status == "pending") {
        bail!("Unresolved imported write; inspect import status and run recover-writes before another import");
    }
    Ok(records
        .into_iter()
        .filter(|entry| entry.status == "completed")
        .map(|entry| entry.record.path)
        .collect())
}

#[derive(Clone, Debug)]
pub struct ReviewPeer {
    pub child: String,
    pub workspace: String,
}
#[derive(Clone, Debug)]
pub struct ReviewFile {
    pub path: String,
    pub diff: String,
    pub peers: Vec<ReviewPeer>,
    pub imported: bool,
}
#[derive(Clone, Debug)]
pub struct Review {
    pub child: String,
    pub head: String,
    pub files: Vec<ReviewFile>,
}
pub fn review(store: &Store, s: &Session, id: &str) -> Result<Review> {
    store.with_project_control(s, "child-import-inspect", |_| {
        let copies = proposal_set(store, s, id)?;
        let selected = copies.iter().find(|p| p.binding.id == id).unwrap();
        let imported = completed(store, s, id)?;
        let files = selected
            .edits
            .iter()
            .map(|edit| ReviewFile {
                path: edit.path.clone(),
                diff: crate::approval_prompt::visible_terminal_text(&crate::changes::unified(
                    &edit.path,
                    edit.before.as_deref(),
                    &edit.after,
                )),
                peers: competing(&copies, selected, &edit.path)
                    .iter()
                    .map(|peer| ReviewPeer {
                        child: peer.receipt.child.clone(),
                        workspace: peer.binding.id.clone(),
                    })
                    .collect(),
                imported: imported.contains(&edit.path),
            })
            .collect();
        Ok(Review {
            child: selected.receipt.child.clone(),
            head: selected.binding.head.clone(),
            files,
        })
    })
}
pub fn conflicts(store: &Store, s: &Session, id: &str) -> Result<String> {
    let review = review(store, s, id)?;
    let mut text = format!(
        "Proposals for {id} · child {}\nConfirmed proposal head: {}\nNo files imported by this inspection.\n",
        review.child, review.head
    );
    for file in review.files {
        let state = if file.imported {
            "journaled import"
        } else if file.peers.is_empty() {
            "uncontested"
        } else {
            "competing proposals"
        };
        text.push_str(&format!("{:?}: {state}", file.path));
        for peer in file.peers {
            text.push_str(&format!(" · {} ({})", peer.child, peer.workspace));
        }
        text.push('\n');
    }
    text.push_str("Choose the workspace, its confirmed --head and explicit --file paths. Different competing proposals require --choose-conflicts; live drift is always refused.\n");
    Ok(crate::approval_prompt::visible_terminal_text(&text))
}

impl Engine {
    pub fn import_child_workspace(
        &self,
        session: &str,
        id: &str,
        paths: &[String],
        choose_conflicts: bool,
        expected_head: &str,
    ) -> Result<String> {
        if paths.is_empty()
            || paths.len() > 32
            || paths.iter().collect::<BTreeSet<_>>().len() != paths.len()
        {
            bail!("Select 1..32 distinct --file paths; no wildcard or automatic whole-copy import");
        }
        let s = self.store.session(session)?;
        self.store.with_project_control(&s, "child-workspace-import", |lease| {
            self.store.ensure_no_pending_writes()?;
            let copies = proposal_set(&self.store, &s, id)?;
            let selected = copies.iter().find(|p| p.binding.id == id).unwrap();
            if selected.binding.head != expected_head {
                bail!("Proposal head changed or was not confirmed; review the current diff/conflicts and pass its --head value");
            }

            let imported = completed(&self.store, &s, id)?;
            let run = selected.workspace_run.as_ref()
                .context("Workspace has no confirmed writer proposals")?;
            let mut edits = Vec::new();
            for path in paths {
                let edit = selected.edits.iter().find(|e| &e.path == path)
                    .with_context(|| format!("Not a pending supported proposal: {path:?}"))?;
                if imported.contains(path) {
                    bail!("File {path:?} was already imported from this workspace; no replay");
                }
                let peers = competing(&copies, selected, path);
                if !peers.is_empty() && !choose_conflicts {
                    let children: Vec<_> = peers.iter().map(|p| &p.receipt.child).collect();
                    bail!("Competing proposals for {path:?} from children {children:?}. Review their diffs, then explicitly choose this workspace with --choose-conflicts");
                }
                check_live(&self.root, edit)?;
                edits.push(edit);
            }
            let origin = ChildImportOrigin {
                selection: uuid::Uuid::new_v4().to_string(),
                workspace: id.into(),
                child: selected.receipt.child.clone(),
                attempt: selected.receipt.attempt.clone(),
                workspace_run: run.clone(),
                head: selected.binding.head.clone(),
            };
            let plan = serde_json::json!({
                "origin": origin, "files": paths,
                "choose_conflicts": choose_conflicts, "initiator": "user",
            });
            self.store.event(&s, Some(&selected.receipt.step),
                "parallel.child-import-started", &plan.to_string())?;
            let mut applied = Vec::new();
            for edit in edits {
                let result = (|| -> Result<()> {
                    if self.tools.stop.load(std::sync::atomic::Ordering::SeqCst) {
                        bail!("Import cancelled before next file");
                    }
                    // Confirm private state is still pinned, without comparing
                    // unrelated live files or blessing the previous live import.
                    proposal_set(&self.store, &s, id)?;
                    check_live(&self.root, edit)?;
                    let edit = NativeEdit {
                        path: &edit.path,
                        before: edit.before.as_deref(),
                        after: &edit.after,
                        origin: Some(&origin),
                        require_non_executable: true,
                    };
                    self.store.apply_native_edit_owned(
                        &self.root, &s, &selected.receipt.step, edit, lease,
                    )
                })();
                if let Err(error) = result {
                    let path = &edit.path;
                    return Err(error.context(format!(
                        "Import stopped at {path:?}; completed files: {applied:?}. No batch rollback. This file may require recover-writes; inspect child-import-status/history before retrying"
                    )));
                }
                applied.push(edit.path.clone());
            }
            let summary = serde_json::json!({
                "selection":origin.selection, "workspace":id, "files":applied,
                "verification":"fresh validation required",
            });
            self.store.event(&s, Some(&selected.receipt.step),
                "parallel.child-import-completed", &summary.to_string())
                .context("Selected files were journaled, but import summary failed; inspect child-import-status before retrying")?;
            Ok(format!("Imported {} selected file(s) through the native journal. Private proposals retained; fresh validation required.", applied.len()))
        })
    }
}
fn check_live(root: &Path, edit: &crate::child_editor::ProposedEdit) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let current = crate::restore::snapshot(root, &edit.path)?;
    if current != edit.before {
        bail!("Live preimage changed for {:?}; refusing to overwrite user edits, even with --choose-conflicts",edit.path);
    }
    if current.is_some() {
        let directory = crate::anchored_fs::Dir::open(root)?;
        if directory
            .open_file(Path::new(&edit.path))?
            .metadata()?
            .permissions()
            .mode()
            & 0o111
            != 0
        {
            bail!(
                "Live executable-mode drift for {:?}; import refused",
                edit.path
            );
        }
    }
    Ok(())
}
pub fn status(store: &Store, s: &Session, id: &str) -> Result<String> {
    uuid::Uuid::parse_str(id).context("Invalid workspace id")?;
    let tx = store.db.unchecked_transaction()?;
    let imports = records(store, s, id)?;
    let mut text = format!("Captured native import accounting · workspace {id}\nJournal completion is not measured validation.\n");
    if imports.is_empty() {
        text.push_str("No native import intents recorded on this branch for this workspace.\n");
    }
    for entry in &imports {
        let record = &entry.record;
        let state = &entry.status;
        text.push_str(&format!(
            "{:?}: {state} · intent {} · child {} · attempt {} · workspace run {} · selection {}\n",
            record.path,
            record.intent,
            record.origin.child,
            record.origin.attempt,
            record.origin.workspace_run,
            record.origin.selection
        ));
    }
    let history = store.history(s)?;
    for event in history
        .iter()
        .filter(|e| e.2 == "parallel.child-import-started")
    {
        let plan: serde_json::Value = serde_json::from_str(&event.3)?;
        if plan["origin"]["workspace"] != id {
            continue;
        }
        let selection = plan["origin"]["selection"]
            .as_str()
            .context("Import plan has no selection id")?;
        let finished = history.iter().any(|e| {
            e.2 == "parallel.child-import-completed"
                && serde_json::from_str::<serde_json::Value>(&e.3)
                    .ok()
                    .is_some_and(|v| v["selection"] == selection)
        });
        text.push_str(&format!(
            "Selection {selection}: {}\n",
            if finished {
                "completion summary saved"
            } else {
                "incomplete or summary unavailable; inspect file intents above"
            }
        ));
        for path in plan["files"]
            .as_array()
            .context("Import plan has no selected files")?
        {
            let path = path.as_str().context("Invalid selected file")?;
            let attempted = imports.iter().any(|entry| {
                entry.record.origin.selection == selection && entry.record.path == path
            });
            if !attempted {
                text.push_str(&format!(
                    "{path:?}: not attempted in selection {selection}; no durable write intent\n"
                ));
            }
        }
    }
    tx.commit()?;
    Ok(crate::approval_prompt::visible_terminal_text(&text))
}
