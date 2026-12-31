use super::*;
use crate::{provider::Script, usage::Scope};
use serde_json::json;
use std::{
    fs,
    sync::{Arc, Mutex},
};
const READ: &str = "action: tool\ntool: read\npath: source.txt";
fn respond(messages: &[Value]) -> std::result::Result<String, String> {
    if messages[0]["content"] == crate::parallel_review::SYSTEM {
        return Ok("Frozen report: supplied evidence only; no tools executed".into());
    }
    let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
    if packet["host_execution_phase"]
        .as_str()
        .unwrap_or("")
        .contains("registered.")
    {
        return Ok("action: finish\nsummary: done".into());
    }
    let reads = messages
        .iter()
        .filter(|v| v["role"] == "assistant" && v["content"] == READ)
        .count();
    if messages[0]["content"] == crate::child_agent::SYSTEM && reads < 4 {
        return Ok(READ.into());
    }
    Ok(format!(
        "action: artifact\nname: {}\ncontent: Four reads recorded; no tests run",
        packet["output"].as_str().unwrap()
    ))
}
struct Fixture {
    root: tempfile::TempDir,
    engine: Engine,
    s: Session,
    script: Arc<Mutex<Script>>,
}
impl Fixture {
    fn new(second_agent: bool, workflow: Option<&str>) -> Self {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("workflows/demo");
        fs::create_dir_all(&folder).unwrap();
        fs::write(root.path().join("greenlight.yaml"),"provider:\n  model: fixture\n  auth: none\n  base_url: http://127.0.0.1:9/v1\npermissions:\n  read: allow\ncontext_compaction:\n  root_trigger_bytes: 1\n").unwrap();
        fs::write(root.path().join("source.txt"), "native child evidence").unwrap();
        fs::write(
            folder.join("workflow.yaml"),
            "id: demo\ntitle: Child provenance\nstart: review\nsteps: [review]\n",
        )
        .unwrap();
        let first = workflow.map_or("      agent: {tools: [read]}".to_owned(), |wf| {
            format!("      agent: {{workflow: {wf}}}")
        });
        let second = if second_agent {
            "      agent: {tools: [read]}\n"
        } else {
            ""
        };
        fs::write(folder.join("review.md"),format!("---\nid: review\nkind: parallel_review\ntools: []\nverification: {{type: none}}\noutputs:\n  required: [left.md, right.md]\nreview:\n  tasks:\n    - id: left\n      prompt: Read source.txt four times honestly\n      output: left.md\n{first}\n    - id: right\n      prompt: Independent supplied-evidence review\n      output: right.md\n{second}---\nIndependent reviewers\n")).unwrap();
        let mut engine = Engine::open(root.path()).unwrap();
        let script = Arc::new(Mutex::new(Script {
            responder: Some(respond),
            ..Default::default()
        }));
        engine.provider.script = Some(script.clone());
        let s = engine
            .store
            .create("demo", "Preserve literal user constraints", "review")
            .unwrap();
        Self {
            root,
            engine,
            s,
            script,
        }
    }
    fn plans(&self) -> Vec<(i64, Plan)> {
        let s = self.engine.store.session(&self.s.id).unwrap();
        self.engine
            .store
            .history(&s)
            .unwrap()
            .iter()
            .filter(|e| e.2 == "context.child-plan")
            .map(|e| (e.0, self.engine.store.context_plan(&s, Some(e.0)).unwrap()))
            .collect()
    }
}
#[tokio::test]
async fn sibling_phase_plans_match_actual_calls_and_protect_drafts_without_child_activation() {
    let mut f = Fixture::new(true, None);
    crate::prepared_input::CONSTRUCTIONS.with(|count| count.set(0));
    f.engine.run(&f.s.id, None, None).await.unwrap();
    let preparations = crate::prepared_input::CONSTRUCTIONS.with(|count| count.get());
    let s = f.engine.store.session(&f.s.id).unwrap();
    assert_eq!(s.status, "completed");
    let plans = f.plans();
    let required = plans
        .iter()
        .map(|(_, plan)| {
            1 + usize::from(plan.retained_messages.as_ref().unwrap() != &plan.messages)
        })
        .sum::<usize>();
    assert_eq!(
        preparations, required,
        "one encoding per distinct retained/stage input, none added by dispatch"
    );
    assert!(plans.iter().any(|(_, p)| !p.candidates.is_empty()));
    let calls = f
        .engine
        .store
        .usage_report(&s, Scope::Session)
        .unwrap()
        .calls;
    assert_eq!(calls.len(), 12);
    assert!(calls
        .iter()
        .all(|c| c.actor.is_some() && c.purpose == crate::parallel_review::PURPOSE));
    for call in &calls {
        let actor = call.actor.as_ref().unwrap();
        assert!(plans.iter().any(|(_, p)| p.actor.as_ref() == Some(actor)
            && p.messages_sha256 == call.context.as_ref().unwrap().messages_sha256));
    }
    for job in ["left", "right"] {
        let scope = plans
            .iter()
            .find(|(_, p)| p.actor.as_ref().unwrap().job == job)
            .unwrap()
            .1
            .actor
            .as_ref()
            .unwrap()
            .scope
            .clone();
        assert!(plans
            .iter()
            .filter(|(_, p)| p.actor.as_ref().unwrap().job == job)
            .all(|(_, p)| p.actor.as_ref().unwrap().scope == scope));
        assert!(plans
            .iter()
            .any(|(_, p)| p.actor.as_ref().unwrap().job == job
                && p.actor.as_ref().unwrap().draft_registered == Some(true)
                && !p.completed.is_empty()));
    }
    let dump = crate::conversation_dump::Dump::load(&f.engine.store, &s.id, None, false).unwrap();
    assert!(plans.iter().all(|(_, p)| p
        .messages
        .iter()
        .chain(p.retained_messages.as_ref().unwrap())
        .chain(p.supervisor.iter())
        .all(|id| dump.messages.contains_key(id))));
    assert!(!f
        .engine
        .store
        .history(&s)
        .unwrap()
        .iter()
        .any(|e| e.2 == "context.compaction-attempted"));
    let before = f.script.lock().unwrap().requests.len();
    assert!(f
        .engine
        .generate_context_memory(&s.id, plans[0].0)
        .await
        .is_err());
    assert_eq!(f.script.lock().unwrap().requests.len(), before);
    let reopened = Store::open(f.root.path()).unwrap();
    assert!(reopened
        .context_plan(&s, Some(plans[0].0))
        .unwrap()
        .actor
        .is_some());
}
#[tokio::test]
async fn stage_advance_resets_exchange_labels_and_binds_workflow_scope() {
    let mut f = Fixture::new(false, Some("child"));
    let folder = f.root.path().join("workflows/child");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("workflow.yaml"),"id: child\ntitle: Child\nstart: one\nsteps: [one, two]\ndefaults:\n  tools: [read]\n  verification: {type: none}\n").unwrap();
    fs::write(folder.join("one.md"),"---\nid: one\nkind: agent\noutputs:\n  required: [one.md]\ntransitions:\n  success: two\n---\nRead evidence\n").unwrap();
    fs::write(folder.join("two.md"),"---\nid: two\nkind: agent\ninputs:\n  required: [one.md]\n  from:\n    - source: previous\noutputs:\n  required: [two.md]\n---\nRead again\n").unwrap();
    f.engine = Engine::open(f.root.path()).unwrap();
    f.engine.provider.script = Some(f.script.clone());
    f.engine.run(&f.s.id, None, None).await.unwrap();
    assert_eq!(f.engine.store.session(&f.s.id).unwrap().status, "completed");
    let plans = f.plans();
    let left = plans
        .iter()
        .filter(|(_, p)| p.actor.as_ref().unwrap().job == "left")
        .collect::<Vec<_>>();
    for stage in ["one", "two"] {
        assert!(left
            .iter()
            .any(
                |(_, p)| p.actor.as_ref().unwrap().stage.as_deref() == Some(stage)
                    && !p.candidates.is_empty()
            ));
    }
    let first = left
        .iter()
        .find(|(_, p)| p.actor.as_ref().unwrap().stage_index == 1)
        .unwrap();
    assert!(first.1.completed.is_empty());
    assert!(first.1.candidates.is_empty());
    assert!(left
        .iter()
        .all(|(_, p)| p.actor.as_ref().unwrap().workflow.as_deref() == Some("child")));
    assert_ne!(
        left[0].1.actor.as_ref().unwrap().scope,
        first.1.actor.as_ref().unwrap().scope
    );
}
fn question(messages: &[Value]) -> std::result::Result<String, String> {
    if messages[0]["content"] != crate::parallel_review::SYSTEM
        && !messages
            .iter()
            .any(|m| m["role"] == "user" && m["content"] == "My literal reply")
    {
        return Ok("action: ask_user\ninput: Which evidence should I use?".into());
    }
    respond(messages)
}
#[tokio::test]
async fn unanswered_question_and_literal_reply_are_never_compactable() {
    let mut f = Fixture::new(false, None);
    f.script.lock().unwrap().responder = Some(question);
    f.engine.run(&f.s.id, None, None).await.unwrap();
    let s = f.engine.store.session(&f.s.id).unwrap();
    let plans = f.plans();
    let waiting = plans
        .iter()
        .find(|(_, p)| p.boundary == Boundary::HumanQuestion)
        .unwrap();
    assert!(waiting.1.candidates.is_empty());
    let cp = f
        .engine
        .store
        .pending_continuation(&s, false)
        .unwrap()
        .unwrap();
    let Frame::ParallelReview { jobs, .. } = &cp.frame else {
        panic!()
    };
    let q = &jobs
        .iter()
        .find(|j| j.id == "left")
        .unwrap()
        .agent
        .as_ref()
        .unwrap()
        .question
        .as_ref()
        .unwrap()
        .id;
    f.engine
        .store
        .answer_child_question(
            f.root.path(),
            &s,
            cp.attempt.as_ref().unwrap(),
            "left",
            q,
            "My literal reply",
        )
        .unwrap();
    let mut reopened = Engine::open(f.root.path()).unwrap();
    reopened.provider.script = Some(f.script.clone());
    reopened.resume_saved(&s.id).await.unwrap();
    f.engine = reopened;
    assert_eq!(f.engine.store.session(&s.id).unwrap().status, "completed");
    for (_, plan) in f
        .plans()
        .iter()
        .filter(|(_, p)| p.actor.as_ref().unwrap().job == "left")
    {
        for (index, id) in plan.retained_messages.as_ref().unwrap().iter().enumerate() {
            let message = crate::conversation_dump::load_message(&f.engine.store, id).unwrap();
            if message["content"] == "My literal reply" {
                assert!(plan
                    .protected
                    .iter()
                    .any(|span| span.start <= index && index < span.end));
            }
        }
    }
}
#[tokio::test]
async fn failed_child_retry_gets_a_new_run_identity_but_preserves_exact_input() {
    let mut f = Fixture::new(false, None);
    f.script.lock().unwrap().responder = None;
    f.script.lock().unwrap().responses = vec![
        Err("fixture offline".into()),
        Ok("Frozen sibling retained".into()),
    ]
    .into();
    f.engine.run(&f.s.id, None, None).await.unwrap();
    let s = f.engine.store.session(&f.s.id).unwrap();
    let initial = f.script.lock().unwrap().requests[0].clone();
    let mut reopened = Engine::open(f.root.path()).unwrap();
    let script = Arc::new(Mutex::new(Script {
        responder: Some(respond),
        ..Default::default()
    }));
    reopened.provider.script = Some(script.clone());
    reopened.resume_saved(&s.id).await.unwrap();
    f.engine = reopened;
    assert_eq!(script.lock().unwrap().requests[0], initial);
    assert_eq!(f.engine.store.session(&s.id).unwrap().status, "completed");
    assert!(f
        .plans()
        .iter()
        .any(|(_, p)| p.actor.as_ref().unwrap().job == "left"
            && p.boundary == Boundary::Retry
            && p.candidates.is_empty()));
}
#[tokio::test]
async fn nested_frozen_members_have_distinct_actor_paths_and_no_tool_candidates() {
    let mut f = Fixture::new(false, Some("child"));
    let folder = f.root.path().join("workflows/child");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("workflow.yaml"),"id: child\ntitle: Frozen reviewers\nstart: checks\nsteps: [checks, final]\ndefaults:\n  tools: []\n  verification: {type: none}\n").unwrap();
    fs::write(folder.join("checks.md"),"---\nid: checks\nkind: review\noutputs:\n  required: [bundle.md]\ntransitions:\n  success: final\nreview:\n  tasks:\n    - id: correctness\n      prompt: Review supplied evidence\n      output: correctness.md\n    - id: safety\n      prompt: Review supplied evidence\n      output: safety.md\n---\nIndependent advice\n").unwrap();
    fs::write(folder.join("final.md"),"---\nid: final\nkind: agent\ninputs:\n  required: [bundle.md]\n  from:\n    - source: previous\noutputs:\n  required: [final.md]\n---\nSynthesize supplied reports\n").unwrap();
    f.engine = Engine::open(f.root.path()).unwrap();
    f.engine.provider.script = Some(f.script.clone());
    crate::prepared_input::CONSTRUCTIONS.with(|count| count.set(0));
    f.engine.run(&f.s.id, None, None).await.unwrap();
    let preparations = crate::prepared_input::CONSTRUCTIONS.with(|count| count.get());
    assert_eq!(f.engine.store.session(&f.s.id).unwrap().status, "completed");
    let plans = f.plans();
    let required = plans
        .iter()
        .map(|(_, plan)| {
            1 + usize::from(plan.retained_messages.as_ref().unwrap() != &plan.messages)
        })
        .sum::<usize>();
    assert_eq!(
        preparations, required,
        "frozen members reuse their single identical retained/prepared encoding"
    );
    let members = plans
        .iter()
        .filter(|(_, p)| p.actor.as_ref().unwrap().member.is_some())
        .collect::<Vec<_>>();
    assert_eq!(members.len(), 2);
    assert_ne!(
        members[0].1.actor.as_ref().unwrap().member,
        members[1].1.actor.as_ref().unwrap().member
    );
    assert!(members.iter().all(|(_, p)| p.completed.is_empty()
        && p.candidates.is_empty()
        && p.boundary == Boundary::FrozenReport));
    assert!(plans.iter().any(|(_, p)| p.boundary == Boundary::HostStage));
}
#[tokio::test]
async fn tampered_actor_or_readiness_cannot_override_the_saved_supervisor() {
    let mut f = Fixture::new(false, None);
    f.script.lock().unwrap().responder = Some(question);
    f.engine.run(&f.s.id, None, None).await.unwrap();
    let s = f.engine.store.session(&f.s.id).unwrap();
    let plans = f.plans();
    let (event, plan) = plans
        .iter()
        .find(|(_, p)| p.boundary == Boundary::HumanQuestion)
        .unwrap();
    let original = serde_json::to_value(plan).unwrap();
    for key in ["actor", "boundary", "supervisor"] {
        let mut bad = original.clone();
        match key {
            "actor" => bad["actor"]["job"] = json!("other"),
            "boundary" => bad["boundary"] = json!("new_request"),
            _ => bad["supervisor"] = json!("0".repeat(64)),
        };
        f.engine
            .store
            .db
            .execute(
                "UPDATE events SET data=?1 WHERE id=?2",
                rusqlite::params![bad.to_string(), event],
            )
            .unwrap();
        let store = Store::open(f.root.path()).unwrap();
        assert!(store.context_plan(&s, Some(*event)).is_err());
    }
}

