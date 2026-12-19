//! Persistent, human-created permission grants. Project grants are private to
//! the local state directory; global grants live in the user's config directory.
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
#[cfg(test)]
use std::fs;
use std::{
    collections::BTreeSet,
    env, io,
    path::{Path, PathBuf},
    sync::OnceLock,
};

static GLOBAL_CONFIG_PATH: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Capture host authority before any checkout dotenv is loaded. A missing or
/// nonabsolute host location stays unavailable; later project data cannot fill it.
pub(crate) fn capture_environment() {
    GLOBAL_CONFIG_PATH.get_or_init(|| {
        if let Some(value) = env::var_os("XDG_CONFIG_HOME") {
            let path = PathBuf::from(value);
            if path.is_absolute() {
                return Some(path.join("greenlight/approvals.yaml"));
            }
        }
        env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|home| home.is_absolute())
            .map(|home| home.join(".config/greenlight/approvals.yaml"))
    });
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Grants {
    #[serde(default)]
    shell: BTreeSet<String>,
    #[serde(default)]
    write: bool,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    mcp: BTreeSet<crate::mcp_journal::GrantKey>,
}

#[derive(Clone, Copy, Debug)]
pub enum Scope {
    Session,
    Project,
    Global,
}

pub struct ApprovalStore {
    session_path: Option<PathBuf>,
    session: Grants,
    project_path: PathBuf,
    global_path: Option<PathBuf>,
    project: Grants,
    global: Grants,
}

impl ApprovalStore {
    #[cfg(test)]
    pub(crate) fn isolated(root: &Path) -> Result<Self> {
        Self::from_paths(
            root.join("project-grants.yaml"),
            Some(root.join("global-grants.yaml")),
        )
    }
    pub fn open(root: &Path) -> Result<Self> {
        let project_path = crate::paths::state_directory(root)?.join("approvals.yaml");
        // An embedding that skipped startup capture cannot use ambient globals.
        let global_path = GLOBAL_CONFIG_PATH.get().cloned().flatten();
        Self::from_paths(project_path, global_path)
    }

    fn from_paths(project_path: PathBuf, global_path: Option<PathBuf>) -> Result<Self> {
        let project = Self::read(&project_path)?;
        let global = match &global_path {
            Some(path) => Self::read(path)?,
            None => Grants::default(),
        };
        if !global.mcp.is_empty() {
            bail!("Global MCP grants are unsupported; use a session or project grant");
        }
        Ok(Self {
            session_path: None,
            session: Grants::default(),
            project_path,
            global_path,
            project,
            global,
        })
    }

    /// Bind only an existing host-selected session, never model-supplied paths.
    pub fn bind_session(&mut self, id: &str) -> Result<()> {
        let id = uuid::Uuid::parse_str(id).context("invalid session grant identity")?;
        let path = self
            .project_path
            .parent()
            .context("invalid project grant path")?
            .join("session-approvals")
            .join(format!("{id}.yaml"));
        let grants = Self::read(&path)?;
        self.session_path = Some(path);
        self.session = grants;
        Ok(())
    }

    fn read(path: &Path) -> Result<Grants> {
        let parent = path.parent().context("invalid approval path")?;
        let directory = match crate::anchored_fs::Dir::open(parent) {
            Ok(dir) => dir,
            Err(error)
                if error
                    .downcast_ref::<io::Error>()
                    .is_some_and(|error| error.kind() == io::ErrorKind::NotFound) =>
            {
                return Ok(Grants::default())
            }
            Err(error) => return Err(error),
        };
        Self::read_at(
            &directory,
            path.file_name().context("approval path lacks filename")?,
        )
    }
    fn read_at(directory: &crate::anchored_fs::Dir, name: &std::ffi::OsStr) -> Result<Grants> {
        let text = match directory.read_string(
            Path::new(name),
            crate::resource_limits::Limits::default().source_bytes as u64,
        ) {
            Ok(text) => text,
            Err(error)
                if error
                    .downcast_ref::<io::Error>()
                    .is_some_and(|error| error.kind() == io::ErrorKind::NotFound) =>
            {
                return Ok(Grants::default())
            }
            Err(error) => return Err(error),
        };
        let grants: Grants = serde_yaml::from_str(&text).context("invalid approvals file")?;
        for key in &grants.mcp {
            key.validate()?;
        }
        Ok(grants)
    }

