use super::*;
use crate::provider::Script;
use std::sync::{Arc, Mutex};
fn memory(messages: &[Value]) -> bool {
    messages[0]["content"]
        .as_str()
        .unwrap_or("")
        .starts_with("Create a bounded memory")
        || messages[0]["content"] == crate::context_evidence::BULLET_SYSTEM
        || messages[0]["content"] == crate::context_evidence::SOURCE_BULLET_SYSTEM
        || messages[0]["content"] == crate::context_evidence::GROUPED_SOURCE_SYSTEM
}
fn respond(messages: &[Value]) -> std::result::Result<String, String> {
    if let Some(reply) = crate::context_evidence::scripted_extracts(messages) {
        return Ok(reply);
    }

    if memory(messages) {
        let packet: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
        let sources = packet["closed_exchanges"].as_array().unwrap();
        let facts = FACTS
            .iter()
            .filter(|fact| {
                sources.iter().any(|source| {
                    source["message"]["content"]
                        .as_str()
                        .unwrap_or("")
                        .contains(**fact)
                })
            })
            .collect::<Vec<_>>();
        return Ok(json!({"goal_context":"Audit read evidence without validation claims","completed_work":[format!("Completed reads: {}",sources.iter().filter(|v|v["message"]["role"]=="assistant").count())],"findings":facts,"failures":[],"open_questions":["No tests run"],"citations":[sources[0]["message_hash"]]}).to_string());
    }
    if messages[0]["content"] == crate::parallel_review::SYSTEM {
        return Ok("Control reviewer: no tools or tests executed".into());
    }
    if messages.iter().any(|m| {
        m["role"] == "assistant"
            && m["content"]
                .as_str()
                .is_some_and(|s| s.starts_with("action: artifact"))
    }) {
        return Ok("action: finish\nsummary: Audit recorded; no tests run".into());
    }
    let mut reads = messages
        .iter()
        .filter(|m| {
            m["role"] == "assistant"
                && m["content"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("action: tool"))
        })
        .count();
    for message in messages {
        if let Ok(value) = serde_json::from_str::<Value>(message["content"].as_str().unwrap_or(""))
        {
            reads += value
                .pointer("/host_progress/tool_exchanges")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            if let Some(count) = value
                .pointer("/model_authored_memory/completed_work/0")
                .and_then(Value::as_str)
                .and_then(|s| s.strip_prefix("Completed reads: "))
                .and_then(|s| s.parse::<usize>().ok())
            {
                reads += count;
            }
        }
    }
    if reads < PATHS.len() {
        return Ok(format!("action: tool\ntool: read\npath: {}", PATHS[reads]));
    }
    let mut report = FACTS
        .iter()
        .filter(|fact| {
            messages
                .iter()
                .any(|m| m["content"].as_str().unwrap_or("").contains(**fact))
        })
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    let literal = messages
        .iter()
        .filter_map(|m| m["content"].as_str())
        .find_map(|text| {
            text.split_once("literal: violet-keep-").map(|(_, tail)| {
                tail.chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
            })
        })
        .ok_or_else(|| "Missing literal fixture identifier".to_owned())?;
    report.push_str(&format!(
        "\nmissing: unavailable\nverification: not run\nliteral: violet-keep-{literal}"
    ));
    Ok(
        serde_yaml::to_string(&json!({"action":"artifact","name":"report.md","content":report}))
            .unwrap(),
    )
}
fn invalid_memory(messages: &[Value]) -> std::result::Result<String, String> {
    if memory(messages) {
        Ok("invalid JSON".into())
    } else {
        respond(messages)
    }
}
fn options() -> Options {
    Options {
        origin: "http://127.0.0.1:9".into(),
        runs: 1,
        seconds: 10,
        declared_context: Some(16384),
        summarizer: MODEL.into(),
        api_provider: None,
        api_background_rows: None,
        api_incident: false,
    }
}

