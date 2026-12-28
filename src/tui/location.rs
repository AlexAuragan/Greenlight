//! Screen identity and return destinations, independent of execution state.
use super::*;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Tab {
    #[default]
    Activity,
    Artifacts,
    Edits,
    Inbox,
}
impl From<View> for Tab {
    fn from(view: View) -> Self {
        match view {
            View::Conversation => Self::Activity,
            View::Artifacts => Self::Artifacts,
            View::Edits => Self::Edits,
        }
    }
}
#[derive(Default)]
pub(super) struct Location {
    pub tab: Tab,
    pub chat_return: Option<(Tab, Option<details::Page>, Option<String>)>,
}
impl App {
    pub(super) fn set_content_view(&mut self, view: View) {
        self.view = view;
        if self.location.tab != Tab::Inbox {
            self.location.tab = view.into();
        }
    }
    pub(super) fn screen_context(&self) -> (String, String, String) {
        let tab = format!("{:?}", self.location.tab);
        if self.shell.sessions {
            return (
                "Sessions / Choose a workflow".into(),
                "Browse sessions without starting or resuming work".into(),
                "Enter opens the selected session · n creates one · Esc returns".into(),
            );
        }
        if self.compose.code.is_some() {
            return (
                format!("{tab} / Copy code"),
                "Select exact code or command text · nothing is executed".into(),
                "Arrows choose · Enter copies · Esc returns to the conversation".into(),
            );
        }
        if self.new_session.is_some() {
            return (
                "New workflow".into(),
                "Choose a workflow and describe its goal".into(),
                "Enter continues · Esc cancels without starting work".into(),
            );
        }
        if self.composer_active() && self.conversing_with_child() {
            let target = &self.compose.reviewer_targets[&self.compose.scope];
            return (
                format!("{tab} / {} agent / Conversation", safe_display(&target.job)),
                self.compose.chat_state.clone(),
                if target.question.is_some() {
                    "Answer this agent's question · Enter sends · Esc returns without sending"
                        .into()
                } else {
                    "Type guidance for this agent · Enter saves it · Esc returns without sending"
                        .into()
                },
            );
        }
        if self.composer_active() {
            let recipient = match self.compose.mode {
                compose::Mode::Step => "Workflow step",
                compose::Mode::Manager => "Manager",
                compose::Mode::Conversation => "Manager / workflow",
                compose::Mode::Command => "Commands",
                compose::Mode::Reviewer => "Selected agent",
            };
            return (
                format!("{tab} / Message / {recipient}"),
                "Your draft · closing preserves unsent text".into(),
                "Enter sends · Alt+Enter adds a line · Esc returns".into(),
            );
        }
        if self.details.page == Some(details::Page::Reviewers) {
            if let Some(snapshot) = &self.details.reviewers {
                return (format!("{tab} / {} / Agents",snapshot.checkpoint.step),format!("{} agents created by this stage · {}",snapshot.jobs().len(),if snapshot.current {"reports are model-authored advice"} else {"archived group · read-only"}),"Enter chats with the selected agent · Right inspects its activity · More opens reports".into());
            }
        }
        if self
            .context_detail
            .as_ref()
            .is_some_and(|text| text.starts_with("Conversation details ·"))
        {
            return (
                format!("{tab} / Conversation details"),
                "Captured model inputs, returned outputs and host feedback · read-only".into(),
                "Scroll and copy the original evidence · Esc returns to the preserved conversation"
                    .into(),
            );
        }
        if self.context_detail.is_some() || self.diagnostic.is_some() {
            return (
                format!("{tab} / Evidence"),
                "Recorded diagnostic for this workflow".into(),
                "Inspect or copy the evidence · Esc returns".into(),
            );
        }
        if self.details.page.is_none()
            && self.view == View::Conversation
            && !self.result_open
            && self.grouped_activity()
        {
            if let Some((group, _)) = self.progress.selected() {
                let children = self
                    .progress
                    .groups
                    .iter()
                    .filter(|g| g.parent == Some(group.id))
                    .filter_map(|g| g.child.as_deref())
                    .collect::<std::collections::BTreeSet<_>>();
                if group.child.is_none() && !children.is_empty() && self.progress.zoom.is_empty() {
                    return (
                        format!("Activity / Stage {}", group.title),
                        format!(
                            "{} agents created by this stage · {}",
                            children.len(),
                            group.state
                        ),
                        "Select an agent · Enter opens its chat · Right opens activity cards"
                            .into(),
                    );
                }
                return (
                    format!(
                        "Activity / {}{}",
                        group.title,
                        if self.progress.zoom.is_empty() {
                            ""
                        } else {
                            " / Records"
                        }
                    ),
                    format!(
                        "{} · {} tool requests · {} returned · {} failed · {} format errors",
                        group.state,
                        group.calls,
                        group.tool_results,
                        group.tool_failures,
                        group.protocol_errors
                    ),
                    if self.progress.zoom.is_empty() {
                        "Enter chats with the agent · Right opens activity cards · Space expands records".into()
                    } else {
                        "Enter opens the selected record · Left goes up one level".into()
                    },
                );
            }
        }
        if self.details.page.is_none()
            && self.location.tab == Tab::Artifacts
            && self.artifact_browser.is_none()
            && !self.inspector_open
        {
            return (
                format!("Artifacts · {} saved", self.artifacts.len()),
                "Documents written by agents · reports are model-authored".into(),
                "Enter reads the selected document · v opens versions".into(),
            );
        }
        let (screen, scope, action) = match self.details.page {
            Some(details::Page::Inbox) => ("Requests", if self.inbox.project { "Project requests · paged session inventory" } else { "Requests waiting for you · this session" }, "Enter opens the selected conversation or decision · Esc returns"),
            Some(details::Page::Reviewers) => ("Agents", "Agents created by the current workflow stage", "Enter chats with the selected agent · Right inspects its activity"),
            Some(details::Page::ReviewerReport) => ("Agent report", "Selected agent's saved result or diagnostic", "Enter opens its conversation · Esc returns to agents"),
            Some(details::Page::ChildConversation) => ("Agent transcript", "Exact saved conversation · technical evidence", "Read-only · Esc returns"),
            Some(page) => return (format!("{tab} / {page:?}"), "Selected workflow · recorded details".into(), "Esc returns to the previous screen".into()),
            None if self.result_open && self.view == View::Conversation => ("Overview", "Workflow result and recorded evidence", "Read the final report or review edits · completion alone is not validation"),
            None if self.location.tab == Tab::Artifacts => (if self.artifact_browser.is_some() || self.inspector_open { "Document" } else { "Documents" }, "Model-authored reports saved by this workflow", "Enter reads the selected document · Esc returns"),
            None if self.location.tab == Tab::Edits => ("Code changes", "Recorded native edits · manual and shell edits may be outside this journal", "Select a file to review its diff · revert requires an explicit confirmation"),
            None if !self.progress.zoom.is_empty() => ("Agent activity", "Messages, tools and responses from the selected recorded stage", "Enter chats with the agent or inspects a record · Left goes up one level"),
            None => ("Workflow activity", "Workflow stages and the agents working within them", "Enter opens an agent's chat · Right drills into its activity · Space expands records"),
        };
        (format!("{tab} / {screen}"), scope.into(), action.into())
    }
}

