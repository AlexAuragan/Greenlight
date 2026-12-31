//! Explicit workflow read context and bounded display-only observations.
use crate::{
    config::{self, Config, LoadedWorkflow, WorkflowUse},
    resource_limits::Limits,
};
use anyhow::{bail, Result};
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    cell::RefCell,
    path::{Path, PathBuf},
    sync::Arc,
};

struct Source {
    path: PathBuf,
    digest: [u8; 32],
    limit: usize,
}
struct Capture {
    sources: Vec<Source>,
    complete: bool,
}
pub(crate) struct Reader<'a> {
    pub root: &'a Path,
    observed: Option<Option<Config>>,
    capture: RefCell<Capture>,
}
impl<'a> Reader<'a> {
    pub fn native(root: &'a Path) -> Self {
        Self {
            root,
            observed: None,
            capture: RefCell::new(Capture {
                sources: vec![],
                complete: true,
            }),
        }
    }
    pub fn configuration(&self) -> Result<Cow<'_, Config>> {
        match &self.observed {
            None => config::load_config(self.root).map(Cow::Owned),
            Some(Some(config)) => Ok(Cow::Borrowed(config)),
            Some(None) => bail!("Workflow observation configuration unavailable"),
        }
    }
    pub fn load(
        &self,
        id: &str,
        ancestors: &[String],
        usage: WorkflowUse,
    ) -> Result<LoadedWorkflow> {
        config::load_workflow_from(self, id, ancestors, usage)
    }
    pub fn read(&self, path: &Path) -> Result<String> {
        if self.observed.is_none() {
            return crate::paths::read_project_file(self.root, path);
        }
        let limit = self
            .configuration()
            .map(|config| config.limits.source_bytes)
            .unwrap_or(Limits::default().source_bytes);
        self.read_limited(path, limit)
    }
    fn read_limited(&self, path: &Path, limit: usize) -> Result<String> {
        let text = crate::paths::read_project_file_limit(self.root, path, limit)?;
        if !self.capture.borrow().complete {
            return Ok(text);
        }
        let digest = Sha256::digest(text.as_bytes()).into();
        let mut capture = self.capture.borrow_mut();
        if let Some(old) = capture
            .sources
            .iter_mut()
            .find(|source| source.path == path)
        {
            if old.digest != digest {
                capture.complete = false;
            } else {
                old.limit = old.limit.min(limit);
            }
        } else if capture.sources.len() < 1024 && path.as_os_str().len() <= 4096 {
            capture.sources.push(Source {
                path: path.into(),
                digest,
                limit,
            });
        } else {
            capture.complete = false;
        }
        Ok(text)
    }
    pub fn render(&self, text: &str, folder: &Path) -> Result<String> {
        if self.observed.is_none() {
            return config::render_includes(text, self.root, folder);
        }
        let limits = self
            .configuration()
            .map(|config| config.limits.clone())
            .unwrap_or_default();
        config::render_includes_using(text, folder, &limits, |path, limit| {
            self.read_limited(path, limit)
        })
    }
}

