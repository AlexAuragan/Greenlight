use super::*;
use crate::{
    context_plan::Transcript,
    engine::Engine,
    parallel_review::{ChildRun, Job},
    provider::Script,
};
use std::{
    fs,
    sync::{atomic::AtomicBool, Arc, Mutex},
};
struct Fixture {
    root: tempfile::TempDir,
    engine: Engine,
    s: Session,
    _owner: crate::session_execution::ExecutionOwner,
    _guards: Vec<crate::approval_context::Guard>,
    source: Checkpoint,
    plan: i64,
    original: Vec<Value>,
    script: Arc<Mutex<Script>>,
}
impl Fixture {
    fn new(staged: bool) -> Self {
        Self::sized(staged, false, false)
    }
    fn sized(staged: bool, large: bool, legacy: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("workflows/demo")).unwrap();
        fs::write(root.path().join("greenlight.yaml"), "provider:\n  model: fixture\n  auth: none\n  base_url: http://127.0.0.1:9/v1\nmodel_roles:\n  summarizer: memory-fixture\n").unwrap();
        fs::write(
            root.path().join("workflows/demo/workflow.yaml"),
            "id: demo\ntitle: Child memory\nstart: review\nsteps: [review]\n",
        )
        .unwrap();
        fs::write(
            root.path().join("workflows/demo/review.md"),
            "---\nid: review\ntools: [read]\nverification: {type: none}\n---\nRead honestly\n",
        )
        .unwrap();
        let mut engine = Engine::open(root.path()).unwrap();
        let s = engine
            .store
            .create("demo", "Keep literal human constraints", "review")
            .unwrap();
        let owner = engine.store.claim_execution(&s.id, None).unwrap();
        let attempt = engine
            .store
            .begin_attempt(&s, "review", "fixture", "fixture")
            .unwrap();
        engine.store.advertise_steering().unwrap();
        engine
            .store
            .open_guidance_boundary(
                &s,
                "review",
                &crate::config::load_workflow(root.path(), "demo").unwrap(),
            )
            .unwrap();
        let (context, parent) = engine.store.approval_context(&s, "review").unwrap();
        let (context, guard) = context.fork(Some("left")).unwrap();
        let mut original = vec![
            json!({"role":"system","content":crate::child_agent::SYSTEM}),
            json!({"role":"user","content":json!({"goal":s.goal,"artifacts":[]}).to_string()}),
        ];
        let mut transcript = Transcript::default();
        transcript.observe(&original).unwrap();
        for _ in 0..if large { 8 } else { 4 } {
            let start = original.len();
            original.push(
                json!({"role":"assistant","content":"action: tool\ntool: read\npath: source.txt"}),
            );
            original.push(json!({"role":"user","content":"read returned:\nTool returned evidence\n".repeat(if large { 1500 } else { 150 })}));
            transcript.complete(&original, start).unwrap();
        }
        let mut state = crate::child_agent::State::default();
        if staged {
            state.source = Some(crate::child_agent::Source {
                workflow: "child".into(),
                step: "first".into(),
                output: "first.md".into(),
                steps: ["first", "second"]
                    .iter()
                    .map(|id| crate::child_agent::Stage {
                        provider_profile: None,
                        kind: Default::default(),
                        id: (*id).into(),
                        prompt: "Read honestly".into(),
                        output: format!("{id}.md"),
                        model: None,
                        inputs: vec![],
                        command: None,
                        definition: None,
                        review: None,
                    })
                    .collect(),
            });
        }
        let job = Job {
            provider_profile: None,
            agent: Some(state),
            id: "left".into(),
            output: "report.md".into(),
            model: "fixture".into(),
            messages: original.clone(),
            report: None,
        };
        let mut sibling = job.clone();
        sibling.id = "right".into();
        *engine.frame.borrow_mut() = Frame::ParallelReview {
            baseline: if legacy {
                engine
                    .continuation_fingerprint_like(&s, &"0".repeat(64))
                    .unwrap()
            } else {
                engine.continuation_fingerprint(&s).unwrap()
            },
            jobs: vec![job.clone(), sibling],
        };
        let source = engine
            .checkpoint(
                &s,
                "review",
                crate::parallel_review::PURPOSE,
                "fixture",
                &[],
                None,
            )
            .unwrap()
            .unwrap();
        let started = engine
            .store
            .event(
                &s,
                Some("review"),
                "parallel.review-started",
                &json!({"job":"left","run":"run-left","owner":engine.store.steering(&s).unwrap().unwrap().token,"attempt":attempt})
                    .to_string(),
            )
            .unwrap();
        engine
            .record_child_context(
                &s,
                "review",
                crate::context_child::Snapshot {
                    job: &job,
                    run: &ChildRun {
                        context,
                        stop: Arc::new(AtomicBool::new(false)),
                        owner: &engine.store.steering(&s).unwrap().unwrap().token,
                        run: "run-left",
                        started,
                    },
                    transcript: &transcript,
                    member: None,
                },
            )
            .unwrap();
        let plan = engine
            .store
            .history(&s)
            .unwrap()
            .iter()
            .rev()
            .find(|e| e.2 == "context.child-plan")
            .unwrap()
            .0;
        let script = Arc::new(Mutex::new(Script {
            responses: vec![Ok("* closed fixture evidence; no tests run".into())].into(),
            ..Default::default()
        }));
        engine.provider.script = Some(script.clone());
        Self {
            root,
            engine,
            s,
            _owner: owner,
            _guards: vec![parent, guard],
            source,
            plan,
            original,
            script,
        }
    }
    async fn generate(&self) -> String {
        self.engine
            .generate_context_memory(&self.s.id, self.plan)
            .await
            .unwrap()
    }
    fn frame(&self, id: &str) -> Frame {
        let candidate = self.engine.store.context_memory(&self.s, id).unwrap();
        let mut frame = self.source.frame.clone();
        let Frame::ParallelReview { jobs, .. } = &mut frame else {
            unreachable!()
        };
        jobs[0].messages = load_messages(
            &self.engine.store,
            candidate.retained_projection.as_ref().unwrap(),
        )
        .unwrap();
        jobs[0].agent.as_mut().unwrap().projection = Some(id.into());
        frame
    }
    fn publish(&self, frame: Frame) -> Result<Checkpoint> {
        *self.engine.frame.borrow_mut() = frame;
        self.engine
            .checkpoint(
                &self.s,
                "review",
                crate::parallel_review::PURPOSE,
                "fixture",
                &[],
                None,
            )?
            .context("Missing checkpoint")
    }
}
#[tokio::test]
async fn child_candidate_is_read_only_and_projection_roundtrips_with_exact_phase_input() {
    let f = Fixture::new(false);
    let id = f.generate().await;
    assert_eq!(f.script.lock().unwrap().requests.len(), 1);
    assert_eq!(
        f.engine
            .store
            .pending_continuation(&f.s, false)
            .unwrap()
            .unwrap()
            .id,
        f.source.id
    );
    let candidate = f.engine.store.context_memory(&f.s, &id).unwrap();
    assert_eq!(candidate.schema_version, 14);
    for variant in 0..3 {
        let mut corrupt = candidate.clone();
        match variant {
            0 => corrupt.actor.as_mut().unwrap().job = "right".into(),
            1 => {
                corrupt.retained_projection.as_mut().unwrap()[2] =
                    corrupt.original_messages[2].clone()
            }
            _ => corrupt.source_checkpoint.as_mut().unwrap().id = "changed".into(),
        }
        let blob = conversation_dump::save_message(
            &f.engine.store,
            &serde_json::to_value(corrupt).unwrap(),
        )
        .unwrap();
        f.engine
            .store
            .event(
                &f.s,
                Some("review"),
                "context.memory",
                &json!({"blob":blob,"messages":[blob]}).to_string(),
            )
            .unwrap();
        assert!(f.engine.store.context_memory(&f.s, &blob).is_err());
    }
    let frame = f.frame(&id);
    let Frame::ParallelReview { jobs, .. } = &frame else {
        unreachable!()
    };
    assert_eq!(&jobs[0].messages[..2], &f.original[..2]);
    assert_eq!(&jobs[0].messages[3..], &f.original[6..]);
    assert_eq!(jobs[1].messages, f.original);
    assert_eq!(
        jobs[0]
            .agent
            .as_ref()
            .unwrap()
            .prepare_messages(&jobs[0].messages, &jobs[0].output),
        load_messages(&f.engine.store, &candidate.prepared_messages).unwrap()
    );
    let cp = f.publish(frame).unwrap();
    assert_eq!(cp.schema_version, 16);
    f.engine.store.history_materializations.set(0);
    assert!(f.engine.store.reviewer_snapshot(&f.s).unwrap().is_some());
    assert_eq!(
        f.engine.store.history_materializations.get(),
        1,
        "Projected candidate/plan/provenance checks must reuse the observation history"
    );
    f.engine.store.checkpoint_decodes.set(0);
    f.engine.store.history_materializations.set(0);
    assert!(f.engine.store.reviewer_overview(&f.s).unwrap().is_some());
    assert_eq!(
        f.engine.store.checkpoint_decodes.get(),
        3,
        "Overview plus candidate and plan source frames retain native validation"
    );
    assert_eq!(f.engine.store.history_materializations.get(), 1);
    f.engine.validate_continuation(&f.s, &cp).unwrap();
    let reopened = Store::open(f.root.path()).unwrap();
    reopened
        .validate_child_projections(&f.s, &cp, true)
        .unwrap();
    assert_eq!(
        reopened
            .context_memory(&f.s, &id)
            .unwrap()
            .original_messages,
        candidate.original_messages
    );
    let mut root = cp.clone();
    root.schema_version = 15;
    root.purpose = "coding".into();
    let messages = load_messages(&f.engine.store, &candidate.prepared_messages).unwrap();
    root.messages = messages.clone();
    root.frame = Frame::Coding {
        projection: Some(id),
        messages,
        response: None,
    };
    assert!(reopened.validate_projected_checkpoint(&f.s, &root).is_err());
}
#[tokio::test]
async fn publication_rejects_sibling_changes_wrong_target_guidance_and_sent_input() {
    let f = Fixture::new(false);
    let id = f.generate().await;
    let mut changed = f.frame(&id);
    let Frame::ParallelReview { jobs, .. } = &mut changed else {
        unreachable!()
    };
    jobs[1]
        .messages
        .push(json!({"role":"user","content":"unrelated sibling change"}));
    assert!(f
        .publish(changed)
        .err()
        .unwrap()
        .to_string()
        .contains("siblings"));
    let mut wrong = f.frame(&id);
    let Frame::ParallelReview { jobs, .. } = &mut wrong else {
        unreachable!()
    };
    jobs.swap(0, 1);
    jobs[0].agent.as_mut().unwrap().projection = Some(id.clone());
    assert!(f.publish(wrong).is_err());
    assert_eq!(
        f.engine
            .store
            .pending_continuation(&f.s, false)
            .unwrap()
            .unwrap()
            .id,
        f.source.id
    );
    f.engine.frame.replace(f.source.frame.clone());
    f.script
        .lock()
        .unwrap()
        .responses
        .push_back(Ok("temporary response".into()));
    f.engine
        .dispatch_model_call(
            &f.s,
            "review",
            crate::parallel_review::PURPOSE,
            "fixture",
            &f.original,
            None,
        )
        .await
        .unwrap();
    assert!(f
        .publish(f.frame(&id))
        .err()
        .unwrap()
        .to_string()
        .contains("exact retry"));
}
#[tokio::test]
async fn child_projection_archives_on_stage_advance_and_does_not_leak_into_next_stage() {
    let f = Fixture::new(true);
    let id = f.generate().await;
    let cp = f.publish(f.frame(&id)).unwrap();
    let mut frame = cp.frame.clone();
    let Frame::ParallelReview { jobs, .. } = &mut frame else {
        unreachable!()
    };
    let state = jobs[0].agent.as_mut().unwrap();
    state.draft = Some("Report, not verified".into());
    state.pending = Some("action: finish\nsummary: done".into());
    assert!(crate::child_agent::advance(&mut jobs[0], "fixture", None).unwrap());
    let state = jobs[0].agent.as_ref().unwrap();
    assert!(state.projection.is_none());
    assert_eq!(state.completed[0].projection.as_deref(), Some(id.as_str()));
    assert_eq!(jobs[0].messages.len(), 2);
    let advanced = f.publish(frame).unwrap();
    f.engine.validate_continuation(&f.s, &advanced).unwrap();
    let mut corrupt = advanced.clone();
    let Frame::ParallelReview { jobs, .. } = &mut corrupt.frame else {
        unreachable!()
    };
    jobs[0].agent.as_mut().unwrap().completed[0].messages[2]["content"] = "changed".into();
    assert!(f
        .engine
        .store
        .validate_child_projections(&f.s, &corrupt, true)
        .is_err());
}
#[tokio::test]
async fn failed_checkpoint_publication_rolls_back_child_link_and_original_slot() {
    let f = Fixture::new(false);
    let id = f.generate().await;
    f.engine.store.db.execute_batch("CREATE TEMP TRIGGER fail_projection BEFORE INSERT ON events WHEN NEW.kind='continuation.state' BEGIN SELECT RAISE(FAIL,'fixture publication failure'); END;").unwrap();
    assert!(f.publish(f.frame(&id)).is_err());
    assert_eq!(
        f.engine
            .store
            .pending_continuation(&f.s, false)
            .unwrap()
            .unwrap()
            .id,
        f.source.id
    );
    assert!(!f
        .engine
        .store
        .history(&f.s)
        .unwrap()
        .iter()
        .any(|e| e.2 == "context.child-projection-linked"));
}