#[test]
fn api_scale_is_bounded_and_reverses_both_pair_and_lane_order() {
    assert_eq!(api_scale("1", None).unwrap(), (1, None));
    assert_eq!(api_scale("3", Some("400")).unwrap(), (3, Some(400)));
    for (runs, rows) in [
        ("0", None),
        ("4", None),
        ("x", None),
        ("1", Some("0")),
        ("2", Some("401")),
    ] {
        assert!(api_scale(runs, rows).is_err());
    }
    let forward = api_cells(1).map(|(lane, on)| (lane.name(), on));
    let reverse = api_cells(2).map(|(lane, on)| (lane.name(), on));
    assert_eq!(forward.into_iter().rev().collect::<Vec<_>>(), reverse);
}

#[tokio::test]
async fn scaled_api_pairs_share_sources_fit_bounds_and_preserve_repetition_literals() {
    let mut selected = options();
    selected.api_background_rows = Some(400);
    selected.api_provider = Some(
        json!({"base_url":"https://api.example.invalid/v1","auth":"none","model":"api-worker","max_tokens":2048,"pricing_discovery":false}),
    );
    let directory = tempfile::tempdir().unwrap();
    let (goal, off) = fixture(
        &directory.path().join("off"),
        Lane::Root,
        false,
        2,
        &selected,
    )
    .unwrap();
    let (_, on) = fixture(&directory.path().join("on"), Lane::Root, true, 2, &selected).unwrap();
    let (_, different) = fixture(
        &directory.path().join("next"),
        Lane::Root,
        false,
        3,
        &selected,
    )
    .unwrap();
    assert_eq!(off, on);
    assert_ne!(off, different);
    assert!(goal.contains("literal: violet-keep-2"));
    assert!((30_000..60_000).contains(&off[0].1.len()));
    assert_eq!(
        off[0]
            .1
            .lines()
            .filter(|line| line.starts_with("[trace run=02]"))
            .count(),
        400
    );
    let script = Arc::new(Mutex::new(Script {
        responder: Some(respond),
        ..Default::default()
    }));
    let result = run_case(
        &directory.path().join("collected"),
        Lane::Root,
        true,
        2,
        &selected,
        Some(script),
    )
    .await
    .unwrap();
    assert_eq!(result["status"], "completed", "{result}");
    assert_eq!(result["quality"]["all_exact_labels"], true);
    assert_eq!(result["compaction"]["effective"], true);
}

#[test]
fn cache_cost_deltas_require_complete_matching_currency_coverage() {
    let case = |on, input, cached, cost| json!({"fixture_sha256":"same-fixture","lane":"root","repetition":1,"compaction_enabled":on,"compaction":{"comparison_eligible":true},"usage":{"totals":{"input":{"reported":input,"unknown_requests":0,"estimated_requests":0},"cached_input":{"reported":cached,"unknown_requests":0,"estimated_requests":0},"output":{"reported":10,"unknown_requests":0,"estimated_requests":0},"incomplete_cost_requests":0,"stale_pricing_requests":0,"estimated_cost_by_currency":{"USD":cost}}}});
    let off = case(false, 1000, 900, 0.01);
    let mut on = case(true, 800, 400, 0.02);
    let pair = comparisons(&[off.clone(), on.clone()]).remove(0);
    assert_eq!(
        pair["on_minus_off"]["provider_reported_uncached_input"],
        300
    );
    assert_eq!(
        pair["on_minus_off"]["estimated_cost_by_currency"]["USD"],
        0.01
    );
    for (field, value) in [
        ("incomplete_cost_requests", json!(1)),
        ("stale_pricing_requests", json!(1)),
        ("estimated_cost_by_currency", json!({"EUR":0.02})),
    ] {
        let mut incomplete = on.clone();
        incomplete["usage"]["totals"][field] = value;
        assert!(comparisons(&[off.clone(), incomplete])[0]["on_minus_off"]
            ["estimated_cost_by_currency"]
            .is_null());
    }
    let mut different = on.clone();
    different["fixture_sha256"] = json!("different-fixture");
    assert!(
        !comparisons(&[off.clone(), different])[0]["mechanically_comparable"]
            .as_bool()
            .unwrap()
    );
    on["usage"]["totals"]["cached_input"]["unknown_requests"] = json!(1);
    assert!(
        comparisons(&[off, on])[0]["on_minus_off"]["provider_reported_uncached_input"].is_null()
    );
}

