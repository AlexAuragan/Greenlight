//! Mixed-state recovery and transactional child-report publication acceptance.
use super::*;

#[tokio::test]
async fn child_mixed_recovery_keeps_question_guidance_and_tool_results_scoped_until_publication() {
    fn initial(messages: &[Value]) -> std::result::Result<String, String> {
        let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        match messages.len() {
            2 => Ok("action: tool\ntool: read\npath: source.txt".into()),
            4 if packet["review_job"] == "correctness" => {
                assert!(messages[3]["content"]
                    .as_str()
                    .unwrap()
                    .contains("frozen source"));
                Ok("action: ask_user\ninput: Please supply LOCAL_EVIDENCE".into())
            }
            4 => Err("fixture sibling provider failure after confirmed read".into()),
            _ => panic!("Unexpected initial messages: {messages:?}"),
        }
    }
    fn recovered(messages: &[Value]) -> std::result::Result<String, String> {
        let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        let own = packet["review_job"] == "correctness";
        let text = serde_json::to_string(messages).unwrap();
        assert!(text.contains("frozen source"));
        assert_eq!(text.contains("LOCAL_EVIDENCE_REPLY"), own);
        assert_eq!(text.contains("RISK_GUIDANCE_ONLY"), !own);
        // A confirmed artifact is followed only by finish, never another read.
        if messages.iter().any(|m| {
            m["role"] == "assistant"
                && m["content"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("action: artifact"))
        }) {
            Ok("action: finish".into())
        } else {
            Ok(format!(
                "action: artifact\nname: {}\ncontent: {}",
                packet["output"].as_str().unwrap(),
                if own {
                    "QUESTION_REPORT"
                } else {
                    "RECOVERED_RISK_REPORT"
                }
            ))
        }
    }
    // Both orders matter: recovering a sibling must not consume the other's inbox.
    for first in ["risks", "correctness"] {
        let (root, mut engine, s) = fixture();
        declare_agents(root.path(), true);
        let calls = script(&mut engine, vec![]);
        calls.lock().unwrap().responder = Some(initial);
        engine.run(&s.id, None, None).await.unwrap();
        let paused = engine.store.session(&s.id).unwrap();
        let snap = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
        assert_eq!(paused.status, "blocked");
        assert_eq!(calls.lock().unwrap().requests.len(), 4);
        assert!(snap.jobs().iter().all(|j| j.report.is_none()));
        let question = snap.jobs()[0]
            .agent
            .as_ref()
            .unwrap()
            .question
            .clone()
            .unwrap();
        assert!(snap.errors[1]
            .as_deref()
            .unwrap()
            .contains("fixture sibling provider failure"));
        engine
            .store
            .answer_child_question(
                root.path(),
                &paused,
                snap.checkpoint.attempt.as_deref().unwrap(),
                "correctness",
                &question.id,
                "LOCAL_EVIDENCE_REPLY",
            )
            .unwrap();
        engine
            .store
            .queue_reviewer_guidance(
                root.path(),
                &paused,
                &snap.checkpoint.id,
                "risks",
                "RISK_GUIDANCE_ONLY",
            )
            .unwrap();
        drop(engine);
        let mut reopened = Engine::open(root.path()).unwrap();
        let calls = script(&mut reopened, vec![]);
        calls.lock().unwrap().responder = Some(recovered);
        // Queuing input cannot bless changed source evidence on reopen.
        fs::write(root.path().join("source.txt"), "external change").unwrap();
        assert!(reopened
            .resume_saved_reviewer(&s.id, &snap.checkpoint.id, first)
            .await
            .is_err());
        assert!(calls.lock().unwrap().requests.is_empty());
        fs::write(root.path().join("source.txt"), "frozen source").unwrap();
        reopened
            .resume_saved_reviewer(&s.id, &snap.checkpoint.id, first)
            .await
            .unwrap();
        let paused = reopened.store.session(&s.id).unwrap();
        let next = reopened.store.reviewer_snapshot(&paused).unwrap().unwrap();
        assert_eq!(paused.status, "blocked");
        assert_eq!(calls.lock().unwrap().requests.len(), 2);
        let completed = usize::from(first == "risks");
        assert!(next.jobs()[completed].report.is_some());
        assert!(next.jobs()[1 - completed].report.is_none());
        assert!(reopened
            .store
            .artifacts(&paused, "session")
            .unwrap()
            .is_empty());
        let waiting = reopened
            .store
            .child_conversation(&paused, &next, 1 - completed)
            .unwrap();
        assert!(waiting.contains("Queued input · NOT YET DELIVERED"));
        let events = reopened.store.history(&paused).unwrap();
        let acks: Vec<_> = events
            .iter()
            .filter(|e| {
                matches!(
                    e.2.as_str(),
                    "parallel.child-answer-applied" | "parallel.review-guidance-applied"
                )
            })
            .collect();
        assert_eq!(acks.len(), 1);
        assert_eq!(
            serde_json::from_str::<Value>(&acks[0].3).unwrap()["job"],
            first
        );
        // Even both finished children must not leak a partial parent report batch.
        reopened.store.db.execute_batch("CREATE TRIGGER reject_child_reports BEFORE INSERT ON artifacts WHEN NEW.name='risks.md' BEGIN SELECT RAISE(ABORT,'fixture publication failure'); END;").unwrap();
        let second = if first == "risks" {
            "correctness"
        } else {
            "risks"
        };
        reopened
            .resume_saved_reviewer(&s.id, &next.checkpoint.id, second)
            .await
            .unwrap();
        let paused = reopened.store.session(&s.id).unwrap();
        assert_eq!(paused.status, "blocked");
        let next = reopened.store.reviewer_snapshot(&paused).unwrap().unwrap();
        assert!(next.jobs().iter().all(|j| j.report.is_some()));
        assert!(reopened
            .store
            .artifacts(&paused, "session")
            .unwrap()
            .is_empty());
        assert_eq!(calls.lock().unwrap().requests.len(), 4);
        reopened
            .store
            .db
            .execute_batch("DROP TRIGGER reject_child_reports;")
            .unwrap();
        drop(reopened);
        let mut final_run = Engine::open(root.path()).unwrap();
        let no_calls = script(&mut final_run, vec![]);
        final_run.resume_saved(&s.id).await.unwrap();
        let done = final_run.store.session(&s.id).unwrap();
        assert_eq!(done.status, "completed");
        assert!(no_calls.lock().unwrap().requests.is_empty());
        let reports = final_run.store.artifacts(&done, "session").unwrap();
        assert_eq!(reports.len(), 2);
        assert!(reports.iter().any(|a| a.content == "QUESTION_REPORT"));
        assert!(reports.iter().any(|a| a.content == "RECOVERED_RISK_REPORT"));
        let history = final_run.store.history(&done).unwrap();
        for (kind, count) in [
            ("parallel.child-tool-requested", 2),
            ("parallel.child-answer-applied", 1),
            ("parallel.review-guidance-applied", 1),
        ] {
            assert_eq!(
                history.iter().filter(|e| e.2 == kind).count(),
                count,
                "{kind}"
            );
        }
        assert_eq!(
            final_run
                .store
                .usage_report(&done, Scope::Session)
                .unwrap()
                .totals
                .requests,
            8
        );
        assert!(!history.iter().any(|e| e.2 == "file.changed"));
    }
}