#[tokio::test]
async fn queued_guidance_is_protected_on_the_next_child_run() {
    let mut f = Fixture::new(false, None);
    {
        let mut script = f.script.lock().unwrap();
        script.responder = None;
        script.responses = vec![
            Ok(READ.into()),
            Ok(READ.into()),
            Ok(READ.into()),
            Err("fixture offline".into()),
            Ok("Frozen sibling retained".into()),
        ]
        .into();
    }
    f.engine.run(&f.s.id, None, None).await.unwrap();
    let s = f.engine.store.session(&f.s.id).unwrap();
    let cp = f
        .engine
        .store
        .pending_continuation(&s, false)
        .unwrap()
        .unwrap();
    f.engine
        .store
        .queue_reviewer_guidance(f.root.path(), &s, &cp.id, "left", "MY EXACT GUIDANCE")
        .unwrap();
    let mut reopened = Engine::open(f.root.path()).unwrap();
    let script = Arc::new(Mutex::new(Script {
        responder: Some(respond),
        ..Default::default()
    }));
    reopened.provider.script = Some(script.clone());
    reopened.resume_saved(&s.id).await.unwrap();
    f.engine = reopened;
    assert_eq!(f.engine.store.session(&s.id).unwrap().status, "completed");
    assert!(script.lock().unwrap().requests[0]
        .iter()
        .any(|m| m["content"]
            .as_str()
            .is_some_and(|text| text.contains("MY EXACT GUIDANCE"))));
    let mut seen = false;
    for (_, p) in f
        .plans()
        .iter()
        .filter(|(_, p)| p.actor.as_ref().unwrap().job == "left")
    {
        for (index, id) in p.retained_messages.as_ref().unwrap().iter().enumerate() {
            let value = crate::conversation_dump::load_message(&f.engine.store, id).unwrap();
            if value["content"]
                .as_str()
                .is_some_and(|text| text.contains("MY EXACT GUIDANCE"))
            {
                seen = true;
                assert!(p
                    .protected
                    .iter()
                    .any(|span| span.start <= index && index < span.end));
            }
        }
    }
    assert!(seen);
}