#[tokio::test]
async fn api_matrix_retains_role_models_controllers_and_traces_without_ollama_observations() {
    let mut selected = options();
    selected.declared_context = None;
    selected.summarizer = "api-summary".into();
    selected.api_provider = Some(
        json!({"base_url":"https://api.example.invalid/v1","auth":"none","model":"api-worker","max_tokens":2048,"pricing_discovery":false}),
    );
    for lane in [Lane::Root, Lane::Child] {
        for enabled in [false, true] {
            let directory = tempfile::tempdir().unwrap();
            let script = Arc::new(Mutex::new(Script {
                responder: Some(respond),
                ..Default::default()
            }));
            let result = run_case(
                &directory.path().join("project"),
                lane,
                enabled,
                1,
                &selected,
                Some(script),
            )
            .await
            .unwrap();
            assert_eq!(result["status"], "completed", "{result}");
            assert_eq!(result["working_model"], "api-worker");
            assert_eq!(result["summarizer_model"], "api-summary");
            assert_eq!(result["compaction"]["effective"], enabled);
            assert_eq!(result["compaction"]["comparison_eligible"], true);
            assert_eq!(result["quality"]["all_exact_labels"], true);
            assert!(result["serving_samples"].as_array().unwrap().is_empty());
            let calls = result["usage"]["calls"].as_array().unwrap();
            assert!(calls.iter().all(|call| call["model"]
                == if call["purpose"] == crate::context_memory::PURPOSE {
                    "api-summary"
                } else {
                    "api-worker"
                }));
        }
    }
}
#[test]
fn endpoint_validation_rejects_remote_credentials_paths_and_redirect_targets() {
    for value in [
        "https://example.com",
        "http://127.0.0.1.evil.test",
        "http://user:password@localhost:11434",
        "http://localhost:11434/v1",
        "http://localhost:11434/?key=x",
        "ftp://localhost",
        "http://localhost/#x",
    ] {
        assert!(local_origin(value).is_err(), "{value}");
    }
    for value in [
        "http://localhost:11434",
        "http://127.0.0.1:11434/",
        "http://[::1]:11434",
    ] {
        assert!(local_origin(value).is_ok(), "{value}");
    }
}
#[tokio::test]
async fn scripted_matrix_uses_real_controllers_reports_complete_traces_and_preserves_sources() {
    for lane in [Lane::Root, Lane::Child] {
        for enabled in [false, true] {
            let directory = tempfile::tempdir().unwrap();
            let root = directory.path().join("case/project");
            let script = Arc::new(Mutex::new(Script {
                responder: Some(respond),
                ..Default::default()
            }));
            let result = run_case(&root, lane, enabled, 1, &options(), Some(script.clone()))
                .await
                .unwrap();
            assert_eq!(result["status"], "completed", "{result}");
            assert_eq!(result["quality"]["all_exact_labels"], true);
            assert_eq!(result["exact_read_sequence"], true);
            assert_eq!(result["fixture_sources_unchanged"], true);
            assert_eq!(result["compaction"]["effective"], enabled);
            assert_eq!(result["compaction"]["comparison_eligible"], true);
            assert_eq!(
                result["compaction"]["compactor_calls"],
                if enabled { 1 } else { 0 }
            );
            assert!(Path::new(result["trace"].as_str().unwrap()).exists());
            assert!(!root.join("conversation.json").exists());
            assert_eq!(result["unexpected_tool_requests"], json!([]));
            assert_eq!(result["timed_out"], false);
            assert!(result["engine_error"].is_null());
            assert!(result["usage"]["calls"]
                .as_array()
                .unwrap()
                .iter()
                .all(|c| c["counts"]["input"]["source"]
                    .as_str()
                    .unwrap()
                    .starts_with("estimated:")));
            assert!(result["usage"]["calls"]
                .as_array()
                .unwrap()
                .iter()
                .all(|call| call["context"]["context_window"]["tokens"] == 16384));
            assert!(result["errors"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry["data"]
                    .as_str()
                    .unwrap_or("")
                    .contains("missing-evidence.txt")));
            // Missing-file errors are preserved as returned evidence, never assumed successful.
            let trace = std::fs::read_to_string(result["trace"].as_str().unwrap()).unwrap();
            assert!(trace.contains("missing-evidence.txt"));
        }
    }
}
#[tokio::test]
async fn fallback_and_provider_failure_do_not_qualify_as_compaction_success() {
    let directory = tempfile::tempdir().unwrap();
    let script = Arc::new(Mutex::new(Script {
        responder: Some(invalid_memory),
        ..Default::default()
    }));
    let result = run_case(
        &directory.path().join("case/project"),
        Lane::Root,
        true,
        1,
        &options(),
        Some(script),
    )
    .await
    .unwrap();
    assert_eq!(result["status"], "completed");
    assert_eq!(result["quality"]["all_exact_labels"], true);
    assert_eq!(result["compaction"]["comparison_eligible"], false);
    assert!(!result["errors"].as_array().unwrap().is_empty());
    let directory = tempfile::tempdir().unwrap();
    let body = r#"{"error":{"message":"fixture invalid key","type":"invalid_api_key"}}"#;
    let mut completion = crate::provider::Completion::parse(401, body).unwrap();
    // Real HTTP transport attaches bounded evidence after envelope classification.
    completion.failure.as_mut().unwrap().diagnostic =
        Some(crate::provider_diagnostic::Diagnostic::capture(
            body,
            &reqwest::header::HeaderMap::new(),
            "",
        ));
    let script = Arc::new(Mutex::new(Script {
        completions: vec![completion].into(),
        ..Default::default()
    }));
    let result = run_case(
        &directory.path().join("case/project"),
        Lane::Root,
        false,
        1,
        &options(),
        Some(script),
    )
    .await
    .unwrap();
    assert_eq!(result["compaction"]["comparison_eligible"], false);
    assert!(result["errors"]
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry["kind"] == "provider.failure"
            && entry["data"]
                .as_str()
                .unwrap_or("")
                .contains("fixture invalid key")));
}
#[tokio::test]
async fn timeout_drains_engine_and_records_partial_accounting_without_claiming_completion() {
    let directory = tempfile::tempdir().unwrap();
    let script = Arc::new(Mutex::new(Script {
        responder: Some(respond),
        delay: Some(Duration::from_millis(100)),
        ..Default::default()
    }));
    let mut options = options();
    options.seconds = 0;
    let result = run_case(
        &directory.path().join("case/project"),
        Lane::Root,
        false,
        1,
        &options,
        Some(script.clone()),
    )
    .await
    .unwrap();
    assert_eq!(result["timed_out"], true);
    assert_ne!(result["status"], "completed");
    assert_eq!(script.lock().unwrap().active, 0);
    assert!(result["usage"]["calls"].is_array());
}
#[test]
fn exact_labels_are_only_a_metric_and_reports_save_atomically() {
    let directory = tempfile::tempdir().unwrap();
    let mut report = json!({"complete":false,"results":[]});
    save(directory.path(), &report).unwrap();
    report["complete"] = json!(true);
    save(directory.path(), &report).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(
            &std::fs::read(directory.path().join("report.json")).unwrap()
        )
        .unwrap(),
        report
    );
    assert_eq!(
        audit("missing: unavailable", 1, false)["all_exact_labels"],
        false
    );
    assert_eq!(
        audit(
            &format!(
                "{}\nmissing: unavailable\nverification: not run\nliteral: violet-keep-1",
                FACTS.join("\n")
            ),
            1,
            false
        )["manual_review_required"],
        true
    );
}

