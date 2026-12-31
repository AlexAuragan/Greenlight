//! Bounded, read-only pending-interaction inventory. Pages are observations, not grants.
use super::*;
use sha2::{Digest, Sha256};

pub const PENDING_SESSION_PAGE: usize = 64;
pub const PENDING_REQUEST_PAGE: usize = 128;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingCursor {
    before: i64,
    offset: usize,
    scope: Option<Target>,
    session_digest: Option<[u8; 32]>,
}
#[derive(Clone, Debug)]
pub enum PendingTarget {
    Question {
        child: String,
        attempt: Option<String>,
        question: String,
    },
    Child {
        child: String,
        attempt: Option<String>,
    },
    Attention {
        kind: crate::attention_state::Kind,
    },
    Clarification(i64),
    /// A live reply channel belongs to another process; its count is unknown.
    LiveOwner,
    Unavailable,
}
#[derive(Clone, Debug)]
pub struct PendingInteraction {
    pub id: String,
    pub session: String,
    pub branch: String,
    pub title: String,
    pub body: String,
    pub target: PendingTarget,
}
#[derive(Clone, Debug)]
pub struct PendingPage {
    pub rows: Vec<PendingInteraction>,
    pub next: Option<PendingCursor>,
    pub revision: (u64, i64),
    pub scanned: usize,
    /// All persisted candidates fit in this first page. Read failures and
    /// LiveOwner rows must still be considered before claiming a complete count.
    pub covers_scope: bool,
    /// Some persisted state could not be read. LiveOwner rows separately mark
    /// process-local decisions whose count is unknown. A next cursor (or an
    /// incoming cursor) also means this page is not a total for the scope.
    pub incomplete: bool,
}
impl LiveApplication<'_> {
    pub(super) fn read_pending(
        &self,
        scope: Option<&Target>,
        cursor: Option<&PendingCursor>,
    ) -> Result<PendingPage> {
        let revision = self.store.data_revision()?;
        if cursor.is_some_and(|cursor| cursor.scope.as_ref() != scope) {
            bail!("Pending cursor belongs to a different request scope");
        }
        let (sessions, next) = if let Some(scope) = scope {
            (vec![(0, self.resolve(scope)?)], None)
        } else {
            // Keep the rowid predicate indexable; an optional-bound OR can
            // turn later pages into repeated scans of all newer sessions.
            let comparison = if cursor.is_some_and(|cursor| cursor.offset == 0) {
                "<"
            } else {
                "<="
            };
            let sql = format!("SELECT rowid,id,workflow,goal,active_branch,current_step,status FROM sessions WHERE rowid {comparison} ?1 ORDER BY rowid DESC LIMIT ?2");
            let mut query = self.store.db.prepare(&sql)?;
            let rows = query.query_map(
                rusqlite::params![
                    cursor.map_or(i64::MAX, |cursor| cursor.before),
                    PENDING_SESSION_PAGE + 1
                ],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        Session {
                            id: row.get(1)?,
                            workflow: row.get(2)?,
                            goal: row.get(3)?,
                            active_branch: row.get(4)?,
                            current_step: row.get(5)?,
                            status: row.get(6)?,
                        },
                    ))
                },
            )?;
            let mut sessions = rows.collect::<rusqlite::Result<Vec<_>>>()?;
            let more = sessions.len() > PENDING_SESSION_PAGE;
            sessions.truncate(PENDING_SESSION_PAGE);
            let next = if more {
                sessions.last().map(|(before, _)| PendingCursor {
                    before: *before,
                    offset: 0,
                    scope: None,
                    session_digest: None,
                })
            } else {
                None
            };
            (sessions, next)
        };
        let mut page = PendingPage {
            rows: vec![],
            next,
            revision,
            scanned: 0,
            incomplete: false,
            covers_scope: true,
        };
        let bodies: Vec<_> = crate::workspace_view::BODY_KINDS
            .iter()
            .chain(crate::attention_state::BODY_KINDS)
            .chain(crate::manager::CLARIFICATION_KINDS)
            .copied()
            .collect();
        let markers: Vec<_> = crate::workspace_view::MARKER_KINDS
            .iter()
            .chain(crate::attention_state::MARKER_KINDS)
            .copied()
            .collect();
        for (rowid, session) in sessions {
            let start = page.rows.len();
            page.scanned += 1;
            let offset = cursor
                .filter(|cursor| cursor.before == rowid)
                .map_or(0, |cursor| cursor.offset);
            let mut add = |id: String, title: String, body: String, target: PendingTarget| {
                page.rows.push(PendingInteraction {
                    id: format!("{}:{}:{id}", session.id, session.active_branch),
                    session: session.id.clone(),
                    branch: session.active_branch.clone(),
                    title: format!("{} · {title}", session.goal),
                    body,
                    target,
                });
            };
            let execution = match self.store.execution_state(&session.id) {
                Ok(execution) => execution,
                Err(error) => {
                    add(
                        "execution-unavailable".into(),
                        "Execution status unavailable".into(),
                        format!("{error:#}"),
                        PendingTarget::Unavailable,
                    );
                    page.incomplete = true;
                    if offset > 0 {
                        bail!("Pending session became unavailable; refresh Inbox");
                    }
                    continue;
                }
            };
            if execution == crate::session_execution::ExecutionState::Live {
                add("remote-decisions".into(), "Another process owns live decisions".into(), "Live tool permissions belong to the owning TUI/CLI and cannot be reconstructed here; their count is unknown.".into(), PendingTarget::LiveOwner);
            }
            let history = match self.store.observation_records(&session, &bodies, &markers) {
                Ok(history) => history,
                Err(error) => {
                    add(
                        "unavailable".into(),
                        "Requests unavailable".into(),
                        format!("{error:#}"),
                        PendingTarget::Unavailable,
                    );
                    page.incomplete = true;
                    if offset > 0 {
                        bail!("Pending session became unavailable; refresh Inbox");
                    }
                    continue;
                }
            };
            let mut child_waits = false;
            match self.read_reviewers(&session) {
                Ok(Some(snapshot)) if snapshot.current => {
                    child_waits = snapshot.jobs.iter().any(|job| !job.report_saved);
                    for job in snapshot.jobs {
                        if let Some(question) = job.target.question {
                            add(
                                question.id.clone(),
                                format!("{} agent · answer needed", job.target.job),
                                question.text,
                                PendingTarget::Question {
                                    child: job.target.job,
                                    attempt: job.target.attempt,
                                    question: question.id,
                                },
                            );
                        } else if !job.report_saved && job.needs_input {
                            add(
                                format!("child:{}:{}", job.target.checkpoint, job.target.job),
                                format!("{} agent · {}", job.target.job, job.status),
                                job.error.unwrap_or_else(|| {
                                    format!("{} agent · {}", job.target.job, job.status)
                                }),
                                PendingTarget::Child {
                                    child: job.target.job,
                                    attempt: job.target.attempt,
                                },
                            );
                        }
                    }
                }
                Ok(_) => {}
                Err(error) => {
                    add(
                        "children-unavailable".into(),
                        "Child status unavailable".into(),
                        format!("{error:#}"),
                        PendingTarget::Unavailable,
                    );
                    page.incomplete = true;
                }
            }
            match crate::manager::clarifications_from(&history) {
                Ok(requests) => {
                    for request in requests.into_iter().filter(|request| !request.answered) {
                        add(
                            format!("clarify:{}", request.event),
                            "Manager clarification".into(),
                            request.content,
                            PendingTarget::Clarification(request.event),
                        );
                    }
                }
                Err(error) => {
                    add(
                        "clarifications-unavailable".into(),
                        "Manager requests unavailable".into(),
                        format!("{error:#}"),
                        PendingTarget::Unavailable,
                    );
                    page.incomplete = true;
                }
            }
            match self.workspace_observation(&session, &history, revision) {
                Ok(workspace) => {
                    if let Some(state) =
                        crate::attention_state::project(&session, &workspace, &history, false, &[])
                    {
                        use crate::attention_state::Kind;
                        if !(child_waits && state.kind == Kind::Blocked)
                            && !matches!(state.kind, Kind::ChildInput | Kind::Observing)
                        {
                            add(
                                format!("attention:{:?}:{:?}", state.kind, state.evidence),
                                state.title,
                                state.reason,
                                PendingTarget::Attention { kind: state.kind },
                            );
                        }
                    }
                }
                Err(error) => {
                    add(
                        "workspace-unavailable".into(),
                        "Recovery status unavailable".into(),
                        format!("{error:#}"),
                        PendingTarget::Unavailable,
                    );
                    page.incomplete = true;
                }
            }
            let mut digest = Sha256::new();
            for row in &page.rows[start..] {
                for field in [&row.id, &row.body] {
                    digest.update((field.len() as u64).to_le_bytes());
                    digest.update(field.as_bytes());
                }
            }
            let session_digest: [u8; 32] = digest.finalize().into();
            if cursor
                .filter(|cursor| cursor.before == rowid && cursor.offset > 0)
                .is_some_and(|cursor| cursor.session_digest != Some(session_digest))
            {
                bail!("Pending session requests changed; refresh Inbox");
            }
            if offset > page.rows.len() - start {
                bail!("Pending requests changed within a session; refresh Inbox");
            }
            page.rows.drain(start..start + offset);
            if page.rows.len() > PENDING_REQUEST_PAGE {
                let consumed = PENDING_REQUEST_PAGE - start;
                page.rows.truncate(PENDING_REQUEST_PAGE);
                page.next = Some(PendingCursor {
                    before: rowid,
                    offset: offset + consumed,
                    scope: scope.cloned(),
                    session_digest: Some(session_digest),
                });
                break;
            }
            if page.rows.len() == PENDING_REQUEST_PAGE && scope.is_none() {
                page.next = Some(PendingCursor {
                    before: rowid,
                    offset: 0,
                    scope: None,
                    session_digest: None,
                });
                break;
            }
        }
        // A page is never tagged as complete after a concurrent database change.
        if self.store.data_revision()? != revision {
            bail!("Pending requests changed during observation; refresh Inbox");
        }
        page.covers_scope = cursor.is_none() && page.next.is_none();
        Ok(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ask(store: &Store, session: &Session) -> i64 {
        let reply = crate::manager::Reply {
            decision: crate::manager::Decision::Clarify {
                schema_version: 1,
                message_id: "m".into(),
                snapshot_id: "s".into(),
                content: "Which target?".into(),
                citations: vec![],
            },
            status: "clarification".into(),
            snapshot_changed: false,
            captured_at: "recorded".into(),
            sources: vec![],
        };
        store
            .event(
                session,
                None,
                "manager.result",
                &serde_json::to_string(&reply).unwrap(),
            )
            .unwrap()
    }
    #[test]
    fn repeated_project_inbox_avoids_full_histories_but_observes_answers_and_owner_loss() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let sessions: Vec<_> = (0..4)
            .map(|_| store.create("demo", "Question", "work").unwrap())
            .collect();
        let questions: Vec<_> = sessions
            .iter()
            .map(|session| ask(&store, session))
            .collect();
        let owner = store.claim_execution(&sessions[0].id, None).unwrap();
        let backend = LiveApplication::new(&store);
        store.history_materializations.set(0);
        for _ in 0..2 {
            let page = backend.pending_interactions(None, None).unwrap();
            assert!(!page.incomplete);
            assert_eq!(
                page.rows
                    .iter()
                    .filter(|row| matches!(row.target, PendingTarget::Clarification(_)))
                    .count(),
                4
            );
            assert!(page
                .rows
                .iter()
                .any(|row| matches!(row.target, PendingTarget::LiveOwner)));
        }
        assert_eq!(store.history_materializations.get(), 0);
        let revision = store.data_revision().unwrap();
        drop(owner);
        let page = backend.pending_interactions(None, None).unwrap();
        assert!(!page
            .rows
            .iter()
            .any(|row| matches!(row.target, PendingTarget::LiveOwner)));
        assert_eq!(store.data_revision().unwrap(), revision);
        assert_eq!(store.history_materializations.get(), 0);
        let peer = Store::open(root.path()).unwrap();
        peer.event(
            &sessions[1],
            None,
            "manager.message",
            &serde_json::json!({"clarification_thread":[{"question_event":questions[1]}]})
                .to_string(),
        )
        .unwrap();
        let page = backend.pending_interactions(None, None).unwrap();
        assert_eq!(
            page.rows
                .iter()
                .filter(|row| matches!(row.target, PendingTarget::Clarification(_)))
                .count(),
            3
        );
        assert!(!page.rows.iter().any(
            |row| matches!(row.target, PendingTarget::Clarification(id) if id == questions[1])
        ));
        assert_eq!(store.history_materializations.get(), 0);
    }
    #[test]
    fn cold_inbox_and_clarifications_ignore_large_conversation_bodies_but_keep_errors_visible() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "Question", "work").unwrap();
        let question = ask(&store, &session);
        store
            .event(&session, Some("work"), "tool.output", &"t".repeat(8192))
            .unwrap();
        store
            .event(&session, Some("work"), "model.output", &"m".repeat(8192))
            .unwrap();
        let full = store.history(&session).unwrap();
        let expected = crate::manager::clarifications_from(&full).unwrap();
        // Reopen to exclude warm full-history reuse from this proof.
        drop(store);
        let mut store = Store::open(root.path()).unwrap();
        store.limits.blob_bytes = 1024;
        store.limits.materialized_bytes = 4096;
        let backend = LiveApplication::new(&store);
        let page = backend.pending_interactions(None, None).unwrap();
        assert!(!page.incomplete);
        assert!(page
            .rows
            .iter()
            .any(|row| matches!(row.target, PendingTarget::Clarification(id) if id == question)));
        assert!(matches!(
            backend
                .query(&Target::from(&session), Query::Workspace)
                .unwrap()
                .value,
            Value::Workspace(_)
        ));
        let requests = crate::manager::clarifications(&store, &session).unwrap();
        assert_eq!(requests.len(), expected.len());
        assert_eq!(requests[0].content, expected[0].content);
        assert_eq!(requests[0].answered, expected[0].answered);
        assert_eq!(requests[0].automatic, expected[0].automatic);
        assert_eq!(store.history_materializations.get(), 0);
        assert!(
            store.history(&session).is_err(),
            "exact history still enforces native limits"
        );
        store
            .event(&session, None, "manager.message", "invalid-json")
            .unwrap();
        assert!(
            matches!(
                backend
                    .query(&Target::from(&session), Query::Workspace)
                    .unwrap()
                    .value,
                Value::Workspace(_)
            ),
            "invalid manager JSON is not a workspace dependency"
        );
        assert!(crate::manager::clarifications(&store, &session).is_err());
        let page = backend.pending_interactions(None, None).unwrap();
        assert!(page.incomplete);
        assert!(page
            .rows
            .iter()
            .any(|row| row.title.contains("Manager requests unavailable")));
    }
    #[test]
    fn project_pages_reach_old_requests_without_duplicates_or_effects() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let old = store.create("demo", "Old question", "work").unwrap();
        let old_event = ask(&store, &old);
        let mut newest = old.clone();
        for n in 0..128 {
            newest = store.create("demo", &format!("Quiet {n}"), "work").unwrap();
        }
        ask(&store, &newest);
        let backend = LiveApplication::new(&store);
        let before = store.data_revision().unwrap();
        let mut cursor = None;
        let mut ids = std::collections::BTreeSet::new();
        let mut scanned = 0;
        let mut pages = 0;
        loop {
            let page = backend.pending_interactions(None, cursor.as_ref()).unwrap();
            assert!(!page.incomplete);
            assert!(page.scanned <= PENDING_SESSION_PAGE);
            assert_eq!(page.revision, before);
            scanned += page.scanned;
            pages += 1;
            for row in page.rows {
                assert!(ids.insert(row.id));
            }
            cursor = page.next;
            if cursor.is_none() {
                break;
            }
        }
        assert_eq!((scanned, pages, ids.len()), (129, 3, 2));
        assert!(ids.contains(&format!(
            "{}:{}:clarify:{old_event}",
            old.id, old.active_branch
        )));
        assert_eq!(
            store.data_revision().unwrap(),
            before,
            "Listing cannot create a decision or start execution"
        );
        let scoped = backend
            .pending_interactions(Some(&Target::from(&old)), None)
            .unwrap();
        assert_eq!(scoped.rows.len(), 1);
        assert!(scoped.next.is_none());
    }
    #[test]
    fn pages_observe_current_answers_and_reject_wrong_scopes_and_branches() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let old = store.create("demo", "Old question", "work").unwrap();
        let event = ask(&store, &old);
        for _ in 0..PENDING_SESSION_PAGE {
            store.create("demo", "Quiet", "work").unwrap();
        }
        let backend = LiveApplication::new(&store);
        let first = backend.pending_interactions(None, None).unwrap();
        let cursor = first.next.unwrap();
        assert!(backend
            .pending_interactions(Some(&Target::from(&old)), Some(&cursor))
            .is_err());
        store
            .event(
                &old,
                None,
                "manager.message",
                &serde_json::json!({"clarification_thread":[{"question_event": event}]})
                    .to_string(),
            )
            .unwrap();
        assert!(backend
            .pending_interactions(None, Some(&cursor))
            .unwrap()
            .rows
            .is_empty());
        let scoped = backend
            .pending_interactions(Some(&Target::from(&old)), None)
            .unwrap();
        assert!(scoped.rows.is_empty());
        let stale = Target {
            branch: "another-branch".into(),
            ..Target::from(&old)
        };
        assert!(backend.pending_interactions(Some(&stale), None).is_err());
    }
    #[test]
    fn one_broken_session_preserves_healthy_requests_and_retries_without_a_commit() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let good = store.create("demo", "Healthy", "work").unwrap();
        ask(&store, &good);
        let bad = store.create("demo", "Broken", "work").unwrap();
        store
            .event(&bad, None, "manager.result", "not-json")
            .unwrap();
        let backend = LiveApplication::new(&store);
        let before = store.data_revision().unwrap();
        for _ in 0..2 {
            let page = backend.pending_interactions(None, None).unwrap();
            assert!(page.incomplete);
            assert!(page.rows.iter().any(|row| row.session == good.id
                && matches!(row.target, PendingTarget::Clarification(_))));
            assert!(page.rows.iter().any(
                |row| row.session == bad.id && matches!(row.target, PendingTarget::Unavailable)
            ));
            assert_eq!(store.data_revision().unwrap(), before);
        }
    }
    #[test]
    fn request_pages_bound_a_single_busy_session_and_bind_their_scope() {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let busy = store.create("demo", "Many questions", "work").unwrap();
        for _ in 0..PENDING_REQUEST_PAGE + 3 {
            ask(&store, &busy);
        }
        let other = store.create("demo", "Other", "work").unwrap();
        let backend = LiveApplication::new(&store);
        for scope in [None, Some(Target::from(&busy))] {
            let first = backend.pending_interactions(scope.as_ref(), None).unwrap();
            assert_eq!(first.rows.len(), PENDING_REQUEST_PAGE);
            let cursor = first.next.unwrap();
            let second = backend
                .pending_interactions(scope.as_ref(), Some(&cursor))
                .unwrap();
            assert_eq!(second.rows.len(), 3);
            assert!(second.next.is_none());
            assert!(second
                .rows
                .iter()
                .all(|row| !first.rows.iter().any(|old| old.id == row.id)));
            assert!(backend
                .pending_interactions(Some(&Target::from(&other)), Some(&cursor))
                .is_err());
            let mut changed = cursor.clone();
            changed.session_digest = Some([0; 32]);
            assert!(backend
                .pending_interactions(scope.as_ref(), Some(&changed))
                .is_err());
        }
        let cursor = backend
            .pending_interactions(None, None)
            .unwrap()
            .next
            .unwrap();
        let peer = Store::open(root.path()).unwrap();
        peer.create("demo", "Concurrent session", "work").unwrap();
        let older = backend.pending_interactions(None, Some(&cursor)).unwrap();
        assert_eq!(
            older.rows.len(),
            3,
            "Newer sessions do not invalidate browsing older requests"
        );
    }
}
