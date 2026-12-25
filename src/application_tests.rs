use super::*;

#[test]
fn application_adapter_queries_are_scoped_read_only_and_keep_storage_errors() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let mut session = store.create("demo", "goal", "review").unwrap();
    let attempt = store
        .begin_attempt(&session, "review", "definition", "fixture")
        .unwrap();
    let event = store
        .event(&session, Some("review"), "user.message", "evidence")
        .unwrap();
    let target = Target::from(&session);
    let backend = LiveApplication::new(&store);
    let before = store.history(&session).unwrap();
    let (_, value) = backend
        .query(&target, Query::Attempts)
        .unwrap()
        .unpack(&target)
        .unwrap();
    let Value::Attempts(attempts) = value else {
        panic!("attempt snapshot")
    };
    assert_eq!(attempts[0].id, attempt);
    let (_, value) = backend
        .query(&target, Query::EventBody { event })
        .unwrap()
        .unpack(&target)
        .unwrap();
    assert!(matches!(value, Value::EventBody(body) if body == "evidence"));
    let Value::Usage(report) = backend.query(&target, Query::Usage).unwrap().value else {
        panic!("usage snapshot")
    };
    assert_eq!(report.session, target.session);
    assert_eq!(report.branch, target.branch);
    assert!(report.calls.is_empty());
    assert_eq!(store.history(&session).unwrap(), before);
    let foreign = store.create("demo", "foreign", "review").unwrap();
    let foreign_event = store
        .event(&foreign, None, "user.message", "foreign")
        .unwrap();
    assert!(backend
        .query(
            &target,
            Query::EventBody {
                event: foreign_event
            }
        )
        .is_err());
    store.fork(&mut session, event, "review").unwrap();
    assert!(backend.query(&target, Query::Attempts).is_err());
    let current = Target::from(&session);
    store.db.execute_batch("DROP TABLE step_attempts").unwrap();
    assert!(backend.query(&current, Query::Attempts).is_err());
}

#[test]
fn application_adapter_commands_refuse_stale_branches_and_reuse_guarded_worker() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("greenlight.yaml"), "provider: {model: fixture, auth: none, base_url: 'http://127.0.0.1:9/v1', pricing_discovery: false}\n").unwrap();
    let store = Store::open(root.path()).unwrap();
    let mut session = store.create("demo", "goal", "review").unwrap();
    let event = store
        .event(&session, None, "user.message", "fork point")
        .unwrap();
    let old = Target::from(&session);
    store.fork(&mut session, event, "review").unwrap();
    let backend = LiveApplication::new(&store);
    let work = WorkspaceWork::Prepare {
        child: "missing-child".into(),
        checkpoint: "missing-checkpoint".into(),
    };
    assert!(backend
        .submit(Command::Workspace {
            target: old,
            work: work.clone()
        })
        .is_err());
    let runner = backend
        .submit(Command::Workspace {
            target: Target::from(&session),
            work,
        })
        .unwrap()
        .into_worker()
        .unwrap();
    // The existing worker rejects an invalid captured checkpoint/child; the port
    // must not synthesize success, grant authority or start model inference.
    assert!(runner
        .finished
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap()
        .is_err());
    assert!(!store
        .history(&session)
        .unwrap()
        .iter()
        .any(|event| matches!(
            event.2.as_str(),
            "model.request" | "parallel.child-workspace-prepared"
        )));
}

#[test]
fn application_reads_catalog_and_history_preserve_preview_limits_and_real_errors() {
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open(root.path()).unwrap();
    let session = store.create("demo", "goal", "review").unwrap();
    let event = store
        .event(
            &session,
            None,
            "user.message",
            &"retained evidence ".repeat(100),
        )
        .unwrap();
    let target = Target::from(&session);
    let catalog = LiveApplication::new(&store).sessions().unwrap();
    assert_eq!(catalog.sessions[0].id, session.id);
    assert_eq!(catalog.activity[&session.id].0, event);
    store.limits.blob_bytes = 16;
    let (_, value) = LiveApplication::new(&store)
        .query(&target, Query::History)
        .unwrap()
        .unpack(&target)
        .unwrap();
    let Value::History(HistoryView::Preview { events, reason }) = value else {
        panic!("bounded preview")
    };
    assert!(events
        .iter()
        .any(|entry| entry.0 == event && entry.3.contains("exceeds")));
    assert!(!reason.is_empty());
    assert!(
        store.event_body(&session, event).is_err(),
        "Preview does not relax exact-body limits"
    );
    store.limits.blob_bytes = 1024 * 1024;
    assert!(matches!(
        LiveApplication::new(&store)
            .query(&target, Query::History)
            .unwrap()
            .value,
        Value::History(HistoryView::Complete(_))
    ));
    store
        .db
        .execute("UPDATE events SET data=x'ff' WHERE id=?1", [event])
        .unwrap();
    assert!(
        LiveApplication::new(&store)
            .query(&target, Query::History)
            .is_err(),
        "Storage corruption is not an incomplete preview or empty history"
    );
}