    /// An allowed command is only the *exact* original shell string.
    /// No prefix, wildcard, or command-name matching: shell metacharacters
    /// otherwise turn seemingly harmless allowlists into arbitrary execution.
    pub fn matched_scope(&self, kind: &str, detail: &str) -> Option<Scope> {
        if kind == "mcp" {
            let key: crate::mcp_journal::GrantKey = serde_json::from_str(detail).ok()?;
            key.validate().ok()?;
            // Revocation in another client must affect the next authorization.
            // Unreadable/invalid saved files cannot authorize a call.
            if let Some(path) = &self.session_path {
                if Self::read(path).ok()?.mcp.contains(&key) {
                    return Some(Scope::Session);
                }
            }
            return Self::read(&self.project_path)
                .ok()?
                .mcp
                .contains(&key)
                .then_some(Scope::Project);
        }
        let matches = |grants: &Grants| match kind {
            "shell" => grants.shell.contains(detail),
            "write" => grants.write,
            _ => false,
        };
        if matches(&self.session) {
            Some(Scope::Session)
        } else if matches(&self.project) {
            Some(Scope::Project)
        } else if kind != "mcp" && matches(&self.global) {
            Some(Scope::Global)
        } else {
            None
        }
    }

    pub fn grant(&mut self, scope: Scope, kind: &str, detail: &str) -> Result<()> {
        let key = if kind == "mcp" {
            if matches!(scope, Scope::Global) {
                bail!("Global MCP grants are unsupported");
            }
            let key: crate::mcp_journal::GrantKey =
                serde_json::from_str(detail).context("Invalid MCP grant key")?;
            key.validate()?;
            Some(key)
        } else {
            None
        };
        self.update(scope, |updated| {
            match kind {
                "shell" => {
                    if detail.is_empty() {
                        bail!("cannot save an empty shell command");
                    }
                    updated.shell.insert(detail.to_string());
                }
                "write" => updated.write = true,
                "mcp" => {
                    updated.mcp.insert(key.context("Missing MCP grant key")?);
                }
                _ => bail!("persistent approval is supported only for shell, write and MCP"),
            }
            Ok(())
        })
    }

    pub fn revoke_mcp(&mut self, scope: Scope, alias: &str) -> Result<()> {
        crate::mcp::tool_name(alias)?;
        if matches!(scope, Scope::Global) {
            bail!("Global MCP grants are unsupported");
        }
        self.update(scope, |grants| {
            grants.mcp.retain(|key| key.alias != alias);
            Ok(())
        })
    }

    fn update(
        &mut self,
        scope: Scope,
        change: impl FnOnce(&mut Grants) -> Result<()>,
    ) -> Result<()> {
        let path = match scope {
            Scope::Session => self
                .session_path
                .as_ref()
                .context("no active session for saved permissions")?,
            Scope::Project => &self.project_path,
            Scope::Global => self
                .global_path
                .as_ref()
                .context("global approvals unavailable: restart Greenlight with an absolute HOME or XDG_CONFIG_HOME exported")?,
        };
        // Lock the stable sibling and merge fresh disk contents, including during revocation.
        let parent = path.parent().context("invalid approvals path")?;
        let directory = crate::anchored_fs::Dir::open(Path::new("/"))?
            .create_dirs(parent.strip_prefix("/")?)?;
        let _lock = crate::locks::LockGuard::wait(
            directory.lock_file(Path::new(
                path.with_extension("lock")
                    .file_name()
                    .context("approval lock lacks name")?,
            ))?,
        )
        .context("locking approval store")?;
        let name = path.file_name().context("approval file lacks name")?;
        let mut updated = Self::read_at(&directory, name)?;
        change(&mut updated)?;
        directory
            .target(Path::new(name))?
            .atomic_write(serde_yaml::to_string(&updated)?.as_bytes())?;
        match scope {
            Scope::Session => self.session = updated,
            Scope::Project => self.project = updated,
            Scope::Global => self.global = updated,
        }
        Ok(())
    }