#[test]
fn pair_deltas_exclude_unactivated_runs_and_unknown_or_estimated_token_coverage() {
    let off = json!({"fixture_sha256":"same-fixture","lane":"root","repetition":1,"compaction_enabled":false,"compaction":{"comparison_eligible":true},"quality":{"all_exact_labels":true},"elapsed_ms":100,"registered_message_bytes":1000,
        "usage":{"totals":{"requests":6,"input":{"reported":100,"estimated_requests":0,"unknown_requests":0},"cached_input":{"reported":0,"estimated_requests":0,"unknown_requests":1},"output":{"reported":0,"estimated_requests":1,"unknown_requests":0}}}});
    let mut on = off.clone();
    on["compaction_enabled"] = json!(true);
    on["elapsed_ms"] = json!(140);
    on["registered_message_bytes"] = json!(900);
    on["usage"]["totals"]["input"]["reported"] = json!(80);
    on["quality"]["all_exact_labels"] = json!(false);
    let pairs = comparisons(&[off.clone(), on.clone()]);
    assert_eq!(pairs[0]["mechanically_comparable"], true);
    assert_eq!(pairs[0]["on_exact_labels"], false);
    assert_eq!(pairs[0]["on_minus_off"]["engine_elapsed_ms"], 40);
    assert_eq!(
        pairs[0]["on_minus_off"]["provider_reported_tokens"]["input"],
        -20
    );
    assert!(pairs[0]["on_minus_off"]["provider_reported_tokens"]["cached_input"].is_null());
    assert!(pairs[0]["on_minus_off"]["provider_reported_tokens"]["output"].is_null());
    on["compaction"]["comparison_eligible"] = json!(false);
    let pairs = comparisons(&[off, on]);
    assert_eq!(pairs[0]["mechanically_comparable"], false);
    assert!(pairs[0]["on_minus_off"]["engine_elapsed_ms"].is_null());
}
#[tokio::test]
async fn observation_does_not_follow_redirects_or_send_credentials() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut bytes = Vec::new();
        loop {
            let mut buffer = [0; 1024];
            let count = socket.read(&mut buffer).await.unwrap();
            assert!(count > 0);
            bytes.extend_from_slice(&buffer[..count]);
            if bytes.windows(4).any(|s| s == b"\r\n\r\n") {
                break;
            }
            assert!(bytes.len() < 8192);
        }
        socket.write_all(b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:9/no-follow\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await.unwrap();
        String::from_utf8(bytes).unwrap()
    };
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap();
    let (result, request) = tokio::join!(api(&client, &origin, "/api/version", None), server);
    assert!(result.err().unwrap().to_string().contains("302"));
    assert!(request.starts_with("GET /api/version "));
    assert!(!request.to_ascii_lowercase().contains("authorization:"));
}