#[tokio::test]
async fn application_reads_child_requests_keep_question_identity_and_filter_recorded_evidence() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(
        root.path().join("greenlight.yaml"),
        "provider: {model: fixture, auth: none, base_url: 'http://127.0.0.1:9/v1', pricing_discovery: false}\n",
    )
    .unwrap();
    let folder = root.path().join("workflows/demo");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("workflow.yaml"),
        "id: demo\ntitle: Review\nstart: review\nsteps: [review]\n",
    )
    .unwrap();
    std::fs::write(folder.join("review.md"),"---\nid: review\nkind: parallel_review\ntools: []\nverification: {type: none}\nreview:\n  tasks:\n    - id: correctness\n      prompt: Check correctness\n      output: correctness.md\n      agent: {tools: [read]}\n    - id: safety\n      prompt: Check safety\n      output: safety.md\n      agent: {tools: [read]}\n---\nReview\n").unwrap();
    let mut engine = crate::engine::Engine::open(root.path()).unwrap();
    let script = std::sync::Arc::new(std::sync::Mutex::new(crate::provider::Script {
        responder: Some(|_| Ok("action: ask_user\ninput: Please supply evidence".into())),
        ..Default::default()
    }));
    engine.provider.script = Some(script.clone());
    let session = engine.store.create("demo", "review", "review").unwrap();
    engine.run(&session.id, None, None).await.unwrap();
    let session = engine.store.session(&session.id).unwrap();
    let scope = Target::from(&session);
    let backend = LiveApplication::new(&engine.store);
    let Value::Reviewers(Some(reviewers)) = backend.query(&scope, Query::Reviewers).unwrap().value
    else {
        panic!("reviewers")
    };
    assert!(reviewers.current);
    assert_eq!(reviewers.jobs.len(), 2);
    let target = reviewers.jobs[0].target.clone();
    assert!(target.question.is_some());
    let Value::ReviewerInspection(Some(inspector)) = backend
        .query(&scope, Query::ReviewerInspection)
        .unwrap()
        .value
    else {
        panic!("inspector")
    };
    let Value::InboxChild(opened) = backend
        .query(
            &scope,
            Query::InboxChild {
                job: target.job.clone(),
                attempt: target.attempt.clone(),
                question: target.question.as_ref().map(|question| question.id.clone()),
            },
        )
        .unwrap()
        .value
    else {
        panic!("Inbox child snapshot");
    };
    assert_eq!(opened.snapshot.jobs()[opened.index].id, target.job);
    assert!(backend
        .query(
            &scope,
            Query::InboxChild {
                job: target.job.clone(),
                attempt: Some("foreign-attempt".into()),
                question: None
            }
        )
        .is_err());
    assert!(backend
        .query(
            &scope,
            Query::InboxChild {
                job: target.job.clone(),
                attempt: target.attempt.clone(),
                question: Some("missing-question".into())
            }
        )
        .is_err());
    let capture = inspector.capture();
    let Value::ReviewerTranscript(frozen) = backend
        .query(
            &scope,
            Query::ReviewerTranscript {
                capture: capture.clone(),
                job: target.job.clone(),
            },
        )
        .unwrap()
        .value
    else {
        panic!("transcript")
    };
    assert!(frozen.contains("Please supply evidence"));
    assert!(
        backend
            .submit(Command::StopReviewer {
                target: scope.clone(),
                checkpoint: inspector.checkpoint.id.clone(),
                job: target.job.clone()
            })
            .is_err(),
        "Idle inspection never grants live cancellation authority"
    );
    let before_requests = script.lock().unwrap().requests.len();
    for (attempt, text) in [
        (target.attempt.clone(), "read failed: recorded failure"),
        (Some("foreign-attempt".into()), "foreign output"),
    ] {
        engine
            .store
            .event(
                &session,
                Some("review"),
                "parallel.child-turn",
                &serde_json::json!({"job":target.job,"attempt":attempt,"result":text}).to_string(),
            )
            .unwrap();
    }
    let request = ConversationTarget::from(&target);
    let Value::ChildConversation(chat) = backend
        .query(&scope, Query::ChildConversation(request.clone()))
        .unwrap()
        .value
    else {
        panic!("conversation")
    };
    assert!(chat.entries.iter().any(|(_,entry)|matches!(entry,ChatEntry::ToolResult {text,failed:true} if text.contains("recorded failure"))));
    assert!(!chat.entries.iter().any(|(_,entry)|matches!(entry,ChatEntry::ToolResult {text,..} if text.contains("foreign output"))));
    let mut checkpoint = engine
        .store
        .pending_continuation(&session, false)
        .unwrap()
        .unwrap();
    checkpoint.id = uuid::Uuid::new_v4().to_string();
    engine
        .store
        .save_continuation(&session, &checkpoint)
        .unwrap();
    assert!(
        backend
            .query(&scope, Query::ChildConversation(request.clone()))
            .is_ok(),
        "Sibling checkpoint progress must not retarget an unchanged question"
    );
    let Value::ReviewerTranscript(still_frozen) = backend
        .query(
            &scope,
            Query::ReviewerTranscript {
                capture: capture.clone(),
                job: target.job.clone(),
            },
        )
        .unwrap()
        .value
    else {
        panic!("transcript")
    };
    assert_eq!(
        frozen, still_frozen,
        "Transcript capture must survive sibling checkpoint progress"
    );
    let mut wrong_capture = capture.clone();
    wrong_capture.checkpoint.attempt = Some("foreign".into());
    assert!(backend
        .query(
            &scope,
            Query::ReviewerTranscript {
                capture: wrong_capture,
                job: target.job.clone()
            }
        )
        .is_err());
    let mut guide = request.clone();
    guide.question = None;
    assert!(
        backend
            .query(&scope, Query::ChildConversation(guide))
            .is_err(),
        "Guidance keeps its checkpoint guard"
    );
    let mut changed = request.clone();
    changed.question = Some("different-question".into());
    assert!(backend
        .query(&scope, Query::ChildConversation(changed))
        .is_err());
    let mut stale_guide = request.clone();
    stale_guide.question = None;
    assert!(backend
        .submit(Command::ChildMessage {
            target: scope.clone(),
            child: stale_guide,
            text: "guide".into(),
        })
        .is_err());
    let literal = "  /restart is evidence\nkeep whitespace  ";
    let Submission::Saved { continuation } = backend
        .submit(Command::ChildMessage {
            target: scope.clone(),
            child: request.clone(),
            text: literal.into(),
        })
        .unwrap()
    else {
        panic!("saved reply")
    };
    assert_eq!(continuation.unwrap().checkpoint, checkpoint.id);
    let history = engine.store.history(&session).unwrap();
    assert!(history
        .iter()
        .any(|event| event.2 == "parallel.child-answer"
            && serde_json::from_str::<serde_json::Value>(&event.3).unwrap()["message"] == literal));
    assert!(backend
        .query(&scope, Query::ChildConversation(request))
        .is_err());
    engine
        .store
        .begin_attempt(&session, "review", "later definition", "fixture")
        .unwrap();
    let Value::ReviewerTranscript(historical) = backend
        .query(
            &scope,
            Query::ReviewerTranscript {
                capture,
                job: target.job.clone(),
            },
        )
        .unwrap()
        .value
    else {
        panic!("historical transcript")
    };
    assert_eq!(
        historical, frozen,
        "Later attempts must not replace the captured conversation"
    );

    assert_eq!(
        script.lock().unwrap().requests.len(),
        before_requests,
        "Read models add no inference"
    );
}

#[test]
fn application_inspections_keep_exact_artifact_identity_and_native_edit_facts() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store.create("demo", "goal", "work").unwrap();
    store
        .add_artifact(&session, "work", "report.md", "original")
        .unwrap();
    let original = store.artifact_versions(&session, "report.md").unwrap()[0].event_id;
    store
        .add_artifact(&session, "work", "report.md", "replacement")
        .unwrap();
    store
        .add_change(&session, "work", "clock.py", Some("base"), "first")
        .unwrap();
    store
        .add_change(&session, "work", "clock.py", Some("external"), "second")
        .unwrap();
    let latest = store
        .workspace_edits(&session)
        .unwrap()
        .last()
        .unwrap()
        .event_id;
    store.event(&session, None, "edits.kept", &serde_json::json!({"session":session.id,"branch":session.active_branch,"files":[{"path":"clock.py","event":latest}]}).to_string()).unwrap();
    let target = Target::from(&session);
    let backend = LiveApplication::new(&store);
    let before = store.history(&session).unwrap();
    let Value::Artifact(body) = backend
        .query(
            &target,
            Query::Artifact {
                name: "report.md".into(),
                event: original,
            },
        )
        .unwrap()
        .value
    else {
        panic!("artifact")
    };
    assert_eq!(body.content, "original");
    assert!(backend
        .query(
            &target,
            Query::Artifact {
                name: "other.md".into(),
                event: original
            }
        )
        .is_err());
    for query in [
        Query::ArtifactComments {
            name: "report.md".into(),
            event: original,
        },
        Query::ArtifactProvenance {
            name: "report.md".into(),
            event: original,
        },
        Query::Artifacts {
            step: "session".into(),
        },
        Query::ArtifactVersions {
            name: "report.md".into(),
        },
    ] {
        backend.query(&target, query).unwrap();
    }
    let Value::NativeEdits(edits) = backend.query(&target, Query::NativeEdits).unwrap().value
    else {
        panic!("native edits")
    };
    assert_eq!(edits.cutoff, before.last().map(|event| event.0));
    assert_eq!(edits.files.len(), 1);
    let file = &edits.files[0];
    assert_eq!(file.before.as_deref(), Some("base"));
    assert_eq!(file.after.as_deref(), Some("second"));
    assert!(file.gap && file.kept);
    assert_eq!(file.writes, 2);
    assert_eq!(file.revision, latest);
    assert_eq!(store.history(&session).unwrap(), before);
    let foreign = store.create("demo", "other", "work").unwrap();
    assert!(backend
        .query(
            &Target::from(&foreign),
            Query::Artifact {
                name: "report.md".into(),
                event: original
            }
        )
        .is_err());
}

