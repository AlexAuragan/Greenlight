//! Capability transitions for reusable tool-free agent stages, using no paid inference.
use super::*;

#[tokio::test]
async fn tool_free_single_stage_rejects_read_without_tool_dispatch_and_returns_mapped_report() {
    fn response(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] == SYSTEM {
            return respond(messages);
        }
        assert_eq!(messages[0]["content"], crate::child_agent::TOOL_FREE_SYSTEM);
        match messages.len() {
            2 => Ok("action: tool\ntool: read\npath: source.txt".into()),
            4 => {
                let error = messages[3]["content"].as_str().unwrap();
                assert!(error.contains("no tools"));
                assert!(!error.contains("tool: read"));
                Ok("action: artifact\nname: report.md\ncontent: TOOL_FREE_REPORT based on supplied evidence only".into())
            }
            6 => Ok("action: finish".into()),
            _ => panic!("Unexpected tool-free messages"),
        }
    }
    let (root, mut engine, s) = fixture();
    let child = reusable_child(root.path(), false);
    let path = child.join("gather.md");
    fs::write(
        &path,
        fs::read_to_string(&path)
            .unwrap()
            .replace("kind: agent", "kind: agent\ntools: []"),
    )
    .unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(response);
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    let snap = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
    assert_eq!(snap.checkpoint.schema_version, 10);
    assert_eq!(
        snap.jobs()[0].agent.as_ref().unwrap().kind(),
        crate::child_agent::StageKind::ToolFreeAgent
    );
    assert!(engine
        .store
        .artifacts(&done, "session")
        .unwrap()
        .iter()
        .any(|a| a.name == "correctness.md" && a.content.contains("TOOL_FREE_REPORT")));
    let history = engine.store.history(&done).unwrap();
    assert!(!history.iter().any(|e| matches!(
        e.2.as_str(),
        "parallel.child-tool-requested" | "permission.decision" | "file.changed"
    )));
    assert_eq!(calls.lock().unwrap().requests.len(), 4);
}

