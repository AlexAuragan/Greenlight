use super::*;

#[tokio::test]
async fn child_conversation_real_tool_results_and_raw_returns_are_isolated_from_sibling() {
    fn respond_scoped(messages: &[Value]) -> std::result::Result<String, String> {
        let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        let own = packet["review_job"] == "correctness";
        match messages.len() {
            2 => Ok(format!(
                "action: tool\ntool: read\npath: {}",
                if own { "own.txt" } else { "other.txt" }
            )),
            4 => Ok(format!(
                "action: artifact\nname: {}\ncontent: {}",
                packet["output"].as_str().unwrap(),
                if own {
                    "OWN_RETURN_MARKER"
                } else {
                    "OTHER_RETURN_MARKER"
                }
            )),
            6 => Ok("action: finish".into()),
            _ => panic!("unexpected scoped conversation"),
        }
    }
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), true);
    fs::write(root.path().join("own.txt"), "OWN_TOOL_OUTPUT").unwrap();
    fs::write(root.path().join("other.txt"), "OTHER_TOOL_OUTPUT").unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(respond_scoped);
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    let snapshot = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
    let before = engine.store.history(&done).unwrap().len();
    let text = engine
        .store
        .child_conversation(&done, &snapshot, 0)
        .unwrap();
    assert!(text.contains("OWN_TOOL_OUTPUT"));
    assert!(text.contains("OWN_RETURN_MARKER"));
    assert!(text.contains("Returned model text · not proof of execution"));
    assert!(text.contains("parallel.child-tool-requested"));
    assert!(!text.contains("OTHER_TOOL_OUTPUT"));
    assert!(!text.contains("OTHER_RETURN_MARKER"));
    let other = engine
        .store
        .child_conversation(&done, &snapshot, 1)
        .unwrap();
    assert!(other.contains("OTHER_TOOL_OUTPUT"));
    assert!(!other.contains("OWN_TOOL_OUTPUT"));
    assert_eq!(calls.lock().unwrap().requests.len(), 6);
    assert_eq!(engine.store.history(&done).unwrap().len(), before);
}
#[tokio::test]
async fn child_conversation_distinguishes_queued_input_and_keeps_capture_frozen() {
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), false);
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(question_response);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    let old = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    let question = old.jobs()[0]
        .agent
        .as_ref()
        .unwrap()
        .question
        .as_ref()
        .unwrap();
    engine
        .store
        .answer_child_question(
            root.path(),
            &paused,
            old.checkpoint.attempt.as_deref().unwrap(),
            "correctness",
            &question.id,
            "QUEUED_REPLY_MARKER",
        )
        .unwrap();
    engine
        .store
        .queue_reviewer_guidance(
            root.path(),
            &paused,
            &old.checkpoint.id,
            "correctness",
            "QUEUED_GUIDANCE_MARKER",
        )
        .unwrap();
    let frozen = engine.store.child_conversation(&paused, &old, 0).unwrap();
    assert!(!frozen.contains("QUEUED_REPLY_MARKER"));
    assert!(!frozen.contains("QUEUED_GUIDANCE_MARKER"));
    let fresh = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    let text = engine.store.child_conversation(&paused, &fresh, 0).unwrap();
    assert!(text.contains("Queued input · NOT YET DELIVERED"));
    assert!(text.contains("QUEUED_REPLY_MARKER"));
    assert!(text.contains("QUEUED_GUIDANCE_MARKER"));
    let confirmed = text
        .split("## Recorded dispatches and scoped events")
        .next()
        .unwrap();
    assert!(!confirmed.contains("QUEUED_REPLY_MARKER"));
    assert!(!confirmed.contains("QUEUED_GUIDANCE_MARKER"));
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
}
#[tokio::test]
async fn child_conversation_retains_exact_provider_diagnostic_and_labels_missing_payloads() {
    let (_root, mut engine, s) = fixture();
    let calls = script(&mut engine, vec![]);
    let body = r#"{"error":{"message":"OWN_PROVIDER_DIAGNOSTIC","type":"bad_request"}}"#;
    let mut failure = crate::provider::Completion::parse(400, body).unwrap();
    failure.failure.as_mut().unwrap().diagnostic =
        Some(crate::provider_diagnostic::Diagnostic::capture(
            body,
            &reqwest::header::HeaderMap::new(),
            "",
        ));
    calls.lock().unwrap().completions.push_back(failure);
    calls.lock().unwrap().completions.push_back(
        crate::provider::Completion::parse(
            200,
            r#"{"choices":[{"message":{"content":"SIBLING_RETURN_ONLY"}}]}"#,
        )
        .unwrap(),
    );
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    let snapshot = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    let text = engine
        .store
        .child_conversation(&paused, &snapshot, 0)
        .unwrap();
    assert!(text.contains("provider.failure"));
    assert!(text.contains("OWN_PROVIDER_DIAGNOSTIC"));
    assert!(!text.contains("SIBLING_RETURN_ONLY"));
    let sibling = engine
        .store
        .child_conversation(&paused, &snapshot, 1)
        .unwrap();
    assert!(!sibling.contains("OWN_PROVIDER_DIAGNOSTIC"));
    let reference = engine
        .store
        .history(&paused)
        .unwrap()
        .into_iter()
        .filter(|e| e.2 == "model.response")
        .find_map(|e| {
            serde_json::from_str::<Value>(&e.3).unwrap()["message"]
                .as_str()
                .map(str::to_owned)
        })
        .unwrap();
    fs::remove_file(
        engine
            .store
            .directory
            .join("blobs")
            .join(format!("trace-{reference}.json")),
    )
    .unwrap();
    let sibling = engine
        .store
        .child_conversation(&paused, &snapshot, 1)
        .unwrap();
    assert!(sibling.contains("Returned payload unavailable"));
    assert!(sibling.contains("Retained final report"));
    assert!(sibling.contains("SIBLING_RETURN_ONLY")); // Saved report remains independently available.
}
#[tokio::test]
async fn child_conversation_preserves_completed_agent_and_human_steps_with_no_sibling_output() {
    use std::time::Duration;
    let (root, mut engine, s) = fixture();
    gated_child(root.path());
    let (prompts, answers) = attach_frontend(&mut engine);
    let path = root.path().to_owned();
    let id = s.id.clone();
    let frontend = std::thread::spawn(move || {
        let prompt = prompts.recv_timeout(Duration::from_secs(5)).unwrap();
        let store = crate::store::Store::open(&path).unwrap();
        let s = store.session(&id).unwrap();
        let snapshot = store.reviewer_snapshot(&s).unwrap().unwrap();
        let text = store.child_conversation(&s, &snapshot, 0).unwrap();
        assert!(text.contains("Host human gate: the saved context below is not a provider request"));
        answers.send(prompt.reply("y")).unwrap();
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(sequential_response);
    engine.run(&s.id, None, None).await.unwrap();
    frontend.join().unwrap();
    let done = engine.store.session(&s.id).unwrap();
    let snapshot = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
    let text = engine
        .store
        .child_conversation(&done, &snapshot, 0)
        .unwrap();
    assert!(text.contains("Completed child step · gather"));
    assert!(text.contains("Completed child step · review"));
    assert!(text.contains("Human gate · decision event"));
    assert!(text.contains("Model: analysis-model"));
    assert!(!text.contains("SIBLING_REPORT"));
}
#[tokio::test]
async fn child_conversation_rejects_cross_scope_and_oversize_without_partial_full_output() {
    let (_root, mut engine, s) = fixture();
    script(&mut engine, vec![Ok("FIRST_REPORT"), Ok("SECOND_REPORT")]);
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    let snapshot = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
    let mut wrong = done.clone();
    wrong.active_branch = "wrong-branch".into();
    assert!(engine
        .store
        .child_conversation(&wrong, &snapshot, 0)
        .is_err());
    assert!(engine
        .store
        .child_conversation(&done, &snapshot, 42)
        .is_err());
    let before = engine.store.history(&done).unwrap().len();
    engine.store.limits.export_bytes = 16;
    let error = engine
        .store
        .child_conversation(&done, &snapshot, 0)
        .unwrap_err();
    assert!(error.to_string().contains("no partial full export"));
    assert_eq!(engine.store.history(&done).unwrap().len(), before);
}
#[tokio::test]
async fn child_conversation_excludes_later_attempt_with_same_child_name_even_without_old_end_event()
{
    let (_root, mut engine, s) = fixture();
    script(
        &mut engine,
        vec![Ok("OLD_OWN_REPORT"), Ok("OLD_SIBLING_REPORT")],
    );
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    let mut old = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
    let new_attempt = engine
        .store
        .begin_attempt(&done, "review", "synthetic later attempt", "fixture")
        .unwrap();
    let messages = vec![
        json!({"role":"system","content":SYSTEM}),
        json!({"role":"user","content":json!({"review_job":"correctness"}).to_string()}),
    ];
    let mut call = crate::usage::Call::new(
        &done,
        "review",
        PURPOSE,
        "fixture",
        "fixture",
        Default::default(),
        &messages,
    );
    engine.store.begin_model_call(&done, &mut call).unwrap();
    assert_eq!(call.attempt.as_deref(), Some(new_attempt.as_str()));
    crate::conversation_dump::record_request(
        &engine.store,
        &done,
        "review",
        &call.id,
        PURPOSE,
        "fixture",
        &messages,
    )
    .unwrap();
    crate::conversation_dump::record_response(
        &engine.store,
        &done,
        &call,
        1,
        Some("LATER_ATTEMPT_SECRET"),
    )
    .unwrap();
    engine
        .store
        .db
        .execute(
            "UPDATE step_attempts SET end_event=NULL WHERE id=?1",
            [old.checkpoint.attempt.as_deref().unwrap()],
        )
        .unwrap();
    old.captured_through = engine.store.history(&done).unwrap().last().unwrap().0;
    let text = engine.store.child_conversation(&done, &old, 0).unwrap();
    assert!(text.contains("OLD_OWN_REPORT"));
    assert!(!text.contains("LATER_ATTEMPT_SECRET"));
    assert!(!text.contains("OLD_SIBLING_REPORT"));
}

#[tokio::test]
async fn child_conversation_expands_exact_request_inputs_and_retained_feedback_after_identical_failures(
) {
    fn respond(messages: &[Value]) -> std::result::Result<String, String> {
        let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        if packet["review_job"] == "correctness" {
            Ok(format!(
                "action: artifact\nname: {}\ncontent: Repeated report\naction: finish\n",
                packet["output"].as_str().unwrap()
            ))
        } else if messages.len() == 2 {
            Ok(format!(
                "action: artifact\nname: {}\ncontent: SIBLING_DISTINCT_REPORT\n",
                packet["output"].as_str().unwrap()
            ))
        } else {
            Ok("action: finish".into())
        }
    }
    let (root, mut engine, s) = fixture();
    declare_agents(root.path(), false);
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(respond);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    let snapshot = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    let before = engine.store.history(&paused).unwrap();
    let text = engine
        .store
        .child_conversation(&paused, &snapshot, 0)
        .unwrap();
    let dispatches = text
        .split("Exact prepared inputs for this dispatch")
        .skip(1)
        .collect::<Vec<_>>();
    assert_eq!(dispatches.len(), 3);
    assert!(!dispatches[0]
        .split("--- Event #")
        .next()
        .unwrap()
        .contains("Invalid YAML action (protocol format error)"));
    for dispatch in &dispatches[1..] {
        let input = dispatch.split("--- Event #").next().unwrap();
        assert!(input.contains("duplicate entry with key"));
        assert!(input.contains("Invalid YAML action (protocol format error)"));
        assert!(input.contains("recorded role: user"));
    }
    assert!(!text.contains("SIBLING_DISTINCT_REPORT"));
    assert_eq!(engine.store.history(&paused).unwrap(), before);
}
