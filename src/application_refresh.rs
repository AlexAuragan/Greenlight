//! Reuse immutable observation data, never liveness or native command authority.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
};

struct DisplaySettings {
    provider: crate::config::ProviderConfig,
    budgets: crate::model_budget::Config,
    roles: crate::config::ModelRoles,
    manager_enabled: bool,
}
struct ParsedSettings {
    path: PathBuf,
    digest: [u8; 32],
    settings: DisplaySettings,
}
struct WorkspaceEntry {
    session: Session,
    revision: (u64, i64),
    definition: u64,
    record: crate::workspace_view::RecordedWorkspace,
}
#[derive(Default)]
pub(super) struct Observations {
    catalog: RefCell<Option<((u64, i64), SessionCatalog)>>,
    config: RefCell<Option<ParsedSettings>>,
    pub(super) workflows: RefCell<crate::workflow_observation::Workflows>,
    workspace: RefCell<Option<WorkspaceEntry>>,
    #[cfg(test)]
    workspace_builds: std::cell::Cell<usize>,
    #[cfg(test)]
    catalog_loads: std::cell::Cell<usize>,
    #[cfg(test)]
    config_parses: std::cell::Cell<usize>,
}
impl LiveApplication<'_> {
    pub(super) fn workspace_observation(
        &self,
        session: &Session,
        history: &[(i64, String, String, String)],
        revision: (u64, i64),
    ) -> Result<crate::workspace_view::SessionWorkspace> {
        let root = self
            .store
            .directory
            .parent()
            .and_then(Path::parent)
            .context("Application project root unavailable")?;
        let workflow = self.observations.workflows.borrow_mut().observe(
            root,
            &session.workflow,
            crate::config::WorkflowUse::Root,
        );
        let source_revision = workflow
            .as_ref()
            .ok()
            .and_then(|workflow| workflow.revision);
        let cacheable = self.store.db.is_autocommit() && self.store.data_revision()? == revision;
        if cacheable {
            if let Some(entry) = self.observations.workspace.borrow().as_ref() {
                if entry.session == *session
                    && entry.revision == revision
                    && source_revision == Some(entry.definition)
                {
                    return entry.record.clone().observe(self.store, session);
                }
            }
        }
        self.observations.workspace.borrow_mut().take();
        #[cfg(test)]
        self.observations
            .workspace_builds
            .set(self.observations.workspace_builds.get() + 1);
        let record = crate::workspace_view::RecordedWorkspace::capture(
            self.store,
            session,
            history,
            workflow
                .as_ref()
                .map(|workflow| workflow.definition.as_ref())
                .map_err(|error| format!("{error:#}")),
        )?;
        if cacheable && record.retainable() && self.store.data_revision()? == revision {
            if let Some(definition) = source_revision {
                *self.observations.workspace.borrow_mut() = Some(WorkspaceEntry {
                    session: session.clone(),
                    revision,
                    definition,
                    record: record.clone(),
                });
            }
        }
        record.observe(self.store, session)
    }
    pub(super) fn session_catalog(&self) -> Result<SessionCatalog> {
        let cacheable = self.store.db.is_autocommit();
        let revision = self.store.data_revision()?;
        if cacheable {
            if let Some((cached_revision, catalog)) = self.observations.catalog.borrow().as_ref() {
                if *cached_revision == revision {
                    return Ok(catalog.clone());
                }
            }
        }
        // Failed reads must retry, and uncommitted rows must never populate this cache.
        self.observations.catalog.borrow_mut().take();
        #[cfg(test)]
        self.observations
            .catalog_loads
            .set(self.observations.catalog_loads.get() + 1);
        let tx = if cacheable {
            Some(self.store.db.unchecked_transaction()?)
        } else {
            None
        };
        let catalog = SessionCatalog {
            sessions: self.store.list()?,
            activity: self.store.session_activity()?,
        };
        if let Some(tx) = tx {
            tx.commit()?;
        }
        if cacheable && self.store.data_revision()? == revision {
            *self.observations.catalog.borrow_mut() = Some((revision, catalog.clone()));
        }
        Ok(catalog)
    }
    pub(super) fn viewer_configuration(&self, root: &Path) -> Option<ViewerConfiguration> {
        // Re-select and safely re-read every time. SQLite generations, mtimes
        // and path existence alone cannot establish unchanged configuration.
        let (path, text) = match crate::config::read_config(root) {
            Ok(source) => source,
            Err(_) => {
                self.observations.config.borrow_mut().take();
                return None;
            }
        };
        let digest: [u8; 32] = Sha256::digest(text.as_bytes()).into();
        let unchanged = self
            .observations
            .config
            .borrow()
            .as_ref()
            .is_some_and(|cached| cached.path == path && cached.digest == digest);
        if !unchanged {
            self.observations.config.borrow_mut().take();
            #[cfg(test)]
            self.observations
                .config_parses
                .set(self.observations.config_parses.get() + 1);
            let config = crate::config::parse_config(&text).ok()?;
            *self.observations.config.borrow_mut() = Some(ParsedSettings {
                path,
                digest,
                settings: DisplaySettings {
                    provider: config.provider,
                    budgets: config.budgets,
                    roles: config.model_roles,
                    manager_enabled: config.manager.enabled,
                },
            });
        }
        let cached = self.observations.config.borrow();
        let settings = &cached.as_ref()?.settings;
        Some(ViewerConfiguration {
            model: settings.provider.model.clone(),
            budgets: settings.budgets.clone(),
            model_roles: settings.roles.clone(),
            // Resolve the current credential observation even on a parse hit.
            provider: crate::provider::ConnectionInfo::current(&settings.provider),
            manager_enabled: settings.manager_enabled,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn settings(root: &Path, model: &str) -> String {
        let text =
            format!("provider:\n  model: {model}\n  auth: none\n  base_url: http://127.0.0.1:9/v1\n  pricing_discovery: false\n");
        fs::write(root.join("greenlight.yaml"), &text).unwrap();
        text
    }
    #[test]
    fn catalog_reuses_owned_rows_and_invalidates_local_and_peer_commits() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let mut session = store.create("demo", "First", "work").unwrap();
        let application = LiveApplication::new(&store);
        let mut first = application.sessions().unwrap();
        first.sessions.clear();
        assert_eq!(application.sessions().unwrap().sessions.len(), 1);
        assert_eq!(application.observations.catalog_loads.get(), 1);
        session.status = "blocked".into();
        store.save(&session).unwrap();
        assert_eq!(
            application.sessions().unwrap().sessions[0].status,
            "blocked"
        );
        let peer = Store::open(root.path()).unwrap();
        peer.create("demo", "Peer", "work").unwrap();
        let catalog = application.sessions().unwrap();
        assert_eq!(catalog.sessions.len(), 2);
        assert_eq!(catalog.activity.len(), 2);
        assert_eq!(application.observations.catalog_loads.get(), 3);
    }
    #[test]
    fn catalog_never_caches_transaction_local_rows_or_failed_reads() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "First", "work").unwrap();
        let application = LiveApplication::new(&store);
        application.sessions().unwrap();
        store.db.execute_batch("BEGIN").unwrap();
        store
            .db
            .execute(
                "UPDATE sessions SET status='blocked' WHERE id=?1",
                [&session.id],
            )
            .unwrap();
        assert_eq!(
            application.sessions().unwrap().sessions[0].status,
            "blocked"
        );
        store.db.execute_batch("ROLLBACK").unwrap();
        assert_eq!(application.sessions().unwrap().sessions[0].status, "ready");
        store
            .db
            .execute_batch("BEGIN; ALTER TABLE events RENAME TO hidden_events;")
            .unwrap();
        assert!(application.sessions().is_err());
        store.db.execute_batch("ROLLBACK").unwrap();
        assert_eq!(application.sessions().unwrap().sessions[0].status, "ready");
        assert_eq!(application.observations.catalog_loads.get(), 5);
    }
    #[test]
    fn viewer_reuses_parsing_but_observes_equal_size_restored_mtime_edits_and_path_precedence() {
        let root = tempfile::tempdir().unwrap();
        let original = settings(root.path(), "one");
        let store = Store::open(root.path()).unwrap();
        let application = LiveApplication::new(&store);
        for _ in 0..3 {
            assert_eq!(
                application.project().unwrap().configuration.unwrap().model,
                "one"
            );
        }
        assert_eq!(application.observations.config_parses.get(), 1);
        let revision = store.data_revision().unwrap();
        let path = root.path().join("greenlight.yaml");
        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        let changed = settings(root.path(), "two");
        assert_eq!(original.len(), changed.len());
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(modified))
            .unwrap();
        assert_eq!(
            application.project().unwrap().configuration.unwrap().model,
            "two"
        );
        assert_eq!(store.data_revision().unwrap(), revision);
        assert_eq!(application.observations.config_parses.get(), 2);
        let private = root.path().join(".greenlight/config.yaml");
        fs::write(&private, &changed).unwrap();
        application.project().unwrap();
        assert_eq!(
            application.observations.config_parses.get(),
            3,
            "Identical bytes at a new selected path still require validation"
        );
        fs::remove_file(private).unwrap();
        application.project().unwrap();
        assert_eq!(application.observations.config_parses.get(), 4);
        assert_eq!(
            crate::config::load_config(root.path())
                .unwrap()
                .provider
                .model,
            "two"
        );
    }
    #[test]
    fn malformed_config_is_unknown_not_stale_and_retries_without_a_database_change() {
        let root = tempfile::tempdir().unwrap();
        let original = settings(root.path(), "one");
        let store = Store::open(root.path()).unwrap();
        let application = LiveApplication::new(&store);
        application.project().unwrap();
        let revision = store.data_revision().unwrap();
        fs::write(
            root.path().join("greenlight.yaml"),
            "provider:\n  model: one\n  forbidden: fake-secret-do-not-display\n",
        )
        .unwrap();
        for _ in 0..2 {
            let state = application.project().unwrap();
            assert!(state.configuration.is_none());
            assert!(!format!("{state:?}").contains("fake-secret-do-not-display"));
        }
        assert_eq!(application.observations.config_parses.get(), 3);
        fs::write(root.path().join("greenlight.yaml"), original).unwrap();
        assert_eq!(
            application.project().unwrap().configuration.unwrap().model,
            "one"
        );
        assert_eq!(application.observations.config_parses.get(), 4);
        assert_eq!(store.data_revision().unwrap(), revision);
    }
    #[cfg(unix)]
    #[test]
    fn viewer_rereads_reject_symlinks_and_oversized_sources_before_cache_hits() {
        let root = tempfile::tempdir().unwrap();
        let original = settings(root.path(), "one");
        let store = Store::open(root.path()).unwrap();
        let application = LiveApplication::new(&store);
        application.project().unwrap();
        let selected = root.path().join("greenlight.yaml");
        let moved = root.path().join("original.yaml");
        fs::rename(&selected, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &selected).unwrap();
        assert!(application.project().unwrap().configuration.is_none());
        fs::remove_file(&selected).unwrap();
        fs::rename(moved, &selected).unwrap();
        assert!(application.project().unwrap().configuration.is_some());
        fs::write(
            &selected,
            " ".repeat(crate::resource_limits::Limits::default().source_bytes + 1),
        )
        .unwrap();
        assert!(application.project().unwrap().configuration.is_none());
        fs::write(&selected, original).unwrap();
        assert!(application.project().unwrap().configuration.is_some());
        assert_eq!(application.observations.config_parses.get(), 3);
    }
    #[test]
    fn project_ownership_stays_fresh_when_catalog_and_config_are_reused() {
        let root = tempfile::tempdir().unwrap();
        settings(root.path(), "one");
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "Ownership", "work").unwrap();
        let application = LiveApplication::new(&store);
        application.project().unwrap();
        let owner = store.claim_execution(&session.id, None).unwrap();
        assert!(
            !application
                .project()
                .unwrap()
                .ownership
                .unwrap()
                .unwrap()
                .interrupted
        );
        application.sessions().unwrap();
        let revision = store.data_revision().unwrap();
        drop(owner);
        assert!(
            application
                .project()
                .unwrap()
                .ownership
                .unwrap()
                .unwrap()
                .interrupted
        );
        application.sessions().unwrap();
        assert_eq!(store.data_revision().unwrap(), revision);
        assert_eq!(application.observations.config_parses.get(), 1);
        assert_eq!(application.observations.catalog_loads.get(), 1);
    }
    fn definition(root: &Path, id: &str, title: &str) {
        let folder = crate::paths::workflows_directory(root).unwrap().join(id);
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("workflow.yaml"),
            format!("id: {id}\ntitle: {title}\nstart: work\nsteps: [work]\n"),
        )
        .unwrap();
        fs::write(
            folder.join("work.md"),
            "---\nid: work\nverification: {type: none}\n---\n# First objective\n",
        )
        .unwrap();
    }
    fn workspace(
        application: &LiveApplication<'_>,
        session: &Session,
    ) -> crate::workspace_view::SessionWorkspace {
        let Value::Workspace(workspace) = application
            .query(&Target::from(session), Query::Workspace)
            .unwrap()
            .value
        else {
            panic!("workspace response")
        };
        *workspace
    }
    #[test]
    fn workflow_discovery_reuses_successes_but_observes_directory_and_precedence_changes() {
        let root = tempfile::tempdir().unwrap();
        settings(root.path(), "one");
        definition(root.path(), "demo", "Legacy");
        let store = Store::open(root.path()).unwrap();
        let application = LiveApplication::new(&store);
        assert_eq!(application.workflows().unwrap()[0].title, "Legacy");
        application.workflows().unwrap();
        assert_eq!(application.observations.workflows.borrow().compiles, 1);
        definition(root.path(), "second", "Second");
        assert_eq!(application.workflows().unwrap().len(), 2);
        assert_eq!(application.observations.workflows.borrow().compiles, 2);
        fs::remove_dir_all(root.path().join("workflows/second")).unwrap();
        assert_eq!(application.workflows().unwrap().len(), 1);
        let private = root.path().join(".greenlight/workflows");
        fs::create_dir_all(&private).unwrap();
        assert!(application.workflows().unwrap().is_empty());
        definition(root.path(), "demo", "Private");
        assert_eq!(application.workflows().unwrap()[0].title, "Private");
        fs::remove_dir_all(private).unwrap();
        assert_eq!(application.workflows().unwrap()[0].title, "Legacy");
    }
    #[test]
    fn recorded_workspace_reuse_keeps_liveness_and_source_changes_fresh() {
        let root = tempfile::tempdir().unwrap();
        settings(root.path(), "one");
        definition(root.path(), "demo", "Demo");
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "Goal", "work").unwrap();
        let application = LiveApplication::new(&store);
        let first = workspace(&application, &session);
        let native = crate::workspace_view::SessionWorkspace::load(
            &store,
            &session,
            &store.history(&session).unwrap(),
        )
        .unwrap();
        assert_eq!(format!("{first:?}"), format!("{native:?}"));
        workspace(&application, &session);
        assert_eq!(application.observations.workspace_builds.get(), 1);
        let owner = store.claim_execution(&session.id, None).unwrap();
        assert_eq!(
            workspace(&application, &session).primary,
            crate::workspace_view::PrimaryAction::Observe
        );
        let builds = application.observations.workspace_builds.get();
        let revision = store.data_revision().unwrap();
        drop(owner);
        let interrupted = workspace(&application, &session);
        assert_eq!(
            interrupted.primary,
            crate::workspace_view::PrimaryAction::RecoverOwner
        );
        assert_eq!(
            interrupted.steps[0].state,
            crate::workspace_view::StepState::Interrupted
        );
        assert_eq!(store.data_revision().unwrap(), revision);
        assert_eq!(application.observations.workspace_builds.get(), builds);
        fs::write(
            root.path().join("workflows/demo/work.md"),
            "---\nid: work\nverification: {type: none}\n---\n# Changed objective\n",
        )
        .unwrap();
        assert_eq!(
            workspace(&application, &session).objective,
            "Changed objective"
        );
        assert_eq!(application.observations.workspace_builds.get(), builds + 1);
    }
    #[test]
    fn recorded_definitions_survive_source_edits_errors_and_transaction_rollback() {
        let root = tempfile::tempdir().unwrap();
        settings(root.path(), "one");
        definition(root.path(), "demo", "Demo");
        let store = Store::open(root.path()).unwrap();
        let mut session = store.create("demo", "Goal", "work").unwrap();
        let attempt = store
            .begin_attempt(
                &session,
                "work",
                "id: work\nprompt: Saved objective\noutputs:\n  required: [saved.md]\n",
                "fixture",
            )
            .unwrap();
        session.status = "blocked".into();
        store.save(&session).unwrap();
        let application = LiveApplication::new(&store);
        assert_eq!(
            workspace(&application, &session).objective,
            "Saved objective"
        );
        let path = root.path().join("workflows/demo/work.md");
        let source = fs::read_to_string(&path).unwrap();
        fs::write(
            &path,
            source.replace("First objective", "Changed objective"),
        )
        .unwrap();
        let view = workspace(&application, &session);
        assert_eq!(view.objective, "Saved objective");
        assert_eq!(view.outputs.unwrap(), vec!["saved.md"]);
        fs::remove_file(&path).unwrap();
        assert!(workspace(&application, &session).warning.is_some());
        fs::write(&path, source).unwrap();
        assert!(workspace(&application, &session).warning.is_none());
        store.db.execute_batch("BEGIN").unwrap();
        store
            .db
            .execute(
                "UPDATE step_attempts SET status='interrupted' WHERE id=?1",
                [&attempt],
            )
            .unwrap();
        assert_eq!(
            workspace(&application, &session).attempt.unwrap().status,
            "interrupted"
        );
        store.db.execute_batch("ROLLBACK").unwrap();
        assert_eq!(
            workspace(&application, &session).attempt.unwrap().status,
            "running"
        );
    }
}