#[test]
fn application_grouped_inspection_preserves_frozen_history_and_native_branch_checks() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let mut session = store.create("demo", "goal", "implement").unwrap();
    store
        .begin_attempt(&session, "implement", "definition", "fixture")
        .unwrap();
    store
        .add_change(
            &session,
            "implement",
            "clock.py",
            Some("before\n"),
            "first\n",
        )
        .unwrap();
    let target = Target::from(&session);
    let backend = LiveApplication::new(&store);
    let before = store.history(&session).unwrap();
    let Value::GroupedEdits(frozen) = backend.query(&target, Query::GroupedEdits).unwrap().value
    else {
        panic!("grouped edits")
    };
    assert_eq!(store.history(&session).unwrap(), before);
    assert_eq!(frozen.cutoff, before.last().map(|event| event.0));
    let text = frozen.text(false, 0).unwrap();
    store
        .add_change(
            &session,
            "implement",
            "clock.py",
            Some("first\n"),
            "later\n",
        )
        .unwrap();
    assert_eq!(frozen.text(false, 0).unwrap(), text);
    let Value::GroupedEdits(next) = backend.query(&target, Query::GroupedEdits).unwrap().value
    else {
        panic!("grouped edits")
    };
    assert!(next.text(false, 0).unwrap().contains("+later"));
    store
        .fork(&mut session, frozen.cutoff.unwrap(), "implement")
        .unwrap();
    assert!(backend.query(&target, Query::GroupedEdits).is_err());
    let Value::GroupedEdits(fork) = backend
        .query(&Target::from(&session), Query::GroupedEdits)
        .unwrap()
        .value
    else {
        panic!("grouped edits")
    };
    let inherited = fork.text(false, 0).unwrap();
    assert!(inherited.contains("(inherited)") && inherited.contains("+first"));
    assert!(!inherited.contains("+later"));
    assert!(!root.path().join("clock.py").exists());
}

#[test]
fn application_artifact_review_keeps_native_version_guards_comments_and_noop_results() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let mut session = store.create("demo", "goal", "plan").unwrap();
    store
        .add_artifact(&session, "plan", "plan.md", "original\n")
        .unwrap();
    let source = store.artifact_versions(&session, "plan.md").unwrap()[0].event_id;
    let target = Target::from(&session);
    let backend = LiveApplication::new(&store);
    let history = store.history(&session).unwrap();
    let Value::ArtifactDraft(draft) = backend
        .query(
            &target,
            Query::ArtifactDraft {
                name: "plan.md".into(),
                source,
                comment: false,
            },
        )
        .unwrap()
        .value
    else {
        panic!("draft")
    };
    assert_eq!(draft.source, source);
    assert_eq!(draft.latest, source);
    assert_eq!(draft.content, "original\n");
    assert_eq!(store.history(&session).unwrap(), history);
    let revision = |latest, content: &str| Command::ReviewArtifact {
        target: target.clone(),
        name: "plan.md".into(),
        source,
        change: ArtifactChange::Revision {
            latest,
            content: content.into(),
        },
    };
    assert!(matches!(
        backend.submit(revision(source, "original\n")).unwrap(),
        Submission::ArtifactReviewed { changed: false }
    ));
    let literal = "  /restart is document content\nkeep whitespace  ";
    assert!(matches!(
        backend.submit(revision(source, literal)).unwrap(),
        Submission::ArtifactReviewed { changed: true }
    ));
    let before_rejection = store.history(&session).unwrap();
    assert!(backend.submit(revision(source, "stale draft")).is_err());
    assert_eq!(store.history(&session).unwrap(), before_rejection);
    assert!(matches!(
        backend
            .submit(Command::ReviewArtifact {
                target: target.clone(),
                name: "plan.md".into(),
                source,
                change: ArtifactChange::Comment {
                    text: "  exact old-version comment\n".into()
                }
            })
            .unwrap(),
        Submission::ArtifactReviewed { changed: true }
    ));
    assert!(store
        .artifact_comments(&session, "plan.md", source)
        .unwrap()
        .contains("  exact old-version comment\n"));
    assert_eq!(
        store
            .artifact_version(&session, "plan.md", source)
            .unwrap()
            .content,
        "original\n"
    );
    assert_eq!(
        store.artifact_versions(&session, "plan.md").unwrap().len(),
        2
    );
    let Value::ArtifactDraft(comment) = backend
        .query(
            &target,
            Query::ArtifactDraft {
                name: "plan.md".into(),
                source,
                comment: true,
            },
        )
        .unwrap()
        .value
    else {
        panic!("comment")
    };
    assert!(comment.content.is_empty());
    assert_ne!(comment.latest, source);
    store.fork(&mut session, source, "plan").unwrap();
    assert!(backend.submit(revision(source, "wrong branch")).is_err());
    assert!(backend
        .query(
            &target,
            Query::ArtifactDraft {
                name: "plan.md".into(),
                source,
                comment: false
            }
        )
        .is_err());
}

