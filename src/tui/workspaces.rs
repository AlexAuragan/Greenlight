//! Frozen workspace/file review. Mutations run through the same guarded backend
//! as the CLI; confirmation never replaces the captured identity/head with latest.
use super::*;
use ratatui::layout::Rect;
use std::collections::BTreeSet;

pub(super) struct Row {
    pub id: String,
    pub child: String,
    pub step: String,
    pub created: String,
    pub bound: bool,
    pub unavailable: Option<String>,
    pub discarded: bool,
    pub bind: bool,
    pub continuation: Option<String>,
}
#[derive(Clone)]
pub(super) struct PrepareTarget {
    pub child: String,
    pub checkpoint: String,
}
pub(super) struct Pending {
    session: String,
    branch: String,
    pub text: String,
    pub work: tui_actions::WorkspaceWork,
    pub conflicts: bool,
    pub choose: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reader {
    Diff,
    Status,
}
#[derive(Default)]
pub(super) struct Workspaces {
    pub scope: Option<(String, String)>,
    pub rows: Vec<Row>,
    pub index: usize,
    pub file: usize,
    pub review: Option<crate::child_import::Review>,
    pub selected: BTreeSet<String>,
    pub reader: Option<Reader>,
    pub error: Option<String>,
    pub pending: Option<Pending>,
    pub prepare: Option<PrepareTarget>,
    pub dirty: bool,
    pub prefer: Option<String>,
    pub revision: u64,
}
impl Workspaces {
    pub fn row(&self) -> Option<&Row> {
        self.rows.get(self.index)
    }
    pub fn primary_actions(&self, busy: bool) -> Vec<shell::Action> {
        use shell::Action::*;
        let all = self.actions(busy);
        if self.pending.is_some() || all.len() <= 4 {
            return all;
        }
        let mut primary = Vec::new();
        if self.reader.is_some() {
            primary.push(WorkspaceBack);
            if all.contains(&ToggleWorkspaceFile) {
                primary.push(ToggleWorkspaceFile);
            }
            if all.contains(&ImportWorkspace) {
                primary.push(ImportWorkspace);
            }
        } else if self.review.is_some() {
            primary.extend(
                [OpenWorkspace, ToggleWorkspaceFile]
                    .into_iter()
                    .filter(|a| all.contains(a)),
            );
            primary.push(if all.contains(&ImportWorkspace) {
                ImportWorkspace
            } else {
                WorkspaceBack
            });
        } else {
            if all.contains(&OpenWorkspace) {
                primary.push(OpenWorkspace);
            }
            if let Some(action) = [BindWorkspace, ContinueWorkspace, PrepareWorkspace]
                .into_iter()
                .find(|a| all.contains(a))
            {
                primary.push(action);
            }
            primary.push(WorkspaceBack);
        }
        if busy && primary.len() < 3 {
            primary.push(Stop);
        }
        primary.push(More);
        primary
    }
    pub fn actions(&self, busy: bool) -> Vec<shell::Action> {
        use shell::Action::*;
        if let Some(pending) = &self.pending {
            let mut actions = vec![CancelWorkspace];
            if pending.conflicts {
                actions.push(ChooseWorkspace);
            }
            if !pending.conflicts || pending.choose {
                actions.push(ConfirmWorkspace);
            }
            actions.push(Help);
            return actions;
        }
        let mut actions = vec![WorkspaceBack];
        if self.reader.is_some() {
            actions.extend([Copy, Editor]);
            if self.reader == Some(Reader::Diff) {
                actions.push(ToggleWorkspaceFile);
            }
        } else if self.review.is_some() {
            if self.review.as_ref().is_some_and(|r| !r.files.is_empty()) {
                actions.extend([OpenWorkspace, ToggleWorkspaceFile]);
            }
        } else if self.row().is_some() {
            actions.push(OpenWorkspace);
        }
        if self.review.is_some() && !self.selected.is_empty() && !busy {
            actions.push(ImportWorkspace);
        }
        if !busy {
            if self.prepare.is_some() && self.review.is_none() {
                actions.push(PrepareWorkspace);
            }
            if let Some(row) = self.row() {
                if row.bind {
                    actions.push(BindWorkspace);
                }
                if row.continuation.is_some() {
                    actions.push(ContinueWorkspace);
                }
                if row.unavailable.is_none() && !row.discarded {
                    actions.push(DiscardWorkspace);
                }
            }
        }
        if self.row().is_some() {
            actions.push(WorkspaceStatus);
        }
        actions.push(RefreshWorkspaces);
        if busy {
            actions.push(Stop);
        }
        actions
    }
}
impl App {
    pub(super) fn reload_child_workspaces(&mut self, store: &Store) -> Result<()> {
        let s = self.session().cloned().context("No selected session")?;
        let scope = (s.id.clone(), s.active_branch.clone());
        let same = self.child_workspaces.scope.as_ref() == Some(&scope);
        let preferred = self.child_workspaces.prefer.take().or_else(|| {
            same.then(|| self.child_workspaces.row().map(|r| r.id.clone()))
                .flatten()
        });
        let prepare = if same {
            self.child_workspaces.prepare.clone()
        } else {
            None
        };
        let revision = self.child_workspaces.revision.wrapping_add(1);
        self.child_workspaces = Workspaces {
            scope: Some(scope),
            prepare,
            revision,
            ..Default::default()
        };
        let snapshot =
            crate::tui::reviewers::read(&crate::application::LiveApplication::new(store), &s)?;
        if self.child_workspaces.prepare.as_ref().is_some_and(|t| {
            snapshot
                .as_ref()
                .is_none_or(|snapshot| snapshot.checkpoint.id != t.checkpoint)
        }) {
            self.child_workspaces.prepare = None;
        }
        let history = store.history(&s)?;
        let mut seen = BTreeSet::new();
        for event in history
            .iter()
            .rev()
            .filter(|e| e.2 == "parallel.child-workspace-prepared")
        {
            let value: serde_json::Value = serde_json::from_str(&event.3)?;
            let Some(id) = value["id"].as_str() else {
                continue;
            };
            if !seen.insert(id.to_owned()) {
                continue;
            }
            use crate::application::{Application, LiveApplication, Query, Target, Value};
            let scope = Target::from(&s);
            let (_, model) = LiveApplication::new(store)
                .query(&scope, Query::EventLocation { event: event.0 })?
                .unpack(&scope)?;
            let Value::EventLocation(location) = model else {
                bail!("Unexpected application event snapshot");
            };
            if location.branch != s.active_branch {
                continue;
            }
            let timestamp = location.timestamp;
            let ordinal = history
                .iter()
                .filter(|prior| {
                    prior.0 <= event.0 && prior.2 == "parallel.child-workspace-prepared"
                })
                .filter_map(|prior| serde_json::from_str::<serde_json::Value>(&prior.3).ok())
                .filter(|prior| {
                    prior["child"] == value["child"] && prior["attempt"] == value["attempt"]
                })
                .count();
            let created = format!(
                "copy {ordinal} · {}Z",
                timestamp.get(5..19).unwrap_or(&timestamp)
            );
            let discarded = history.iter().any(|e| {
                e.2 == "parallel.child-workspace-discarded"
                    && serde_json::from_str::<serde_json::Value>(&e.3)
                        .ok()
                        .is_some_and(|v| v["id"] == id)
            });
            let accounted = history.iter().any(|e| {
                e.2 == "file.write-origin"
                    && serde_json::from_str::<serde_json::Value>(&e.3)
                        .ok()
                        .is_some_and(|v| v["origin"]["workspace"] == id)
            });
            if discarded && !accounted {
                continue;
            }
            let receipt = match crate::child_workspace::load(store, &s, id) {
                Ok(receipt) => receipt,
                Err(error) => {
                    self.child_workspaces.rows.push(Row {
                        id: id.into(),
                        child: value["child"].as_str().unwrap_or("Unknown child").into(),
                        step: event.1.clone(),
                        created,
                        bound: false,
                        bind: false,
                        continuation: None,
                        discarded,
                        unavailable: (!discarded).then(|| format!("{error:#}")),
                    });
                    continue;
                }
            };
            let bound = history.iter().any(|e| {
                e.2 == "parallel.child-workspace-bound"
                    && serde_json::from_str::<serde_json::Value>(&e.3)
                        .ok()
                        .is_some_and(|v| v["workspace"] == id)
            });
            let current = snapshot.as_ref().and_then(|snapshot| {
                snapshot
                    .jobs()
                    .iter()
                    .position(|job| job.id == receipt.child)
                    .map(|index| (snapshot, index))
            });
            let bind = current.is_some_and(|(snap, index)| {
                snap.can_continue(index)
                    && snap.checkpoint.id == receipt.checkpoint
                    && snap.jobs()[index]
                        .agent
                        .as_ref()
                        .is_some_and(|state| state.writer && state.workspace.is_none())
            });
            let continuation = current
                .filter(|(snap, index)| {
                    snap.can_continue(*index)
                        && snap.jobs()[*index]
                            .agent
                            .as_ref()
                            .and_then(|state| state.workspace.as_ref())
                            .is_some_and(|bound| bound == id)
                })
                .map(|(snap, _)| snap.checkpoint.id.clone());
            self.child_workspaces.rows.push(Row {
                id: id.into(),
                child: receipt.child,
                step: receipt.step,
                created,
                bound,
                unavailable: None,
                discarded: false,
                bind,
                continuation,
            });
        }
        if let Some(id) = preferred {
            self.child_workspaces.index = self
                .child_workspaces
                .rows
                .iter()
                .position(|row| row.id == id)
                .unwrap_or(0);
        }
        self.details.text.clear();
        self.detail_scroll = 0;
        self.shell.actions_focus = false;
        Ok(())
    }
    pub(super) fn workspace_back(&mut self, store: &Store) {
        let state = &mut self.child_workspaces;
        state.revision = state.revision.wrapping_add(1);
        self.detail_scroll = 0;
        if state.pending.take().is_some() {
            self.notice = "Workspace action cancelled; no files changed.".into();
        } else if state.reader.take().is_some() {
        } else if state.review.take().is_some() || state.error.take().is_some() {
            state.selected.clear();
        } else {
            self.back_run_details(store);
        }
    }
    pub(super) fn confirm_workspace(
        &mut self,
        application: &dyn crate::application::Application,
    ) -> Result<()> {
        let s = self.session().cloned().context("No selected session")?;
        if self.details.page != Some(details::Page::Workspaces)
            || self.child_workspaces.scope.as_ref()
                != Some(&(s.id.clone(), s.active_branch.clone()))
        {
            self.child_workspaces.pending = None;
            bail!("Workspace view scope changed; reopen before acting");
        }
        if self.runner.is_some() || self.too_small() {
            self.notice = "Wait for current work or enlarge the terminal before confirming.".into();
            return Ok(());
        }
        let pending = self
            .child_workspaces
            .pending
            .take()
            .context("No workspace confirmation")?;
        if pending.session != s.id || pending.branch != s.active_branch {
            bail!("Workspace confirmation scope changed; nothing was applied");
        }
        if pending.conflicts && !pending.choose {
            self.child_workspaces.pending = Some(pending);
            self.notice = "Choose this copy with [o] before confirming competing proposals.".into();
            return Ok(());
        }
        let mut work = pending.work.clone();
        if let tui_actions::WorkspaceWork::Import { choose, .. } = &mut work {
            *choose = pending.choose;
        }
        let command = crate::application::Command::Workspace {
            target: crate::application::Target {
                session: pending.session.clone(),
                branch: pending.branch.clone(),
            },
            work,
        };
        match application
            .submit(command)
            .and_then(crate::application::Submission::into_worker)
        {
            Ok(runner) => self.runner = Some(runner),
            Err(error) => {
                self.child_workspaces.pending = Some(pending);
                return Err(error);
            }
        }
        self.notice="Updating private workspace/selected files. Import writes commit per file; k stops before the next file.".into();
        Ok(())
    }

