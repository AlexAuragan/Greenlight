//! Static executable nesting: real native reads, mapped local reports and shared recovery.
use super::*;
fn nested_child(root: &Path) -> std::path::PathBuf {
    let folder = reusable_child(root, false);
    fs::write(folder.join("workflow.yaml"),"id: inspect\ntitle: Nested child\nstart: seed\nsteps: [seed, left, right, finish]\ndefaults:\n  tools: []\n  verification: {type: none}\n").unwrap();
    fs::write(folder.join("seed.md"),"---\nid: seed\nkind: agent\noutputs:\n  required: [seed.md]\ntransitions:\n  success: left\n---\nPrepare supplied evidence.\n").unwrap();
    fs::write(folder.join("left.md"),"---\nid: left\nkind: child_workflow\nworkflow: leaf\nmodel: left-model\ninputs:\n  required: [seed.md]\n  from:\n    - source: seed\noutputs:\n  required: [left.md]\ntransitions:\n  success: right\n---\n{{ include \"wrapper-policy.md\" }}\nLEFT_INVOCATION\n").unwrap();
    fs::write(folder.join("right.md"),"---\nid: right\nkind: child_workflow\nworkflow: leaf\noutputs:\n  required: [right.md]\ntransitions:\n  success: finish\n---\nRIGHT_INVOCATION\n").unwrap();
    fs::write(folder.join("finish.md"),"---\nid: finish\nkind: agent\nmodel: final-model\ninputs:\n  required: [left.md, right.md]\n  from:\n    - source: left\n    - source: right\noutputs:\n  required: [final.md]\n---\nSynthesize both mapped reports.\n").unwrap();
    fs::write(folder.join("wrapper-policy.md"), "WRAPPER_POLICY").unwrap();
    let leaf = root.join("workflows/leaf");
    fs::create_dir_all(&leaf).unwrap();
    fs::write(leaf.join("workflow.yaml"),"id: leaf\ntitle: Gather and summarize\nstart: read\nsteps: [read, summarize]\ndefaults:\n  model: leaf-model\n  tools: [read]\n  verification: {type: none}\n").unwrap();
    fs::write(leaf.join("read.md"),"---\nid: read\nkind: agent\noutputs:\n  required: [evidence.md]\ntransitions:\n  success: summarize\n---\n{{ include \"policy.md\" }}\nRead source.txt and register evidence.md.\n").unwrap();
    fs::write(leaf.join("summarize.md"),"---\nid: summarize\nkind: agent\ntools: []\ninputs:\n  required: [evidence.md]\n  from:\n    - source: previous\noutputs:\n  required: [report.md]\n---\nSynthesize selected evidence.\n").unwrap();
    fs::write(leaf.join("policy.md"), "LEAF_POLICY").unwrap();
    folder
}
fn nested_response(messages: &[Value]) -> std::result::Result<String, String> {
    if messages[0]["content"] == SYSTEM {
        return respond(messages);
    }
    let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
    let step = packet["child_workflow"]["step"].as_str().unwrap();
    let artifacts = packet["artifacts"].as_array().unwrap();
    assert_eq!(packet["current_stage"]["output"], packet["output"]);
    assert_eq!(
        packet["current_stage"]["step"],
        packet["child_workflow"]["step"]
    );
    assert_eq!(packet["host_mapping"]["parent_export"], "correctness.md");
    match step {
        "left--read" | "right--read" => assert_eq!(packet["output"], "evidence.md"),
        "left--summarize" | "right--summarize" => assert_eq!(packet["output"], "report.md"),
        _ => {}
    }

    let actions: Vec<_> = messages
        .iter()
        .filter(|m| m["role"] == "assistant")
        .filter_map(|m| crate::tools::parse_action(m["content"].as_str().unwrap()).ok())
        .collect();
    let phase = packet["host_execution_phase"].as_str().unwrap();
    if actions.iter().any(|action| action.action == "artifact") {
        assert!(phase.contains("only action: finish"));
        return Ok("action: finish".into());
    }
    assert!(phase.contains(&format!(
        "then register {}",
        packet["output"].as_str().unwrap()
    )));
    assert!(!phase.contains("registered. Acknowledge"));
    match step {
        "seed" => Ok("action: artifact\nname: seed.md\ncontent: SEED_ONLY".into()),
        "left--read" | "right--read" => {
            let left = step.starts_with("left");
            assert_eq!(messages[0]["content"], crate::child_agent::SYSTEM);
            assert_eq!(packet["child_workflow"]["definition"]["workflow"], "leaf");
            assert_eq!(packet["child_workflow"]["definition"]["step"], "read");
            assert_eq!(
                packet["child_workflow"]["definition"]["output"],
                "evidence.md"
            );
            assert!(packet["task"].as_str().unwrap().contains("LEAF_POLICY"));
            assert_eq!(
                packet["task"].as_str().unwrap().contains("WRAPPER_POLICY"),
                left
            );
            assert_eq!(artifacts.iter().any(|a| a["content"] == "SEED_ONLY"), left);
            assert!(!artifacts
                .iter()
                .any(|a| a["content"] == "LEFT_NESTED_REPORT"));
            if !actions.iter().any(|a| a.action == "tool") {
                return Ok("action: tool\ntool: read\npath: source.txt".into());
            }
            assert!(messages.last().unwrap()["content"]
                .as_str()
                .unwrap()
                .contains("read returned:\nfrozen source"));
            Ok("action: artifact\nname: evidence.md\ncontent: READ_EVIDENCE".into())
        }
        "left--summarize" | "right--summarize" => {
            let left = step.starts_with("left");
            assert_eq!(messages[0]["content"], crate::child_agent::TOOL_FREE_SYSTEM);
            assert_eq!(artifacts.len(), if left { 2 } else { 1 });
            assert_eq!(artifacts.iter().any(|a| a["content"] == "SEED_ONLY"), left);
            let report = artifacts
                .iter()
                .find(|a| a["content"] == "READ_EVIDENCE")
                .unwrap();
            assert_eq!(
                report["name"],
                if left {
                    "left/evidence.md"
                } else {
                    "right/evidence.md"
                }
            );
            assert_eq!(report["definition"]["output"], "evidence.md");
            Ok(format!(
                "action: artifact\nname: report.md\ncontent: {}",
                if left {
                    "LEFT_NESTED_REPORT"
                } else {
                    "RIGHT_NESTED_REPORT"
                }
            ))
        }
        "finish" => {
            assert_eq!(artifacts.len(), 2);
            assert!(artifacts
                .iter()
                .any(|a| a["name"] == "left.md" && a["content"] == "LEFT_NESTED_REPORT"));
            assert!(artifacts
                .iter()
                .any(|a| a["name"] == "right.md" && a["content"] == "RIGHT_NESTED_REPORT"));
            Ok("action: artifact\nname: final.md\ncontent: NESTED_FINAL".into())
        }
        _ => panic!("Unexpected nested step {step}"),
    }
}
#[tokio::test]
async fn nested_child_repeated_definitions_map_exports_select_inputs_and_keep_independent_steps() {
    let (root, mut engine, s) = fixture();
    nested_child(root.path());
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(nested_response);
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    let snap = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
    assert_eq!(snap.checkpoint.schema_version, 12);
    let state = snap.jobs()[0].agent.as_ref().unwrap();
    assert_eq!(state.completed.len(), 5);
    assert_eq!(
        state
            .completed
            .iter()
            .map(|step| step.step.as_str())
            .collect::<Vec<_>>(),
        [
            "seed",
            "left--read",
            "left--summarize",
            "right--read",
            "right--summarize"
        ]
    );
    let mut at_read = state.clone();
    at_read.completed.truncate(1);
    at_read.draft = None;
    at_read.source.as_mut().unwrap().step = "left--read".into();
    at_read.source.as_mut().unwrap().output = "left/evidence.md".into();
    assert!(crate::child_agent::parse(
        "action: artifact\nname: evidence.md\ncontent: local alias",
        "correctness.md",
        &at_read
    )
    .is_ok());
    for raw in [
        "action: finish",
        "action: artifact\nname: wrong.md\ncontent: rejected",
    ] {
        let error = crate::child_agent::parse(raw, "correctness.md", &at_read)
            .err()
            .unwrap();
        let feedback = crate::child_agent::repair_feedback(&error, &at_read, "correctness.md");
        assert!(feedback.contains("evidence.md"), "{feedback}");
        assert!(!feedback.contains("left/evidence.md"), "{feedback}");
        assert!(!feedback.contains("correctness.md"), "{feedback}");
    }
    assert!(at_read.draft.is_none());
    for name in ["right/evidence.md", "left.md", "correctness.md"] {
        assert!(crate::child_agent::parse(
            &format!("action: artifact\nname: {name}\ncontent: foreign export"),
            "correctness.md",
            &at_read
        )
        .is_err());
    }
    assert_eq!(state.completed[1].model, "left-model");
    assert_eq!(state.completed[2].model, "left-model");
    assert_eq!(state.completed[3].model, "leaf-model");
    assert_eq!(snap.jobs()[0].model, "final-model");
    let reports = engine.store.artifacts(&done, "session").unwrap();
    assert_eq!(reports.len(), 2);
    assert!(reports
        .iter()
        .any(|a| a.name == "correctness.md" && a.content == "NESTED_FINAL"));
    assert_eq!(calls.lock().unwrap().requests.len(), 15);
    assert_eq!(
        engine
            .store
            .usage_report(&done, Scope::Session)
            .unwrap()
            .totals
            .requests,
        15
    );
    let transcript = engine.store.child_conversation(&done, &snap, 0).unwrap();
    assert!(transcript.contains("Nested definition: leaf / read"));
    assert_eq!(
        engine
            .store
            .history(&done)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "parallel.child-tool-requested")
            .count(),
        2
    );
}
#[tokio::test]
async fn nested_child_reopens_after_later_failure_without_replaying_prior_invocation_and_refuses_include_drift(
) {
    fn fail(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] != SYSTEM {
            let packet: Value =
                serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
            if packet["child_workflow"]["step"] == "right--read" {
                return Err("fixture later nested failure".into());
            }
        }
        nested_response(messages)
    }
    let (root, mut engine, s) = fixture();
    nested_child(root.path());
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(fail);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let snap = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    assert_eq!(snap.jobs()[0].agent.as_ref().unwrap().completed.len(), 3);
    assert!(snap.jobs()[1].report.is_some());
    drop(engine);
    let mut resumed = Engine::open(root.path()).unwrap();
    let calls = script(&mut resumed, vec![]);
    calls.lock().unwrap().responder = Some(nested_response);
    let policy = root.path().join("workflows/leaf/policy.md");
    fs::write(&policy, "CHANGED_LEAF_POLICY").unwrap();
    assert!(resumed.resume_saved(&s.id).await.is_err());
    assert!(calls.lock().unwrap().requests.is_empty());
    fs::write(&policy, "LEAF_POLICY").unwrap();
    resumed.resume_saved(&s.id).await.unwrap();
    let done = resumed.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 7);
    assert_eq!(
        resumed
            .store
            .history(&done)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "parallel.child-tool-requested")
            .count(),
        2
    );
}