#[test]
fn application_project_metadata_is_read_only_refreshes_settings_and_exposes_only_safe_provider_data(
) {
    let root = tempfile::tempdir().unwrap();
    crate::project::init(root.path()).unwrap();
    let config = crate::paths::config_path(root.path()).unwrap();
    let variable = format!("GL038_PROJECT_METADATA_{}", uuid::Uuid::new_v4().simple());
    let secret = "first-private-middle-final";
    std::env::set_var(&variable, secret);
    std::fs::write(&config, format!("provider:\n  model: viewer-one\n  api_key_env: {variable}\n  base_url: 'https://user:password@example.invalid/v1?url-secret=yes'\n  pricing_discovery: false\nmanager: {{enabled: true}}\nmodel_roles: {{coding: coder-one}}\nbudgets: {{session: {{requests: 17}}}}\n")).unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store.create("demo", "goal", "work").unwrap();
    let backend = LiveApplication::new(&store);
    let before = store.history(&session).unwrap();
    let state = backend.project().unwrap();
    assert!(state.ownership.as_ref().unwrap().is_none());
    assert!(!state.mcp_pending);
    assert_eq!(state.state_directory, store.directory);
    let settings = state.configuration.as_ref().unwrap();
    assert_eq!(settings.model, "viewer-one");
    assert_eq!(settings.model_roles.coding.as_deref(), Some("coder-one"));
    assert_eq!(settings.budgets.session.requests, Some(17));
    assert!(settings.manager_enabled);
    assert_eq!(settings.provider.endpoint, "https://example.invalid");
    let safe = format!("{state:?}");
    for private in [secret, "password", "url-secret"] {
        assert!(!safe.contains(private));
    }
    assert!(settings.provider.credential.masked.contains('…'));
    assert_eq!(store.history(&session).unwrap(), before);
    let owner = store.claim_execution(&session.id, None).unwrap();
    let owned_history = store.history(&session).unwrap();
    let busy = backend.project().unwrap().ownership.unwrap().unwrap();
    assert!(!busy.interrupted);
    assert_eq!(busy.session.unwrap().id, session.id);
    assert_eq!(store.history(&session).unwrap(), owned_history);
    store.finish_execution(&session.id, &owner, None).unwrap();
    drop(owner);
    std::fs::write(&config, "provider: {model: viewer-two, auth: none, base_url: 'http://127.0.0.1:11434/v1', pricing_discovery: false}\nmanager: {enabled: false}\n").unwrap();
    let fresh = backend.project().unwrap().configuration.unwrap();
    assert_eq!(fresh.model, "viewer-two");
    assert!(!fresh.manager_enabled);
    std::fs::write(&config, format!("provider: {{model: [{secret}}}\n")).unwrap();
    let unavailable = backend.project().unwrap();
    assert!(unavailable.configuration.is_none());
    assert!(!format!("{unavailable:?}").contains(secret));
    std::env::remove_var(&variable);
}

#[test]
fn application_creation_discovers_and_revalidates_definitions_without_starting_work() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("workflows/demo");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("workflow.yaml"),
        "id: demo\ntitle: Demo\nstart: work\nsteps: [work]\n",
    )
    .unwrap();
    let step = "---\nid: work\nverification: {type: none}\n---\nWork\n";
    std::fs::write(directory.join("work.md"), step).unwrap();
    let store = Store::open(root.path()).unwrap();
    let backend = LiveApplication::new(&store);
    let choices = backend.workflows().unwrap();
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0].id, "demo");
    assert!(store.list().unwrap().is_empty());
    std::fs::remove_file(directory.join("work.md")).unwrap();
    assert!(backend.create_session("demo", "literal goal").is_err());
    assert!(store.list().unwrap().is_empty());
    std::fs::write(directory.join("work.md"), step).unwrap();
    assert!(backend.create_session("demo", "  ").is_err());
    let created = backend
        .create_session("demo", "  /restart is a goal\nnot a command  ")
        .unwrap();
    assert_eq!(created.goal, "/restart is a goal\nnot a command");
    assert_eq!(created.status, "ready");
    assert!(store.attempts(&created).unwrap().is_empty());
    let before = store.history(&created).unwrap();
    assert_eq!(before.len(), 1);
    assert!(store
        .claim_created_execution(&created.id, &created.active_branch, "different-step")
        .is_err());
    assert!(store
        .claim_created_execution(&created.id, "different-branch", "work")
        .is_err());
    assert_eq!(store.history(&created).unwrap(), before);
    assert!(store.project_status().unwrap().is_none());
    let other = store.create("demo", "owner", "work").unwrap();
    let owner = store.claim_execution(&other.id, None).unwrap();
    assert!(backend
        .submit(Command::StartSession {
            target: Target::from(&created),
            step: "work".into()
        })
        .is_err());
    assert_eq!(store.session(&created.id).unwrap().status, "ready");
    assert_eq!(store.history(&created).unwrap(), before);
    store.finish_execution(&other.id, &owner, None).unwrap();
    drop(owner);
    let owner = store
        .claim_created_execution(&created.id, &created.active_branch, "work")
        .unwrap();
    store.finish_execution(&created.id, &owner, None).unwrap();
    drop(owner);
    assert_eq!(store.session(&created.id).unwrap().status, "blocked");
    let blocked = store.history(&created).unwrap();
    assert!(store
        .claim_created_execution(&created.id, &created.active_branch, "work")
        .is_err());
    assert_eq!(store.history(&created).unwrap(), blocked);
}

#[test]
fn application_recovery_retains_native_owner_and_mcp_guards_without_resuming_or_replay() {
    use crate::mcp_journal::{Authorization, GrantKey, State};
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let mut session = store.create("demo", "goal", "work").unwrap();
    let target = Target::from(&session);
    let backend = LiveApplication::new(&store);
    let owner = store.claim_execution(&session.id, None).unwrap();
    store
        .begin_attempt(&session, "work", "fixture", "fixture")
        .unwrap();
    let (context, guard) = store.approval_context(&session, "work").unwrap();
    let intent = store
        .prepare_mcp_call(
            &context,
            GrantKey {
                alias: "mcp.issues.lookup".into(),
                registration_sha256: "a".repeat(64),
                definition_sha256: "b".repeat(64),
            },
            serde_json::json!({"issue":"fixture"}),
            Authorization::Once,
            None,
        )
        .unwrap();
    store
        .transition_mcp_call(&context, &intent.id, State::Dispatched, None)
        .unwrap();
    let live_history = store.history(&session).unwrap();
    assert!(backend
        .submit(Command::RecoverOwner {
            target: target.clone()
        })
        .is_err());
    assert!(backend
        .acknowledge_mcp(&intent.id, "must wait for owner")
        .is_err());
    assert_eq!(store.history(&session).unwrap(), live_history);
    drop(guard);
    drop(owner); // Interrupted ownership and uncertain remote outcome remain durable.
    let before_report = store.history(&session).unwrap();
    assert!(backend.mcp_report().unwrap().contains(&intent.id));
    assert_eq!(store.history(&session).unwrap(), before_report);
    let Submission::OwnerRecovered { message } = backend
        .submit(Command::RecoverOwner {
            target: target.clone(),
        })
        .unwrap()
    else {
        panic!("owner recovery")
    };
    assert!(message.contains("did not resume"));
    assert_eq!(store.session(&session.id).unwrap().status, "blocked");
    assert!(store.ensure_no_pending_mcp().is_err());
    assert!(backend.acknowledge_mcp(&intent.id, " ").is_err());
    let note = "  /resume is evidence, not an instruction\n";
    backend.acknowledge_mcp(&intent.id, note).unwrap();
    let saved = store.mcp_intents().unwrap().remove(0);
    assert_eq!(saved.state, State::Acknowledged);
    let evidence = saved.evidence.unwrap();
    assert_eq!(evidence["user_note"], note);
    assert_eq!(evidence["replayed"], false);
    assert_eq!(evidence["remote_outcome_verified_by_greenlight"], false);
    assert_eq!(
        store.execution_state(&session.id).unwrap(),
        crate::session_execution::ExecutionState::Idle
    );
    let acknowledged = store.history(&session).unwrap();
    assert!(backend.acknowledge_mcp(&intent.id, "duplicate").is_err());
    assert_eq!(store.history(&session).unwrap(), acknowledged);
    let noop = backend
        .submit(Command::RecoverOwner {
            target: target.clone(),
        })
        .unwrap();
    assert!(matches!(noop, Submission::OwnerRecovered { .. }));
    assert_eq!(store.history(&session).unwrap(), acknowledged);
    store
        .fork(&mut session, acknowledged.last().unwrap().0, "work")
        .unwrap();
    let before_stale = store.history(&session).unwrap();
    assert!(backend
        .submit(Command::RecoverOwner {
            target: target.clone()
        })
        .is_err());
    let mut stale = session.clone();
    stale.active_branch = target.branch;
    assert!(store.recover_selected_session(&stale).is_err());
    assert_eq!(store.history(&session).unwrap(), before_stale);
    assert!(store
        .usage_report(&session, crate::usage::Scope::Session)
        .unwrap()
        .calls
        .is_empty());
}

