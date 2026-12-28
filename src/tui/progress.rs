//! Deterministic recorded stages; no inferred plan or second execution state machine.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Progress {
    pub raw: bool,
    pub zoom: Vec<i64>,
    pub records: BTreeMap<i64, Record>,
    pub groups: Vec<Group>,
    pub index: usize,
    pub expanded: BTreeSet<i64>,
    pub inspect_group: bool,
    pub scope: Option<(String, String)>,
}
pub(super) struct Record {
    pub title: String,
    pub step: String,
    pub preview: String,
    pub kind: String,
    pub visible: bool,
}
pub(super) struct Group {
    pub child: Option<String>,
    pub attempt: Option<String>,
    pub protocol_errors: usize,
    pub tool_failures: usize,
    pub tool_results: usize,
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
        if let Some(id) = self.zoom.last() {
            if let Some((index, group)) = self.groups.iter().enumerate().find(|(_, g)| g.id == *id)
            {
                rows.extend(
                    self.groups
                        .iter()
                        .enumerate()
                        .filter(|(_, g)| g.parent == Some(*id))
                        .map(|(i, _)| (i, None)),
                );
                rows.extend(
                    group
                        .events
                        .iter()
                        .filter(|event| self.records.get(event).is_some_and(|r| r.visible))
                        .map(|event| (index, Some(*event))),
                );
            }
            return rows;
        }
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
        format!("# {}\n\n**Recorded status:** {}\n\n{} tool requests · {} returned · {} failed\n\n{} response format errors · {} report/draft records\n\nRight opens the {} supporting records as cards. Enter on an agent opens its conversation.\n\nA rejected response is not a failed tool call. These are loaded host records, not a measured improvement or an inferred model plan. Raw events remain available in More.",group.title,group.state,group.calls,group.tool_results,group.tool_failures,group.protocol_errors,group.reports,group.events.len())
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
    pub(super) fn load_progress(
        &mut self,
        application: &dyn crate::application::Application,
        session: &Session,
        history: &[(i64, String, String, String)],
    ) -> Result<()> {
        use crate::application::{Query, Target, Value};
        let target = Target::from(session);
        let (_, value) = application
            .query(&target, Query::Attempts)?
            .unpack(&target)?;
        let Value::Attempts(attempts) = value else {
            bail!("Unexpected application activity snapshot");
        };
        self.rebuild_progress(session, &attempts, history);
        Ok(())
    }

