//! Branch-visible native edit facts. Presentation and restore decisions remain outside this query.
use crate::store::{Session, Store};
use anyhow::{Context, Result};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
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
