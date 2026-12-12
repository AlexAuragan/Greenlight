//! Deterministic recorded stages; no inferred plan or second execution state machine.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Progress {
    pub raw: bool,
    pub groups: Vec<Group>,
    pub index: usize,
    pub expanded: BTreeSet<i64>,
    pub inspect_group: bool,
    pub scope: Option<(String, String)>,
}
pub(super) struct Group {
    pub id: i64,
    pub parent: Option<i64>,
    pub title: String,
    pub state: String,
    pub events: Vec<i64>,
    pub calls: usize,
    pub errors: usize,
    pub reports: usize,
    pub runs: BTreeSet<String>,
}
impl Progress {
    pub fn rows(&self) -> Vec<(usize, Option<i64>)> {
        let mut rows = Vec::new();
        for (root, group) in self
            .groups
            .iter()
            .enumerate()
            .filter(|(_, g)| g.parent.is_none())
        {
            rows.push((root, None));
            if self.expanded.contains(&group.id) {
                rows.extend(group.events.iter().map(|id| (root, Some(*id))));
            }
            for (index, child) in self
                .groups
                .iter()
                .enumerate()
                .filter(|(_, g)| g.parent == Some(group.id))
            {
                rows.push((index, None));
                if self.expanded.contains(&child.id) {
                    rows.extend(child.events.iter().map(|id| (index, Some(*id))));
                }
            }
        }
        rows
    }
    pub fn selected(&self) -> Option<(&Group, Option<i64>)> {
        let (index, event) = *self.rows().get(self.index)?;
        Some((&self.groups[index], event))
    }
    pub fn document(&self) -> String {
        let Some((group, _)) = self.selected() else {
            return "No recorded stages yet.".into();
        };
        format!("# {}\n\n**Recorded status:** {}\n\n{} tool requests · {} report/draft records · {} errors · {} execution episode(s)\n\nSpace expands the {} supporting records. Enter on a record opens its evidence.\n\nThese are loaded host records, not a measured improvement or an inferred model plan. Raw events remain available in More.",group.title,group.state,group.calls,group.reports,group.errors,group.runs.len(),group.events.len())
    }
}
impl App {
    pub(super) fn grouped_activity(&self) -> bool {
        !self.progress.raw
            && !self.show_all
            && self.activity_query.is_empty()
            && !self.partial_history
            && !self.progress.groups.is_empty()
    }
    pub(super) fn rebuild_progress(
        &mut self,
        store: &Store,
        session: &Session,
        history: &[(i64, String, String, String)],
    ) {
        let scope = (session.id.clone(), session.active_branch.clone());
        let previous = if self.progress.scope.as_ref() == Some(&scope) {
            self.progress.selected().map(|(g, e)| (g.id, e))
        } else {
            self.progress.expanded.clear();
            None
        };
        let visible: BTreeSet<_> = history.iter().map(|e| e.0).collect();
        let mut attempts = Vec::new();
        if let Ok(mut query) = store.db.prepare("SELECT id,step,start_event,end_event FROM step_attempts WHERE session=?1 ORDER BY start_event") {
            if let Ok(rows) = query.query_map([&session.id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?,r.get::<_,Option<i64>>(3)?))) {
                attempts = rows.flatten().filter(|a|visible.contains(&a.2)).collect();
            }
        }
        let mut groups: Vec<Group> = Vec::new();
        let mut roots = BTreeMap::new();
        let mut children = BTreeMap::new();
        let mut stages: BTreeMap<(String, String), String> = BTreeMap::new();
        let mut fallback = 0;
        for (id, step, kind, data) in history {
            if kind == "branch.forked" || kind == "step.started" {
                fallback = *id;
            }
            let attempt = attempts
                .iter()
                .rev()
                .find(|a| a.1 == *step && a.2 <= *id && a.3.is_none_or(|end| *id <= end))
                .map(|a| a.0.clone())
                .unwrap_or_else(|| format!("unknown:{fallback}"));
            let key = (attempt.clone(), step.clone());
            let root = *roots.entry(key).or_insert_with(|| {
                let index = groups.len();
                groups.push(Group {
                    id: *id,
                    parent: None,
                    title: if step.is_empty() || (fallback == 0 && attempt.starts_with("unknown:"))
                    {
                        "Session / other records".into()
                    } else {
                        step.replace(['_', '-'], " ")
                    },
                    state: "Recorded work".into(),
                    events: Vec::new(),
                    calls: 0,
                    errors: 0,
                    reports: 0,
                    runs: BTreeSet::new(),
                });
                index
            });
            let value = serde_json::from_str::<serde_json::Value>(data).ok();
            let child = value.as_ref().and_then(|v| v["job"].as_str());
            let index = if let Some(child) = child {
                let stage_key = (attempt.clone(), child.to_owned());
                let stage = value
                    .as_ref()
                    .and_then(|v| {
                        v["child_step"]
                            .as_str()
                            .or_else(|| v["source"]["step"].as_str())
                    })
                    .map(str::to_owned)
                    .or_else(|| stages.get(&stage_key).cloned())
                    .unwrap_or_else(|| "Work".into());
                stages.insert(stage_key.clone(), stage.clone());
                let child_key = (attempt, child.to_owned(), stage.clone());
                let index = *children.entry(child_key).or_insert_with(|| {
                    let index = groups.len();
                    groups.push(Group {
                        id: *id,
                        parent: Some(groups[root].id),
                        title: format!("{child} · {}", stage.replace(['_', '-'], " ")),
                        state: "Recorded work".into(),
                        events: Vec::new(),
                        calls: 0,
                        errors: 0,
                        reports: 0,
                        runs: BTreeSet::new(),
                    });
                    index
                });
                if kind == "parallel.child-step-completed" {
                    if let Some(next) = value.as_ref().and_then(|v| v["next_step"].as_str()) {
                        stages.insert(stage_key, next.into());
                    }
                }
                index
            } else {
                root
            };
            let group = &mut groups[index];
            group.events.push(*id);
            if kind == "tool.request" || kind == "parallel.child-tool-requested" {
                group.calls += 1;
            }
            if kind == "artifact.created"
                || value.as_ref().is_some_and(|v| {
                    v["result"]
                        .as_str()
                        .is_some_and(|r| r.starts_with("Declared report retained"))
                })
            {
                group.reports += 1;
            }
            if let Some(run) = value.as_ref().and_then(|v| v["run"].as_str()) {
                group.runs.insert(run.into());
            }
            if kind.contains("error")
                || kind == "step.blocked"
                || kind == "provider.failure"
                || value
                    .as_ref()
                    .is_some_and(|v| v["validation_error"].is_string())
            {
                group.errors += 1;
                group.state = "Needs attention".into();
            }
            if matches!(kind.as_str(), "step.started" | "parallel.review-started") {
                group.state = "Started".into();
            }
            if matches!(
                kind.as_str(),
                "step.completed" | "parallel.child-step-completed" | "parallel.review-returned"
            ) {
                group.state = "Completed".into();
            }
            if kind == "parallel.review-paused" {
                group.state = "Paused".into();
            }
            if kind == "parallel.child-question" {
                group.state = "Needs your answer".into();
            }
            if kind == "parallel.child-answer" {
                group.state = "Reply saved".into();
            }
            if kind == "parallel.child-gate-requested" {
                group.state = "Human decision needed".into();
            }
            if kind == "parallel.child-gate-approved" {
                group.state = "Approved inputs".into();
            }
        }
        self.progress.groups = groups;
        self.progress.scope = Some(scope);
        self.progress
            .expanded
            .retain(|id| self.progress.groups.iter().any(|g| g.id == *id));
        let rows = self.progress.rows();
        self.progress.index = previous
            .and_then(|(id, event)| {
                rows.iter()
                    .position(|(i, e)| self.progress.groups[*i].id == id && *e == event)
            })
            .unwrap_or_else(|| {
                if self.follow_activity {
                    rows.len().saturating_sub(1)
                } else {
                    0
                }
            });
    }
    pub(super) fn progress_open(&mut self, store: &Store) -> Result<()> {
        let Some((_, event)) = self.progress.selected() else {
            return Ok(());
        };
        self.progress.inspect_group = event.is_none();
        if let Some(id) = event {
            if !self.events.iter().any(|e| e.id == id) {
                self.show_all = true;
                self.refresh(store)?;
            }
            self.event_index = self
                .events
                .iter()
                .position(|e| e.id == id)
                .context("Record not in loaded history")?;
            self.load_selected_event(store)?;
        }
        self.inspector_open = true;
        self.focus = Focus::Detail;
        self.follow_activity = false;
        self.detail_scroll = 0;
        Ok(())
    }
}
pub(super) fn draw(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let rows = app.progress.rows();
    let items = rows
        .iter()
        .map(|(index, event)| {
            let group = &app.progress.groups[*index];
            if let Some(id) = event {
                let label = app
                    .activity_rows
                    .iter()
                    .find(|e| e.id == *id)
                    .map(|e| app.card(e).title.clone())
                    .unwrap_or_else(|| "Technical event".into());
                ListItem::new(Line::styled(
                    format!("    · {label}"),
                    Style::default().fg(theme::MUTED),
                ))
            } else {
                let prefix = if group.parent.is_some() { "  " } else { "" };
                let marker = if app.progress.expanded.contains(&group.id) {
                    "▾"
                } else {
                    "▸"
                };
                ListItem::new(vec![
                    Line::styled(
                        format!("{prefix}{marker} {}", group.title),
                        Style::default()
                            .fg(if group.errors > 0 {
                                theme::ATTENTION
                            } else {
                                theme::TEXT
                            })
                            .add_modifier(Modifier::BOLD),
                    ),
                    Line::styled(
                        format!(
                            "{prefix}  {} · {} calls · {} errors",
                            group.state, group.calls, group.errors
                        ),
                        Style::default().fg(theme::MUTED),
                    ),
                ])
            }
        })
        .collect::<Vec<_>>();
    let mut state = ListState::default().with_selected(Some(app.progress.index));
    let block = border(
        " Progress · Space expands · Enter inspects ",
        app.focus == Focus::Events,
    );
    let inner = block.inner(area);
    frame.render_stateful_widget(
        List::new(items)
            .block(block)
            .highlight_symbol("› ")
            .highlight_style(Style::default().fg(theme::FOCUS).bg(theme::PANEL)),
        area,
        &mut state,
    );
    let mut y = inner.y;
    for (index, (_, event)) in rows.iter().enumerate().skip(state.offset()) {
        if y >= inner.bottom() {
            break;
        }
        let height = if event.is_some() { 1 } else { 2 };
        app.shell.hit(
            ratatui::layout::Rect::new(inner.x, y, inner.width, height.min(inner.bottom() - y)),
            shell::Action::ProgressRow(index),
        );
        y += height;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interleaved_children_keep_stages_and_original_records_without_writes() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "Goal", "review").unwrap();
        for (kind, body) in [
            ("step.started", ""),
            (
                "parallel.child-started",
                r#"{"job":"a","source":{"step":"inspect"}}"#,
            ),
            (
                "parallel.child-started",
                r#"{"job":"b","source":{"step":"inspect"}}"#,
            ),
            (
                "parallel.child-question",
                r#"{"job":"a","question":{"text":"Run `cargo test`?"}}"#,
            ),
            (
                "parallel.child-tool-requested",
                r#"{"job":"b","child_step":"inspect"}"#,
            ),
            (
                "parallel.child-step-completed",
                r#"{"job":"b","child_step":"inspect","next_step":"report"}"#,
            ),
            (
                "parallel.child-turn",
                r#"{"job":"b","result":"Report draft retained"}"#,
            ),
        ] {
            store.event(&session, Some("review"), kind, body).unwrap();
        }
        let before = store.history(&session).unwrap();
        let mut app = App::new(Some(&session.id));
        app.refresh(&store).unwrap();
        assert!(app.grouped_activity());
        assert_eq!(
            app.progress
                .groups
                .iter()
                .find(|g| g.title == "a · inspect")
                .unwrap()
                .state,
            "Needs your answer"
        );
        assert_eq!(
            app.progress
                .groups
                .iter()
                .find(|g| g.title == "b · inspect")
                .unwrap()
                .calls,
            1
        );
        assert!(app.progress.groups.iter().any(|g| g.title == "b · report"));
        let mut ids = app
            .progress
            .groups
            .iter()
            .flat_map(|g| g.events.iter().copied())
            .collect::<Vec<_>>();
        ids.sort_unstable();
        assert_eq!(ids, before.iter().map(|e| e.0).collect::<Vec<_>>());
        let group = app
            .progress
            .groups
            .iter()
            .find(|g| g.title == "a · inspect")
            .unwrap()
            .id;
        app.progress.expanded.insert(group);
        app.progress.index = app
            .progress
            .rows()
            .iter()
            .position(|(i, event)| app.progress.groups[*i].id == group && event.is_some())
            .unwrap();
        app.progress_open(&store).unwrap();
        assert!(!app.progress.inspect_group);
        assert_eq!(app.event().unwrap().kind, "parallel.child-started");
        assert_eq!(store.history(&session).unwrap(), before);
        app.partial_history = true;
        assert!(!app.grouped_activity());
    }
}