#[tokio::test]
async fn nested_child_single_read_definition_and_max_depth_keep_entry_metadata_and_local_alias() {
    fn response(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] == SYSTEM {
            return respond(messages);
        }
        let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(packet["child_workflow"]["definition"]["workflow"], "leaf");
        assert_eq!(packet["child_workflow"]["definition"]["step"], "gather");
        assert!(packet["child_workflow"]["step"]
            .as_str()
            .unwrap()
            .ends_with("--gather"));
        assert_eq!(packet["output"], "report.md");
        assert_eq!(packet["current_stage"]["output"], "report.md");
        assert_eq!(packet["host_mapping"]["stage_export"], "export.md");
        assert_eq!(
            packet["task"]
                .as_str()
                .unwrap()
                .matches("Nested invocation:")
                .count(),
            1
        );
        assert!(!packet["task"]
            .as_str()
            .unwrap()
            .contains("local output report.md → middle.md"));
        match messages.len() {
            2 => Ok("action: tool\ntool: read\npath: source.txt".into()),
            4 => Ok("action: artifact\nname: report.md\ncontent: SINGLE_NESTED".into()),
            6 => Ok("action: finish".into()),
            _ => panic!("Unexpected single nested conversation"),
        }
    }
    for deep in [false, true] {
        let (root, mut engine, s) = fixture();
        let folder = reusable_child(root.path(), false);
        let leaf = root.path().join("workflows/leaf");
        fs::create_dir_all(&leaf).unwrap();
        for name in ["workflow.yaml", "gather.md", "policy.md"] {
            let text = fs::read_to_string(folder.join(name)).unwrap();
            fs::write(
                leaf.join(name),
                if name == "workflow.yaml" {
                    text.replace("id: inspect", "id: leaf")
                } else {
                    text
                },
            )
            .unwrap();
        }
        if deep {
            let middle = root.path().join("workflows/middle");
            fs::create_dir_all(&middle).unwrap();
            fs::write(middle.join("workflow.yaml"),"id: middle\ntitle: Middle\nstart: inner\nsteps: [inner]\ndefaults:\n  tools: []\n  verification: {type: none}\n").unwrap();
            fs::write(middle.join("inner.md"),"---\nid: inner\nkind: child_workflow\nworkflow: leaf\noutputs:\n  required: [middle.md]\n---\nMiddle instructions.\n").unwrap();
        }
        fs::write(folder.join("workflow.yaml"),"id: inspect\ntitle: Nested single reader\nstart: call\nsteps: [call]\ndefaults:\n  tools: []\n  verification: {type: none}\n").unwrap();
        fs::write(folder.join("call.md"),format!("---\nid: call\nkind: child_workflow\nworkflow: {}\noutputs:\n  required: [export.md]\n---\nInvoke reader.\n",if deep {"middle"}else{"leaf"})).unwrap();
        let calls = script(&mut engine, vec![]);
        calls.lock().unwrap().responder = Some(response);
        engine.run(&s.id, None, None).await.unwrap();
        let done = engine.store.session(&s.id).unwrap();
        assert_eq!(done.status, "completed");
        let snap = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
        assert_eq!(snap.checkpoint.schema_version, 12);
        let stage = &snap.jobs()[0]
            .agent
            .as_ref()
            .unwrap()
            .source
            .as_ref()
            .unwrap()
            .steps[0];
        assert_eq!(
            stage.id,
            if deep {
                "call--inner--gather"
            } else {
                "call--gather"
            }
        );
        assert_eq!(stage.definition.as_ref().unwrap().output, "report.md");
        assert_eq!(calls.lock().unwrap().requests.len(), 4);
        assert!(engine
            .store
            .artifacts(&done, "session")
            .unwrap()
            .iter()
            .any(|a| a.name == "correctness.md" && a.content == "SINGLE_NESTED"));
    }
}