pub(super) fn draw_banner(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let (title, scope, action) = app.screen_context();
    if area.height == 1 {
        frame.render_widget(
            Paragraph::new(view::fit(&title, area.width as usize)).style(
                Style::default()
                    .fg(theme::TEXT)
                    .add_modifier(Modifier::BOLD),
            ),
            area,
        );
        return;
    }
    let block = Block::bordered()
        .border_type(ratatui::widgets::BorderType::Rounded)
        .border_style(Style::default().fg(theme::BORDER))
        .title(Line::styled(
            format!(" {} ", inline_display(&title)),
            Style::default()
                .fg(theme::TEXT)
                .add_modifier(Modifier::BOLD),
        ));
    frame.render_widget(
        Paragraph::new(vec![
            Line::styled(
                view::fit(&scope, area.width.saturating_sub(2) as usize),
                Style::default().fg(theme::TEXT),
            ),
            Line::styled(
                view::fit(&action, area.width.saturating_sub(2) as usize),
                Style::default().fg(theme::MUTED),
            ),
        ])
        .block(block),
        area,
    );
}

pub(super) fn banner_height(height: u16) -> u16 {
    if height < 18 {
        1
    } else if height < 28 {
        3
    } else {
        4
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn paused_agents() -> (tempfile::TempDir, Store, Session, App) {
        let (root, store, s, mut app, _received, owner) = crate::tui::checkpoint::tests::fixture();
        let attempt = store.active_attempt(&s, &s.current_step).unwrap().0;
        let jobs = ["correctness", "safety"].into_iter().map(|id| crate::parallel_review::Job {
                    provider_profile: None,
            id: id.into(), output: format!("{id}.md"), model: "local-test".into(), report: None,
            messages: vec![serde_json::json!({"role":"system","content":"SYSTEM PROMPT STAYS OUT OF CHAT"})],
            agent: Some(crate::child_agent::State::default()),
        }).collect();
        for child in ["correctness", "safety"] {
            store
                .event(
                    &s,
                    Some(&s.current_step),
                    "parallel.child-started",
                    &serde_json::json!({"job":child,"source":{"step":"collect--gather"}})
                        .to_string(),
                )
                .unwrap();
            for i in 0..if child == "correctness" { 6 } else { 1 } {
                for (kind, body) in [
                    (
                        "parallel.child-response",
                        serde_json::json!({"job":child,"response":format!("BROKEN_RESPONSE_{i}")}),
                    ),
                    (
                        "parallel.child-tool-requested",
                        serde_json::json!({"job":child,"child_step":"collect--gather","action":{"action":"tool","tool":"read","path":"README.md"}}),
                    ),
                    (
                        "parallel.child-turn",
                        serde_json::json!({"job":child,"result":if i==0 {"read failed: file missing"} else {"read returned:\nfile body"}}),
                    ),
                    (
                        "parallel.child-turn",
                        serde_json::json!({"job":child,"validation_error":format!("unknown action in RESPONSE_{i}"),"result":"Invalid YAML action (protocol format error)"}),
                    ),
                ] {
                    store
                        .event(&s, Some(&s.current_step), kind, &body.to_string())
                        .unwrap();
                }
            }
            store.event(&s,Some(&s.current_step),"parallel.review-paused",&serde_json::json!({"job":child,"error":"Action-format recovery paused. No rejected action was executed."}).to_string()).unwrap();
        }
        let cp = crate::continuation::Checkpoint {
            schema_version: 9,
            id: "paused-agents".into(),
            session: s.id.clone(),
            branch: s.active_branch.clone(),
            step: s.current_step.clone(),
            attempt: Some(attempt),
            purpose: crate::parallel_review::PURPOSE.into(),
            model: "local-test".into(),
            messages: vec![],
            interaction: None,
            frame: crate::continuation::Frame::ParallelReview {
                baseline: "synthetic".into(),
                jobs,
            },
            checks: vec![],
            fingerprint: "synthetic".into(),
            cooldown_until: None,
        };
        store.save_continuation(&s, &cp).unwrap();
        store.finish_execution(&s.id, &owner, None).unwrap();
        drop(owner);
        let mut s = store.session(&s.id).unwrap();
        s.status = "blocked".into();
        store.save(&s).unwrap();
        app.approval = None;
        app.runner = None;
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        app.clear_diagnostic();
        app.blocker_card = false;
        app.focus = Focus::Events;
        (root, store, s, app)
    }
    fn key(app: &mut App, store: &Store, root: &Path, code: KeyCode) {
        assert!(!app
            .on_key(
                KeyEvent::new(code, KeyModifiers::NONE),
                root,
                &crate::application::LiveApplication::new(store)
            )
            .unwrap());
    }
    #[test]
    fn paused_inbox_enters_agent_chat_and_escape_returns_to_requests_with_draft() {
        let (root, store, s, mut app) = paused_agents();
        let before = store.history(&s).unwrap();
        app.activate(
            shell::Action::Reviewers,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        for (w, h) in [(80, 24), (120, 40), (40, 14)] {
            crate::tui::presentation_tests::screen(&mut app, w, h, "polish-agents-list");
        }
        assert!(!app.footer_actions().contains(&shell::Action::GuideReviewer));
        app.activate(
            shell::Action::InspectAgent,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        for (w, h) in [(80, 24), (120, 40), (40, 14)] {
            crate::tui::presentation_tests::screen(&mut app, w, h, "polish-agent-status");
        }
        app.details.close();
        app.activate(
            shell::Action::Inbox,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert_eq!(app.location.tab, Tab::Inbox);
        assert_eq!(app.inbox.pending_count(), 2);
        app.inbox.selected = app
            .inbox
            .rows
            .iter()
            .find(|r| r.title.contains("correctness"))
            .map(|r| r.id.clone());
        let selected = app.inbox.selected.clone();
        for (w, h) in [(80, 24), (120, 40), (40, 14)] {
            crate::tui::presentation_tests::screen(&mut app, w, h, "polish-inbox-paused-agents");
        }
        key(&mut app, &store, root.path(), KeyCode::Enter);
        assert!(app.composer_active() && app.conversing_with_child());
        assert_eq!(
            app.detail_scroll,
            u16::MAX,
            "show the latest pause reason on opening"
        );
        assert!(
            !app.replying_to_child(),
            "a protocol pause must not invent a question"
        );
        assert!(app
            .screen_context()
            .0
            .contains("Inbox / correctness agent / Conversation"));
        let chat = &app.compose.chat.as_ref().unwrap().1;
        assert!(chat.contains("Response format error"));
        assert!(chat.contains("BROKEN_RESPONSE"));
        assert!(!chat.contains("SYSTEM PROMPT STAYS OUT OF CHAT"));
        app.composer = "Please inspect the actual error; do not retry yet.".into();
        for (w, h) in [(80, 24), (120, 40), (40, 14)] {
            let buffer =
                crate::tui::presentation_tests::screen(&mut app, w, h, "polish-paused-agent-chat");
            if w == 80 {
                assert!(buffer
                    .content
                    .iter()
                    .map(|cell| cell.symbol())
                    .collect::<String>()
                    .contains("Agent paused"));
                assert!(buffer
                    .content
                    .iter()
                    .map(|cell| cell.symbol())
                    .collect::<String>()
                    .contains("Conversation details"));
            }
        }
        let chat_scroll = app.detail_scroll;
        assert!(app
            .footer_actions()
            .contains(&shell::Action::ConversationDetails));
        app.activate(
            shell::Action::ConversationDetails,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert!(app
            .context_detail
            .as_ref()
            .unwrap()
            .contains("SYSTEM PROMPT STAYS OUT OF CHAT"));
        assert!(
            app.context_detail.as_ref().unwrap().contains("Response")
                || app.context_detail.as_ref().unwrap().contains("response")
        );
        assert!(app.screen_context().0.contains("Conversation details"));
        for (w, h) in [(80, 24), (120, 40), (40, 14)] {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            loop {
                let buffer = crate::tui::presentation_tests::screen(
                    &mut app,
                    w,
                    h,
                    "conversation-details-reader",
                );
                let text = buffer
                    .content
                    .iter()
                    .map(|cell| cell.symbol())
                    .collect::<String>();
                if !text.contains("Preparing document preview") {
                    assert!(!text.contains("Document preview unavailable"));
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "conversation evidence reader did not finish"
                );
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        key(&mut app, &store, root.path(), KeyCode::Esc);
        assert!(app.composer_active());
        assert_eq!(app.detail_scroll, chat_scroll);
        assert_eq!(
            app.composer,
            "Please inspect the actual error; do not retry yet."
        );
        key(&mut app, &store, root.path(), KeyCode::Esc);
        assert_eq!(app.details.page, Some(details::Page::Inbox));
        assert_eq!(app.inbox.selected, selected);
        assert_eq!(app.location.tab, Tab::Inbox);
        assert_eq!(
            app.composer,
            "Please inspect the actual error; do not retry yet."
        );
        key(&mut app, &store, root.path(), KeyCode::Enter);
        assert!(app.composer_active());
        assert_eq!(
            app.composer,
            "Please inspect the actual error; do not retry yet."
        );
        assert_eq!(store.history(&s).unwrap(), before);
        assert!(app.runner.is_none() && app.manager_job.is_none());
    }
    #[test]
    fn agent_activity_drills_into_boxed_records_and_keeps_exact_evidence_after_refresh() {
        let (root, store, s, mut app) = paused_agents();
        let group = app
            .progress
            .groups
            .iter()
            .find(|g| g.child.as_deref() == Some("correctness"))
            .unwrap();
        assert_eq!(
            (group.calls, group.tool_failures, group.protocol_errors),
            (6, 1, 6)
        );
        let id = group.id;
        app.progress.index = app
            .progress
            .rows()
            .iter()
            .position(|(i, e)| app.progress.groups[*i].id == id && e.is_none())
            .unwrap();
        assert!(app
            .screen_context()
            .1
            .contains("1 failed · 6 format errors"));
        for (w, h) in [(80, 24), (120, 40)] {
            crate::tui::presentation_tests::screen(&mut app, w, h, "polish-agents-tree");
        }
        key(&mut app, &store, root.path(), KeyCode::Right);
        assert_eq!(app.progress.zoom.last(), Some(&id));
        assert!(app.footer_actions().contains(&shell::Action::ProgressUp));
        assert!(app.progress.rows().iter().all(|(_, event)| event.is_some()));
        for (w, h) in [(80, 24), (120, 40), (40, 14)] {
            crate::tui::presentation_tests::screen(&mut app, w, h, "polish-agent-activity-cards");
        }
        let event = app
            .progress
            .rows()
            .iter()
            .find_map(|(_, event)| {
                event.filter(|id| app.progress.records[id].kind == "parallel.child-response")
            })
            .unwrap();
        app.progress.index = app
            .progress
            .rows()
            .iter()
            .position(|(_, e)| *e == Some(event))
            .unwrap();
        key(&mut app, &store, root.path(), KeyCode::Enter);
        assert_eq!(app.event().unwrap().id, event);
        assert!(app.detail().contains("BROKEN_RESPONSE_0"));
        assert!(app
            .footer_actions()
            .contains(&shell::Action::ConversationDetails));

        assert!(!app.show_all);
        app.refresh(&crate::application::LiveApplication::new(&store))
            .unwrap();
        assert_eq!(app.event().unwrap().id, event);
        key(&mut app, &store, root.path(), KeyCode::Esc);
        assert_eq!(app.focus, Focus::Events);
        assert_eq!(app.progress.zoom.last(), Some(&id));
        key(&mut app, &store, root.path(), KeyCode::Left);
        assert!(app.progress.zoom.is_empty());
        assert_eq!(app.progress.selected().unwrap().0.id, id);
        key(&mut app, &store, root.path(), KeyCode::Enter);
        assert!(app.composer_active());
        key(&mut app, &store, root.path(), KeyCode::Esc);
        assert_eq!(app.location.tab, Tab::Activity);
        assert!(app.details.page.is_none());
        assert!(app.runner.is_none());
        assert_eq!(store.session(&s.id).unwrap().status, "blocked");
    }
    #[test]
    fn main_tab_style_and_back_stack_match_the_screen_and_pending_badge_is_red() {
        let (root, store, _s, mut app) = paused_agents();
        for (action, tab, label) in [
            (shell::Action::Activity, Tab::Activity, "[1] Activity"),
            (shell::Action::Artifacts, Tab::Artifacts, "[2] Artifacts"),
            (shell::Action::Edits, Tab::Edits, "[3] Edits"),
            (shell::Action::Inbox, Tab::Inbox, "[4] Inbox"),
        ] {
            app.activate(
                action,
                root.path(),
                &crate::application::LiveApplication::new(&store),
            )
            .unwrap();
            assert_eq!(app.location.tab, tab);
            let buffer =
                crate::tui::presentation_tests::screen(&mut app, 120, 40, "polish-tab-location");
            let row = &buffer.content[240..360];
            let text = row.iter().map(|c| c.symbol()).collect::<String>();
            let index = text.find(label).unwrap();
            assert_eq!(row[index].fg, theme::FOCUS);
            if tab == Tab::Inbox {
                let badge = index + label.len() + 1;
                assert_eq!(row[badge].symbol(), "2");
                assert_eq!(row[badge].fg, theme::ERROR);
            }
        }
        app.activate(
            shell::Action::Reviewers,
            root.path(),
            &crate::application::LiveApplication::new(&store),
        )
        .unwrap();
        assert_eq!(app.location.tab, Tab::Activity);
        assert!(app.screen_context().0.contains("Agents"));
        key(&mut app, &store, root.path(), KeyCode::Esc);
        assert_eq!(app.details.page, Some(details::Page::Inbox));
        assert_eq!(app.location.tab, Tab::Inbox);
        assert!(app.screen_context().0.contains("Requests"));
        key(&mut app, &store, root.path(), KeyCode::Esc);
        assert_eq!(app.location.tab, Tab::Edits);
        assert!(app.details.page.is_none());
    }
}