#[test]
fn application_restart_review_rejects_drift_and_restores_only_after_confirmation() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store.create("demo", "goal", "work").unwrap();
    let checkpoint = store.history(&session).unwrap()[0].0;
    std::fs::write(root.path().join("code.txt"), "before").unwrap();
    store
        .apply_native_write(
            root.path(),
            &session,
            "work",
            "code.txt",
            Some("before"),
            "after",
        )
        .unwrap();
    let target = Target::from(&session);
    let backend = LiveApplication::new(&store);
    let candidate = crate::tui_actions::RestartCandidate {
        step: "work".into(),
        prior_event: checkpoint,
    };
    let before = store.history(&session).unwrap();
    let Value::RestartReview(review) = backend
        .query(
            &target,
            Query::RestartPreview {
                candidate: candidate.clone(),
            },
        )
        .unwrap()
        .value
    else {
        panic!("preview")
    };
    assert_eq!(store.history(&session).unwrap(), before);
    assert_eq!(
        std::fs::read_to_string(root.path().join("code.txt")).unwrap(),
        "after"
    );
    let mut changed = (*review).clone();
    changed.candidate.step = "other-step".into();
    assert!(backend
        .submit(Command::ConfirmRestart { review: changed })
        .is_err());
    std::fs::write(root.path().join("code.txt"), "manual edit").unwrap();
    assert!(backend
        .submit(Command::ConfirmRestart {
            review: (*review).clone()
        })
        .is_err());
    assert_eq!(
        std::fs::read_to_string(root.path().join("code.txt")).unwrap(),
        "manual edit"
    );
    std::fs::write(root.path().join("code.txt"), "after").unwrap();
    store
        .event(&session, None, "fixture.progress", "new history")
        .unwrap();
    assert!(backend
        .submit(Command::ConfirmRestart { review: *review })
        .is_err());
    let Value::RestartReview(fresh) = backend
        .query(&target, Query::RestartPreview { candidate })
        .unwrap()
        .value
    else {
        panic!("fresh preview")
    };
    let Submission::Restarted {
        session: fork,
        route: None,
    } = backend
        .submit(Command::ConfirmRestart { review: *fresh })
        .unwrap()
    else {
        panic!("restart")
    };
    assert_ne!(fork.active_branch, session.active_branch);
    assert_eq!(
        std::fs::read_to_string(root.path().join("code.txt")).unwrap(),
        "before"
    );
    assert_eq!(
        store.execution_state(&session.id).unwrap(),
        crate::session_execution::ExecutionState::Idle
    );
    assert!(store
        .usage_report(&fork, crate::usage::Scope::Session)
        .unwrap()
        .calls
        .is_empty());
}

#[test]
fn application_resume_and_rerun_keep_locked_targets_and_do_not_dispatch_on_refusal() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store.create("demo", "goal", "work").unwrap();
    let backend = LiveApplication::new(&store);
    let target = Target::from(&session);
    let before = store.history(&session).unwrap();
    let literal = "  /restart is literal step guidance\nkeep whitespace  ";
    assert!(backend
        .submit(Command::ResumeStep {
            target: target.clone(),
            step: "different".into(),
            instruction: literal.into()
        })
        .is_err());
    assert!(store
        .claim_selected_execution(&session.id, "foreign", "work", literal)
        .is_err());
    assert!(store
        .claim_selected_execution(&session.id, &session.active_branch, "different", literal)
        .is_err());
    assert_eq!(store.history(&session).unwrap(), before);
    let owner = store
        .claim_selected_execution(&session.id, &session.active_branch, "work", literal)
        .unwrap();
    let claimed = store.history(&session).unwrap();
    assert!(claimed
        .iter()
        .any(|event| event.2 == "user.instruction" && event.3 == literal));
    assert!(backend
        .submit(Command::ResumeStep {
            target: target.clone(),
            step: "work".into(),
            instruction: "not sent".into()
        })
        .is_err());
    assert!(backend
        .submit(Command::RerunTool {
            target: target.clone(),
            request: 999
        })
        .is_err());
    assert_eq!(store.history(&session).unwrap(), claimed);
    store.finish_execution(&session.id, &owner, None).unwrap();
    drop(owner);
    // Blocked sessions retain the normal resume path, unlike initial-start-only claims.
    let owner = store
        .claim_selected_execution(
            &session.id,
            &session.active_branch,
            "work",
            "second instruction",
        )
        .unwrap();
    store.finish_execution(&session.id, &owner, None).unwrap();
    drop(owner);
    let foreign = store.create("demo", "foreign", "work").unwrap();
    let foreign_request = store
        .event(
            &foreign,
            Some("work"),
            "tool.request",
            "action: tool\ntool: read\ninput: file.txt",
        )
        .unwrap();
    let invalid = store
        .event(&session, Some("work"), "user.message", "not a tool")
        .unwrap();
    let before_refusal = store.history(&session).unwrap();
    for request in [foreign_request, invalid] {
        assert!(backend
            .submit(Command::RerunTool {
                target: target.clone(),
                request
            })
            .is_err());
    }
    assert_eq!(store.history(&session).unwrap(), before_refusal);
    assert!(store
        .usage_report(&session, crate::usage::Scope::Session)
        .unwrap()
        .calls
        .is_empty());
}

