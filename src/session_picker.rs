//! Read-only session discovery and validated creation for the TUI.
use crate::{
    config,
    store::{Session, Store},
};
use anyhow::{bail, Result};
use std::{collections::HashMap, path::Path};

#[derive(Clone, Debug)]
pub struct WorkflowChoice {
    pub id: String,
    pub title: String,
    pub error: Option<String>,
    pub child_only: bool,
    pub summary: String,
}
#[cfg(test)]
pub fn discover(root: &Path) -> Result<Vec<WorkflowChoice>> {
    discover_using(root, |id, usage| {
        let workflow = config::load_workflow_inner(root, id, &[], usage)?;
        Ok((workflow.definition.title, workflow.definition.steps))
    })
}
pub(crate) fn discover_using(
    root: &Path,
    mut load: impl FnMut(&str, config::WorkflowUse) -> Result<(String, Vec<String>)>,
) -> Result<Vec<WorkflowChoice>> {
    let directory = crate::paths::workflows_directory(root)?;
    let mut workflows = Vec::new();
    match std::fs::read_dir(&directory) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry?;
                if !entry.file_type()?.is_dir() {
                    continue;
                }
                let Some(id) = entry.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                let (title, error, summary, child_only) = match load(&id, config::WorkflowUse::Root)
                {
                    Ok((title, steps)) => (title, None, steps.join(" → "), false),
                    Err(error) => match load(&id, config::WorkflowUse::ExecutableChild) {
                        Ok((title, _)) => (
                            title,
                            Some(
                                "Reusable child definition; start its parent workflow instead."
                                    .into(),
                            ),
                            "Reusable child definition · started by a parent".into(),
                            true,
                        ),
                        Err(_) => (id.clone(), Some(format!("{error:#}")), String::new(), false),
                    },
                };
                workflows.push(WorkflowChoice {
                    id,
                    title,
                    error,
                    summary,
                    child_only,
                });
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    workflows.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(workflows)
}
pub fn create_session(root: &Path, store: &Store, workflow: &str, goal: &str) -> Result<Session> {
    let goal = goal.trim();
    if goal.is_empty() {
        bail!("Enter a goal before creating a session")
    }
    // Reload on submission; discovery is not authority to execute a definition.
    let definition = config::load_workflow(root, workflow)?;
    store.ensure_no_pending_writes()?;
    store.create(workflow, goal, &definition.definition.start)
}

pub type Activity = HashMap<String, (i64, String)>;
impl Store {
    pub fn session_activity(&self) -> Result<Activity> {
        let mut query=self.db.prepare("SELECT session,id,timestamp FROM events WHERE id IN (SELECT MAX(id) FROM events GROUP BY session)")?;
        let rows = query.query_map([], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?))))?;
        Ok(rows.collect::<rusqlite::Result<Activity>>()?)
    }
}
pub fn filter_and_sort(sessions: &mut Vec<Session>, query: &str, activity: &Activity) {
    let query = query.to_lowercase();
    sessions.retain(|s| {
        [&s.goal, &s.workflow, &s.current_step, &s.status, &s.id]
            .iter()
            .any(|text| text.to_lowercase().contains(&query))
    });
    sessions.sort_by(|a, b| {
        (b.status == "blocked")
            .cmp(&(a.status == "blocked"))
            .then_with(|| {
                activity
                    .get(&b.id)
                    .map(|v| v.0)
                    .cmp(&activity.get(&a.id).map(|v| v.0))
            })
            .then_with(|| a.id.cmp(&b.id))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn workflow(root: &Path) {
        let folder = root.join("workflows/demo");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("workflow.yaml"),
            "id: demo\ntitle: Demo workflow\nstart: work\nsteps: [work]\n",
        )
        .unwrap();
        std::fs::write(
            folder.join("work.md"),
            "---\nid: work\nverification:\n  type: none\n---\nWork\n",
        )
        .unwrap();
    }
    #[test]
    fn blocked_first_then_activity_and_case_insensitive_search() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let mut blocked = store.create("demo", "Écrire parser", "work").unwrap();
        blocked.status = "blocked".into();
        store.save(&blocked).unwrap();
        let newer = store.create("demo", "Recent goal", "review").unwrap();
        let older = store.create("demo", "Another goal", "work").unwrap();
        store.event(&newer, None, "user.message", "latest").unwrap();
        let activity = store.session_activity().unwrap();
        let mut sessions = store.list().unwrap();
        filter_and_sort(&mut sessions, "", &activity);
        assert_eq!(
            sessions.iter().map(|s| &s.id).collect::<Vec<_>>(),
            [&blocked.id, &newer.id, &older.id]
        );
        for query in ["ÉCRIRE", "BLOCKED", &blocked.id] {
            let mut sessions = store.list().unwrap();
            filter_and_sort(&mut sessions, query, &activity);
            assert_eq!(sessions.len(), 1);
            assert_eq!(sessions[0].id, blocked.id);
        }
        filter_and_sort(&mut sessions, "no matches", &activity);
        assert!(sessions.is_empty());
    }
    #[test]
    fn reusable_child_is_labelled_and_cannot_start_as_a_root_workflow() {
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/gl021");
        let picker = discover(&examples).unwrap();
        let index = picker.iter().position(|w| w.id == "gl021-worker").unwrap();
        assert!(picker[index].child_only);
        assert!(picker[index].summary.contains("started by a parent"));
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        assert!(create_session(&examples, &store, &picker[index].id, "Should not start").is_err());
        assert!(store.list().unwrap().is_empty());
    }
    #[test]
    fn discovery_exposes_invalid_workflows_and_creation_revalidates_files() {
        let root = tempfile::tempdir().unwrap();
        workflow(root.path());
        std::fs::create_dir_all(root.path().join("workflows/broken")).unwrap();
        let store = Store::open(root.path()).unwrap();
        let choices = discover(root.path()).unwrap();
        assert_eq!(choices.len(), 2);
        assert!(choices[0].error.is_some());
        assert!(create_session(root.path(), &store, "demo", "   ").is_err());
        std::fs::remove_file(root.path().join("workflows/demo/work.md")).unwrap();
        assert!(create_session(root.path(), &store, "demo", "  A clear goal  ").is_err());
        assert!(store.list().unwrap().is_empty());
        workflow(root.path());
        let session = create_session(root.path(), &store, "demo", "  A clear goal  ").unwrap();
        assert_eq!(session.goal, "A clear goal");
        assert_eq!(session.status, "ready");
        assert_eq!(store.history(&session).unwrap().len(), 1);
        assert!(store.attempts(&session).unwrap().is_empty());
    }
    #[test]
    fn empty_project_has_no_workflows_and_no_side_effects() {
        let root = tempfile::tempdir().unwrap();
        assert!(discover(root.path()).unwrap().is_empty());
        assert!(!root.path().join("workflows").exists());
    }
}
