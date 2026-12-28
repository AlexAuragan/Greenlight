//! Historical diagnostic for revision 67a00fa, not the current regression suite.
//! It asserts pre-fix behavior. No inference, external services or tool execution.
use crate::{
    application::{Application, LiveApplication, Query, Target},
    engine::Engine,
    store::Store,
};
use serde_json::json;
use std::{fs, time::Instant};
fn timed(mut run: impl FnMut(), repetitions: usize) -> f64 {
    let start = Instant::now();
    for _ in 0..repetitions {
        run();
    }
    start.elapsed().as_secs_f64() * 1000.0 / repetitions as f64
}
#[test]
fn review_budget_disk_identity_and_read_costs() {
    let root = tempfile::tempdir().unwrap();
    crate::project::init(root.path()).unwrap();
    let mut engine = Engine::open(root.path()).unwrap();
    let session = engine
        .store
        .create("fix-bug", "review fixture", "investigate")
        .unwrap();
    let model = engine.cfg.provider.model.clone();
    *engine.frame.borrow_mut() = crate::continuation::Frame::Coding {
        projection: None,
        messages: vec![json!({"role":"user","content":"review fixture"})],
        response: None,
    };
    let checkpoint = engine
        .checkpoint(
            &session,
            "investigate",
            "coding",
            &model,
            &[json!({"role":"user","content":"review fixture"})],
            None,
        )
        .unwrap()
        .unwrap();
    engine.validate_continuation(&session, &checkpoint).unwrap();
    engine.cfg.budgets.session.requests = Some(100);
    let in_memory_change_accepted = engine.validate_continuation(&session, &checkpoint).is_ok();
    let config = root.path().join(".greenlight/config.yaml");
    let original = fs::read_to_string(&config).unwrap();
    fs::write(
        &config,
        format!("{original}\nbudgets:\n  session:\n    requests: 100\n"),
    )
    .unwrap();
    let reopened = Engine::open(root.path()).unwrap();
    let disk_change = reopened
        .validate_continuation(&session, &checkpoint)
        .map_err(|error| format!("{error:#}"));
    println!(
        "REVIEW_BUDGET {}",
        json!({"memory_change_accepted":in_memory_change_accepted,"disk_change_accepted":disk_change.is_ok(),"disk_error":disk_change.err()})
    );
    assert!(in_memory_change_accepted);
    assert!(reopened
        .validate_continuation(&session, &checkpoint)
        .is_err());
    // Restore config for observation-only timings.
    fs::write(&config, &original).unwrap();
    let store = Store::open(root.path()).unwrap();
    let application = LiveApplication::new(&store);
    let target = Target::from(&session);
    for events in [100usize, 1000, 10000] {
        let count: i64 = store
            .db
            .query_row("SELECT count(*) FROM events", [], |row| row.get(0))
            .unwrap();
        let tx = store.db.unchecked_transaction().unwrap();
        for index in count..events as i64 {
            store
                .event(
                    &session,
                    Some("investigate"),
                    "review.fixture",
                    &format!("{index}: {}", "data ".repeat(100)),
                )
                .unwrap();
        }
        tx.commit().unwrap();
        store.history(&session).unwrap();
        let history_ms = timed(
            || {
                std::hint::black_box(store.history(&session).unwrap());
            },
            20,
        );
        let workspace_ms = timed(
            || {
                std::hint::black_box(application.query(&target, Query::Workspace).unwrap());
            },
            10,
        );
        let reviewer_ms = timed(
            || {
                std::hint::black_box(application.query(&target, Query::Reviewers).unwrap());
            },
            10,
        );
        let project_ms = timed(
            || {
                std::hint::black_box(application.project().unwrap());
            },
            10,
        );
        println!(
            "REVIEW_READ {}",
            json!({"events":events,"cached_history_ms":history_ms,"workspace_query_ms":workspace_ms,"project_query_ms":project_ms,"reviewer_query_ms":reviewer_ms})
        );
    }
}
#[test]
fn review_trace_and_checkpoint_growth() {
    let root = tempfile::tempdir().unwrap();
    crate::project::init(root.path()).unwrap();
    let store = Store::open(root.path()).unwrap();
    let session = store.create("fix-bug", "fixture", "investigate").unwrap();
    let mut messages = vec![json!({"role":"system","content":"fixed context"})];
    let mut sizes = vec![];
    for turn in 1..=64 {
        messages.push(
            json!({"role":"assistant","content":format!("turn {turn}: {}", "x".repeat(1024))}),
        );
        let checkpoint = crate::continuation::Checkpoint {
            schema_version: 1,
            id: format!("checkpoint-{turn}"),
            session: session.id.clone(),
            branch: session.active_branch.clone(),
            step: "investigate".into(),
            attempt: None,
            purpose: "coding".into(),
            model: "fixture".into(),
            messages: messages.clone(),
            interaction: None,
            frame: crate::continuation::Frame::Coding {
                projection: None,
                messages: messages.clone(),
                response: None,
            },
            checks: vec![],
            fingerprint: "fixture".into(),
            cooldown_until: None,
        };
        let bytes = serde_json::to_vec(&checkpoint).unwrap().len();
        sizes.push(bytes);
        store.save_continuation(&session, &checkpoint).unwrap();
        if [8, 16, 32, 64].contains(&turn) {
            println!(
                "REVIEW_CHECKPOINT {}",
                json!({"turn":turn,"last_checkpoint_bytes":bytes,"cumulative_checkpoint_bytes":sizes.iter().sum::<usize>(),"current_messages_bytes":serde_json::to_vec(&messages).unwrap().len()})
            );
        }
    }
    let once = timed(
        || {
            crate::conversation_dump::record_request(
                &store,
                &session,
                "investigate",
                "fixture-call",
                "coding",
                "fixture",
                &messages,
            )
            .unwrap()
        },
        1,
    );
    let repeated = timed(
        || {
            crate::conversation_dump::record_request(
                &store,
                &session,
                "investigate",
                "fixture-call",
                "coding",
                "fixture",
                &messages,
            )
            .unwrap()
        },
        10,
    );
    println!(
        "REVIEW_TRACE {}",
        json!({"messages":messages.len(),"first_record_ms":once,"repeated_record_ms":repeated})
    );
}
#[test]
fn review_usage_aggregation_and_scan_costs() {
    let root = tempfile::tempdir().unwrap();
    crate::project::init(root.path()).unwrap();
    let engine = Engine::open(root.path()).unwrap();
    let session = engine
        .store
        .create("fix-bug", "fixture", "investigate")
        .unwrap();
    let mut call = crate::usage::Call::new(
        &session,
        "investigate",
        "coding",
        "fixture",
        "fixture",
        Default::default(),
        &[],
    );
    let mut created = 0;
    for count in [100, 1000, 5000] {
        let tx = engine.store.db.unchecked_transaction().unwrap();
        while created < count {
            call.id = format!("review-{created}");
            engine.store.begin_model_call(&session, &mut call).unwrap();
            created += 1;
        }
        tx.commit().unwrap();
        let usage_ms = timed(
            || {
                std::hint::black_box(
                    engine
                        .store
                        .usage_report(&session, crate::usage::Scope::Session)
                        .unwrap(),
                );
            },
            5,
        );
        println!(
            "REVIEW_USAGE {}",
            json!({"calls":count,"usage_report_ms":usage_ms})
        );
    }
    let source = root.path().join("source");
    fs::create_dir(&source).unwrap();
    for index in 0..64 {
        fs::write(
            source.join(format!("file-{index}.txt")),
            "a".repeat(128 * 1024),
        )
        .unwrap();
    }
    let scan = crate::workspace::scan(root.path()).unwrap();
    let scan_ms = timed(
        || {
            std::hint::black_box(crate::workspace::scan(root.path()).unwrap());
        },
        5,
    );
    println!(
        "REVIEW_SCAN {}",
        json!({"files":scan.scan_stats.as_ref().unwrap().files,"bytes":scan.scan_stats.as_ref().unwrap().bytes_hashed,"scan_ms":scan_ms})
    );
}