#[tokio::test]
async fn child_batch_rejection_keeps_reads_and_requires_one_host_acknowledged_artifact() {
    fn repair(messages: &[Value]) -> std::result::Result<String, String> {
        let next = respond(messages)?;
        if next.starts_with("action: artifact")
            && !messages.iter().any(|message| {
                message["content"]
                    .as_str()
                    .unwrap_or("")
                    .contains("The entire response was rejected")
            })
        {
            return Ok(format!(
                "```yaml\n{next}\n```\n```yaml\naction: finish\nsummary: Already registered\n```"
            ));
        }
        if messages.last().unwrap()["content"]
            .as_str()
            .unwrap_or("")
            .contains("The entire response was rejected")
        {
            let feedback = messages.last().unwrap()["content"].as_str().unwrap();
            assert!(feedback.contains("no artifact was stored by it"));
            assert!(feedback.contains("registered required outputs = []"));
            assert!(feedback.contains("pending required outputs = [\"left.md\"]"));
        }
        Ok(next)
    }
    let mut f = Fixture::new(false, None);
    f.script.lock().unwrap().responder = Some(repair);
    f.engine.run(&f.s.id, None, None).await.unwrap();
    let s = f.engine.store.session(&f.s.id).unwrap();
    assert_eq!(s.status, "completed");
    let history = f.engine.store.history(&s).unwrap();
    assert_eq!(
        history
            .iter()
            .filter(|e| e.2 == "parallel.child-tool-requested")
            .count(),
        4
    );
    let turns = history
        .iter()
        .filter(|e| e.2 == "parallel.child-turn")
        .map(|e| serde_json::from_str::<Value>(&e.3).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        turns
            .iter()
            .filter(|turn| turn.get("validation_error").is_some())
            .count(),
        1
    );
    assert_eq!(
        turns
            .iter()
            .filter(|turn| turn["result"]
                .as_str()
                .unwrap_or("")
                .contains("Declared report retained as a child draft"))
            .count(),
        1
    );
}