#[tokio::test]
async fn tool_free_middle_stage_receives_selected_report_and_read_profile_returns_only_next_stage()
{
    fn response(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] == SYSTEM {
            return respond(messages);
        }
        let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        match packet["child_workflow"]["step"].as_str().unwrap() {
            "gather" => sequential_response(messages),
            "analyze" => {
                assert_eq!(messages[0]["content"], crate::child_agent::TOOL_FREE_SYSTEM);
                assert!(packet["artifacts"].to_string().contains("GATHERED_MARKER"));
                assert!(!packet["artifacts"].to_string().contains("CHAIN_FINAL"));
                match messages.len() {
                    2 => Ok("action: tool\ntool: read\npath: source.txt".into()),
                    4 => {
                        assert!(messages[3]["content"]
                            .as_str()
                            .unwrap()
                            .contains("no tools"));
                        Ok(
                            "action: artifact\nname: evaluation.md\ncontent: TOOL_FREE_SYNTHESIS"
                                .into(),
                        )
                    }
                    6 => Ok("action: finish".into()),
                    _ => panic!("Unexpected synthesis conversation"),
                }
            }
            "verify" => {
                assert_eq!(messages[0]["content"], crate::child_agent::SYSTEM);
                let artifacts = packet["artifacts"].to_string();
                assert!(artifacts.contains("TOOL_FREE_SYNTHESIS"));
                assert!(!artifacts.contains("GATHERED_MARKER"));
                match messages.len() {
                    2 => Ok("action: tool\ntool: read\npath: source.txt".into()),
                    4 => {
                        assert!(messages[3]["content"]
                            .as_str()
                            .unwrap()
                            .contains("read returned:\nfrozen source"));
                        Ok(
                            "action: artifact\nname: final.md\ncontent: FINAL_AFTER_SYNTHESIS"
                                .into(),
                        )
                    }
                    6 => Ok("action: finish".into()),
                    _ => panic!("Unexpected final conversation"),
                }
            }
            _ => panic!("Unexpected child step"),
        }
    }
    let (root, mut engine, s) = fixture();
    let child = sequential_child(root.path());
    let path = child.join("workflow.yaml");
    fs::write(
        &path,
        fs::read_to_string(&path)
            .unwrap()
            .replace("[gather, analyze]", "[gather, analyze, verify]"),
    )
    .unwrap();
    let path = child.join("analyze.md");
    fs::write(
        &path,
        fs::read_to_string(&path).unwrap().replace(
            "kind: agent",
            "kind: agent\ntools: []\ntransitions:\n  success: verify",
        ),
    )
    .unwrap();
    fs::write(child.join("verify.md"), "---\nid: verify\nkind: agent\ninputs:\n  required: [evaluation.md]\n  from:\n    - source: previous\noutputs:\n  required: [final.md]\n---\nRead again after synthesis.\n").unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(response);
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    let snap = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
    assert_eq!(snap.checkpoint.schema_version, 10);
    let state = snap.jobs()[0].agent.as_ref().unwrap();
    assert_eq!(state.completed.len(), 2);
    assert_eq!(
        state.completed[1].messages[0]["content"],
        crate::child_agent::TOOL_FREE_SYSTEM
    );
    let history = engine.store.history(&done).unwrap();
    let reads: Vec<_> = history
        .iter()
        .filter(|e| e.2 == "parallel.child-tool-requested")
        .map(|e| {
            serde_json::from_str::<Value>(&e.3).unwrap()["child_step"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    assert_eq!(reads, ["gather", "verify"]);
    let reports = engine.store.artifacts(&done, "session").unwrap();
    assert_eq!(reports.len(), 2);
    assert!(reports
        .iter()
        .any(|a| a.name == "correctness.md" && a.content == "FINAL_AFTER_SYNTHESIS"));
    assert_eq!(calls.lock().unwrap().requests.len(), 10);
}

#[tokio::test]
async fn tool_free_question_reopens_with_scoped_reply_and_guidance_without_replaying_reads() {
    fn question(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] != crate::child_agent::TOOL_FREE_SYSTEM {
            return sequential_response(messages);
        }
        Ok("action: ask_user\ninput: Supply SYNTHESIS_EVIDENCE".into())
    }
    fn answered(messages: &[Value]) -> std::result::Result<String, String> {
        assert_eq!(messages[0]["content"], crate::child_agent::TOOL_FREE_SYSTEM);
        let text = serde_json::to_string(messages).unwrap();
        assert!(text.contains("LITERAL_SYNTHESIS_REPLY"));
        assert!(text.contains("SYNTHESIS_GUIDANCE"));
        if messages.iter().any(|m| {
            m["role"] == "assistant"
                && m["content"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("action: artifact"))
        }) {
            Ok("action: finish".into())
        } else {
            Ok("action: artifact\nname: evaluation.md\ncontent: ANSWERED_SYNTHESIS".into())
        }
    }
    let (root, mut engine, s) = fixture();
    let child = sequential_child(root.path());
    let path = child.join("analyze.md");
    fs::write(
        &path,
        fs::read_to_string(&path)
            .unwrap()
            .replace("kind: agent", "kind: agent\ntools: []"),
    )
    .unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(question);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    let snap = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    assert_eq!(paused.status, "blocked");
    assert_eq!(snap.checkpoint.schema_version, 10);
    let state = snap.jobs()[0].agent.as_ref().unwrap();
    assert_eq!(state.completed.len(), 1);
    let q = state.question.as_ref().unwrap();
    engine
        .store
        .answer_child_question(
            root.path(),
            &paused,
            snap.checkpoint.attempt.as_deref().unwrap(),
            "correctness",
            &q.id,
            "LITERAL_SYNTHESIS_REPLY",
        )
        .unwrap();
    engine
        .store
        .queue_reviewer_guidance(
            root.path(),
            &paused,
            &snap.checkpoint.id,
            "correctness",
            "SYNTHESIS_GUIDANCE",
        )
        .unwrap();
    drop(engine);
    let mut resumed = Engine::open(root.path()).unwrap();
    let calls = script(&mut resumed, vec![]);
    calls.lock().unwrap().responder = Some(answered);
    let original = fs::read_to_string(&path).unwrap();
    fs::write(&path, original.replace("tools: []", "tools: [read]")).unwrap();
    assert!(resumed.resume_saved(&s.id).await.is_err());
    assert!(calls.lock().unwrap().requests.is_empty());
    fs::write(&path, original).unwrap();
    resumed
        .resume_saved_reviewer(&s.id, &snap.checkpoint.id, "correctness")
        .await
        .unwrap();
    let done = resumed.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 2);
    let snap = resumed.store.reviewer_snapshot(&done).unwrap().unwrap();
    assert_eq!(snap.checkpoint.schema_version, 10);
    assert_eq!(snap.jobs()[0].agent.as_ref().unwrap().answers.len(), 1);
    let history = resumed.store.history(&done).unwrap();
    assert_eq!(
        history
            .iter()
            .filter(|e| e.2 == "parallel.child-tool-requested")
            .count(),
        1
    );
    assert_eq!(
        history
            .iter()
            .filter(|e| e.2 == "parallel.child-answer-applied")
            .count(),
        1
    );
    assert_eq!(
        history
            .iter()
            .filter(|e| e.2 == "parallel.review-guidance-applied")
            .count(),
        1
    );
    let transcript = resumed.store.child_conversation(&done, &snap, 0).unwrap();
    assert!(transcript.contains("GATHERED_MARKER"));
    assert!(transcript.contains("ANSWERED_SYNTHESIS"));
}