#[test]
fn application_manager_projection_scopes_clarifications_and_retains_original_after_worker_failure()
{
    use crate::manager::{Decision, Reply};
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(root.path()).unwrap();
    // Deliberately invalid configuration prevents inference in the background worker.
    std::fs::write(
        root.path().join(".greenlight/config.yaml"),
        "provider: []\n",
    )
    .unwrap();
    let mut session = store.create("demo", "Goal", "work").unwrap();
    let target = Target::from(&session);
    let backend = LiveApplication::new(&store);
    let original = crate::manager::save_message(&store, &session.id, "Original question").unwrap();
    let question = store
        .event(
            &session,
            None,
            "manager.result",
            &serde_json::to_string(&Reply {
                decision: Decision::Clarify {
                    schema_version: 1,
                    message_id: original.message_id.clone(),
                    snapshot_id: "snapshot".into(),
                    content: "Which file?".into(),
                    citations: vec![],
                },
                status: "clarification_needed".into(),
                snapshot_changed: false,
                captured_at: "fixture".into(),
                sources: vec![],
            })
            .unwrap(),
        )
        .unwrap();
    store
        .event(
            &session,
            None,
            "manager.routing-requested",
            &serde_json::json!({"message_id":original.message_id}).to_string(),
        )
        .unwrap();
    let before = store.history(&session).unwrap();
    let (_, Value::ManagerClarifications(requests)) = backend
        .query(&target, Query::ManagerClarifications)
        .unwrap()
        .unpack(&target)
        .unwrap()
    else {
        panic!("clarifications");
    };
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].event, question);
    assert_eq!(requests[0].content, "Which file?");
    assert!(requests[0].automatic);
    assert!(!requests[0].answered);
    assert_eq!(store.history(&session).unwrap(), before);
    let foreign = store.create("demo", "Other", "work").unwrap();
    assert!(backend
        .query(
            &Target::from(&foreign),
            Query::ManagerReply { event: question }
        )
        .is_err());
    let Submission::ManagerWorker(worker) = backend
        .submit(Command::AskManager {
            target: target.clone(),
            text: "  widgets/clock.py — é\n".into(),
            parent: Some(question),
            automatic: true,
        })
        .unwrap()
    else {
        panic!("manager worker");
    };
    assert!(worker.automatic);
    assert!(worker
        .finished
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap()
        .is_err());
    let history = store.history(&session).unwrap();
    let message: serde_json::Value = serde_json::from_str(
        &history
            .iter()
            .rev()
            .find(|e| e.2 == "manager.message")
            .unwrap()
            .3,
    )
    .unwrap();
    assert_eq!(message["text"], "  widgets/clock.py — é\n");
    assert_eq!(
        message["clarification_thread"][0]["question_event"],
        question
    );
    assert!(history.iter().any(|e| e.2 == "manager.failed"));
    let (_, Value::ManagerClarifications(requests)) = backend
        .query(&target, Query::ManagerClarifications)
        .unwrap()
        .unpack(&target)
        .unwrap()
    else {
        panic!("clarifications");
    };
    assert!(requests[0].answered);
    let old = session.clone();
    store.fork(&mut session, question, "work").unwrap();
    let before = store.history(&session).unwrap();
    assert!(crate::manager::save_clarification_scoped(&store, &old, "stale", None).is_err());
    assert!(store
        .withdraw_manager_route_scoped(&old, "missing")
        .is_err());
    for command in [
        Command::AskManager {
            target: target.clone(),
            text: "stale".into(),
            parent: None,
            automatic: false,
        },
        Command::AcceptRoute {
            target: target.clone(),
            event: question,
        },
        Command::WithdrawRoute {
            target: target.clone(),
            message: "missing".into(),
        },
        Command::ContinueGuidance {
            target,
            hold: crate::manager_inbox::GuidanceHold {
                event: 0,
                step: "work".into(),
                attempt: "attempt".into(),
            },
        },
    ] {
        assert!(backend.submit(command).is_err());
    }
    assert_eq!(store.history(&session).unwrap(), before);
    assert!(store
        .usage_report(&session, crate::usage::Scope::Session)
        .unwrap()
        .calls
        .is_empty());
}

#[test]
fn application_human_review_validation_is_read_only_scoped_and_preserves_exact_inputs() {
    use crate::approval_prompt::{HumanReview, HumanReviewKind};
    let root = tempfile::tempdir().unwrap();
    crate::project::init(root.path()).unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store.create("demo", "Goal", "review").unwrap();
    store
        .add_artifact(&session, "plan", "plan.md", "Original plan")
        .unwrap();
    store
        .add_artifact(&session, "plan", "risk.md", "Original risk")
        .unwrap();
    let owner = store.claim_execution(&session.id, None).unwrap();
    let session = store.session(&session.id).unwrap();
    let attempt = store
        .begin_attempt(&session, "review", "definition", "fixture")
        .unwrap();
    let documents = store.artifacts(&session, "plan").unwrap();
    let manifest = store
        .record_input_manifest(&session, "review", &documents)
        .unwrap();
    let review = HumanReview {
        kind: HumanReviewKind::Checkpoint,
        session: session.id.clone(),
        branch: session.active_branch.clone(),
        step: "review".into(),
        attempt,
        manifest: Some(manifest),
        question: "Review all inputs".into(),
        documents,
    };
    let target = Target::from(&session);
    let backend = LiveApplication::new(&store);
    let check = |review: HumanReview, worker_session| {
        backend.query(
            &target,
            Query::ValidateHumanReview {
                review: Box::new(review),
                worker_session,
            },
        )
    };
    let before = store.history(&session).unwrap();
    assert!(matches!(
        check(review.clone(), Some(session.id.clone()))
            .unwrap()
            .unpack(&target)
            .unwrap()
            .1,
        Value::HumanReviewValid
    ));
    assert!(check(review.clone(), None).is_err());
    assert!(check(review.clone(), Some("other-worker".into())).is_err());
    for field in [
        "session",
        "branch",
        "step",
        "attempt",
        "manifest",
        "body",
        "selection",
        "child",
    ] {
        let mut stale = review.clone();
        match field {
            "session" => stale.session = "other-session".into(),
            "branch" => stale.branch = "other-branch".into(),
            "step" => stale.step = "other-step".into(),
            "attempt" => stale.attempt = "other-attempt".into(),
            "manifest" => stale.manifest = None,
            "body" => stale.documents[0].content = "Unrecorded body".into(),
            "selection" => stale.documents[0] = stale.documents[1].clone(),
            "child" => stale.kind = HumanReviewKind::ChildCheckpoint,
            _ => unreachable!(),
        }
        assert!(check(stale, Some(session.id.clone())).is_err(), "{field}");
    }
    let mut result = review.clone();
    result.kind = HumanReviewKind::StepResult;
    result.manifest = None;
    result.documents.clear();
    assert!(check(result, Some(session.id.clone())).is_ok());
    assert_eq!(store.history(&session).unwrap(), before);
    store
        .add_artifact(&session, "plan", "plan.md", "New unseen plan")
        .unwrap();
    assert!(check(review.clone(), Some(session.id.clone())).is_err());
    assert!(review
        .documents
        .iter()
        .any(|doc| doc.content == "Original plan"));
    drop(owner);
    assert!(check(review, Some(session.id.clone())).is_err());
    assert!(!store
        .history(&session)
        .unwrap()
        .iter()
        .any(|e| e.2 == "human.approved" || e.2 == "verification.human"));
}