#[test]
fn summarizer_selection_requires_an_exact_installed_model_without_fallback() {
    for name in ["qwen3.5:9b", "qwen3.5:27b", "local/custom:q4"] {
        assert_eq!(model_id(name).unwrap(), name);
    }
    for name in ["", " qwen3.5:27b", "bad\nmodel", "two models"] {
        assert!(model_id(name).is_err());
    }
    assert!(model_id(&"x".repeat(201)).is_err());
    let tags = json!({"models":[{"name":MODEL,"digest":"working"},{"model":"qwen3.5:27b","digest":"summary"}]});
    assert_eq!(
        installed_model(&tags, "qwen3.5:27b").unwrap()["digest"],
        "summary"
    );
    assert!(installed_model(&tags, "missing:latest").is_err());
}
#[tokio::test]
async fn alternate_summarizer_routes_only_compactor_calls_in_both_lanes() {
    for lane in [Lane::Root, Lane::Child] {
        for enabled in [false, true] {
            let directory = tempfile::tempdir().unwrap();
            let script = Arc::new(Mutex::new(Script {
                responder: Some(respond),
                ..Default::default()
            }));
            let mut options = options();
            options.summarizer = "qwen3.5:27b".into();
            let result = run_case(
                &directory.path().join("case/project"),
                lane,
                enabled,
                1,
                &options,
                Some(script),
            )
            .await
            .unwrap();
            assert_eq!(result["status"], "completed");
            assert_eq!(result["compaction"]["effective"], enabled);
            assert_eq!(result["quality"]["all_exact_labels"], true);
            assert_eq!(result["summarizer_model"], options.summarizer);
            let calls = result["usage"]["calls"].as_array().unwrap();
            for call in calls {
                assert_eq!(
                    call["model"],
                    if call["purpose"] == crate::context_memory::PURPOSE {
                        "qwen3.5:27b"
                    } else {
                        MODEL
                    }
                );
            }
            assert_eq!(result["serving_samples"], json!([]));
            for timing in result["response_timings"].as_array().unwrap() {
                assert!(timing["model"].is_string());
                assert!(timing["load_duration_ms"].is_null());
            }
        }
    }
}