#[tokio::test]
async fn nested_child_question_guidance_and_literal_reply_survive_reopening_in_same_namespace() {
    fn question(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] != SYSTEM {
            let packet: Value =
                serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
            if packet["child_workflow"]["step"] == "left--summarize" {
                return Ok("action: ask_user\ninput: Supply nested evidence".into());
            }
        }
        nested_response(messages)
    }
    fn answered(messages: &[Value]) -> std::result::Result<String, String> {
        let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        if packet["child_workflow"]["step"] == "left--summarize" {
            let text = serde_json::to_string(messages).unwrap();
            assert!(text.contains("NESTED_LITERAL_REPLY"));
            assert!(text.contains("NESTED_GUIDANCE"));
            assert_eq!(packet["child_workflow"]["definition"]["workflow"], "leaf");
        }
        nested_response(messages)
    }
    let (root, mut engine, s) = fixture();
    nested_child(root.path());
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(question);
    engine.run(&s.id, None, None).await.unwrap();
    let paused = engine.store.session(&s.id).unwrap();
    assert_eq!(paused.status, "blocked");
    let snap = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
    assert_eq!(snap.checkpoint.schema_version, 12);
    let state = snap.jobs()[0].agent.as_ref().unwrap();
    assert_eq!(state.completed.len(), 2);
    let question = state.question.as_ref().unwrap();
    engine
        .store
        .answer_child_question(
            root.path(),
            &paused,
            snap.checkpoint.attempt.as_deref().unwrap(),
            "correctness",
            &question.id,
            "NESTED_LITERAL_REPLY",
        )
        .unwrap();
    engine
        .store
        .queue_reviewer_guidance(
            root.path(),
            &paused,
            &snap.checkpoint.id,
            "correctness",
            "NESTED_GUIDANCE",
        )
        .unwrap();
    drop(engine);
    let mut resumed = Engine::open(root.path()).unwrap();
    let calls = script(&mut resumed, vec![]);
    calls.lock().unwrap().responder = Some(answered);
    resumed
        .resume_saved_reviewer(&s.id, &snap.checkpoint.id, "correctness")
        .await
        .unwrap();
    let done = resumed.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    assert_eq!(calls.lock().unwrap().requests.len(), 9);
    let snap = resumed.store.reviewer_snapshot(&done).unwrap().unwrap();
    assert_eq!(snap.checkpoint.schema_version, 12);
    assert_eq!(snap.jobs()[0].agent.as_ref().unwrap().answers.len(), 1);
    assert_eq!(
        resumed
            .store
            .history(&done)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "parallel.child-tool-requested")
            .count(),
        2
    );
}