#[test]
fn tool_free_prompt_examples_and_inherited_profile_never_authorize_tools() {
    let (root, _, _) = fixture();
    let child = reusable_child(root.path(), false);
    let definition = child.join("workflow.yaml");
    fs::write(
        &definition,
        fs::read_to_string(&definition)
            .unwrap()
            .replace("tools: [read]", "tools: []"),
    )
    .unwrap();
    let wf = crate::config::load_workflow(root.path(), "demo").unwrap();
    let task = &wf.steps["review"].review.as_ref().unwrap().tasks[0];
    let state = crate::child_agent::State {
        source: task.agent.as_ref().unwrap().resolved.clone(),
        draft: Some("Saved draft".into()),
        ..Default::default()
    };
    assert_eq!(state.kind(), crate::child_agent::StageKind::ToolFreeAgent);
    let examples: Vec<_> = crate::child_agent::TOOL_FREE_SYSTEM
        .split("```yaml\n")
        .skip(1)
        .map(|s| s.split("```").next().unwrap())
        .collect();
    assert_eq!(examples.len(), 3);
    for example in examples {
        crate::child_agent::parse(example, "declared-output.md", &state).unwrap();
    }
    for tool in ["read", "write", "shell", "web"] {
        assert!(crate::child_agent::parse(
            &format!("action: tool\ntool: {tool}\npath: source.txt\ninput: ls"),
            "correctness.md",
            &state
        )
        .is_err());
    }
    let encoded = serde_json::to_value(&state).unwrap();
    let decoded: crate::child_agent::State = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded.kind(), crate::child_agent::StageKind::ToolFreeAgent);
    assert_eq!(decoded.system(), crate::child_agent::TOOL_FREE_SYSTEM);
}

#[tokio::test]
async fn tool_free_stages_keep_pinned_human_gate_and_decision_provenance() {
    fn response(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] == SYSTEM {
            return respond(messages);
        }
        assert_eq!(messages[0]["content"], crate::child_agent::TOOL_FREE_SYSTEM);
        let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        if packet["child_workflow"]["step"] == "analyze" {
            assert!(packet["artifacts"][0]["human_approvals"]
                .as_array()
                .is_some_and(|a| a.len() == 1));
        }
        if messages.len() == 2 {
            Ok(format!(
                "action: artifact\nname: {}\ncontent: TOOL_FREE_GATE_REPORT",
                packet["output"].as_str().unwrap()
            ))
        } else {
            Ok("action: finish".into())
        }
    }
    let (root, mut engine, s) = fixture();
    let child = gated_child(root.path());
    for name in ["gather.md", "analyze.md"] {
        let path = child.join(name);
        fs::write(
            &path,
            fs::read_to_string(&path)
                .unwrap()
                .replace("kind: agent", "kind: agent\ntools: []"),
        )
        .unwrap();
    }
    let (prompts, answers) = attach_frontend(&mut engine);
    let path = root.path().to_owned();
    let id = s.id.clone();
    let frontend = std::thread::spawn(move || {
        let prompt = prompts
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert_eq!(prompt.mode, crate::approval_prompt::ApprovalMode::Human);
        let review = prompt.review.as_ref().unwrap();
        assert_eq!(review.documents.len(), 1);
        assert_eq!(review.documents[0].content, "TOOL_FREE_GATE_REPORT");
        let store = crate::store::Store::open(&path).unwrap();
        store
            .check_child_review(&store.session(&id).unwrap(), review)
            .unwrap();
        answers.send(prompt.reply("y")).unwrap();
    });
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(response);
    engine.run(&s.id, None, None).await.unwrap();
    frontend.join().unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    let snap = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
    assert_eq!(snap.checkpoint.schema_version, 10);
    let state = snap.jobs()[0].agent.as_ref().unwrap();
    assert_eq!(state.completed.len(), 2);
    assert!(state.completed[1].human_approval.is_some());
    let history = engine.store.history(&done).unwrap();
    assert!(!history
        .iter()
        .any(|e| e.2 == "parallel.child-tool-requested"));
    assert_eq!(calls.lock().unwrap().requests.len(), 5);
}