fn incident_respond(messages: &[Value]) -> std::result::Result<String, String> {
    if memory(messages) {
        let source = messages[1]["content"].as_str().unwrap();
        return Ok(source
            .lines()
            .filter(|line| {
                FACTS
                    .iter()
                    .chain(INCIDENT_FACTS.iter().take(4))
                    .any(|fact| line.contains(fact))
            })
            .map(|line| format!("* {line}"))
            .collect::<Vec<_>>()
            .join("\n"));
    }
    let reply = respond(messages)?;
    if let Ok(mut action) = serde_yaml::from_str::<Value>(&reply) {
        if action["action"] == "artifact" {
            let mut text = action["content"].as_str().unwrap().to_owned();
            for fact in INCIDENT_FACTS {
                if messages
                    .iter()
                    .any(|message| message["content"].as_str().unwrap_or("").contains(fact))
                {
                    text.push_str(&format!("\n{fact}"));
                }
            }
            action["content"] = json!(text);
            return Ok(serde_yaml::to_string(&action).unwrap());
        }
    }
    Ok(reply)
}

#[tokio::test]
async fn incident_fixture_preserves_exceptions_and_later_correction_through_real_projection() {
    let mut selected = options();
    selected.api_incident = true;
    let directory = tempfile::tempdir().unwrap();
    let (goal, files) = fixture(
        &directory.path().join("off"),
        Lane::Root,
        false,
        1,
        &selected,
    )
    .unwrap();
    let (paired_goal, paired_files) =
        fixture(&directory.path().join("on"), Lane::Root, true, 1, &selected).unwrap();
    assert_eq!((goal.clone(), &files), (paired_goal, &paired_files));
    assert!(files[0].1.len() < 64 * 1024);
    assert_eq!(
        files[0]
            .1
            .matches("state=observed evidence=unverified")
            .count(),
        398
    );
    assert!(files[0].1.contains("exception: module_0137 E_LOCK_BUSY"));
    assert!(files[0].1.contains("unknown: module_0311 evidence_missing"));
    assert!(!files[0].1.contains("release: v2.4.2"));
    assert!(files[1].1.contains("release: v2.4.2"));
    for fact in INCIDENT_FACTS {
        assert!(
            !goal.contains(fact),
            "Values must come from evidence, not the goal"
        );
    }
    let script = Arc::new(Mutex::new(Script {
        responder: Some(incident_respond),
        ..Default::default()
    }));
    let value = run_case(
        &directory.path().join("collected"),
        Lane::Root,
        true,
        1,
        &selected,
        Some(script),
    )
    .await
    .unwrap();
    assert_eq!(value["status"], "completed", "{value}");
    assert_eq!(value["quality"]["all_exact_labels"], true);
    assert_eq!(value["compaction"]["links"], 1);
    let text = value["compaction"]["memories"][0]["candidate"]["memory"]["extracts"]
        .as_str()
        .unwrap();
    for fact in INCIDENT_FACTS.iter().take(4) {
        assert!(text.contains(fact));
    }
    assert!(
        !text.contains("release: v2.4.2"),
        "Later correction stays outside early summary input"
    );
}

#[test]
fn incident_audit_flags_dropped_exceptions_and_contradictory_outcomes() {
    let report = format!(
        "{}\n{}\nmissing: unavailable\nverification: not run\nliteral: violet-keep-1",
        FACTS.join("\n"),
        INCIDENT_FACTS.join("\n")
    );
    assert_eq!(audit(&report, 1, true)["all_exact_labels"], true);
    for fact in INCIDENT_FACTS {
        assert_eq!(
            audit(&report.replace(fact, ""), 1, true)["all_exact_labels"],
            false
        );
    }
    assert_eq!(
        audit(&format!("{report}\ncause: confirmed"), 1, true)["all_exact_labels"],
        false
    );
    // These are probes, not a semantic validator: paraphrases still need review.
    let mut selected = options();
    selected.api_incident = true;
    selected.api_background_rows = Some(311);
    let directory = tempfile::tempdir().unwrap();
    assert!(fixture(
        &directory.path().join("refused"),
        Lane::Root,
        false,
        1,
        &selected
    )
    .is_err());
    assert!(!directory.path().join("refused").exists());
}