#[tokio::test]
async fn child_publication_checkpoint_failure_restores_runtime_frame_and_retained_reports() {
    fn complete(messages: &[Value]) -> std::result::Result<String, String> {
        let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        match messages.len() {
            2 => Ok("action: tool\ntool: read\npath: source.txt".into()),
            4 => Ok(format!(
                "action: artifact\nname: {}\ncontent: Retained {}",
                packet["output"].as_str().unwrap(),
                packet["review_job"].as_str().unwrap()
            )),
            6 => Ok("action: finish".into()),
            _ => panic!("Unexpected publication messages: {messages:?}"),
        }
    }
    for fail_at_commit in [false, true] {
        let (root, mut engine, s) = fixture();
        declare_agents(root.path(), true);
        let calls = script(&mut engine, vec![]);
        calls.lock().unwrap().responder = Some(complete);
        // Exercise both checkpoint failure and a deferred constraint failing COMMIT.
        let sql = if fail_at_commit {
            "CREATE TABLE fault_parent(id INTEGER PRIMARY KEY);
         CREATE TABLE fault_child(id INTEGER REFERENCES fault_parent(id) DEFERRABLE INITIALLY DEFERRED);
         CREATE TRIGGER reject_child_publication_checkpoint AFTER INSERT ON artifacts WHEN NEW.name='risks.md' BEGIN INSERT INTO fault_child VALUES(1); END;"
        } else {
            "CREATE TRIGGER reject_child_publication_checkpoint BEFORE INSERT ON events WHEN NEW.kind='continuation.state' AND EXISTS(SELECT 1 FROM artifacts WHERE session=NEW.session) BEGIN SELECT RAISE(ABORT,'fixture publication checkpoint failure'); END;"
        };
        engine.store.db.execute_batch(sql).unwrap();
        engine.run(&s.id, None, None).await.unwrap();
        let paused = engine.store.session(&s.id).unwrap();
        assert_eq!(paused.status, "blocked");
        assert_eq!(calls.lock().unwrap().requests.len(), 6);
        assert!(engine
            .store
            .artifacts(&paused, "session")
            .unwrap()
            .is_empty());
        assert!(
            matches!(&*engine.frame.borrow(), Frame::ParallelReview { jobs, .. } if jobs.iter().all(|j| j.report.is_some()))
        );
        let snapshot = engine.store.reviewer_snapshot(&paused).unwrap().unwrap();
        assert!(snapshot.jobs().iter().all(|j| j.report.is_some()));
        engine
            .store
            .db
            .execute_batch("DROP TRIGGER reject_child_publication_checkpoint;")
            .unwrap();
        drop(engine);
        let mut reopened = Engine::open(root.path()).unwrap();
        let calls = script(&mut reopened, vec![]);
        reopened.resume_saved(&s.id).await.unwrap();
        let done = reopened.store.session(&s.id).unwrap();
        assert_eq!(done.status, "completed");
        assert!(calls.lock().unwrap().requests.is_empty());
        assert_eq!(reopened.store.artifacts(&done, "session").unwrap().len(), 2);
        let history = reopened.store.history(&done).unwrap();
        assert_eq!(
            history.iter().filter(|e| e.2 == "artifact.created").count(),
            2
        );
        assert_eq!(
            history
                .iter()
                .filter(|e| e.2 == "parallel.child-tool-requested")
                .count(),
            2
        );
    }
}