    pub(super) fn rebuild_progress(
        &mut self,
        session: &Session,
        attempts: &[crate::store::AttemptInfo],
        history: &[(i64, String, String, String)],
    ) {
        let scope = (session.id.clone(), session.active_branch.clone());
        let previous = if self.progress.scope.as_ref() == Some(&scope) {
            self.progress.selected().map(|(g, e)| (g.id, e))
        } else {
            self.progress.expanded.clear();
            self.progress.zoom.clear();
            None
        };
        let visible: BTreeSet<_> = history.iter().map(|e| e.0).collect();
        let attempts: Vec<_> = attempts
            .iter()
            .filter(|attempt| visible.contains(&attempt.start_event))
            .collect();
        let mut groups: Vec<Group> = Vec::new();
        self.progress.records.clear();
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
                .find(|a| a.step == *step && a.start_event <= *id)
                .map(|a| a.id.clone())
                .unwrap_or_else(|| format!("unknown:{fallback}"));
            let key = (attempt.clone(), step.clone());
            let root = *roots.entry(key).or_insert_with(|| {
                let index = groups.len();
                groups.push(Group {
                    child: None,
                    attempt: (!attempt.starts_with("unknown:")).then(|| attempt.clone()),
                    protocol_errors: 0,
                    tool_failures: 0,
                    tool_results: 0,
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
                let child_key = (attempt.clone(), child.to_owned(), stage.clone());
                let index = *children.entry(child_key).or_insert_with(|| {
                    let index = groups.len();
                    groups.push(Group {
                        child: Some(child.to_owned()),
                        attempt: (!stage_key.0.starts_with("unknown:"))
                            .then(|| stage_key.0.clone()),
                        protocol_errors: 0,
                        tool_failures: 0,
                        tool_results: 0,
                        id: *id,
                        parent: Some(groups[root].id),
                        title: format!(
                            "{child} agent · {}",
                            stage.replace("--", " / ").replace(['_', '-'], " ")
                        ),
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
            let (category, body) = if kind == "parallel.child-tool-requested" {
                (
                    "Tool request",
                    value
                        .as_ref()
                        .map(|v| serde_yaml::to_string(&v["action"]).unwrap_or_default())
                        .unwrap_or_default(),
                )
            } else if kind == "parallel.child-response" {
                (
                    "Agent response",
                    value
                        .as_ref()
                        .and_then(|v| v["response"].as_str())
                        .unwrap_or(data)
                        .to_owned(),
                )
            } else if kind == "parallel.child-question" {
                (
                    "Agent question",
                    value
                        .as_ref()
                        .and_then(|v| v["question"]["text"].as_str())
                        .unwrap_or(data)
                        .to_owned(),
                )
            } else if kind == "parallel.child-answer" || kind == "parallel.guidance" {
                (
                    "You",
                    value
                        .as_ref()
                        .and_then(|v| v["message"].as_str())
                        .unwrap_or(data)
                        .to_owned(),
                )
            } else if value
                .as_ref()
                .is_some_and(|v| v["validation_error"].is_string())
            {
                (
                    "Response format error",
                    value.as_ref().unwrap()["validation_error"]
                        .as_str()
                        .unwrap()
                        .to_owned(),
                )
            } else if kind == "parallel.child-turn" {
                (
                    if value
                        .as_ref()
                        .and_then(|v| v["result"].as_str())
                        .is_some_and(|s| {
                            s.starts_with("read failed:") || s.starts_with("write failed:")
                        })
                    {
                        "Tool failed"
                    } else {
                        "Tool / host response"
                    },
                    value
                        .as_ref()
                        .and_then(|v| v["result"].as_str())
                        .unwrap_or(data)
                        .to_owned(),
                )
            } else {
                (
                    activity::conversational_label(kind),
                    value
                        .as_ref()
                        .and_then(|v| v["summary"].as_str().or_else(|| v["reason"].as_str()))
                        .unwrap_or(data)
                        .to_owned(),
                )
            };
            self.progress.records.insert(
                *id,
                Record {
                    title: category.into(),
                    step: step.clone(),
                    preview: view::fit(&inline_display(&body), 180),
                    kind: kind.clone(),
                    visible: matches!(
                        kind.as_str(),
                        "parallel.child-response"
                            | "parallel.child-tool-requested"
                            | "parallel.child-turn"
                            | "parallel.child-question"
                            | "parallel.child-answer"
                            | "parallel.guidance"
                            | "parallel.review-paused"
                            | "parallel.review-failed"
                            | "tool.request"
                            | "tool.result"
                            | "tool.error"
                            | "user.message"
                            | "step.blocked"
                            | "artifact.created"
                    ),
                },
            );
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
            if value.as_ref().is_some_and(|v| {
                v["validation_error"].is_string()
                    || v["result"].as_str().is_some_and(|r| {
                        r.starts_with("Invalid YAML action")
                            || r.starts_with("Invalid child action")
                    })
            }) {
                group.protocol_errors += 1;
            }
            if kind == "parallel.child-turn" {
                if let Some(result) = value.as_ref().and_then(|v| v["result"].as_str()) {
                    if result.starts_with("read returned:") || result.starts_with("write returned:")
                    {
                        group.tool_results += 1;
                    }
                    if result.starts_with("read failed:") || result.starts_with("write failed:") {
                        group.tool_failures += 1;
                    }
                }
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
            .zoom
            .retain(|id| self.progress.groups.iter().any(|g| g.id == *id));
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
    pub(super) fn drill_progress(&mut self) {
        if let Some((group, event)) = self.progress.selected() {
            if event.is_none() {
                let id = group.id;
                self.progress.zoom.push(id);
                self.progress.index = 0;
                self.progress.inspect_group = false;
                self.inspector_open = false;
                self.focus = Focus::Events;
                self.follow_activity = false;
            }
        }
    }
    pub(super) fn progress_up(&mut self) {
        if let Some(id) = self.progress.zoom.pop() {
            self.progress.index = self
                .progress
                .rows()
                .iter()
                .position(|(i, event)| self.progress.groups[*i].id == id && event.is_none())
                .unwrap_or(0);
            self.inspector_open = false;
            self.progress.inspect_group = false;
            self.focus = Focus::Events;
        }
    }
    pub(super) fn open_progress_selection(
        &mut self,
        root: &Path,
        application: &dyn crate::application::Application,
    ) -> Result<()> {
        let Some((group, event)) = self.progress.selected() else {
            return Ok(());
        };
        let chat = event.is_none()
            || event
                .and_then(|id| self.progress.records.get(&id))
                .is_some_and(|r| r.kind == "parallel.child-question");
        let target = group.child.clone().zip(group.attempt.clone());
        if chat {
            if let Some((child, attempt)) = target {
                let session = self.session().context("No session")?;
                if let Some(snapshot) = crate::tui::reviewers::read(application, session)? {
                    if snapshot.current && snapshot.checkpoint.attempt.as_ref() == Some(&attempt) {
                        if let Some(index) = snapshot.jobs().iter().position(|j| j.id == child) {
                            self.details.reviewers = Some(snapshot);
                            self.details.reviewer_index = index;
                            self.location.chat_return =
                                Some((self.location.tab, None, Some(child)));
                            self.activate(shell::Action::OpenReviewer, root, application)?;
                            return Ok(());
                        }
                    }
                }
            }
        }
        self.progress_open(application)
    }
    pub(super) fn progress_open(
        &mut self,
        application: &dyn crate::application::Application,
    ) -> Result<()> {
        let Some((_, event)) = self.progress.selected() else {
            return Ok(());
        };
        self.progress.inspect_group = event.is_none();
        if let Some(id) = event {
            let record = self
                .progress
                .records
                .get(&id)
                .context("Record not in loaded stage")?;
            let session = self.session().context("No selected session")?;
            let crate::application::Value::EventBody(data) = Self::read_inspection(
                application,
                session,
                crate::application::Query::EventBody { event: id },
            )?
            else {
                bail!("Unexpected exact event response");
            };
            self.exact_event = Some(std::sync::Arc::new(EventRow {
                id,
                step: record.step.clone(),
                kind: record.kind.clone(),
                data,
            }));
            if let Some(index) = self.events.iter().position(|event| event.id == id) {
                self.event_index = index;
            }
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
                let record = app.progress.records.get(id);
                let label = record
                    .map(|r| r.title.as_str())
                    .unwrap_or("Technical event");
                if !app.progress.zoom.is_empty() {
                    let width = area.width.saturating_sub(6) as usize;
                    let label = view::fit(label, width.saturating_sub(4));
                    let preview = view::fit(
                        record.map(|r| r.preview.as_str()).unwrap_or(""),
                        width.saturating_sub(3),
                    );
                    ListItem::new(vec![
                        Line::styled(
                            format!(
                                "╭ {} {}╮",
                                label,
                                "─".repeat(width.saturating_sub(
                                    unicode_width::UnicodeWidthStr::width(label.as_str()) + 4
                                ))
                            ),
                            Style::default()
                                .fg(if label.contains("error") || label.contains("failed") {
                                    theme::ERROR
                                } else if label == "You" {
                                    theme::USER
                                } else {
                                    theme::TEXT
                                })
                                .add_modifier(Modifier::BOLD),
                        ),
                        Line::raw(format!(
                            "│ {}{}│",
                            preview,
                            " ".repeat(width.saturating_sub(
                                unicode_width::UnicodeWidthStr::width(preview.as_str()) + 3
                            ))
                        )),
                        Line::styled(
                            format!("╰{}╯", "─".repeat(width.saturating_sub(2))),
                            Style::default().fg(theme::BORDER),
                        ),
                        Line::default(),
                    ])
                } else {
                    ListItem::new(Line::styled(
                        format!("    · {label}"),
                        Style::default().fg(theme::MUTED),
                    ))
                }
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
                            .fg(
                                if group.errors > 0
                                    || group.protocol_errors > 0
                                    || group.tool_failures > 0
                                {
                                    theme::ATTENTION
                                } else {
                                    theme::TEXT
                                },
                            )
                            .add_modifier(Modifier::BOLD),
                    ),
                    Line::styled(
                        format!(
                            "{prefix}  {} · {} tools · {} response errors",
                            group.state, group.calls, group.protocol_errors
                        ),
                        Style::default().fg(theme::MUTED),
                    ),
                ])
            }
        })
        .collect::<Vec<_>>();
    let mut state = ListState::default().with_selected(Some(app.progress.index));
    let block = border(
        if app.progress.zoom.is_empty() {
            " Progress · Right drills in · Enter chats "
        } else {
            " Agent activity · Left goes up · Enter opens "
        },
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
        let height = if event.is_some() {
            if app.progress.zoom.is_empty() {
                1
            } else {
                4
            }
        } else {
            2
        };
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
    fn application_adapter_activity_accepts_fixtures_and_refuses_wrong_scope_without_retargeting() {
        use crate::application::{fixture::FakeApplication, Query, Snapshot, Target, Value};
        let session = Session {
            id: "fixture".into(),
            workflow: "review".into(),
            goal: "Inspect".into(),
            active_branch: "branch-a".into(),
            current_step: "review".into(),
            status: "running".into(),
        };
        let target = Target::from(&session);
        let fake = FakeApplication::default();
        let attempts = vec![crate::store::AttemptInfo {
            id: "attempt".into(),
            step: "review".into(),
            definition_event: 1,
            start_event: 2,
            end_event: None,
            status: "running".into(),
        }];
        fake.responses.borrow_mut().push_back(Ok(Snapshot {
            target: target.clone(),
            revision: (3, 4),
            value: Value::Attempts(attempts),
        }));
        let history = vec![(2, "review".into(), "step.started".into(), String::new())];
        let mut app = App::new(Some(&session.id));
        app.load_progress(&fake, &session, &history).unwrap();
        assert_eq!(app.progress.groups[0].attempt.as_deref(), Some("attempt"));
        assert_eq!(fake.queries.borrow()[0], (target.clone(), Query::Attempts));
        fake.responses.borrow_mut().push_back(Ok(Snapshot {
            target: Target {
                branch: "branch-b".into(),
                ..target.clone()
            },
            revision: (3, 5),
            value: Value::Attempts(vec![]),
        }));
        assert!(app.load_progress(&fake, &session, &history).is_err());
        assert_eq!(app.progress.groups[0].attempt.as_deref(), Some("attempt"));
        fake.responses.borrow_mut().push_back(Ok(Snapshot {
            target: target.clone(),
            revision: (3, 6),
            value: Value::Reviewers(None),
        }));
        assert!(app.load_progress(&fake, &session, &history).is_err());
        fake.responses
            .borrow_mut()
            .push_back(Err("fixture backend unavailable".into()));
        assert!(app
            .load_progress(&fake, &session, &history)
            .unwrap_err()
            .to_string()
            .contains("unavailable"));
        assert!(fake.commands.borrow().is_empty());
    }

    #[test]
    fn query_snapshots_group_and_navigate_agents_without_a_database() {
        let mut session = Session {
            id: "fixture-session".into(),
            workflow: "review".into(),
            goal: "Inspect changes".into(),
            active_branch: "fixture-branch".into(),
            current_step: "review".into(),
            status: "running".into(),
        };
        let attempt = crate::store::AttemptInfo {
            id: "attempt-1".into(),
            step: "review".into(),
            definition_event: 1,
            start_event: 2,
            end_event: None,
            status: "running".into(),
        };
        let history: Vec<_> = [
            (2,"step.started",""),
            (3,"parallel.child-started",r#"{"job":"correctness","source":{"step":"inspect"}}"#),
            (4,"parallel.child-started",r#"{"job":"safety","source":{"step":"inspect"}}"#),
            (5,"parallel.child-question",r#"{"job":"correctness","question":{"text":"Which behavior should change?"}}"#),
            (6,"parallel.child-tool-requested",r#"{"job":"safety","child_step":"inspect"}"#),
            (7,"parallel.child-turn",r#"{"job":"safety","validation_error":"invalid action","result":"No tool attempted"}"#),
        ].into_iter().map(|(id,kind,data)|(id,"review".into(),kind.into(),data.into())).collect();
        let mut app = App::new(Some(&session.id));
        app.rebuild_progress(&session, std::slice::from_ref(&attempt), &history);
        let correctness = app
            .progress
            .groups
            .iter()
            .find(|g| g.child.as_deref() == Some("correctness"))
            .unwrap();
        assert_eq!(correctness.state, "Needs your answer");
        assert_eq!(correctness.attempt.as_deref(), Some("attempt-1"));
        let selected = correctness.id;
        let safety = app
            .progress
            .groups
            .iter()
            .find(|g| g.child.as_deref() == Some("safety"))
            .unwrap();
        assert_eq!(
            (safety.calls, safety.protocol_errors, safety.tool_failures),
            (1, 1, 0)
        );
        app.progress.index = app
            .progress
            .rows()
            .iter()
            .position(|(i, event)| app.progress.groups[*i].id == selected && event.is_none())
            .unwrap();
        app.drill_progress();
        assert_eq!(app.progress.zoom.last(), Some(&selected));
        app.rebuild_progress(&session, std::slice::from_ref(&attempt), &history);
        assert_eq!(app.progress.zoom.last(), Some(&selected));
        session.active_branch = "another-branch".into();
        app.rebuild_progress(&session, &[], &[]);
        assert!(app.progress.zoom.is_empty());
        assert!(app.progress.groups.is_empty());
    }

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
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        assert!(app.grouped_activity());
        assert_eq!(
            app.progress
                .groups
                .iter()
                .find(|g| g.title == "a agent · inspect")
                .unwrap()
                .state,
            "Needs your answer"
        );
        assert_eq!(
            app.progress
                .groups
                .iter()
                .find(|g| g.title == "b agent · inspect")
                .unwrap()
                .calls,
            1
        );
        assert!(app
            .progress
            .groups
            .iter()
            .any(|g| g.title == "b agent · report"));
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
            .find(|g| g.title == "a agent · inspect")
            .unwrap()
            .id;
        app.progress.expanded.insert(group);
        app.progress.index = app
            .progress
            .rows()
            .iter()
            .position(|(i, event)| app.progress.groups[*i].id == group && event.is_some())
            .unwrap();
        app.progress_open(&crate::application::LiveApplication::new(&store))
            .unwrap();
        assert!(!app.progress.inspect_group);
        assert_eq!(app.event().unwrap().kind, "parallel.child-started");
        assert_eq!(store.history(&session).unwrap(), before);
        app.partial_history = true;
        assert!(!app.grouped_activity());
    }
}

#[cfg(test)]
mod read_model_tests {
    use super::*;
    #[test]
    fn application_reads_frontend_catalog_history_and_questions_need_no_database() {
        use crate::application::{
            fixture::FakeApplication, ChildTarget, HistoryView, Query, ReviewerSummary, Reviewers,
            SessionCatalog, Snapshot, Target, Value,
        };
        let session = Session {
            id: "fixture".into(),
            workflow: "review".into(),
            goal: "Review".into(),
            active_branch: "branch".into(),
            current_step: "review".into(),
            status: "blocked".into(),
        };
        let target = Target::from(&session);
        let fake = FakeApplication::default();
        let mut app = App::new(Some(&session.id));
        fake.catalogs.borrow_mut().push_back(Ok(SessionCatalog {
            sessions: vec![session.clone()],
            activity: Default::default(),
        }));
        app.load_session_catalog(&fake);
        assert_eq!(app.sessions[0].id, session.id);
        let jobs = ["correctness", "safety"]
            .into_iter()
            .map(|job| ReviewerSummary {
                target: ChildTarget {
                    checkpoint: "captured-checkpoint".into(),
                    job: job.into(),
                    attempt: Some("attempt".into()),
                    question: Some(crate::child_agent::Question {
                        id: format!("question-{job}"),
                        text: format!("Evidence for {job}?"),
                    }),
                },
                status: crate::reviewer_state::ReviewerState {
                    status: crate::reviewer_state::ReviewerStatus::WaitingReply,
                    queued_guidance: 0,
                },
                report_saved: false,
                needs_input: false,
                error: None,
            })
            .collect();
        let reviewers = Reviewers {
            current: true,
            jobs,
        };
        fake.responses.borrow_mut().push_back(Ok(Snapshot {
            target: target.clone(),
            revision: (1, 1),
            value: Value::Reviewers(Some(reviewers.clone())),
        }));
        app.composer = "draft stays literal".into();
        app.refresh_question_notifications(
            &fake,
            &session,
            (session.id.clone(), session.active_branch.clone(), (1, 1)),
        );
        assert_eq!(app.questions.pending.len(), 2);
        assert!(app
            .questions
            .announcement
            .as_ref()
            .unwrap()
            .contains("needs your answer"));
        assert_eq!(
            app.questions.pending[1].question.as_ref().unwrap().id,
            "question-safety"
        );
        fake.responses.borrow_mut().push_back(Ok(Snapshot {
            target: target.clone(),
            revision: (1, 1),
            value: Value::History(HistoryView::Preview {
                events: vec![(
                    1,
                    "review".into(),
                    "user.message".into(),
                    "bounded preview".into(),
                )],
                reason: "history limit".into(),
            }),
        }));
        assert!(matches!(
            App::read_history(&fake, &session).unwrap(),
            HistoryView::Preview { .. }
        ));
        fake.responses
            .borrow_mut()
            .push_back(Err("question reader unavailable".into()));
        app.refresh_question_notifications(
            &fake,
            &session,
            (session.id.clone(), session.active_branch.clone(), (1, 2)),
        );
        assert!(app.questions.pending.is_empty());
        assert!(app.questions.error.is_some());
        fake.pending_pages
            .borrow_mut()
            .push_back(Ok(crate::application::PendingPage {
                rows: reviewers
                    .jobs
                    .iter()
                    .map(|job| {
                        let question = job.target.question.as_ref().unwrap();
                        crate::application::PendingInteraction {
                            id: question.id.clone(),
                            session: session.id.clone(),
                            branch: session.active_branch.clone(),
                            title: format!("{} agent", job.target.job),
                            body: question.text.clone(),
                            target: crate::application::PendingTarget::Question {
                                child: job.target.job.clone(),
                                attempt: job.target.attempt.clone(),
                                question: question.id.clone(),
                            },
                        }
                    })
                    .collect(),
                next: None,
                revision: fake.generation.get(),
                scanned: 1,
                incomplete: false,
                covers_scope: true,
            }));
        app.load_inbox(&fake, true).unwrap();
        assert_eq!(app.inbox.pending_count(), 2);
        for (width, height) in [(56, 18), (120, 32)] {
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
            terminal
                .draw(|frame| crate::tui::inbox::draw(frame, &app, frame.area()))
                .unwrap();
            let rendered = terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>();
            assert!(rendered.contains("correctness"));
            assert!(rendered.contains("safety"));
        }

        assert!(app.inbox.rows.iter().any(|row|matches!(&row.target,crate::tui::inbox::Target::Question {child,attempt,question} if child=="safety" && attempt.as_deref()==Some("attempt") && question=="question-safety")));
        fake.pending_pages
            .borrow_mut()
            .push_back(Ok(crate::application::PendingPage {
                rows: vec![crate::application::PendingInteraction {
                    id: "unavailable".into(),
                    session: session.id.clone(),
                    branch: session.active_branch.clone(),
                    title: "Requests unavailable".into(),
                    body: "incomplete request evidence".into(),
                    target: crate::application::PendingTarget::Unavailable,
                }],
                next: None,
                revision: fake.generation.get(),
                scanned: 1,
                incomplete: true,
                covers_scope: true,
            }));
        app.load_inbox(&fake, true).unwrap();
        assert!(app.inbox.availability_unknown());
        assert_eq!(app.inbox.pending_count(), 0);
        assert_eq!(app.composer, "draft stays literal");
        assert!(fake.commands.borrow().is_empty());
        assert!(fake
            .queries
            .borrow()
            .iter()
            .any(|(_, query)| *query == Query::History));
        fake.catalogs
            .borrow_mut()
            .push_back(Err("catalog unavailable".into()));
        app.load_session_catalog(&fake);
        assert!(app.sessions.is_empty());
        assert!(app.navigation.error.is_some());
    }
}
