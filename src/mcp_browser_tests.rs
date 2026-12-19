//! Opt-in real Playwright/browser integration, using private loopback injection.
use super::*;

async fn browser_runtime(root: &Path, base: &str) -> runtime::Runtime {
    let url = reqwest::Url::parse(base).unwrap();
    assert_eq!(url.scheme(), "http");
    assert_eq!(url.host_str(), Some("127.0.0.1"));
    assert!(url.port().is_some() && url.path() == "/" && url.query().is_none());
    let actual = std::env::var("GL_MCP4_ENDPOINT").unwrap_or_else(|_| format!("{base}/mcp"));
    let target = reqwest::Url::parse(&actual).unwrap();
    assert_eq!(target.host_str(), Some("127.0.0.1"));
    assert_eq!(target.path(), "/mcp");
    assert!(matches!(target.scheme(), "http" | "https"));
    let endpoint = format!("https://{}/mcp", target.authority());
    let auth = match std::env::var("GL_MCP4_AUTH_MODE").as_deref() {
        Ok("bearer") => "{bearer_env: GL_MCP4_TOKEN}",
        Ok("header") => "{env_headers: {X-MCP4-Key: GL_MCP4_TOKEN}}",
        _ => "none",
    };
    let registry_path = root.join("host-mcp.yaml");
    let registration = format!("transport: streamable_http\nurl: {endpoint}\nauth: {auth}\ntools: {{lookup: browser_navigate, snapshot: browser_snapshot, submit: browser_click}}\ntimeouts: {{startup_ms: 10000, catalog_ms: 10000, call_ms: 20000}}\n");
    std::fs::write(
        &registry_path,
        format!(
            "servers:\n  issues:\n{}",
            registration
                .lines()
                .map(|line| format!("    {line}\n"))
                .collect::<String>()
        ),
    )
    .unwrap();
    let server: Server = serde_yaml::from_str(&registration).unwrap();
    let secrets = Secrets::default();
    let mut client = Client::new(&server, Arc::new(Budget::default()), secrets.clone()).unwrap();
    if target.scheme() == "https" {
        let pem = std::fs::read(std::env::var("GL_MCP4_CA").unwrap()).unwrap();
        // Explicit trust for this disposable test CA only. Certificate and
        // hostname verification remain enabled; production trust is unchanged.
        client.http = Client::http_builder(&server)
            .add_root_certificate(reqwest::Certificate::from_pem(&pem).unwrap())
            .build()
            .unwrap();
    } else {
        // Same private injection as deterministic fixtures; no production HTTP switch.
        client.endpoint = Arc::from(actual);
    }
    let mut connection = connect(
        client,
        &server,
        &[
            ("mcp.issues.lookup".into(), "browser_navigate".into()),
            ("mcp.issues.snapshot".into(), "browser_snapshot".into()),
            ("mcp.issues.submit".into(), "browser_click".into()),
        ],
        &mut 0,
    )
    .await
    .unwrap();
    connection.client.endpoint = Arc::from(endpoint.as_str());
    connection.catalog["endpoint"] = json!(endpoint);
    for selected in connection.catalog["tools"].as_array_mut().unwrap() {
        let binding = json!({"endpoint": endpoint, "alias": selected["alias"], "external_tool":selected["definition"]["name"], "credential_sources":server.credential_sources().unwrap()});
        selected["registration_sha256"] = json!(format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&binding).unwrap())
        ));
    }
    runtime::Runtime {
        connections: BTreeMap::from([("issues".into(), connection)]),
        registry_path,
        secrets,
    }
}

