//! Durable intent before mutation; explicit reconciliation never rewrites files.
use crate::{
    restore::{checked_path, snapshot, snapshot_target},
    store::{Session, Store},
};
use anyhow::{bail, Context, Result};
use rusqlite::params;
#[cfg(test)]
use std::fs;
use std::{io::Write, path::Path};
use uuid::Uuid;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ChildImportOrigin {
    pub selection: String,
    pub workspace: String,
    pub child: String,
    pub attempt: String,
    pub workspace_run: String,
    pub head: String,
}
pub(crate) struct NativeEdit<'a> {
    pub path: &'a str,
    pub before: Option<&'a str>,
    pub after: &'a str,
    pub origin: Option<&'a ChildImportOrigin>,
    pub require_non_executable: bool,
}

struct Intent {
    id: String,
    session: String,
    branch: String,
    step: String,
    path: String,
    before: Option<String>,
    after: String,
}

impl Store {
    pub(crate) fn native_write_lock(&self) -> Result<crate::locks::LockGuard> {
        let file = self
            .directory_fd
            .lock_file(Path::new("native-write.lock"))?;
        let file = crate::locks::LockGuard::acquire(file)
            .context("another native write, recovery or restore is active")?;
        Ok(file)
    }

    pub fn ensure_no_pending_writes(&self) -> Result<()> {
        let count = self.pending_write_count()?;
        if count != 0 {
            bail!("{count} unresolved native write(s); inspect history and run greenlight recover-writes before continuing");
        }
        Ok(())
    }
    pub fn pending_write_count(&self) -> Result<u64> {
        self.db
            .query_row(
                "SELECT count(*) FROM write_intents WHERE status='pending'",
                [],
                |row| row.get(0),
            )
            .map_err(Into::into)
    }

