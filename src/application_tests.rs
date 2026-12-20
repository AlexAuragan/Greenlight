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
        .query(
            &target,
            Query::AttemptWindow {
                attempt,
                step: "review".into(),
            },
        )
        .unwrap()
        .unpack(&target)
        .unwrap();
    assert!(matches!(value, Value::AttemptWindow(Some(_))));
    let (_, value) = backend
        .query(&target, Query::EventLocation { event })
        .unwrap()
        .unpack(&target)
        .unwrap();
    assert!(matches!(value, Value::EventLocation(location) if location.branch == target.branch));
    assert_eq!(store.history(&session).unwrap(), before);
    let foreign = store.create("demo", "foreign", "review").unwrap();
    let foreign_event = store
        .event(&foreign, None, "user.message", "foreign")
        .unwrap();
    assert!(backend
        .query(
            &target,
            Query::EventLocation {
                event: foreign_event
            }
        )
        .is_err());
    assert!(backend
        .query(
            &target,
            Query::AttemptWindow {
                attempt: "unknown".into(),
                step: "different".into()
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