#[test]
fn captured_size_checks_preserve_phase_growth_and_archived_chain_reports() {
    use crate::child_agent::{Completed, Source, State};
    let state = State {
        source: Some(Source {
            workflow: "child".into(), step: "second".into(), output: "second.md".into(),
            steps: ["first", "second"].iter().map(|id| serde_json::from_value(json!({"id":id,"prompt":"Work within the existing profile","output":format!("{id}.md"),"inputs":[]})).unwrap()).collect(),
        }),
        completed: vec![Completed {
            projection: None, human_approval: None, command: None, review: None,
            step: "first".into(), output: "first.md".into(), content: "archived report".repeat(4096), model: "fixture".into(),
            messages: vec![json!({"role":"user","content":"earlier instructions"})],
        }],
        ..Default::default()
    };
    let mut job = Job {
        provider_profile: None,
        id: "child".into(),
        output: "second.md".into(),
        model: "fixture".into(),
        messages: vec![
            json!({"role":"system","content":"Read-only"}),
            json!({"role":"user","content":"Literal instructions"}),
        ],
        report: None,
        agent: Some(state),
    };
    let actor = Actor::job(&job, "run", "owner", "scope");
    let retained_bytes = serde_json::to_vec(&job.messages).unwrap().len();
    let captured = CapturedInput {
        input: crate::prepared_input::PreparedInput::owned(actor.prepare(&job.messages)).unwrap(),
        actor,
        retained_bytes,
    };
    let current = captured.input().json().len();
    let required = serde_json::to_vec(&job).unwrap().len() + current.saturating_sub(retained_bytes);
    assert!(
        current > retained_bytes,
        "stage instructions count towards the bound"
    );
    assert!(
        required > current,
        "archived content remains in the whole-chain bound"
    );
    for limit in [retained_bytes, current, required - 1, required] {
        assert_eq!(
            captured.check_limit(&job, limit).is_ok(),
            crate::child_agent::check_limit(&job, limit).is_ok()
        );
    }
    assert!(captured.check_limit(&job, current).is_err());
    assert!(captured.check_limit(&job, required).is_ok());
    let state = job.agent.as_mut().unwrap();
    state.source = None;
    state.completed.clear();
    assert!(captured.check_limit(&job, current).is_ok());
    assert!(captured.check_limit(&job, current - 1).is_err());
}