    fn prepare_write(
        &self,
        s: &Session,
        step: &str,
        path: &str,
        before: Option<&str>,
        after: &str,
        origin: Option<&ChildImportOrigin>,
    ) -> Result<String> {
        self.ensure_no_pending_writes()?;
        let id = Uuid::new_v4().to_string();
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO write_intents(id,session,branch,step,path,before_text,after_text,status)
            VALUES (?1,?2,?3,?4,?5,?6,?7,'pending')",
            params![id, s.id, s.active_branch, step, path, before, after],
        )?;
        self.event(s, Some(step), "file.write-intent", &format!("{id}: {path}"))?;
        if let Some(origin) = origin {
            self.event(
                s,
                Some(step),
                "file.write-origin",
                &serde_json::json!({"intent":id,"path":path,"origin":origin}).to_string(),
            )?;
        }
        tx.commit()?;
        Ok(id)
    }

    fn finish_write(&self, intent: &Intent, applied: bool) -> Result<()> {
        let mut session = self.session(&intent.session)?;
        session.active_branch.clone_from(&intent.branch);
        let tx = self.db.unchecked_transaction()?;
        if applied {
            self.add_change(
                &session,
                &intent.step,
                &intent.path,
                intent.before.as_deref(),
                &intent.after,
            )?;
        } else {
            self.event(
                &session,
                Some(&intent.step),
                "file.write-cancelled",
                &intent.id,
            )?;
        }
        let changed = tx.execute(
            "UPDATE write_intents SET status=?2 WHERE id=?1 AND status='pending'",
            params![intent.id, if applied { "completed" } else { "cancelled" }],
        )?;
        if changed != 1 {
            bail!("native write intent is no longer pending");
        }
        tx.commit()?;
        Ok(())
    }

    fn pending_writes(&self) -> Result<Vec<Intent>> {
        let mut query = self.db.prepare(
            "SELECT id,session,branch,step,path,before_text,after_text
            FROM write_intents WHERE status='pending' ORDER BY rowid",
        )?;
        let rows = query.query_map([], |row| {
            Ok(Intent {
                id: row.get(0)?,
                session: row.get(1)?,
                branch: row.get(2)?,
                step: row.get(3)?,
                path: row.get(4)?,
                before: row.get(5)?,
                after: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn apply_native_write(
        &self,
        root: &Path,
        s: &Session,
        step: &str,
        relative: &str,
        before: Option<&str>,
        after: &str,
    ) -> Result<()> {
        self.owned_native_write(s, |lease| {
            self.apply_native_edit_owned(
                root,
                s,
                step,
                NativeEdit {
                    path: relative,
                    before,
                    after,
                    origin: None,
                    require_non_executable: false,
                },
                lease,
            )
        })
    }

    pub(crate) fn apply_native_edit_owned(
        &self,
        root: &Path,
        s: &Session,
        step: &str,
        edit: NativeEdit<'_>,
        lease: &crate::project_execution::ProjectLease,
    ) -> Result<()> {
        let NativeEdit {
            path: relative,
            before,
            after,
            origin,
            require_non_executable,
        } = edit;
        self.check_project(lease, s)?;
        let _lock = self.native_write_lock()?;
        self.ensure_no_pending_writes()?;
        checked_path(root, relative)?;
        let directory = crate::anchored_fs::Dir::open(root)?;
        let target = directory.target(Path::new(relative))?;
        let check_preimage = |stage: &str| -> Result<()> {
            if snapshot_target(&target, relative)?.as_deref() != before {
                bail!("file changed {stage} native write; edit not applied");
            }
            if require_non_executable {
                use std::os::unix::fs::PermissionsExt;
                match target.open() {
                    Ok(file) if file.metadata()?.permissions().mode() & 0o111 != 0 => {
                        bail!("Live executable-mode drift; import refused");
                    }
                    Ok(_) => {}
                    Err(error)
                        if error
                            .downcast_ref::<std::io::Error>()
                            .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) => {}
                    Err(error) => return Err(error),
                }
            }
            Ok(())
        };
        check_preimage("before")?;
        let id = self.prepare_write(s, step, relative, before, after, origin)?;
        let intent = Intent {
            id,
            session: s.id.clone(),
            branch: s.active_branch.clone(),
            step: step.into(),
            path: relative.into(),
            before: before.map(str::to_owned),
            after: after.into(),
        };
        let temp_name = format!(".greenlight-write-{}.tmp", intent.id);
        let temp = target.parent.target(Path::new(&temp_name))?;
        // Pinned parent descriptors survive path replacement; no await between
        // durable intent and completion of the synchronous mutation.
        let mutation: Result<()> = (|| {
            let mut file = temp.create_new()?;
            if let Ok(previous) = target.open() {
                file.set_permissions(previous.metadata()?.permissions())?;
            }
            file.write_all(after.as_bytes())?;
            file.sync_all()?;
            check_preimage("during")?;
            target.check_parent(&directory, Path::new(relative))?;
            temp.rename_to(&target)?;
            target.check_file(&file)?;
            target.check_parent(&directory, Path::new(relative))
        })();
        if let Err(error) = mutation {
            // Keep the intent: even an I/O error can occur after replacement.
            return Err(error.context(format!("native write {} interrupted; run greenlight recover-writes; temporary file may remain at {}", intent.id, temp_name)));
        }
        self.finish_write(&intent, true)
            .context("file changed but journal completion failed; run greenlight recover-writes")
    }

    pub fn recover_writes(&self, root: &Path) -> Result<Vec<String>> {
        // Acquire project before any session/native-write locks. No pending work
        // needs no durable maintenance record, but still refuses another live owner.
        let initial = self.pending_writes()?;
        let Some(first) = initial.iter().min_by_key(|i| &i.session) else {
            self.ensure_project_available()?;
            let _lock = self.project_lock()?;
            if let Some(owner) = self.project_record()? {
                bail!(
                    "Interrupted project owner {}; recover-session first",
                    owner.session
                );
            }
            let _write = self.native_write_lock()?;
            return Ok(Vec::new());
        };
        let session = self.session(&first.session)?;
        self.with_project_control(&session, "recover-writes", |lease| {
        self.check_project(lease, &session)?;
        let mut sessions = self.pending_writes()?.into_iter().map(|i|i.session).collect::<std::collections::BTreeSet<_>>();
        sessions.remove(&session.id); // outer control already holds this session lock
        let _sessions = sessions.into_iter().map(|id|self.lock_idle_session(&id)).collect::<Result<Vec<_>>>()?;
        let _lock = self.native_write_lock()?;
        let mut outcomes = Vec::new();
        for intent in self.pending_writes()? {
            let current = match snapshot(root, &intent.path) {
                Ok(current) => current,
                Err(error) => {
                    outcomes.push(format!(
                        "Unresolved {} ({}): {error:#}",
                        intent.id, intent.path
                    ));
                    continue;
                }
            };
            let applied = if current.as_deref() == Some(&intent.after) {
                true
            } else if current == intent.before {
                false
            } else {
                outcomes.push(format!("Conflict {} ({}): contents match neither original nor intended write; preserve manual edits and reconcile explicitly", intent.id, intent.path));
                continue;
            };
            if applied {
                checked_path(root, &intent.path)?;
                let target =
                    crate::anchored_fs::Dir::open(root)?.target(Path::new(&intent.path))?;
                target.open()?.sync_all()?;
                target.parent.sync()?;
            }
            // A recovered session must not retain a stale running flag.
            // Saving it first is safe to repeat if journal completion fails.
            let mut session = self.session(&intent.session)?;
            session.status = "blocked".into();
            self.save(&session)?;
            self.finish_write(&intent, applied)?;
            outcomes.push(format!(
                "{} {} ({})",
                if applied { "Journaled" } else { "Cancelled" },
                intent.id,
                intent.path
            ));
        }
        Ok(outcomes)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_death_preserves_recoverable_intents() {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};
        const FIXTURE: &str = "GREENLIGHT_WRITE_CRASH_FIXTURE";
        if let Some(root) = std::env::var_os(FIXTURE) {
            let root = Path::new(&root);
            let store = Store::open(root).unwrap();
            let _lock = store.native_write_lock().unwrap();
            let session = store.create("demo", "goal", "edit").unwrap();
            store
                .prepare_write(
                    &session,
                    "edit",
                    "file.txt",
                    Some("original"),
                    "replacement",
                    None,
                )
                .unwrap();
            if std::env::var_os("GREENLIGHT_WRITE_CRASH_APPLIED").is_some() {
                fs::write(root.join("file.txt"), "replacement").unwrap();
            }
            println!("JOURNAL-READY");
            std::io::stdout().flush().unwrap();
            let mut input = String::new();
            std::io::stdin().read_line(&mut input).unwrap();
            panic!("parent should kill the worker before it returns");
        }
        for applied in [false, true] {
            let root = tempfile::tempdir().unwrap();
            fs::write(root.path().join("file.txt"), "original").unwrap();
            let mut command = Command::new(std::env::current_exe().unwrap());
            command
                .args([
                    "--exact",
                    "write_journal::tests::process_death_preserves_recoverable_intents",
                    "--nocapture",
                ])
                .env(FIXTURE, root.path())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped());
            if applied {
                command.env("GREENLIGHT_WRITE_CRASH_APPLIED", "1");
            } else {
                command.env_remove("GREENLIGHT_WRITE_CRASH_APPLIED");
            }
            let mut child = command.spawn().unwrap();
            let output = BufReader::new(child.stdout.take().unwrap());
            let mut ready = false;
            for line in output.lines() {
                if line.unwrap() == "JOURNAL-READY" {
                    ready = true;
                    break;
                }
            }
            if ready {
                child.kill().unwrap();
            }
            let status = child.wait().unwrap();
            assert!(ready, "worker exited before saving intent: {status}");
            assert!(!status.success());
            let store = Store::open(root.path()).unwrap();
            assert!(store.ensure_no_pending_writes().is_err());
            let session = store.list().unwrap().remove(0);
            store.recover_writes(root.path()).unwrap();
            assert_eq!(store.changes(&session).unwrap().len(), usize::from(applied));
            assert_eq!(
                snapshot(root.path(), "file.txt").unwrap().as_deref(),
                Some(if applied { "replacement" } else { "original" })
            );
        }
    }

    #[test]
    fn interrupted_writes_recover_before_and_after_replacement() {
        for applied in [false, true] {
            for original in [None, Some("original")] {
                let root = tempfile::tempdir().unwrap();
                let file = root.path().join("file.txt");
                if let Some(text) = original {
                    fs::write(&file, text).unwrap();
                }
                let session;
                {
                    let store = Store::open(root.path()).unwrap();
                    session = store.create("demo", "goal", "edit").unwrap();
                    store
                        .prepare_write(&session, "edit", "file.txt", original, "replacement", None)
                        .unwrap();
                    // Simulate process death on either side of atomic replacement.
                    if applied {
                        fs::write(&file, "replacement").unwrap();
                    }
                }
                let store = Store::open(root.path()).unwrap();
                assert!(store.ensure_no_pending_writes().is_err());
                assert!(store.changes(&session).unwrap().is_empty());
                store.recover_writes(root.path()).unwrap();
                store.ensure_no_pending_writes().unwrap();
                assert_eq!(store.changes(&session).unwrap().len(), usize::from(applied));
                assert_eq!(
                    snapshot(root.path(), "file.txt").unwrap().as_deref(),
                    if applied {
                        Some("replacement")
                    } else {
                        original
                    }
                );
                assert!(store.recover_writes(root.path()).unwrap().is_empty());
                if applied {
                    let change = &store.changes(&session).unwrap()[0];
                    assert_eq!(change.before.as_deref(), original);
                    assert_eq!(change.after, "replacement");
                    let start = store.history(&session).unwrap()[0].0;
                    crate::restore::RestorePlan::prepare(root.path(), &store, &session, start)
                        .unwrap()
                        .apply_silent(root.path(), &store, &session)
                        .unwrap();
                    assert_eq!(
                        snapshot(root.path(), "file.txt").unwrap().as_deref(),
                        original
                    );
                }
            }
        }
    }

    #[test]
    fn recovery_preserves_manual_edits_and_blocks_mutation_until_reconciled() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "goal", "edit").unwrap();
        store
            .prepare_write(
                &session,
                "edit",
                "file.txt",
                Some("original"),
                "replacement",
                None,
            )
            .unwrap();
        fs::write(root.path().join("file.txt"), "manual").unwrap();
        let outcomes = store.recover_writes(root.path()).unwrap();
        assert!(outcomes[0].starts_with("Conflict"));
        assert_eq!(
            fs::read_to_string(root.path().join("file.txt")).unwrap(),
            "manual"
        );
        assert!(store
            .apply_native_write(root.path(), &session, "edit", "other.txt", None, "other")
            .is_err());
        let start = store.history(&session).unwrap()[0].0;
        assert!(
            crate::restore::RestorePlan::prepare(root.path(), &store, &session, start).is_err()
        );
        let mut selected = session.clone();
        assert!(store.fork(&mut selected, start, "edit").is_err());
        assert!(store
            .switch_branch(&mut selected, &session.active_branch, "edit")
            .is_err());
        assert!(!root.path().join("other.txt").exists());
        fs::write(root.path().join("file.txt"), "original").unwrap();
        store.recover_writes(root.path()).unwrap();
        store.ensure_no_pending_writes().unwrap();
    }

    #[test]
    fn failed_intent_persistence_never_changes_source() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "goal", "edit").unwrap();
        fs::write(root.path().join("file.txt"), "original").unwrap();
        store
            .db
            .execute_batch(
                "CREATE TRIGGER reject_intent BEFORE INSERT ON write_intents
            BEGIN SELECT RAISE(ABORT, 'injected intent failure'); END;",
            )
            .unwrap();
        assert!(store
            .apply_native_write(
                root.path(),
                &session,
                "edit",
                "file.txt",
                Some("original"),
                "replacement"
            )
            .is_err());
        assert_eq!(
            snapshot(root.path(), "file.txt").unwrap().as_deref(),
            Some("original")
        );
        assert!(!store
            .history(&session)
            .unwrap()
            .iter()
            .any(|(_, _, k, _)| k == "file.write-intent"));
        store.ensure_no_pending_writes().unwrap();
    }

    #[test]
    fn failed_journal_completion_can_be_recovered_without_duplicate_edits() {
        let root = tempfile::tempdir().unwrap();
        let session;
        {
            let store = Store::open(root.path()).unwrap();
            session = store.create("demo", "goal", "edit").unwrap();
            store
                .db
                .execute_batch(
                    "CREATE TRIGGER reject_change BEFORE INSERT ON file_changes
                BEGIN SELECT RAISE(ABORT, 'injected journal failure'); END;",
                )
                .unwrap();
            assert!(store
                .apply_native_write(
                    root.path(),
                    &session,
                    "edit",
                    "file.txt",
                    None,
                    "replacement"
                )
                .is_err());
            assert_eq!(
                snapshot(root.path(), "file.txt").unwrap().as_deref(),
                Some("replacement")
            );
            assert!(store.changes(&session).unwrap().is_empty());
            assert!(!store
                .history(&session)
                .unwrap()
                .iter()
                .any(|(_, _, k, _)| k == "file.changed"));
            store
                .db
                .execute_batch("DROP TRIGGER reject_change;")
                .unwrap();
        }
        let store = Store::open(root.path()).unwrap();
        store.recover_writes(root.path()).unwrap();
        assert_eq!(store.changes(&session).unwrap().len(), 1);
        assert!(store.recover_writes(root.path()).unwrap().is_empty());
        assert_eq!(store.changes(&session).unwrap().len(), 1);
    }

    #[test]
    fn recovery_and_other_writes_cannot_race_an_active_writer() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let other = Store::open(root.path()).unwrap();
        let session = store.create("demo", "goal", "edit").unwrap();
        let lock = store.native_write_lock().unwrap();
        assert!(other.recover_writes(root.path()).is_err());
        assert!(other
            .apply_native_write(root.path(), &session, "edit", "file.txt", None, "new")
            .is_err());
        drop(lock);
        other
            .apply_native_write(root.path(), &session, "edit", "file.txt", None, "new")
            .unwrap();
        assert_eq!(other.changes(&session).unwrap().len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn recovery_does_not_follow_replaced_symlinks() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "goal", "edit").unwrap();
        store
            .prepare_write(&session, "edit", "file.txt", None, "new", None)
            .unwrap();
        fs::write(root.path().join("manual.txt"), "new").unwrap();
        std::os::unix::fs::symlink("manual.txt", root.path().join("file.txt")).unwrap();
        assert!(store.recover_writes(root.path()).unwrap()[0].starts_with("Unresolved"));
        assert!(store.ensure_no_pending_writes().is_err());
        assert_eq!(
            fs::read_to_string(root.path().join("manual.txt")).unwrap(),
            "new"
        );
    }
}