#[test]
fn nested_child_references_reject_root_use_cycles_expanded_bounds_and_namespace_collisions() {
    for variant in [
        "root", "cycle", "depth", "count", "id", "output", "tools", "forward",
    ] {
        let (root, _, _) = fixture();
        let folder = nested_child(root.path());
        let target = folder.join("left.md");
        let valid = fs::read_to_string(&target).unwrap();
        match variant {
            "root" => {
                assert!(crate::config::load_workflow(root.path(), "inspect").is_err());
                continue;
            }
            "cycle" => {
                fs::write(
                    &target,
                    valid.replace("workflow: leaf", "workflow: inspect"),
                )
                .unwrap();
            }
            "depth" => {
                fs::write(&target, valid.replace("workflow: leaf", "workflow: middle")).unwrap();
                for (id, next) in [("middle", "deeper"), ("deeper", "leaf")] {
                    let f = root.path().join("workflows").join(id);
                    fs::create_dir_all(&f).unwrap();
                    fs::write(f.join("workflow.yaml"),format!("id: {id}\ntitle: Depth\nstart: call\nsteps: [call]\ndefaults:\n  tools: []\n  verification: {{type: none}}\n")).unwrap();
                    fs::write(f.join("call.md"),format!("---\nid: call\nkind: child_workflow\nworkflow: {next}\noutputs:\n  required: [report.md]\n---\nNested depth.\n")).unwrap();
                }
            }
            "count" => {
                let f = root.path().join("workflows/leaf");
                let names: Vec<_> = (0..16).map(|i| format!("s{i}")).collect();
                fs::write(f.join("workflow.yaml"),format!("id: leaf\ntitle: Full chain\nstart: s0\nsteps: [{}]\ndefaults:\n  tools: []\n  verification: {{type: none}}\n",names.join(", "))).unwrap();
                for i in 0..16 {
                    fs::write(f.join(format!("s{i}.md")),format!("---\nid: s{i}\nkind: agent\noutputs:\n  required: [r{i}.md]\n{}---\nReturn a report.\n",if i<15 {format!("transitions:\n  success: s{}\n",i+1)}else{String::new()})).unwrap();
                }
            }
            "id" => {
                let path = folder.join("workflow.yaml");
                fs::write(
                    &path,
                    fs::read_to_string(&path)
                        .unwrap()
                        .replace("right, finish]", "right, left--read]"),
                )
                .unwrap();
                let path = folder.join("right.md");
                fs::write(
                    &path,
                    fs::read_to_string(&path)
                        .unwrap()
                        .replace("success: finish", "success: left--read"),
                )
                .unwrap();
                fs::write(
                    folder.join("left--read.md"),
                    fs::read_to_string(folder.join("finish.md"))
                        .unwrap()
                        .replace("id: finish", "id: left--read"),
                )
                .unwrap();
            }
            "output" => {
                fs::write(
                    &target,
                    valid.replace("required: [left.md]", "required: [left/evidence.md]"),
                )
                .unwrap();
            }
            "tools" => {
                fs::write(
                    &target,
                    valid.replace(
                        "kind: child_workflow",
                        "kind: child_workflow\ntools: [shell]",
                    ),
                )
                .unwrap();
            }
            "forward" => {
                fs::write(
                    &target,
                    valid
                        .replace("source: seed", "source: right")
                        .replace("required: [seed.md]", "required: [right.md]"),
                )
                .unwrap();
            }
            _ => unreachable!(),
        }
        assert!(
            crate::config::load_workflow(root.path(), "demo").is_err(),
            "accepted {variant}"
        );
    }
}

