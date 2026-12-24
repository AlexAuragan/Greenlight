//! Branch-visible native edit facts. Presentation and restore decisions remain outside this query.
use crate::store::{Session, Store};
use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct File {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub gap: bool,
    pub writes: usize,
    pub revision: i64,
    pub kept: bool,
}
impl File {
    pub fn changed(&self) -> bool {
        self.before != self.after
    }
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Revision {
    pub path: String,
    pub event: i64,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Review {
    pub session: String,
    pub branch: String,
    pub files: Vec<Revision>,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub cutoff: Option<i64>,
    pub files: Vec<File>,
}
impl Snapshot {
    pub fn load(store: &Store, session: &Session) -> Result<Self> {
        let transaction = if store.db.is_autocommit() {
            Some(store.db.unchecked_transaction()?)
        } else {
            None
        };
        let history = store.history(session)?;
        let mut files: BTreeMap<String, File> = BTreeMap::new();
        for edit in store.workspace_edits(session)? {
            let file = files.entry(edit.path.clone()).or_insert_with(|| File {
                path: edit.path,
                before: edit.before.clone(),
                after: edit.before.clone(),
                gap: false,
                writes: 0,
                revision: edit.event_id,
                kept: false,
            });
            file.gap |= file.after != edit.before;
            file.after = edit.after;
            file.writes += 1;
            file.revision = edit.event_id;
        }
        for (_, _, kind, raw) in &history {
            if kind != "edits.kept" {
                continue;
            }
            let review: Review =
                serde_json::from_str(raw).context("Invalid saved edit review marker")?;
            if review.session != session.id || review.branch != session.active_branch {
                continue;
            }
            for mark in review.files {
                if let Some(file) = files.get_mut(&mark.path) {
                    if file.revision == mark.event {
                        file.kept = true;
                    }
                }
            }
        }
        if let Some(transaction) = transaction {
            transaction.commit()?;
        }
        Ok(Self {
            cutoff: history.last().map(|event| event.0),
            files: files.into_values().collect(),
        })
    }
}

/// Exact displayed revision selection; no filesystem authority is carried here.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Selection {
    pub cutoff: Option<i64>,
    pub files: Vec<File>,
    pub all: bool,
}
impl Selection {
    pub(crate) fn validate(&self, store: &Store, session: &Session) -> Result<()> {
        if store.session(&session.id)?.active_branch != session.active_branch {
            bail!("Session branch changed; refresh the recorded edits");
        }
        let recorded = Snapshot::load(store, session)?;
        if recorded.cutoff != self.cutoff {
            bail!("Session, branch or recorded revision changed; review the refreshed edits first");
        }
        if self.files.is_empty() || !self.all && self.files.len() != 1 {
            bail!("No valid recorded file selection");
        }
        let expected = if self.all {
            recorded
                .files
                .iter()
                .filter(|file| file.changed() || file.gap)
                .collect::<Vec<_>>()
        } else {
            vec![recorded
                .files
                .iter()
                .find(|file| file.path == self.files[0].path)
                .context("Selected recorded file unavailable")?]
        };
        let selected = self
            .files
            .iter()
            .map(|file| (&file.path, file))
            .collect::<BTreeMap<_, _>>();
        let expected = expected
            .into_iter()
            .map(|file| (&file.path, file))
            .collect::<BTreeMap<_, _>>();
        if selected.len() != self.files.len() || selected != expected {
            bail!("Recorded snapshots changed; refresh and review again");
        }
        Ok(())
    }
}
/// Persist review intent only. No permissions, verification or Git state change.
pub(crate) fn keep(
    root: &std::path::Path,
    store: &Store,
    session: &Session,
    selection: &Selection,
) -> Result<usize> {
    let _owner = store.lock_idle_session(&session.id)?;
    let _writes = store.native_write_lock()?;
    store.ensure_no_pending_writes()?;
    selection.validate(store, session)?;
    for file in &selection.files {
        if file.gap {
            bail!("History gap for {}; Keep is unavailable", file.path);
        }
        if !file.changed() {
            bail!("{} has no net recorded change to Keep", file.path);
        }
        if crate::restore::snapshot(root, &file.path)? != file.after {
            bail!("{} differs from its latest recorded snapshot; preserve manual/shell changes before reviewing again", file.path);
        }
    }
    let review = Review {
        session: session.id.clone(),
        branch: session.active_branch.clone(),
        files: selection
            .files
            .iter()
            .map(|file| Revision {
                path: file.path.clone(),
                event: file.revision,
            })
            .collect(),
    };
    store.event(
        session,
        None,
        "edits.kept",
        &serde_json::to_string(&review)?,
    )?;
    Ok(selection.files.len())
}