    pub(super) fn workspace_action(&mut self, action: shell::Action, store: &Store) -> Result<()> {
        use shell::Action::*;
        let s = self.session().cloned().context("No selected session")?;
        if self.details.page != Some(details::Page::Workspaces)
            || self.child_workspaces.scope.as_ref()
                != Some(&(s.id.clone(), s.active_branch.clone()))
        {
            self.child_workspaces.pending = None;
            bail!("Workspace view scope changed; reopen before acting");
        }
        self.child_workspaces.revision = self.child_workspaces.revision.wrapping_add(1);
        match action {
            RefreshWorkspaces => self.reload_child_workspaces(store)?,
            WorkspaceBack | CancelWorkspace => self.workspace_back(store),
            WorkspaceRow(index) => {
                if self.child_workspaces.review.is_some() {
                    if self
                        .child_workspaces
                        .review
                        .as_ref()
                        .is_some_and(|r| index < r.files.len())
                    {
                        self.child_workspaces.file = index;
                        self.workspace_action(OpenWorkspace, store)?;
                    }
                } else if index < self.child_workspaces.rows.len() {
                    self.child_workspaces.index = index;
                    self.workspace_action(OpenWorkspace, store)?;
                }
            }
            OpenWorkspace => {
                if let Some(review) = &self.child_workspaces.review {
                    if let Some(file) = review.files.get(self.child_workspaces.file) {
                        self.details.text = format!(
                            "Private proposal · {}\n{}\n\n{}",
                            super::safe_display(&file.path),
                            if file.imported {
                                "Already journaled; current live contents may differ."
                            } else {
                                "Captured diff; no import or measured validation implied."
                            },
                            file.diff
                        );
                        self.child_workspaces.reader = Some(Reader::Diff);
                    }
                } else {
                    let row = self
                        .child_workspaces
                        .row()
                        .context("No workspace selected")?;
                    if row.discarded {
                        self.details.text = crate::child_import::status(store, &s, &row.id)?;
                        self.child_workspaces.reader = Some(Reader::Status);
                        return Ok(());
                    }
                    if let Some(error) = &row.unavailable {
                        self.child_workspaces.error = Some(format!("Copy unavailable: {error}\nImport status remains available. No mutation is enabled for untrusted metadata."));
                        return Ok(());
                    }
                    match crate::child_import::review(store, &s, &row.id) {
                        Ok(review) => {
                            self.child_workspaces.review = Some(review);
                            self.child_workspaces.file = 0;
                            self.child_workspaces.selected.clear();
                            self.child_workspaces.error = None;
                        }
                        Err(error) => {
                            self.child_workspaces.error=Some(format!("Proposal review unavailable: {error:#}\n\nInspect status or refresh after the worker stops. Unbound copies must be bound before they can produce proposals."));
                        }
                    }
                }
                self.detail_scroll = 0;
            }
            ToggleWorkspaceFile => {
                let file = self
                    .child_workspaces
                    .review
                    .as_ref()
                    .and_then(|r| r.files.get(self.child_workspaces.file))
                    .context("No file selected")?;
                if file.imported {
                    bail!("This proposal already has a journaled import");
                }
                let path = file.path.clone();
                if !self.child_workspaces.selected.remove(&path) {
                    if self.child_workspaces.selected.len() >= 32 {
                        bail!("Select at most 32 files per import");
                    }
                    self.child_workspaces.selected.insert(path);
                }
            }
            WorkspaceStatus => {
                let row = self
                    .child_workspaces
                    .row()
                    .context("No workspace selected")?;
                self.details.text = crate::child_import::status(store, &s, &row.id)?;
                self.child_workspaces.reader = Some(Reader::Status);
                self.detail_scroll = 0;
            }
            ChooseWorkspace => {
                let pending = self
                    .child_workspaces
                    .pending
                    .as_mut()
                    .context("No workspace confirmation")?;
                if pending.conflicts {
                    pending.choose = !pending.choose;
                }
            }
            ConfirmWorkspace => {
                self.confirm_workspace(&crate::application::LiveApplication::new(store))?
            }
            ContinueWorkspace => {
                if self.runner.is_some() {
                    bail!("Wait for current work to stop");
                }
                let row = self
                    .child_workspaces
                    .row()
                    .context("No workspace selected")?;
                let checkpoint = row
                    .continuation
                    .clone()
                    .context("Child is no longer continuable")?;
                use crate::application::{Application, Command, LiveApplication, Target};
                self.runner = Some(
                    LiveApplication::new(store)
                        .submit(Command::ContinueReviewer {
                            target: Target::from(&s),
                            checkpoint,
                            job: row.child.clone(),
                        })?
                        .into_worker()?,
                );
                self.notice =
                    "Continuing the selected child against its bound private copy.".into();
            }
            PrepareWorkspace | BindWorkspace | ImportWorkspace | DiscardWorkspace => {
                if self.runner.is_some() {
                    bail!("Stop current work before changing a workspace");
                }
                let (work, text, conflicts) = match action {
                    PrepareWorkspace => {
                        let target = self
                            .child_workspaces
                            .prepare
                            .as_ref()
                            .context("Refresh reviewers and select an unbound writer first")?;
                        (tui_actions::WorkspaceWork::Prepare {child:target.child.clone(),checkpoint:target.checkpoint.clone()},format!("Prepare a private copy for {}?\n\nCopies permitted source only (bounded to 64 MiB). Settings, credentials, Git and generated dependencies are excluded. Live files are unchanged. Bind the copy separately to enable its declared writer.",target.child),false)
                    }
                    BindWorkspace => {
                        let row = self
                            .child_workspaces
                            .row()
                            .context("No workspace selected")?;
                        if !row.bind {
                            bail!("This copy cannot be bound to the current child; refresh first");
                        }
                        (tui_actions::WorkspaceWork::Bind {child:row.child.clone(),workspace:row.id.clone()},format!("Bind this private copy to {}?\n\nThe declared child can read/write its copy, subject to tool permissions. It cannot change live source or run commands. Continue is a separate action.",row.child),false)
                    }
                    ImportWorkspace => {
                        let row = self
                            .child_workspaces
                            .row()
                            .context("No workspace selected")?;
                        let review = self
                            .child_workspaces
                            .review
                            .as_ref()
                            .context("Open a confirmed proposal view first")?;
                        if self.child_workspaces.selected.is_empty() {
                            bail!("Select files to import first");
                        }
                        let files: Vec<_> =
                            self.child_workspaces.selected.iter().cloned().collect();
                        let peers: Vec<_> = review
                            .files
                            .iter()
                            .filter(|f| files.contains(&f.path) && !f.peers.is_empty())
                            .map(|f| {
                                format!(
                                    "{}: {}",
                                    f.path,
                                    f.peers
                                        .iter()
                                        .map(|peer| peer.child.as_str())
                                        .collect::<Vec<_>>()
                                        .join(", ")
                                )
                            })
                            .collect();
                        let text=format!("Import {} selected file(s) into the live project?\n\n{}\n\n{}\n\nUnrelated live edits are preserved. Changed live preimages or proposal heads refuse import. Files commit independently; earlier successes remain if a later file fails. Review Edits and rerun checks afterward.",files.len(),files.join("\n"),if peers.is_empty(){"No competing proposals in the captured selection.".into()}else{format!("Competing proposals:\n{}\n\n[o] explicitly chooses this copy for those paths.",peers.join("\n"))});
                        (
                            tui_actions::WorkspaceWork::Import {
                                workspace: row.id.clone(),
                                head: review.head.clone(),
                                files,
                                choose: false,
                            },
                            text,
                            !peers.is_empty(),
                        )
                    }
                    DiscardWorkspace => {
                        let row = self
                            .child_workspaces
                            .row()
                            .context("No workspace selected")?;
                        let stamp = crate::child_workspace::copy_stamp(store, &s, &row.id)?;
                        (tui_actions::WorkspaceWork::Discard {workspace:row.id.clone(),stamp},format!("Discard the private copy for {}?\n\nThis removes its private files, including manual edits. Imported live files and recorded history remain. A changed copy or active worker refuses discard.",row.child),false)
                    }
                    _ => unreachable!(),
                };
                self.child_workspaces.pending = Some(Pending {
                    session: s.id,
                    branch: s.active_branch,
                    text: super::safe_display(&text),
                    work,
                    conflicts,
                    choose: false,
                });
                self.detail_scroll = 0;
            }
            _ => {}
        }
        Ok(())
    }
}

pub(super) fn draw(frame: &mut Frame, app: &App, area: Rect) {
    let state = &app.child_workspaces;
    if let Some(pending) = &state.pending {
        let popup = Rect::new(
            area.x + area.width / 20,
            area.y + area.height / 12,
            area.width.saturating_sub(area.width / 10),
            area.height.saturating_sub(area.height / 6),
        );
        frame.render_widget(ratatui::widgets::Clear, popup);
        let text = format!(
            "{}\n\n{}\n[y] Confirm · [n]/Esc cancel · Enter does not apply changes.",
            pending.text,
            if pending.conflicts {
                if pending.choose {
                    "Choice: use this copy for competing paths."
                } else {
                    "Choose this copy with [o] before confirming conflicts."
                }
            } else {
                ""
            }
        );
        reader::draw_document(
            frame,
            app,
            reader::Document {
                tag: format!("workspace-confirm:{}", state.revision),
                source: &text,
                markdown: false,
                headers: vec![],
            },
            border(" Workspace action · explicit confirmation ", true)
                .style(Style::default().bg(theme::PANEL).fg(theme::ATTENTION)),
            popup,
        );
        return;
    }
    if state.reader.is_some() {
        reader::draw_diff_document(
            frame,
            app,
            reader::Document {
                tag: format!("workspace-reader:{}", state.revision),
                source: &app.details.text,
                markdown: false,
                headers: vec![],
            },
            border(
                if state.reader == Some(Reader::Status) {
                    " Import status · captured native intents "
                } else {
                    " Private diff · captured proposal "
                },
                true,
            ),
            area,
        );
        return;
    }
    let sections = Layout::vertical([Constraint::Length(3), Constraint::Min(1)]).split(area);
    let title = if let Some(row) = state.row().filter(|_| state.review.is_some()) {
        format!("Private proposals · {} · {} selected\nSpace selects · Enter reads diff · R refreshes and clears selection",row.child,state.selected.len())
    } else {
        format!(
            "Private workspaces{}\nSelect a copy · Enter reviews proposals · R refreshes",
            state
                .prepare
                .as_ref()
                .map(|t| format!(" · prepare for {}", t.child))
                .unwrap_or_default()
        )
    };
    frame.render_widget(
        Paragraph::new(title).style(Style::default().fg(theme::MUTED)),
        sections[0],
    );
    if let Some(error) = &state.error {
        frame.render_widget(
            Paragraph::new(super::safe_display(error))
                .wrap(Wrap { trim: false })
                .style(Style::default().fg(theme::ATTENTION)),
            sections[1],
        );
        return;
    }
    let (items, index): (Vec<_>, usize) = if let Some(review) = &state.review {
        (
            review
                .files
                .iter()
                .map(|file| {
                    let label = if file.imported {
                        "Imported"
                    } else if file.peers.is_empty() {
                        "Uncontested"
                    } else {
                        "Competing proposals"
                    };
                    ListItem::new(Line::from(vec![
                        Span::styled(
                            if state.selected.contains(&file.path) {
                                "[x] "
                            } else {
                                "[ ] "
                            },
                            Style::default().fg(theme::USER),
                        ),
                        Span::raw(super::safe_display(&file.path)),
                        Span::styled(
                            format!(" · {label}"),
                            Style::default().fg(if file.imported {
                                theme::GOOD
                            } else if file.peers.is_empty() {
                                theme::MUTED
                            } else {
                                theme::ATTENTION
                            }),
                        ),
                    ]))
                })
                .collect(),
            state.file,
        )
    } else {
        (
            state
                .rows
                .iter()
                .map(|row| {
                    ListItem::new(Line::from(vec![
                        Span::raw(super::safe_display(&format!(
                            "{} · {} · {}",
                            row.child, row.step, row.created
                        ))),
                        Span::styled(
                            if row.discarded {
                                " · Discarded; import history"
                            } else if row.unavailable.is_some() {
                                " · Unavailable; inspect status"
                            } else if row.bound {
                                " · Bound copy"
                            } else {
                                " · Prepared; not bound"
                            },
                            Style::default().fg(if row.discarded {
                                theme::MUTED
                            } else if row.unavailable.is_some() {
                                theme::ERROR
                            } else if row.bound {
                                theme::TEXT
                            } else {
                                theme::ATTENTION
                            }),
                        ),
                    ]))
                })
                .collect(),
            state.index,
        )
    };
    if items.is_empty() {
        let text = if state.review.is_some() {
            "No proposed edits yet. Continue the child to generate private proposals."
        } else if state.prepare.is_some() {
            "No private copies yet. Prepare a copy for the selected writer, then bind it."
        } else {
            "No private copies. Open Reviewers, select an unbound writer and choose Workspaces."
        };
        frame.render_widget(
            Paragraph::new(text)
                .wrap(Wrap { trim: false })
                .style(Style::default().fg(theme::MUTED)),
            sections[1],
        );
        return;
    }
    let len = items.len();
    let mut list = ListState::default().with_selected(Some(index));
    frame.render_stateful_widget(
        List::new(items).highlight_symbol("› ").highlight_style(
            Style::default()
                .fg(theme::FOCUS)
                .bg(theme::PANEL)
                .add_modifier(Modifier::BOLD),
        ),
        sections[1],
        &mut list,
    );
    for (line, index) in (list.offset()..len)
        .take(sections[1].height as usize)
        .enumerate()
    {
        app.shell.hit(
            Rect::new(
                sections[1].x,
                sections[1].y + line as u16,
                sections[1].width,
                1,
            ),
            shell::Action::WorkspaceRow(index),
        );
    }
}

#[cfg(test)]
#[path = "workspaces_tests.rs"]
mod tests;