#[tokio::test]
async fn nested_child_command_and_human_gate_keep_exact_provenance_without_host_stage_inference() {
    use std::os::unix::process::ExitStatusExt;
    fn response(messages: &[Value]) -> std::result::Result<String, String> {
        if messages[0]["content"] == SYSTEM {
            return respond(messages);
        }
        assert_eq!(messages[0]["content"], crate::child_agent::TOOL_FREE_SYSTEM);
        let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(packet["child_workflow"]["step"], "call--summarize");
        assert_eq!(packet["child_workflow"]["definition"]["workflow"], "leaf");
        let artifact = &packet["artifacts"][0];
        assert_eq!(artifact["name"], "call/command.md");
        assert_eq!(artifact["definition"]["step"], "collect");
        assert_eq!(artifact["command"]["command"], "cat source.txt");
        assert_eq!(artifact["human_approvals"].as_array().unwrap().len(), 1);
        if messages.len() == 2 {
            Ok("action: artifact\nname: report.md\ncontent: NESTED_GATE_REPORT".into())
        } else {
            Ok("action: finish".into())
        }
    }
    let (root, mut engine, s) = fixture();
    let folder = reusable_child(root.path(), false);
    fs::write(folder.join("workflow.yaml"),"id: inspect\ntitle: Mixed nested child\nstart: call\nsteps: [call]\ndefaults:\n  tools: []\n  verification: {type: none}\n").unwrap();
    fs::write(folder.join("call.md"),"---\nid: call\nkind: child_workflow\nworkflow: leaf\noutputs:\n  required: [nested.md]\n---\nCollect, review, summarize.\n").unwrap();
    let leaf = root.path().join("workflows/leaf");
    fs::create_dir_all(&leaf).unwrap();
    fs::write(leaf.join("workflow.yaml"),"id: leaf\ntitle: Command and gate\nstart: collect\nsteps: [collect, review, summarize]\ndefaults:\n  tools: []\n  verification: {type: none}\n").unwrap();
    fs::write(leaf.join("collect.md"),"---\nid: collect\nkind: command\ntools: [shell]\ncommand: cat source.txt\noutputs:\n  required: [command.md]\ntransitions:\n  success: review\n---\nCollect evidence.\n").unwrap();
    fs::write(leaf.join("review.md"),"---\nid: review\nkind: human\ninputs:\n  required: [command.md]\n  from:\n    - source: collect\ntransitions:\n  success: summarize\n---\nApprove captured evidence.\n").unwrap();
    fs::write(leaf.join("summarize.md"),"---\nid: summarize\nkind: agent\ninputs:\n  required: [command.md]\n  from:\n    - source: collect\noutputs:\n  required: [report.md]\n---\nSummarize approved command evidence.\n").unwrap();
    engine.tools.policies.shell = "allow".into();
    engine
        .child_commands
        .borrow_mut()
        .push_back(Ok(std::process::Output {
            status: std::process::ExitStatus::from_raw(0),
            stdout: b"frozen source".to_vec(),
            stderr: Vec::new(),
        }));
    let (prompts, answers) = attach_frontend(&mut engine);
    let path = root.path().to_owned();
    let id = s.id.clone();
    let frontend = std::thread::spawn(move || {
        let prompt = prompts
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert_eq!(
            prompt.origin.as_ref().unwrap().child.as_deref(),
            Some("correctness/call--review")
        );
        let review = prompt.review.as_ref().unwrap();
        assert_eq!(review.documents.len(), 1);
        assert_eq!(review.documents[0].name, "call/command.md");
        assert!(review.documents[0].content.contains("frozen source"));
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
    assert_eq!(snap.checkpoint.schema_version, 12);
    let completed = &snap.jobs()[0].agent.as_ref().unwrap().completed;
    assert_eq!(completed.len(), 2);
    assert!(completed[0].command.is_some());
    assert!(completed[1].human_approval.is_some());
    assert!(completed
        .iter()
        .all(|step| step.model.is_empty() && step.messages.len() == 2));
    assert_eq!(calls.lock().unwrap().requests.len(), 3);
    assert!(engine.child_commands.borrow().is_empty());
}

#[tokio::test]
async fn nested_provider_routes_pin_each_stage_and_reset_to_invocation_default() {
    let (root, mut engine, s) = fixture();
    let folder = nested_child(root.path());
    let config = root.path().join("greenlight.yaml");
    let original = fs::read_to_string(&config).unwrap();
    fs::write(&config, format!("{original}\nprovider_profiles:\n  local:\n    model: local-model\n    auth: none\n    base_url: http://127.0.0.1:11434/v1\n  remote:\n    model: remote-model\n    auth: none\n    base_url: http://127.0.0.1:11435/v1\n")).unwrap();
    let left = folder.join("left.md");
    fs::write(
        &left,
        fs::read_to_string(&left)
            .unwrap()
            .replace("id: left", "id: left\nprovider_profile: remote"),
    )
    .unwrap();
    let leaf = root.path().join("workflows/leaf/read.md");
    fs::write(
        &leaf,
        fs::read_to_string(&leaf)
            .unwrap()
            .replace("id: read", "id: read\nprovider_profile: local"),
    )
    .unwrap();
    drop(engine);
    engine = Engine::open(root.path()).unwrap();
    let calls = script(&mut engine, vec![]);
    calls.lock().unwrap().responder = Some(nested_response);
    for provider in engine.provider_transports.values_mut() {
        provider.script = Some(calls.clone());
    }
    engine.run(&s.id, None, None).await.unwrap();
    let done = engine.store.session(&s.id).unwrap();
    assert_eq!(done.status, "completed");
    let snapshot = engine.store.reviewer_snapshot(&done).unwrap().unwrap();
    let child = &snapshot.jobs()[0];
    let stages = &child.agent.as_ref().unwrap().source.as_ref().unwrap().steps;
    assert_eq!(
        stages
            .iter()
            .map(|stage| stage.provider_profile.as_deref())
            .collect::<Vec<_>>(),
        [
            Some("default"),
            Some("local"),
            Some("remote"),
            Some("local"),
            Some("default"),
            Some("default")
        ]
    );
    assert_eq!(child.provider_profile.as_deref(), Some("default"));
    let usage = engine
        .store
        .usage_report(&done, crate::usage::Scope::Session)
        .unwrap();
    assert!(usage
        .calls
        .iter()
        .any(|call| call.provider_profile.as_deref() == Some("local")));
    assert!(usage
        .calls
        .iter()
        .any(|call| call.provider_profile.as_deref() == Some("remote")));
    assert!(usage
        .calls
        .iter()
        .filter(|call| call.model == "final-model")
        .all(|call| call.provider_profile.as_deref() == Some("default")));
}