#[tokio::test]
#[ignore = "requires pinned Playwright MCP and Chromium; run examples/mcp4/run.cjs; no paid model requests"]
async fn integration_playwright_disposable_form() {
    let base = std::env::var("GL_MCP4_FIXTURE").expect("Run examples/mcp4/run.cjs");
    let mut tls_checks = json!({"enabled":false});
    if let Ok(ca_path) = std::env::var("GL_MCP4_CA") {
        if !ca_path.is_empty() {
            let endpoint = std::env::var("GL_MCP4_ENDPOINT").unwrap();
            let target = reqwest::Url::parse(&endpoint).unwrap();
            assert_eq!(target.scheme(), "https");
            assert_eq!(target.host_str(), Some("127.0.0.1"));
            let server: Server = serde_yaml::from_str(&format!(
                "transport: streamable_http\nurl: {endpoint}\nauth: none\ntools: {{}}\n"
            ))
            .unwrap();
            let untrusted = Client::http_builder(&server)
                .build()
                .unwrap()
                .get(&endpoint)
                .send()
                .await
                .unwrap_err();
            assert!(
                format!("{untrusted:?}")
                    .to_lowercase()
                    .contains("certificate"),
                "{untrusted:?}"
            );
            let certificate =
                reqwest::Certificate::from_pem(&std::fs::read(ca_path).unwrap()).unwrap();
            let wrong_host = Client::http_builder(&server)
                .add_root_certificate(certificate.clone())
                .resolve(
                    "mcp-wrong.invalid",
                    format!("127.0.0.1:{}", target.port().unwrap())
                        .parse()
                        .unwrap(),
                )
                .build()
                .unwrap()
                .get(format!(
                    "https://mcp-wrong.invalid:{}/mcp",
                    target.port().unwrap()
                ))
                .send()
                .await
                .unwrap_err();
            assert!(
                format!("{wrong_host:?}")
                    .to_lowercase()
                    .contains("certificate"),
                "{wrong_host:?}"
            );
            let http = Client::http_builder(&server)
                .add_root_certificate(certificate)
                .build()
                .unwrap();
            assert_eq!(
                http.post(&endpoint)
                    .body("{}")
                    .send()
                    .await
                    .unwrap()
                    .status(),
                401
            );
            let header = if std::env::var("GL_MCP4_AUTH_MODE").as_deref() == Ok("header") {
                "X-MCP4-Key"
            } else {
                "Authorization"
            };
            assert_eq!(
                http.post(&endpoint)
                    .header(header, "invalid-test-credential")
                    .body("{}")
                    .send()
                    .await
                    .unwrap()
                    .status(),
                401
            );
            tls_checks = json!({"enabled":true,"test_ca_only":true,"untrusted_ca_rejected":true,"wrong_hostname_rejected":true,"missing_credential_status":401,"incorrect_credential_status":401,"auth_mode":std::env::var("GL_MCP4_AUTH_MODE").unwrap()});
        }
    }
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("workflows/demo")).unwrap();
    std::fs::write(
        root.path().join("greenlight.yaml"),
        "provider: {model: unused}\nmcp: {tools: [mcp.issues.lookup, mcp.issues.snapshot, mcp.issues.submit]}\n",
    )
    .unwrap();
    std::fs::write(
        root.path().join("workflows/demo/workflow.yaml"),
        "id: demo\ntitle: Browser test\nstart: work\nsteps: [work]\n",
    )
    .unwrap();
    std::fs::write(root.path().join("workflows/demo/work.md"), "---\nid: work\ntools: [mcp.issues.lookup, mcp.issues.snapshot, mcp.issues.submit]\nverification: {type: none}\n---\nTest-owned browser form only\n").unwrap();
    let runtime = browser_runtime(root.path(), &base).await;
    let catalog = runtime.connections["issues"].catalog.clone();
    let (mut tools, store, session, owner, guard, prompts, answers) =
        live_tools(root.path(), runtime);
    let reviewer = thread::spawn(move || {
        // A deterministic user script, not an automatic production approval policy.
        for choice in ["y", "y", "n", "y", "y", "y"] {
            let prompt = prompts.recv_timeout(Duration::from_secs(30)).unwrap();
            assert_eq!(prompt.mode, crate::approval_prompt::ApprovalMode::Mcp);
            answers.send(prompt.reply(choice)).unwrap();
        }
        // Preserve the channel through explicit rerun; an extra prompt is a failure.
        assert!(matches!(
            prompts.recv_timeout(Duration::from_secs(45)),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        ));
    });
    let query: crate::tools::AgentAction = serde_json::from_value(
        json!({"action":"tool","tool":"mcp.issues.lookup","arguments":{"url":format!("{base}/")}}),
    )
    .unwrap();
    let result = tools
        .call_journaled(&query, &store, &session, "work", None)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&result).unwrap()["isError"],
        false,
        "{result}"
    );
    // Current Playwright returns an artifact link after navigation. Request an
    // explicit inline snapshot rather than following a remote file/path link.
    let snapshot: crate::tools::AgentAction = serde_json::from_value(
        json!({"action":"tool","tool":"mcp.issues.snapshot","arguments":{}}),
    )
    .unwrap();
    let snapshot_result = tools
        .call_journaled(&snapshot, &store, &session, "work", None)
        .await
        .unwrap();
    let snapshot_value: Value = serde_json::from_str(&snapshot_result).unwrap();
    assert_eq!(snapshot_value["isError"], false, "{snapshot_result}");
    assert!(
        snapshot_result.contains("Submit test record"),
        "{snapshot_result}"
    );
    let action: crate::tools::AgentAction = serde_json::from_value(json!({"action":"tool","tool":"mcp.issues.submit","arguments":{"element":"Submit test record","target":"#submit-test"}})).unwrap();
    let http = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let state_url = format!("{base}/state");
    assert!(tools
        .call_journaled(&action, &store, &session, "work", None)
        .await
        .is_err());
    let denied: Value = http
        .get(&state_url)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(denied["submissions"].as_array().unwrap().len(), 0);
    assert_eq!(
        denied["calls"].as_array().unwrap().len(),
        2,
        "denied mutation must not reach MCP server"
    );
    let allowed = tools
        .call_journaled(&action, &store, &session, "work", None)
        .await
        .unwrap();
    let after_allowed: Value = http
        .get(&state_url)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(after_allowed["submissions"].as_array().unwrap().len(), 1);
    assert_eq!(
        serde_json::from_str::<Value>(&allowed).unwrap()["isError"],
        false,
        "{allowed}"
    );
    let lost = action;
    let request = store
        .event(
            &session,
            Some("work"),
            "tool.request",
            &serde_yaml::to_string(&lost).unwrap(),
        )
        .unwrap();
    http.post(format!("{base}/fault"))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    assert!(tools
        .call_journaled(&lost, &store, &session, "work", Some(request))
        .await
        .is_err());
    let after_lost: Value = http
        .get(&state_url)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(after_lost["submissions"].as_array().unwrap().len(), 2);
    assert_eq!(after_lost["dropped_replies"], 1);
    assert_eq!(
        after_lost["calls"].as_array().unwrap().len(),
        4,
        "no effectful retry"
    );
    let original = store.mcp_rerun_source(&session, request);
    assert!(original.is_err(), "unknown outcome must block rerun");
    let intent = store
        .mcp_intents()
        .unwrap()
        .into_iter()
        .find(|i| i.request_event == Some(request))
        .unwrap();
    assert_eq!(intent.state, crate::mcp_journal::State::OutcomeUnknown);
    drop(guard);
    store.finish_execution(&session.id, &owner, None).unwrap();
    drop(owner);
    assert!(store
        .claim_tool_execution(&session.id, &session.active_branch)
        .is_err());
    store
        .acknowledge_mcp(
            &intent.id,
            "Fixture state independently confirms two submissions; reply was lost after effect",
        )
        .unwrap();
    let acknowledged: Value = http
        .get(&state_url)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        after_lost, acknowledged,
        "acknowledgement itself must not call service"
    );
    // The lost connection closed Playwright's page. The user first repairs
    // browser state via a separately journaled/approved navigation. This is
    // explicit setup, not an implicit change to the original click request.
    let repair_owner = store.claim_execution(&session.id, None).unwrap();
    store
        .begin_attempt(&session, "work", "fixture repair", "unused")
        .unwrap();
    let (repair_context, repair_guard) = store.approval_context(&session, "work").unwrap();
    tools.prompts.bind_context(Some(repair_context));
    tools.mcp = Some(browser_runtime(root.path(), &base).await);
    let repaired = tools
        .call_journaled(&query, &store, &session, "work", None)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&repaired).unwrap()["isError"],
        false,
        "{repaired}"
    );
    let after_repair: Value = http
        .get(&state_url)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(after_repair["submissions"].as_array().unwrap().len(), 2);
    assert_eq!(after_repair["calls"].as_array().unwrap().len(), 5);
    drop(repair_guard);
    store
        .finish_execution(&session.id, &repair_owner, None)
        .unwrap();
    drop(repair_owner);
    let source = store.mcp_rerun_source(&session, request).unwrap();
    let owner = store
        .claim_tool_execution(&session.id, &session.active_branch)
        .unwrap();
    let (context, rerun_guard) = store.mcp_rerun_context(&session, &source).unwrap();
    tools.prompts.bind_context(Some(context));
    let next = store
        .event(
            &session,
            Some("work"),
            "tool.request",
            &serde_yaml::to_string(&lost).unwrap(),
        )
        .unwrap();
    store
        .event(
            &session,
            Some("work"),
            "tool.rerun",
            &serde_json::to_string(&crate::tool_rerun::Link {
                source_request: request,
                request_event: next,
                initiator: "user".into(),
            })
            .unwrap(),
        )
        .unwrap();
    let rerun = tools
        .call_user_requested(&lost, &store, &session, "work", Some(next))
        .await
        .unwrap();
    let after_rerun: Value = http
        .get(&state_url)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(after_rerun["calls"].as_array().unwrap().len(), 6);
    assert_eq!(
        serde_json::from_str::<Value>(&rerun).unwrap()["isError"],
        false,
        "{rerun}"
    );
    assert_eq!(after_rerun["submissions"].as_array().unwrap().len(), 3);
    if tls_checks["enabled"] == true {
        assert_eq!(after_rerun["auth"]["rejected"], 2);
        assert!(after_rerun["auth"]["accepted"].as_u64().unwrap() >= 6);
    }
    assert_eq!(
        store
            .db
            .query_row("SELECT count(*) FROM model_calls", [], |r| r
                .get::<_, usize>(0))
            .unwrap(),
        0
    );
    let evidence = json!({"scope":if tls_checks["enabled"]==true {"real Playwright MCP over verified loopback HTTPS; test-only CA trust"} else {"real Playwright MCP over private loopback HTTP; HTTPS/auth unverified"},"tls_checks":tls_checks,"catalog":catalog,"denied":denied,"allowed":after_allowed,"lost_reply":after_lost,"repair":after_repair,"rerun":after_rerun,"rerun_result":serde_json::from_str::<Value>(&rerun).unwrap(),"intents":store.mcp_intents().unwrap()});
    let encoded = serde_json::to_vec_pretty(&evidence).unwrap();
    if let Ok(token) = std::env::var("GL_MCP4_TOKEN") {
        if !token.is_empty() {
            assert!(!String::from_utf8_lossy(&encoded).contains(&token));
        }
    }
    std::fs::write(std::env::var("GL_MCP4_EVIDENCE").unwrap(), encoded).unwrap();
    drop(rerun_guard);
    store.finish_execution(&session.id, &owner, None).unwrap();
    tools.mcp = None;
    drop(tools);
    reviewer.join().unwrap();
}