#[tokio::test]
async fn queued_guidance_and_renewed_child_run_prevent_first_publication() {
    let f = Fixture::new(false);
    let id = f.generate().await;
    f.engine
        .store
        .queue_reviewer_guidance(
            f.root.path(),
            &f.s,
            &f.source.id,
            "left",
            "Literal new constraint",
        )
        .unwrap();
    assert!(f
        .publish(f.frame(&id))
        .err()
        .unwrap()
        .to_string()
        .contains("guidance"));
    let f = Fixture::new(false);
    let id = f.generate().await;
    f.engine.store.event(&f.s,Some("review"),"parallel.review-started",&json!({"job":"left","run":"renewed","owner":f.engine.store.steering(&f.s).unwrap().unwrap().token,"attempt":f.source.attempt}).to_string()).unwrap();
    assert!(f
        .publish(f.frame(&id))
        .err()
        .unwrap()
        .to_string()
        .contains("run changed"));
}
#[tokio::test]
async fn child_links_cannot_be_removed_reused_or_downgraded() {
    let f = Fixture::new(false);
    let id = f.generate().await;
    let cp = f.publish(f.frame(&id)).unwrap();
    let mut downgraded = cp.clone();
    downgraded.schema_version = 14;
    assert!(f.engine.store.save_continuation(&f.s, &downgraded).is_err());
    let mut dropped = cp.frame.clone();
    let Frame::ParallelReview { jobs, .. } = &mut dropped else {
        unreachable!()
    };
    jobs[0].agent.as_mut().unwrap().projection = None;
    assert!(f
        .publish(dropped)
        .err()
        .unwrap()
        .to_string()
        .contains("cannot be dropped"));
    let mut reused = cp.frame.clone();
    let Frame::ParallelReview { jobs, .. } = &mut reused else {
        unreachable!()
    };
    jobs[1].agent.as_mut().unwrap().projection = Some(id);
    assert!(f.publish(reused).is_err());
}
#[tokio::test]
async fn projected_phase_changes_and_retained_response_survive_reopen() {
    let f = Fixture::new(false);
    let id = f.generate().await;
    let cp = f.publish(f.frame(&id)).unwrap();
    let mut frame = cp.frame.clone();
    let Frame::ParallelReview { jobs, .. } = &mut frame else {
        unreachable!()
    };
    jobs[0].agent.as_mut().unwrap().draft = Some("Draft is evidence, not verification".into());
    let actor = Actor::job(
        &jobs[0],
        "run-left",
        &f.engine.store.steering(&f.s).unwrap().unwrap().token,
        "fixture-scope",
    );
    let messages = actor.prepare(&jobs[0].messages);
    assert_ne!(
        messages,
        load_messages(
            &f.engine.store,
            &f.engine
                .store
                .context_memory(&f.s, &id)
                .unwrap()
                .prepared_messages
        )
        .unwrap()
    );
    f.script
        .lock()
        .unwrap()
        .responses
        .push_back(Ok("action: finish\nsummary: done".into()));
    let raw = f
        .engine
        .dispatch_prepared_call(
            &f.s,
            "review",
            crate::parallel_review::PURPOSE,
            "fixture",
            crate::engine::ModelRequest {
                input: crate::prepared_input::Input::Values(&messages),
                actor: Some(&actor),
                interaction: None,
            },
            &f.engine.provider,
        )
        .await
        .unwrap();
    jobs[0].agent.as_mut().unwrap().pending = Some(raw);
    let retained = f.publish(frame).unwrap();
    let reopened = Store::open(f.root.path()).unwrap();
    let saved = reopened.pending_continuation(&f.s, false).unwrap().unwrap();
    assert_eq!(saved.id, retained.id);
    reopened
        .validate_child_projections(&f.s, &saved, true)
        .unwrap();
    let Frame::ParallelReview { jobs, .. } = &saved.frame else {
        unreachable!()
    };
    assert_eq!(actor.prepare(&jobs[0].messages), messages);
    assert_eq!(
        jobs[0].agent.as_ref().unwrap().pending.as_deref(),
        Some("action: finish\nsummary: done")
    );
    assert_eq!(f.script.lock().unwrap().requests.len(), 2);
}