#[test]
fn application_edit_decisions_freeze_revisions_and_rebuild_only_the_reviewed_revert() {
    use crate::edit_review::{Selection, Snapshot as EditSnapshot};
    let root = tempfile::tempdir().unwrap();
    crate::project::init(root.path()).unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store.create("demo", "Goal", "work").unwrap();
    for path in ["a.txt", "b.txt"] {
        std::fs::write(root.path().join(path), "candidate").unwrap();
        store
            .add_change(&session, "work", path, Some("original"), "candidate")
            .unwrap();
    }
    let target = Target::from(&session);
    let backend = LiveApplication::new(&store);
    let capture = |all| {
        let snapshot = EditSnapshot::load(&store, &session).unwrap();
        Selection {
            cutoff: snapshot.cutoff,
            files: snapshot
                .files
                .into_iter()
                .filter(|file| {
                    if all {
                        file.changed() || file.gap
                    } else {
                        file.path == "a.txt"
                    }
                })
                .collect(),
            all,
        }
    };
    let mut reversed = capture(true);
    reversed.files.reverse();
    assert!(matches!(
        backend
            .submit(Command::KeepEdits {
                target: target.clone(),
                selection: Box::new(reversed)
            })
            .unwrap(),
        Submission::EditsKept { count: 2 }
    ));
    let snapshot = EditSnapshot::load(&store, &session).unwrap();
    assert!(snapshot.files.iter().all(|file| file.kept));
    let preview = |selection| {
        let (_, Value::RevertReview(review)) = backend
            .query(
                &target,
                Query::RevertPreview {
                    selection: Box::new(selection),
                },
            )
            .unwrap()
            .unpack(&target)
            .unwrap()
        else {
            panic!("revert review");
        };
        review
    };
    let before = store.history(&session).unwrap();
    let review = preview(capture(true));
    assert!(review.reverse.contains("a.txt") && review.reverse.contains("b.txt"));
    assert_eq!(store.history(&session).unwrap(), before);
    let mut tampered = review.clone();
    tampered.stamp.push_str("-stale");
    assert!(backend
        .submit(Command::ConfirmRevert { review: tampered })
        .is_err());
    assert_eq!(store.history(&session).unwrap(), before);
    store
        .event(&session, None, "user.note", "new history")
        .unwrap();
    assert!(backend
        .query(
            &target,
            Query::RevertCurrent {
                cutoff: review.selection.cutoff
            }
        )
        .is_err());
    assert!(backend.submit(Command::ConfirmRevert { review }).is_err());
    std::fs::write(root.path().join("b.txt"), "manual work").unwrap();
    assert!(backend
        .query(
            &target,
            Query::RevertPreview {
                selection: Box::new(capture(true))
            }
        )
        .is_err());
    let selected = preview(capture(false));
    let mut changed_selection = selected.clone();
    changed_selection.selection.files[0].before = Some("wrong original".into());
    assert!(backend
        .submit(Command::ConfirmRevert {
            review: changed_selection
        })
        .is_err());
    std::fs::write(root.path().join("a.txt"), "manual a").unwrap();
    assert!(backend
        .submit(Command::ConfirmRevert {
            review: selected.clone()
        })
        .is_err());
    assert_eq!(
        std::fs::read_to_string(root.path().join("a.txt")).unwrap(),
        "manual a"
    );
    std::fs::write(root.path().join("a.txt"), "candidate").unwrap();
    assert!(matches!(
        backend
            .submit(Command::ConfirmRevert {
                review: selected.clone()
            })
            .unwrap(),
        Submission::EditsReverted
    ));
    assert!(backend
        .submit(Command::ConfirmRevert { review: selected })
        .is_err());
    assert_eq!(
        std::fs::read_to_string(root.path().join("a.txt")).unwrap(),
        "original"
    );
    assert_eq!(
        std::fs::read_to_string(root.path().join("b.txt")).unwrap(),
        "manual work"
    );
    let snapshot = EditSnapshot::load(&store, &session).unwrap();
    assert!(!snapshot.files[0].kept && !snapshot.files[0].changed());
    let before = store.history(&session).unwrap();
    assert!(backend
        .submit(Command::KeepEdits {
            target,
            selection: Box::new(capture(true))
        })
        .is_err());
    assert_eq!(store.history(&session).unwrap(), before);
}

#[test]
fn application_remaining_inspections_preserve_fork_scope_and_exact_historical_requests() {
    use crate::{
        provider_failure::{Failure, Kind},
        usage::{Call, ModelMetadata},
    };
    let root = tempfile::tempdir().unwrap();
    crate::project::init(root.path()).unwrap();
    let store = Store::open(root.path()).unwrap();
    let mut session = store.create("fix-bug", "Goal", "investigate").unwrap();
    let first_attempt = store
        .begin_attempt(
            &session,
            "investigate",
            "id: investigate\nprompt: First recorded definition\n",
            "fixture",
        )
        .unwrap();
    let mut first = Call::new(
        &session,
        "investigate",
        "coding",
        "first-model",
        "fixture",
        ModelMetadata::default(),
        &[],
    );
    first.attempt = Some(first_attempt.clone());
    store.begin_model_call(&session, &mut first).unwrap();
    first.status = "request-failed".into();
    store.finish_model_call(&session, &first).unwrap();
    let first_error = store
        .event(
            &session,
            Some("investigate"),
            "provider.failure",
            &serde_json::json!({"call_id":first.id,"failure":Failure::local(Kind::RateLimit)})
                .to_string(),
        )
        .unwrap();
    let old_target = Target::from(&session);
    let parent = session.clone();
    store
        .fork(&mut session, first_error, "investigate")
        .unwrap();
    let excluded = store
        .event(&parent, None, "user.message", "late parent evidence")
        .unwrap();
    let attempt = store
        .begin_attempt(
            &session,
            "investigate",
            "id: investigate\nprompt: Second recorded definition\n",
            "fixture",
        )
        .unwrap();
    let mut current = Call::new(
        &session,
        "investigate",
        "coding",
        "second-model",
        "fixture",
        ModelMetadata::default(),
        &[],
    );
    current.attempt = Some(attempt.clone());
    store.begin_model_call(&session, &mut current).unwrap();
    current.status = "request-failed".into();
    store.finish_model_call(&session, &current).unwrap();
    store
        .event(
            &session,
            Some("investigate"),
            "provider.failure",
            &serde_json::json!({"call_id":current.id,"failure":Failure::local(Kind::Billing)})
                .to_string(),
        )
        .unwrap();
    session.status = "blocked".into();
    store.save(&session).unwrap();
    let target = Target::from(&session);
    let backend = LiveApplication::new(&store);
    let before = store.history(&session).unwrap();
    assert!(backend.query(&old_target, Query::Session).is_err());
    assert!(backend
        .query(&target, Query::EventBody { event: excluded })
        .is_err());
    assert!(
        matches!(backend.query(&target, Query::EventBody { event: first_error }).unwrap().value, Value::EventBody(body) if body.contains(&first.id))
    );
    let Value::ProviderEvidence(Some(historical)) = backend
        .query(
            &target,
            Query::ProviderEvidence {
                request: Some(first.id.clone()),
            },
        )
        .unwrap()
        .value
    else {
        panic!("historical provider error");
    };
    assert_eq!(historical.call, first.id);
    assert_eq!(historical.failure.kind, Kind::RateLimit);
    let Value::ProviderEvidence(Some(latest)) = backend
        .query(&target, Query::ProviderEvidence { request: None })
        .unwrap()
        .value
    else {
        panic!("current provider error");
    };
    assert_eq!(latest.call, current.id);
    assert_eq!(latest.failure.kind, Kind::Billing);
    assert!(backend
        .query(
            &target,
            Query::ProviderEvidence {
                request: Some("missing-call".into())
            }
        )
        .is_err());
    assert!(backend
        .query(
            &target,
            Query::TechnicalEvidence {
                attempt: Some(first_attempt)
            }
        )
        .is_err());
    let Value::TechnicalEvidence(evidence) = backend
        .query(
            &target,
            Query::TechnicalEvidence {
                attempt: Some(attempt),
            },
        )
        .unwrap()
        .value
    else {
        panic!("technical evidence");
    };
    assert_eq!(evidence.call.as_ref().unwrap().id, current.id);
    assert!(evidence
        .definition
        .as_ref()
        .unwrap()
        .1
        .contains("Second recorded definition"));
    assert!(matches!(
        backend.query(&target, Query::LatestSummary).unwrap().value,
        Value::LatestSummary(None)
    ));
    assert!(
        matches!(backend.query(&target, Query::ConversationDump).unwrap().value, Value::ConversationDump(dump) if dump.session.active_branch == session.active_branch && !dump.events.iter().any(|e| e.id == excluded))
    );
    assert!(
        matches!(backend.query(&target, Query::WorkspaceCopies).unwrap().value, Value::WorkspaceCopies(copies) if copies.rows.is_empty())
    );
    assert!(matches!(
        backend
            .query(&target, Query::CompareBranches)
            .unwrap()
            .value,
        Value::CompareBranches(_)
    ));
    assert!(matches!(
        backend
            .query(
                &target,
                Query::BudgetStatus {
                    config: Box::default()
                }
            )
            .unwrap()
            .value,
        Value::BudgetStatus(_)
    ));
    assert!(matches!(
        backend.query(&target, Query::ManagerContext).unwrap().value,
        Value::ManagerContext(_)
    ));
    let foreign = store.create("fix-bug", "Other", "investigate").unwrap();
    assert!(backend
        .query(
            &Target::from(&foreign),
            Query::ProviderEvidence {
                request: Some(first.id)
            }
        )
        .is_err());
    assert_eq!(store.history(&session).unwrap(), before);
    assert_eq!(
        store
            .usage_report(&session, crate::usage::Scope::Session)
            .unwrap()
            .calls
            .len(),
        2
    );
    std::fs::write(
        root.path().join(".greenlight/config.yaml"),
        "provider: [do-not-display-this-config-secret",
    )
    .unwrap();
    assert!(matches!(
        backend
            .query(
                &target,
                Query::BudgetStatus {
                    config: Box::default()
                }
            )
            .unwrap()
            .value,
        Value::BudgetStatus(_)
    ));
}