#[derive(Clone)]
pub(crate) struct StepDisplay {
    pub objective: String,
    pub outputs: Vec<String>,
}
impl From<&config::Step> for StepDisplay {
    fn from(step: &config::Step) -> Self {
        Self {
            objective: step
                .prompt
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(|line| line.trim_start_matches('#').trim().to_string())
                .unwrap_or_else(|| "Step objective unavailable; inspect workflow/history".into()),
            outputs: step.outputs.required.clone(),
        }
    }
}
#[derive(Clone)]
pub(crate) struct Definition {
    pub title: String,
    pub steps: Vec<String>,
    pub contexts: std::collections::HashMap<String, StepDisplay>,
}
impl From<LoadedWorkflow> for Definition {
    fn from(workflow: LoadedWorkflow) -> Self {
        Self {
            title: workflow.definition.title,
            steps: workflow.definition.steps,
            contexts: workflow
                .steps
                .into_iter()
                .map(|(id, step)| (id, StepDisplay::from(&step)))
                .collect(),
        }
    }
}
struct Entry {
    id: String,
    usage: WorkflowUse,
    folder: PathBuf,
    config_path: PathBuf,
    config_digest: [u8; 32],
    sources: Vec<Source>,
    definition: Arc<Definition>,
    revision: u64,
}
#[derive(Default)]
pub(crate) struct Workflows {
    entries: Vec<Entry>,
    revision: u64,
    #[cfg(test)]
    pub compiles: usize,
}
pub(crate) struct Observed {
    pub definition: Arc<Definition>,
    pub revision: Option<u64>,
}
impl Workflows {
    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.entries.retain(|entry| keep(&entry.id));
    }
    pub fn observe(&mut self, root: &Path, id: &str, usage: WorkflowUse) -> Result<Observed> {
        let folder = crate::paths::workflows_directory(root)?;
        let source = config::read_config(root).ok();
        let key = source.as_ref().map(|(path, text)| {
            (
                path.clone(),
                <[u8; 32]>::from(Sha256::digest(text.as_bytes())),
            )
        });
        if let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.id == id && entry.usage == usage)
        {
            let entry = &self.entries[index];
            if key.as_ref().is_some_and(|(path, digest)| {
                *path == entry.config_path && *digest == entry.config_digest
            }) && folder == entry.folder
                && entry.sources.iter().all(|source| {
                    crate::paths::read_project_file_limit(root, &source.path, source.limit)
                        .is_ok_and(|text| {
                            <[u8; 32]>::from(Sha256::digest(text.as_bytes())) == source.digest
                        })
                })
            {
                return Ok(Observed {
                    definition: entry.definition.clone(),
                    revision: Some(entry.revision),
                });
            }
            self.entries.remove(index);
        }
        #[cfg(test)]
        {
            self.compiles += 1;
        }
        let reader = if let Some((_, text)) = &source {
            Reader {
                root,
                observed: Some(config::parse_config(text).ok()),
                capture: RefCell::new(Capture {
                    sources: vec![],
                    complete: true,
                }),
            }
        } else {
            Reader::native(root)
        };
        let definition = Arc::new(Definition::from(reader.load(id, &[], usage)?));
        let capture = reader.capture.into_inner();
        // Bounded retained display data; large legitimate definitions simply
        // remain uncached. Never truncate a definition or retain a failed load.
        let mut bytes =
            definition.title.len() + definition.steps.iter().map(String::len).sum::<usize>();
        let mut budget = crate::resource_limits::Budget::new(1024 * 1024);
        for (id, step) in &definition.contexts {
            bytes = bytes.saturating_add(
                id.len()
                    + step.objective.len()
                    + step.outputs.iter().map(String::len).sum::<usize>()
                    + 128,
            );
        }
        for source in &capture.sources {
            bytes = bytes.saturating_add(source.path.as_os_str().len() + 96);
        }
        if capture.complete && budget.charge(bytes).is_ok() {
            if let Some((config_path, config_digest)) = key {
                self.revision = self.revision.wrapping_add(1);
                let revision = self.revision;
                // Keep an admitted working set. Evicting on every insertion
                // would make directory sweeps larger than the cap thrash.
                if self.entries.len() >= 8 {
                    return Ok(Observed {
                        definition,
                        revision: None,
                    });
                }
                self.entries.push(Entry {
                    id: id.into(),
                    usage,
                    folder,
                    config_path,
                    config_digest,
                    sources: capture.sources,
                    definition: definition.clone(),
                    revision,
                });
                return Ok(Observed {
                    definition,
                    revision: Some(revision),
                });
            }
        }
        Ok(Observed {
            definition,
            revision: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn project() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::write(
            root.path().join("greenlight.yaml"),
            "provider:\n  model: fixture\n  pricing_discovery: false\n",
        )
        .unwrap();
        workflow(root.path(), "demo", "work");
        root
    }
    fn workflow(root: &Path, id: &str, step: &str) {
        let folder = root.join("workflows").join(id);
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("workflow.yaml"),
            format!("id: {id}\ntitle: {id}\nstart: {step}\nsteps: [{step}]\n"),
        )
        .unwrap();
        fs::write(
            folder.join(format!("{step}.md")),
            format!("---\nid: {step}\nverification: {{type: none}}\n---\n# one\n"),
        )
        .unwrap();
    }
    #[test]
    fn observed_sources_reuse_compilation_and_recheck_bytes_paths_and_config_limits() {
        let root = project();
        let mut cache = Workflows::default();
        let first = cache
            .observe(root.path(), "demo", WorkflowUse::Root)
            .unwrap();
        assert_eq!(
            cache
                .observe(root.path(), "demo", WorkflowUse::Root)
                .unwrap()
                .revision,
            first.revision
        );
        assert_eq!(cache.compiles, 1);
        let file = root.path().join("workflows/demo/work.md");
        let modified = fs::metadata(&file).unwrap().modified().unwrap();
        let text = fs::read_to_string(&file).unwrap();
        fs::write(&file, text.replace("# one", "# two")).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&file)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(modified))
            .unwrap();
        let second = cache
            .observe(root.path(), "demo", WorkflowUse::Root)
            .unwrap();
        assert_ne!(second.revision, first.revision);
        assert_eq!(second.definition.contexts["work"].objective, "two");
        let config = root.path().join("greenlight.yaml");
        let original = fs::read_to_string(&config).unwrap();
        fs::write(&config, format!("{original}limits:\n  source_bytes: 32\n")).unwrap();
        assert!(cache
            .observe(root.path(), "demo", WorkflowUse::Root)
            .is_err());
        fs::write(config, original).unwrap();
        assert_eq!(
            cache
                .observe(root.path(), "demo", WorkflowUse::Root)
                .unwrap()
                .definition
                .contexts["work"]
                .objective,
            "two"
        );
        assert_eq!(cache.compiles, 4);
        // Native loads remain fresh and never consume the observation cache.
        fs::write(&file, text).unwrap();
        assert!(
            config::load_workflow(root.path(), "demo").unwrap().steps["work"]
                .prompt
                .contains("one")
        );
    }
    #[test]
    fn imported_definitions_and_includes_invalidate_and_repair_without_last_good_fallback() {
        let root = project();
        workflow(root.path(), "child", "check");
        let parent = root.path().join("workflows/demo/work.md");
        fs::write(parent,"---\nid: work\nkind: review_workflow\nworkflow: child\nverification: {type: none}\n---\nParent policy\n").unwrap();
        let step = root.path().join("workflows/child/check.md");
        let source="---\nid: check\nkind: parallel_review\nverification: {type: none}\nreview:\n  tasks:\n    - id: correctness\n      prompt: Assess\n      output: report.md\n    - id: safety\n      prompt: Assess safety\n      output: safety.md\n---\n{{ include \"policy.md\" }}\n";
        fs::write(&step, source).unwrap();
        let policy = root.path().join("workflows/child/policy.md");
        fs::write(&policy, "Child one").unwrap();
        let mut cache = Workflows::default();
        let first = cache
            .observe(root.path(), "demo", WorkflowUse::Root)
            .unwrap();
        fs::write(&policy, "Child two").unwrap();
        assert_ne!(
            cache
                .observe(root.path(), "demo", WorkflowUse::Root)
                .unwrap()
                .revision,
            first.revision
        );
        fs::write(
            &step,
            source.replace("kind: parallel_review", "kind: invalid"),
        )
        .unwrap();
        assert!(cache
            .observe(root.path(), "demo", WorkflowUse::Root)
            .is_err());
        fs::write(&step, source).unwrap();
        fs::remove_file(&policy).unwrap();
        assert!(cache
            .observe(root.path(), "demo", WorkflowUse::Root)
            .is_err());
        fs::write(&policy, "Child repaired").unwrap();
        assert!(cache
            .observe(root.path(), "demo", WorkflowUse::Root)
            .is_ok());
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            fs::write(outside.path().join("policy"), "outside").unwrap();
            fs::remove_file(&policy).unwrap();
            std::os::unix::fs::symlink(outside.path().join("policy"), &policy).unwrap();
            assert!(cache
                .observe(root.path(), "demo", WorkflowUse::Root)
                .is_err());
            fs::remove_file(&policy).unwrap();
            fs::write(&policy, "Restored").unwrap();
            assert!(cache
                .observe(root.path(), "demo", WorkflowUse::Root)
                .is_ok());
        }
    }
    #[test]
    fn large_display_definitions_remain_exact_but_uncached() {
        let root = project();
        let folder = root.path().join("workflows/demo");
        fs::write(
            folder.join("workflow.yaml"),
            "id: demo\ntitle: Demo\nstart: work\nsteps: [work, extra]\n",
        )
        .unwrap();
        for id in ["work", "extra"] {
            fs::write(
                folder.join(format!("{id}.md")),
                format!(
                    "---\nid: {id}\nverification: {{type: none}}\n---\n{}\n",
                    "x".repeat(600_000)
                ),
            )
            .unwrap();
        }
        let mut cache = Workflows::default();
        for _ in 0..2 {
            let observed = cache
                .observe(root.path(), "demo", WorkflowUse::Root)
                .unwrap();
            assert!(observed.revision.is_none());
            assert_eq!(
                observed.definition.contexts["work"].objective.len(),
                600_000
            );
        }
        assert_eq!(cache.compiles, 2);
        let small = project();
        let mut bounded = Workflows::default();
        let ids = [
            "demo", "one", "two", "three", "four", "five", "six", "seven", "eight",
        ];
        for id in &ids[1..] {
            workflow(small.path(), id, "work");
        }
        for _ in 0..2 {
            for id in ids {
                bounded
                    .observe(small.path(), id, WorkflowUse::Root)
                    .unwrap();
            }
        }
        assert_eq!(
            bounded.compiles, 10,
            "An over-capacity directory sweep must not evict every admitted entry"
        );
    }
}