#[tokio::test]
async fn manager_slot_is_independent_and_completed_group_can_enter_verification() {
    let f = Fixture::new(false);
    let id = f.generate().await;
    let cp = f.publish(f.frame(&id)).unwrap();
    *f.engine.frame.borrow_mut() = Frame::Manager;
    let manager = f
        .engine
        .checkpoint(
            &f.s,
            "review",
            "manager",
            "fixture",
            &[],
            Some(("message", "route")),
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        f.engine
            .store
            .pending_continuation(&f.s, true)
            .unwrap()
            .unwrap()
            .id,
        manager.id
    );
    assert_eq!(
        f.engine
            .store
            .pending_continuation(&f.s, false)
            .unwrap()
            .unwrap()
            .id,
        cp.id
    );
    assert!(f
        .publish(Frame::Verify {
            summary: "premature".into()
        })
        .is_err());
    let mut completed = cp.frame;
    let Frame::ParallelReview { jobs, .. } = &mut completed else {
        unreachable!()
    };
    for job in jobs {
        job.report = Some("Unverified report".into());
    }
    let completed = f.publish(completed).unwrap();
    f.publish(Frame::Verify {
        summary: "Model-authored reports returned; no validation claimed".into(),
    })
    .unwrap();
    let reopened = Store::open(f.root.path()).unwrap();
    reopened
        .validate_child_projections(&f.s, &completed, true)
        .unwrap();
}