#[test]
fn application_exports_keep_literal_snapshots_and_native_checkpoint_guards() {
    let root = tempfile::tempdir().unwrap();
    crate::project::init(root.path()).unwrap();
    std::fs::create_dir(root.path().join(".git")).unwrap();
    let head = "a".repeat(40) + "\n";
    std::fs::write(root.path().join(".git/HEAD"), &head).unwrap();
    std::fs::write(root.path().join(".git/index"), "opaque unchanged index").unwrap();
    std::fs::write(
        root.path().join(".git/config"),
        "Not a parsed Git configuration",
    )
    .unwrap();
    let store = Store::open(root.path()).unwrap();
    let mut session = store.create("demo", "Goal", "work").unwrap();
    std::fs::write(root.path().join("file.txt"), "candidate\n").unwrap();
    store
        .add_change(
            &session,
            "work",
            "file.txt",
            Some("original\n"),
            "candidate\n",
        )
        .unwrap();
    store
        .add_artifact(&session, "work", "report.md", "Recorded report")
        .unwrap();
    store
        .event(
            &session,
            Some("work"),
            "verification.none",
            "No checks required",
        )
        .unwrap();
    let target = Target::from(&session);
    let backend = LiveApplication::new(&store);
    let before = store.history(&session).unwrap();
    for kind in [RecordedExport::NativePatch, RecordedExport::Verification] {
        let Submission::Exported { path } = backend
            .submit(Command::ExportRecorded {
                target: target.clone(),
                kind,
            })
            .unwrap()
        else {
            panic!("export path");
        };
        let text = std::fs::read_to_string(path).unwrap();
        match kind {
            RecordedExport::NativePatch => {
                assert!(text.contains("-original") && text.contains("+candidate"))
            }
            RecordedExport::Verification => assert!(text.contains("verification.none")),
        }
    }
    let literal = format!(
        "  touch {}\n# Unicode é 漢字\n  ",
        root.path().join("must-not-run").display()
    );
    let path = backend.save_text(TextExport::StoredText, &literal).unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), literal);
    assert!(!root.path().join("must-not-run").exists());
    let frozen = crate::conversation_dump::Dump::load(
        &store,
        &session.id,
        Some(&session.active_branch),
        false,
    )
    .unwrap()
    .markdown()
    .unwrap();
    assert_eq!(store.history(&session).unwrap(), before);
    let Submission::CheckpointRecorded { event } = backend
        .submit(Command::RecordCheckpoint {
            target: target.clone(),
            label: "  Explicit checkpoint é  ".into(),
        })
        .unwrap()
    else {
        panic!("checkpoint");
    };
    let checkpoint = store.git_checkpoint(&session, event).unwrap();
    assert_eq!(checkpoint.label, "  Explicit checkpoint é  ");
    assert_eq!(
        std::fs::read_to_string(root.path().join(".git/HEAD")).unwrap(),
        head
    );
    assert_eq!(
        std::fs::read_to_string(root.path().join(".git/index")).unwrap(),
        "opaque unchanged index"
    );
    assert_eq!(
        std::fs::read_to_string(root.path().join("file.txt")).unwrap(),
        "candidate\n"
    );
    let owner = store.claim_execution(&session.id, None).unwrap();
    assert!(backend
        .submit(Command::RecordCheckpoint {
            target: target.clone(),
            label: "busy".into()
        })
        .is_err());
    store.finish_execution(&session.id, &owner, None).unwrap();
    drop(owner);
    let cutoff = store.history(&session).unwrap().last().unwrap().0;
    store.fork(&mut session, cutoff, "work").unwrap();
    let before = store.history(&session).unwrap();
    for kind in [RecordedExport::NativePatch, RecordedExport::Verification] {
        assert!(backend
            .submit(Command::ExportRecorded {
                target: target.clone(),
                kind
            })
            .is_err());
    }
    assert!(backend
        .submit(Command::RecordCheckpoint {
            target,
            label: "stale".into()
        })
        .is_err());
    let path = backend
        .save_text(TextExport::Conversation, &frozen)
        .unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), frozen);
    assert_eq!(store.history(&session).unwrap(), before);
    assert!(store
        .usage_report(&session, crate::usage::Scope::Session)
        .unwrap()
        .calls
        .is_empty());
}

#[cfg(unix)]
#[test]
fn application_text_publication_rejects_size_and_symlink_destinations_without_partial_outputs() {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    let mut store = Store::open(root.path()).unwrap();
    store.limits.blob_bytes = 4;
    store.limits.export_bytes = 4;
    let backend = LiveApplication::new(&store);
    for kind in [TextExport::StoredText, TextExport::Conversation] {
        assert!(backend.save_text(kind, "12345").is_err());
    }
    assert!(!store.directory.join("blobs").exists());
    assert!(!root.path().join(".greenlight/exports").exists());
    let outside = tempfile::tempdir().unwrap();
    symlink(outside.path(), store.directory.join("blobs")).unwrap();
    symlink(outside.path(), root.path().join(".greenlight/exports")).unwrap();
    for kind in [TextExport::StoredText, TextExport::Conversation] {
        assert!(backend.save_text(kind, "safe").is_err());
    }
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
}