    pub fn describe(&self) -> Result<String> {
        let project = serde_yaml::to_string(&self.project)?;
        let session = match &self.session_path {
            Some(path) => format!(
                "Session ({}):\n{}\n",
                path.display(),
                serde_yaml::to_string(&self.session)?
            ),
            None => "Session: not selected\n".into(),
        };
        let global = match &self.global_path {
            Some(path) => format!(
                "Global ({}):\n{}",
                path.display(),
                serde_yaml::to_string(&self.global)?
            ),
            None => {
                "Global: unavailable (restart with an absolute HOME or XDG_CONFIG_HOME exported)\n"
                    .into()
            }
        };
        Ok(format!(
            "{session}Project ({}):\n{}\n{}",
            self.project_path.display(),
            project,
            global
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_host_paths_stay_unavailable_after_dotenv_and_repeated_capture() {
        const ROOT: &str = "GREENLIGHT_TEST_HOST_APPROVAL_ROOT";
        if let Some(root) = env::var_os(ROOT) {
            let root = PathBuf::from(root);
            capture_environment();
            crate::project::load_environment(&root).unwrap();
            assert!(env::var_os("XDG_CONFIG_HOME").is_some());
            assert!(env::var_os("HOME").is_some());
            capture_environment(); // Absence at startup is a captured value too.
            let mut store = ApprovalStore::open(&root).unwrap();
            assert!(store.global_path.is_none());
            assert!(store.matched_scope("write", "source.rs").is_none());
            assert!(store.grant(Scope::Global, "write", "").is_err());
            store
                .grant(Scope::Project, "shell", "project-command")
                .unwrap();
            let id = uuid::Uuid::new_v4().to_string();
            store.bind_session(&id).unwrap();
            store
                .grant(Scope::Session, "shell", "session-command")
                .unwrap();
            let mut reopened = ApprovalStore::open(&root).unwrap();
            reopened.bind_session(&id).unwrap();
            assert!(reopened.global_path.is_none());
            assert!(matches!(
                reopened.matched_scope("shell", "project-command"),
                Some(Scope::Project)
            ));
            assert!(matches!(
                reopened.matched_scope("shell", "session-command"),
                Some(Scope::Session)
            ));
            assert_eq!(
                fs::read_to_string(root.join("decoy-config/greenlight/approvals.yaml")).unwrap(),
                "write: true\n"
            );
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let decoy = root.path().join("decoy-config");
        fs::create_dir_all(decoy.join("greenlight")).unwrap();
        fs::write(decoy.join("greenlight/approvals.yaml"), "write: true\n").unwrap();
        fs::write(
            root.path().join(".env"),
            format!(
                "XDG_CONFIG_HOME={}\nHOME={}\n",
                decoy.display(),
                root.path().join("decoy-home").display()
            ),
        )
        .unwrap();
        let result = std::process::Command::new(env::current_exe().unwrap())
            .args(["--exact", "approvals::tests::missing_host_paths_stay_unavailable_after_dotenv_and_repeated_capture"])
            .env(ROOT, root.path()).env_remove("HOME").env_remove("XDG_CONFIG_HOME")
            .output().unwrap();
        assert!(
            result.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    }

    #[test]
    fn approvals_persist_and_are_scoped() {
        let dir = tempfile::tempdir().unwrap();
        let local = dir.path().join("project/approvals.yaml");
        let global = dir.path().join("global/approvals.yaml");

        let mut grants = ApprovalStore::from_paths(local.clone(), Some(global.clone())).unwrap();
        assert!(grants.matched_scope("shell", "ls -la").is_none());
        grants.grant(Scope::Project, "shell", "ls -la").unwrap();
        grants.grant(Scope::Global, "shell", "pwd").unwrap();
        grants.grant(Scope::Project, "write", "unused").unwrap();

        let again = ApprovalStore::from_paths(local, Some(global)).unwrap();
        assert!(matches!(
            again.matched_scope("shell", "ls -la"),
            Some(Scope::Project)
        ));
        assert!(matches!(
            again.matched_scope("shell", "pwd"),
            Some(Scope::Global)
        ));
        assert!(matches!(
            again.matched_scope("write", "another/file.rs"),
            Some(Scope::Project)
        ));
        assert!(again
            .matched_scope("shell", "ls -la; rm important")
            .is_none());
        assert!(again.matched_scope("shell", "ls -l").is_none());
    }

    #[test]
    fn session_grants_survive_reopen_without_crossing_session_or_project() {
        let root = tempfile::tempdir().unwrap();
        let a = uuid::Uuid::new_v4().to_string();
        let b = uuid::Uuid::new_v4().to_string();
        let mut store = ApprovalStore::isolated(root.path()).unwrap();
        assert!(store.grant(Scope::Session, "shell", "cat notes").is_err());
        assert!(store.bind_session("../escape").is_err());
        store.bind_session(&a).unwrap();
        store.grant(Scope::Session, "shell", "cat notes").unwrap();
        store.grant(Scope::Session, "write", "").unwrap();
        let mut reopened = ApprovalStore::isolated(root.path()).unwrap();
        assert!(reopened.matched_scope("shell", "cat notes").is_none());
        reopened.bind_session(&a).unwrap();
        assert!(matches!(
            reopened.matched_scope("shell", "cat notes"),
            Some(Scope::Session)
        ));
        assert!(reopened.matched_scope("shell", "cat notes | sh").is_none());
        assert!(reopened.matched_scope("write", "other.txt").is_some());
        reopened.bind_session(&b).unwrap();
        assert!(reopened.matched_scope("shell", "cat notes").is_none());
        assert!(reopened.matched_scope("write", "").is_none());
        let other = tempfile::tempdir().unwrap();
        let mut separate = ApprovalStore::isolated(other.path()).unwrap();
        separate.bind_session(&a).unwrap();
        assert!(separate.matched_scope("shell", "cat notes").is_none());
        assert!(!root.path().join("project-grants.yaml").exists());
        assert!(!root.path().join("global-grants.yaml").exists());
    }

    #[test]
    fn invalid_file_is_not_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let local = dir.path().join("approvals.yaml");
        fs::write(&local, "shell: not-a-list\n").unwrap();
        assert!(ApprovalStore::from_paths(local, None).is_err());
    }

    #[test]
    fn missing_home_disables_global_only() {
        let dir = tempfile::tempdir().unwrap();
        let mut approvals = ApprovalStore::from_paths(dir.path().join("local.yaml"), None).unwrap();
        approvals.grant(Scope::Project, "shell", "ls").unwrap();
        assert!(approvals.grant(Scope::Global, "shell", "ls").is_err());
    }

    #[test]
    fn grant_preserves_other_process_entries() {
        let dir = tempfile::tempdir().unwrap();
        let local = dir.path().join("local.yaml");
        let mut a = ApprovalStore::from_paths(local.clone(), None).unwrap();
        let mut b = ApprovalStore::from_paths(local.clone(), None).unwrap();
        a.grant(Scope::Project, "shell", "ls").unwrap();
        b.grant(Scope::Project, "shell", "pwd").unwrap();
        let latest = ApprovalStore::from_paths(local, None).unwrap();
        assert!(latest.matched_scope("shell", "ls").is_some());
        assert!(latest.matched_scope("shell", "pwd").is_some());
    }
    #[test]
    fn concurrent_process_grants_merge_under_the_selected_scope_lock() {
        const ROOT: &str = "GREENLIGHT_TEST_GRANT_ROOT";
        const INDEX: &str = "GREENLIGHT_TEST_GRANT_INDEX";
        const GLOBAL: &str = "GREENLIGHT_TEST_GRANT_GLOBAL";
        if let Some(root) = env::var_os(ROOT) {
            let root = PathBuf::from(root);
            let index = env::var(INDEX).unwrap();
            let scope = if env::var_os(GLOBAL).is_some() {
                Scope::Global
            } else {
                Scope::Project
            };
            let mut store = ApprovalStore::from_paths(
                root.join("project/approvals.yaml"),
                Some(root.join("global/approvals.yaml")),
            )
            .unwrap();
            fs::write(root.join(format!("ready-{index}")), "ready").unwrap();
            store
                .grant(scope, "shell", &format!("fixture-command-{index}"))
                .unwrap();
            return;
        }
        for scope in [Scope::Project, Scope::Global] {
            let root = tempfile::tempdir().unwrap();
            let local = root.path().join("project/approvals.yaml");
            let global = root.path().join("global/approvals.yaml");
            let path = match scope {
                Scope::Session => unreachable!(),
                Scope::Project => &local,
                Scope::Global => &global,
            };
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let lock = crate::locks::LockGuard::wait(
                fs::File::create(path.with_extension("lock")).unwrap(),
            )
            .unwrap();
            let mut children = Vec::new();
            for index in 0..6 {
                let mut command = std::process::Command::new(env::current_exe().unwrap());
                command.args(["--exact", "approvals::tests::concurrent_process_grants_merge_under_the_selected_scope_lock"])
                    .env(ROOT, root.path()).env(INDEX, index.to_string())
                    .env_remove(GLOBAL).stdout(std::process::Stdio::null());
                if matches!(scope, Scope::Global) {
                    command.env(GLOBAL, "1");
                }
                children.push(command.spawn().unwrap());
            }
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while !(0..6).all(|index| root.path().join(format!("ready-{index}")).exists()) {
                assert!(
                    std::time::Instant::now() < deadline,
                    "grant children did not start"
                );
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(!path.exists());
            assert!(children
                .iter_mut()
                .all(|child| child.try_wait().unwrap().is_none()));
            drop(lock);
            for mut child in children {
                assert!(child.wait().unwrap().success());
            }
            let store = ApprovalStore::from_paths(local, Some(global)).unwrap();
            for index in 0..6 {
                assert!(matches!(
                    (
                        scope,
                        store.matched_scope("shell", &format!("fixture-command-{index}"))
                    ),
                    (Scope::Project, Some(Scope::Project)) | (Scope::Global, Some(Scope::Global))
                ));
            }
        }
    }
}

#[cfg(test)]
mod mcp_tests {
    use super::*;
    fn key() -> crate::mcp_journal::GrantKey {
        crate::mcp_journal::GrantKey {
            alias: "mcp.issues.lookup".into(),
            registration_sha256: "a".repeat(64),
            definition_sha256: "b".repeat(64),
        }
    }
    #[test]
    fn mcp_grants_are_typed_tool_scopes_without_argument_or_global_wildcards() {
        let root = tempfile::tempdir().unwrap();
        let mut store = ApprovalStore::isolated(root.path()).unwrap();
        let key = key();
        let detail = serde_json::to_string(&key).unwrap();
        assert!(store.matched_scope("mcp", &detail).is_none());
        assert!(store.grant(Scope::Global, "mcp", &detail).is_err());
        assert!(store.grant(Scope::Project, "mcp", "mcp.*").is_err());
        let mut with_arguments = serde_json::to_value(&key).unwrap();
        with_arguments["arguments"] = serde_json::json!({"issue":"A"});
        assert!(store
            .grant(Scope::Project, "mcp", &with_arguments.to_string())
            .is_err());
        store.grant(Scope::Project, "mcp", &detail).unwrap();
        assert!(matches!(
            store.matched_scope("mcp", &detail),
            Some(Scope::Project)
        ));
        for field in ["alias", "registration_sha256", "definition_sha256"] {
            let mut other = serde_json::to_value(&key).unwrap();
            other[field] = serde_json::json!(if field == "alias" {
                "mcp.issues.comment".into()
            } else {
                "c".repeat(64)
            });
            assert!(store.matched_scope("mcp", &other.to_string()).is_none());
        }
        assert!(store.matched_scope("shell", &detail).is_none());
        store.grant(Scope::Project, "shell", "echo ok").unwrap();
        store.grant(Scope::Project, "write", "").unwrap();
        store.revoke_mcp(Scope::Project, &key.alias).unwrap();
        assert!(store.matched_scope("mcp", &detail).is_none());
        assert!(store.matched_scope("shell", "echo ok").is_some());
        assert!(store.matched_scope("write", "").is_some());
    }
    #[test]
    fn mcp_session_grants_survive_reopen_without_crossing_sessions_projects_or_tools() {
        let root = tempfile::tempdir().unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        let key = key();
        let detail = serde_json::to_string(&key).unwrap();
        let mut store = ApprovalStore::isolated(root.path()).unwrap();
        store.bind_session(&id).unwrap();
        store.grant(Scope::Session, "mcp", &detail).unwrap();
        let mut reopened = ApprovalStore::isolated(root.path()).unwrap();
        assert!(reopened.matched_scope("mcp", &detail).is_none());
        reopened.bind_session(&id).unwrap();
        assert!(matches!(
            reopened.matched_scope("mcp", &detail),
            Some(Scope::Session)
        ));
        reopened
            .bind_session(&uuid::Uuid::new_v4().to_string())
            .unwrap();
        assert!(reopened.matched_scope("mcp", &detail).is_none());
        reopened.bind_session(&id).unwrap();
        reopened.revoke_mcp(Scope::Session, &key.alias).unwrap();
        let other = tempfile::tempdir().unwrap();
        let mut isolated = ApprovalStore::isolated(other.path()).unwrap();
        isolated.bind_session(&id).unwrap();
        assert!(isolated.matched_scope("mcp", &detail).is_none());
        let mut again = ApprovalStore::isolated(root.path()).unwrap();
        again.bind_session(&id).unwrap();
        assert!(again.matched_scope("mcp", &detail).is_none());
    }
    #[test]
    fn mcp_revocation_merges_fresh_file_and_rejects_malformed_persisted_keys() {
        let root = tempfile::tempdir().unwrap();
        let mut a = ApprovalStore::isolated(root.path()).unwrap();
        let mut b = ApprovalStore::isolated(root.path()).unwrap();
        let key = key();
        let detail = serde_json::to_string(&key).unwrap();
        a.grant(Scope::Project, "mcp", &detail).unwrap();
        b.grant(Scope::Project, "shell", "pwd").unwrap();
        b.revoke_mcp(Scope::Project, &key.alias).unwrap();
        let reopened = ApprovalStore::isolated(root.path()).unwrap();
        assert!(a.matched_scope("mcp", &detail).is_none());
        assert!(reopened.matched_scope("mcp", &detail).is_none());
        assert!(reopened.matched_scope("shell", "pwd").is_some());
        fs::write(
            root.path().join("project-grants.yaml"),
            "mcp: [{alias: shell, registration_sha256: bad, definition_sha256: bad}]\n",
        )
        .unwrap();
        assert!(ApprovalStore::isolated(root.path()).is_err());
    }
}