#[tokio::test]
async fn bounded_child_prefix_binds_both_phase_forms_and_preserves_sibling_and_suffix() {
    let f = Fixture::sized(false, true, false);
    let id = f.generate().await;
    let candidate = f.engine.store.context_memory(&f.s, &id).unwrap();
    assert_eq!(candidate.schema_version, 14);
    let selected = candidate.selection.as_ref().unwrap();
    assert!(!selected.is_empty() && selected.len() < 6);
    let frame = f.frame(&id);
    let Frame::ParallelReview { jobs, .. } = &frame else {
        unreachable!()
    };
    let first = selected[0].start;
    let end = selected.last().unwrap().end;
    assert_eq!(&jobs[0].messages[..first], &f.original[..first]);
    assert_eq!(&jobs[0].messages[first + 1..], &f.original[end..]);
    assert_eq!(jobs[1].messages, f.original);
    let cp = f.publish(frame).unwrap();
    let reopened = Store::open(f.root.path()).unwrap();
    reopened
        .validate_child_projections(&f.s, &cp, true)
        .unwrap();
    assert_eq!(
        reopened.context_memory(&f.s, &id).unwrap().selection,
        candidate.selection
    );
}

#[tokio::test]
async fn old_child_memory_versions_remain_reopenable_after_scoped_prompt_upgrade() {
    for (large, contract) in [
        (false, crate::context_memory::Contract::Legacy),
        (true, crate::context_memory::Contract::Legacy),
        (false, crate::context_memory::Contract::Selected),
        (true, crate::context_memory::Contract::Selected),
        (false, crate::context_memory::Contract::Grounded),
        (true, crate::context_memory::Contract::Grounded),
        (false, crate::context_memory::Contract::Bullets),
        (true, crate::context_memory::Contract::Bullets),
        (false, crate::context_memory::Contract::SourceBullets),
        (true, crate::context_memory::Contract::SourceBullets),
    ] {
        let f = Fixture::sized(false, large, false);
        let id =
            crate::context_memory::tests::historical_candidate(&f.engine, &f.s, f.plan, contract)
                .await;
        let candidate = f.engine.store.context_memory(&f.s, &id).unwrap();
        assert_eq!(
            candidate.schema_version,
            if contract == crate::context_memory::Contract::SourceBullets {
                12
            } else if contract == crate::context_memory::Contract::Bullets {
                10
            } else if contract == crate::context_memory::Contract::Grounded {
                8
            } else if contract == crate::context_memory::Contract::Selected {
                6
            } else if large {
                4
            } else {
                2
            }
        );
        let cp = f.publish(f.frame(&id)).unwrap();
        Store::open(f.root.path())
            .unwrap()
            .validate_child_projections(&f.s, &cp, true)
            .unwrap();
    }
}

#[tokio::test]
async fn legacy_supervisor_identity_survives_child_memory_generation_and_publication() {
    let f = Fixture::sized(false, false, true);
    assert!(!f.source.fingerprint.starts_with("v2:"));
    let id = f.generate().await;
    let saved = f.publish(f.frame(&id)).unwrap();
    assert_eq!(saved.schema_version, 16);
    assert_eq!(saved.fingerprint, f.source.fingerprint);
    let reopened = Engine::open(f.root.path()).unwrap();
    reopened.validate_continuation(&f.s, &saved).unwrap();
    assert_eq!(f.script.lock().unwrap().requests.len(), 1);
}
