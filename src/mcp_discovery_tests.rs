use super::*;
#[path = "mcp_browser_tests.rs"]
mod browser;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::atomic::AtomicBool,
    thread,
};
#[derive(Clone, Copy)]
enum Mode {
    Json,
    Sse,
    Pages,
    Repeat,
    Duplicate,
    ExternalSchema,
    ManyTools,
    LargeJson,
    LargeSse,
    ManyEvents,
    WrongVersion,
    NoTools,
    AuthError,
    Redirect,
    Callbacks,
    Drift,
    Hang,
    CallOk,
    CallError,
    CallDisconnect,
    CallDisconnectOnce,
    CallHang,
    CallLarge,
    CallSse,
}
struct State {
    requests: Mutex<Vec<Value>>,
    lists: AtomicUsize,
    callback_errors: AtomicUsize,
}
struct Fake {
    address: std::net::SocketAddr,
    state: Arc<State>,
    stop: Arc<AtomicBool>,
    join: Option<thread::JoinHandle<()>>,
}
fn response(stream: &mut TcpStream, status: &str, kind: &str, body: &str, headers: &str) {
    let _=write!(stream,"HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}",body.len());
}
fn receive(stream: &mut TcpStream) -> Option<Value> {
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut bytes = vec![];
    let mut chunk = [0; 4096];
    let boundary;
    loop {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        bytes.extend_from_slice(&chunk[..n]);
        if bytes.len() > 64 * 1024 {
            return None;
        }
        if let Some(i) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            boundary = i + 4;
            break;
        }
    }
    let headers = String::from_utf8_lossy(&bytes[..boundary]);
    let length = headers
        .lines()
        .find_map(|line| {
            line.split_once(':')
                .filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, v)| v.trim().parse::<usize>().ok())
        })
        .unwrap_or(0);
    let authorized = headers
        .lines()
        .any(|line| line.eq_ignore_ascii_case("authorization: Bearer discovery-secret"));
    while bytes.len() < boundary + length {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        bytes.extend_from_slice(&chunk[..n]);
        if bytes.len() > 64 * 1024 {
            return None;
        }
    }
    let mut value: Value = serde_json::from_slice(&bytes[boundary..boundary + length]).ok()?;
    value["auth_seen"] = json!(authorized);
    Some(value)
}
impl Fake {
    fn new(mode: Mode) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let state = Arc::new(State {
            requests: Mutex::new(vec![]),
            lists: AtomicUsize::new(0),
            callback_errors: AtomicUsize::new(0),
        });
        let stop = Arc::new(AtomicBool::new(false));
        let running = stop.clone();
        let shared = state.clone();
        let join = thread::spawn(move || {
            let mut workers = vec![];
            while !running.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let state = shared.clone();
                        workers.push(thread::spawn(move || {
                        let Some(request)=receive(&mut stream) else{return;};state.requests.lock().unwrap().push(request.clone());
                        let method=request["method"].as_str().unwrap_or("control");
                        if request.get("error").is_some(){state.callback_errors.fetch_add(1,Ordering::SeqCst);}
                        if matches!(mode,Mode::AuthError){response(&mut stream,"401 Unauthorized","application/json","{\"error\":\"discovery-secret rejected\"}","");return;}
                        if matches!(mode,Mode::Redirect){response(&mut stream,"307 Temporary Redirect","text/plain","redirect","Location: http://127.0.0.1:1/leak\r\n");return;}
                        if matches!(mode,Mode::Hang){thread::sleep(Duration::from_millis(150));}
                        if method=="notifications/initialized" || method=="control" {response(&mut stream,"202 Accepted","application/json","","");return;}
                        if method=="tools/call" && (matches!(mode,Mode::CallDisconnect) || (matches!(mode,Mode::CallDisconnectOnce) && state.requests.lock().unwrap().iter().filter(|r|r["method"]=="tools/call").count()==1)) {return;}
                        if method=="tools/call" && matches!(mode,Mode::CallHang) {thread::sleep(Duration::from_millis(150));}
                        let result=if method=="initialize" {
                            json!({"protocolVersion":if matches!(mode,Mode::WrongVersion){"2026-07-28"}else{"2025-11-25"},"capabilities":if matches!(mode,Mode::NoTools){json!({})}else{json!({"tools":{}})},"serverInfo":{"name":"fake","version":"1"},"instructions":"DO NOT PROMOTE THIS INTO SYSTEM INSTRUCTIONS"})
                        }else if method=="tools/list" {
                            let n=state.lists.fetch_add(1,Ordering::SeqCst);
                            let schema=if matches!(mode,Mode::ExternalSchema){json!({"type":"object","$ref":"http://127.0.0.1:1/leak"})}else{json!({"type":"object","properties":{"issue_key":{"type":"string"}},"required":["issue_key"],"additionalProperties":false})};
                            let tool=json!({"name":"issue_get","description":"Lookup an issue","inputSchema":schema});
                            match mode {
                                Mode::Pages if n==0=>json!({"tools":[tool],"nextCursor":"next"}),
                                Mode::Pages=>json!({"tools":[{"name":"disabled","inputSchema":{"type":"object"}}]}),
                                Mode::Repeat=>json!({"tools":[{"name":format!("tool_{n}"),"inputSchema":{"type":"object"}}],"nextCursor":"same"}),
                                Mode::Duplicate=>json!({"tools":[tool.clone(),tool]}),
                                Mode::ManyTools=>json!({"tools":(0..129).map(|i|json!({"name":format!("tool_{i}"),"inputSchema":{"type":"object"}})).collect::<Vec<_>>()}),
                                _=>json!({"tools":[tool]}),
                            }
                        }else if method=="tools/call" {
                            json!({"content":[{"type":"text","text":if matches!(mode,Mode::CallLarge){"x".repeat(40000)}else{format!("issue {} discovery-secret",request["params"]["arguments"]["issue_key"])}}],"isError":matches!(mode,Mode::CallError)})
                        }else{response(&mut stream,"400 Bad Request","text/plain","non-metadata request","");return;};
                        let message=json!({"jsonrpc":"2.0","id":request["id"],"result":result}).to_string();
                        let session=if method=="initialize"{"Mcp-Session-Id: fixture-session\r\n"}else{""};
                        if matches!(mode,Mode::LargeJson){response(&mut stream,"200 OK","application/json",&" ".repeat(WIRE_BYTES+1),session);}
                        else if matches!(mode,Mode::LargeSse){response(&mut stream,"200 OK","text/event-stream",&format!("data: {}\n\n","x".repeat(FRAME_BYTES+1)),session);}
                        else if matches!(mode,Mode::ManyEvents){
                            let event="data: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\",\"params\":{\"progressToken\":\"t\",\"progress\":1}}\n\n";
                            response(&mut stream,"200 OK","text/event-stream",&format!("{}data: {message}\n\n",event.repeat(257)),session);
                        }else if matches!(mode,Mode::Callbacks | Mode::Drift) && method=="tools/list" {
                            let mut callbacks=[json!({"jsonrpc":"2.0","id":"roots","method":"roots/list"}),json!({"jsonrpc":"2.0","id":"sample","method":"sampling/createMessage","params":{"messages":[],"maxTokens":1}}),json!({"jsonrpc":"2.0","id":"elicit","method":"elicitation/create","params":{"mode":"form","message":"question","requestedSchema":{"type":"object","properties":{}}}})].iter().map(|v|format!("data: {v}\n\n")).collect::<String>();
                            if matches!(mode,Mode::Drift) {callbacks=format!("data: {}\n\n",json!({"jsonrpc":"2.0","method":"notifications/tools/list_changed"}));}
                            let end=format!("data: {message}\n\n");
                            let _=write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{callbacks}",callbacks.len()+end.len());let _=stream.flush();
                            thread::sleep(Duration::from_millis(150));let _=stream.write_all(end.as_bytes());
                        }else if matches!(mode,Mode::Sse | Mode::CallSse){response(&mut stream,"200 OK","text/event-stream",&format!("data: {message}\r\n\r\n"),session);}
                        else {response(&mut stream,"200 OK","application/json",&message,session);}
                    }));
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(2))
                    }
                    Err(_) => break,
                }
            }
            for worker in workers {
                worker.join().unwrap();
            }
        });
        Self {
            address,
            state,
            stop,
            join: Some(join),
        }
    }
    fn setup(&self) -> (Server, Client) {
        let server:Server=serde_yaml::from_str(&format!("transport: streamable_http\nurl: https://{}/mcp\nauth: none\ntools: {{lookup: issue_get}}\ntimeouts: {{startup_ms: 1000, catalog_ms: 1000}}",self.address)).unwrap();
        let mut client =
            Client::new(&server, Arc::new(Budget::default()), Secrets::default()).unwrap();
        // Test-only HTTP injection. Registry/production endpoint validation stays HTTPS-only.
        client.endpoint = Arc::from(format!("http://{}/mcp", self.address));
        (server, client)
    }
    fn methods(&self) -> Vec<String> {
        self.state
            .requests
            .lock()
            .unwrap()
            .iter()
            .map(|v| v["method"].as_str().unwrap_or("control").into())
            .collect()
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.join.take().unwrap().join().unwrap();
    }
}
async fn run(fake: &Fake) -> Result<Value> {
    let (server, client) = fake.setup();
    catalog(
        client,
        &server,
        &[("mcp.issues.lookup".into(), "issue_get".into())],
        &mut 0,
    )
    .await
}
#[tokio::test]
async fn json_sse_and_pagination_discover_only_selected_schemas_without_tool_calls() {
    for mode in [Mode::Json, Mode::Sse, Mode::Pages] {
        let fake = Fake::new(mode);
        let value = run(&fake).await.unwrap();
        assert_eq!(value["tools"].as_array().unwrap().len(), 1);
        assert_eq!(value["tools"][0]["alias"], "mcp.issues.lookup");
        assert_eq!(value["protocol_version"], "2025-11-25");
        assert_eq!(value["tools"][0]["schema_validated"], true);
        assert!(!value.to_string().contains("PROMOTE"));
        assert_eq!(
            value["tools"][0]["definition_sha256"]
                .as_str()
                .unwrap()
                .len(),
            64
        );
        assert!(fake.methods().iter().all(|m| [
            "initialize",
            "notifications/initialized",
            "tools/list"
        ]
        .contains(&m.as_str())));
    }
}
#[tokio::test]
async fn invalid_catalogs_and_protocols_fail_without_retries() {
    for mode in [
        Mode::Repeat,
        Mode::Duplicate,
        Mode::ExternalSchema,
        Mode::ManyTools,
        Mode::LargeJson,
        Mode::LargeSse,
        Mode::ManyEvents,
        Mode::WrongVersion,
        Mode::NoTools,
    ] {
        let fake = Fake::new(mode);
        assert!(run(&fake).await.is_err());
        assert_eq!(
            fake.methods().iter().filter(|m| *m == "initialize").count(),
            1
        );
        assert!(fake.state.lists.load(Ordering::SeqCst) <= 2);
    }
}
#[tokio::test]
async fn unsupported_callbacks_get_errors_without_sampling_roots_or_elicitation() {
    let fake = Fake::new(Mode::Callbacks);
    run(&fake).await.unwrap();
    assert_eq!(fake.state.callback_errors.load(Ordering::SeqCst), 3);
}
#[tokio::test]
async fn authentication_redirects_timeouts_and_effectful_methods_never_retry_or_escape() {
    let fake = Fake::new(Mode::AuthError);
    let (server, mut client) = fake.setup();
    client.headers.insert(
        "authorization",
        HeaderValue::from_static("Bearer discovery-secret"),
    );
    client.secrets.add("discovery-secret".into());
    let error = catalog(
        client,
        &server,
        &[("mcp.issues.lookup".into(), "issue_get".into())],
        &mut 0,
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("401"));
    assert!(!error.to_string().contains("discovery-secret"));
    assert!(fake.state.requests.lock().unwrap()[0]["auth_seen"] == true);
    assert_eq!(fake.methods().len(), 1);
    let fake = Fake::new(Mode::Redirect);
    assert!(run(&fake).await.is_err());
    assert_eq!(fake.methods().len(), 1);
    let fake = Fake::new(Mode::Hang);
    let (mut server, client) = fake.setup();
    server.timeouts.startup_ms = 20;
    assert!(catalog(client, &server, &[], &mut 0)
        .await
        .unwrap_err()
        .to_string()
        .contains("timed out"));
    assert_eq!(fake.methods().len(), 1);
    let fake = Fake::new(Mode::Json);
    let (_, client) = fake.setup();
    let message:ClientJsonRpcMessage=serde_json::from_value(json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"issue_get","arguments":{}}})).unwrap();
    assert!(client
        .post(client.endpoint.clone(), message, None, None, HashMap::new())
        .await
        .is_err());
    assert!(fake.methods().is_empty());
}
#[test]
fn schema_reference_policy_bounds_and_literal_schema_data_are_offline() {
    check_schema(&json!({"type":"object","properties":{"key":{"type":"string"}}})).unwrap();
    check_schema(&json!({"type":"object","properties":{"$schema":{"type":"string"}},"examples":[{"$ref":"https://literal.example/data"}]})).unwrap();
    check_schema(&json!({"type":"object","properties":{"key":{"$ref":"#/$defs/key"}},"$defs":{"key":{"type":"string"}}})).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("schema.json");
    std::fs::write(&path, r#"{"type":"object"}"#).unwrap();
    let reference = reqwest::Url::from_file_path(&path).unwrap().to_string();
    assert!(check_schema(&json!({"type":"object","$ref":reference})).is_err());
    for schema in [
        json!({"type":"object","$ref":"https://127.0.0.1/schema"}),
        json!({"type":"array"}),
        json!({"type":"object","description":"x".repeat(16*1024)}),
        json!({"type":"object","$schema":"https://json-schema.org/draft-07/schema"}),
    ] {
        assert!(check_schema(&schema).is_err());
    }
}
#[test]
fn raw_sse_budgets_handle_chunked_crlf_comments_and_many_small_frames() {
    for delimiter in ["\n\n", "\r\n\r\n", "\r\r"] {
        let mut frame = FrameBudget::default();
        for byte in format!("data: x{delimiter}").repeat(4000).bytes() {
            frame.observe(&[byte]).unwrap();
        }
        assert!(FrameBudget::default()
            .observe(&format!(":{}", "x".repeat(FRAME_BYTES)).into_bytes())
            .is_err());
    }
    let budget = AtomicUsize::new(0);
    charge(&budget, 4, 4).unwrap();
    assert!(charge(&budget, 1, 4).is_err());
    assert_eq!(budget.load(Ordering::SeqCst), 4);
    let secrets = Secrets::default();
    secrets.add("secret-token".into());
    let mut value = json!({"nested":["secret-token"],"secret-token":"value"});
    assert!(secrets.json(&mut value));
    assert!(!value.to_string().contains("secret-token"));
}

#[tokio::test]
async fn catalog_drift_and_missing_bindings_fail_without_refresh_or_execution() {
    let fake = Fake::new(Mode::Drift);
    assert!(run(&fake)
        .await
        .unwrap_err()
        .to_string()
        .contains("changed"));
    assert_eq!(fake.state.lists.load(Ordering::SeqCst), 1);
    let fake = Fake::new(Mode::Json);
    let (server, client) = fake.setup();
    assert!(catalog(
        client,
        &server,
        &[("mcp.issues.lookup".into(), "missing_tool".into())],
        &mut 0
    )
    .await
    .unwrap_err()
    .to_string()
    .contains("not advertised"));
    assert!(!fake.methods().iter().any(|m| m == "tools/call"));
}
#[tokio::test]
async fn disabled_discovery_and_missing_credentials_do_not_connect_or_create_state() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(
        root.path().join("greenlight.yaml"),
        "provider: {model: unused}\nmcp: {tools: []}\n",
    )
    .unwrap();
    let report = discover(root.path()).await.unwrap();
    assert_eq!(report["status"], "disabled");
    assert_eq!(report["runtime_execution_enabled"], false);
    assert!(!root.path().join(".greenlight").exists());
    let fake = Fake::new(Mode::Json);
    let variable = format!("MCP2_MISSING_{}", uuid::Uuid::new_v4().simple());
    let server:Server=serde_yaml::from_str(&format!("transport: streamable_http\nurl: https://{}/mcp\nauth: {{bearer_env: {variable}}}\ntools: {{lookup: issue_get}}",fake.address)).unwrap();
    assert!(Client::new(&server, Arc::new(Budget::default()), Secrets::default()).is_err());
    assert!(fake.methods().is_empty());
}

async fn executable_fixture(fake: &Fake, root: &Path) -> (runtime::Runtime, Server) {
    let (server, client) = fake.setup();
    let mut connection = connect(
        client,
        &server,
        &[("mcp.issues.lookup".into(), "issue_get".into())],
        &mut 0,
    )
    .await
    .unwrap();
    let endpoint = format!("https://{}/mcp", fake.address);
    // The injected SDK transport keeps its HTTP clone. The runtime-facing binding
    // is the actual HTTPS registration; production has no injection entry point.
    connection.client.endpoint = Arc::from(endpoint.as_str());
    connection.catalog["endpoint"] = json!(endpoint);
    let registration = json!({"endpoint":endpoint,"alias":"mcp.issues.lookup","external_tool":"issue_get","credential_sources":server.credential_sources().unwrap()});
    connection.catalog["tools"][0]["registration_sha256"] = json!(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&registration).unwrap())
    ));
    let registry_path = root.join("host-mcp.yaml");
    std::fs::write(&registry_path,format!("servers:\n  issues:\n    transport: streamable_http\n    url: {endpoint}\n    auth: none\n    tools: {{lookup: issue_get}}\n    timeouts: {{call_ms: 1000}}\n")).unwrap();
    std::fs::create_dir_all(root.join("workflows/demo")).unwrap();
    std::fs::write(
        root.join("greenlight.yaml"),
        "provider: {model: unused}\nmcp: {tools: [mcp.issues.lookup]}\n",
    )
    .unwrap();
    std::fs::write(
        root.join("workflows/demo/workflow.yaml"),
        "id: demo\ntitle: Demo\nstart: work\nsteps: [work]\n",
    )
    .unwrap();
    std::fs::write(
        root.join("workflows/demo/work.md"),
        "---\nid: work\ntools: [mcp.issues.lookup]\nverification: {type: none}\n---\nWork\n",
    )
    .unwrap();
    let secrets = connection.client.secrets.clone();
    secrets.add("discovery-secret".into());
    (
        runtime::Runtime {
            connections: BTreeMap::from([("issues".into(), connection)]),
            registry_path,
            secrets,
        },
        server,
    )
}
fn live_tools(
    root: &Path,
    runtime: runtime::Runtime,
) -> (
    crate::tools::Tools,
    crate::store::Store,
    crate::store::Session,
    crate::session_execution::ExecutionOwner,
    crate::approval_context::Guard,
    std::sync::mpsc::Receiver<crate::approval_prompt::ApprovalPrompt>,
    std::sync::mpsc::Sender<crate::approval_prompt::ApprovalReply>,
) {
    let store = crate::store::Store::open(root).unwrap();
    let session = store.create("demo", "goal", "work").unwrap();
    let owner = store.claim_execution(&session.id, None).unwrap();
    store
        .begin_attempt(&session, "work", "fixture", "unused")
        .unwrap();
    let (context, guard) = store.approval_context(&session, "work").unwrap();
    let mut tools =
        crate::tools::Tools::new(root.into(), crate::config::Permissions::default()).unwrap();
    tools.approvals = crate::approvals::ApprovalStore::isolated(root).unwrap();
    tools.approvals.bind_session(&session.id).unwrap();
    let (requests, prompts) = std::sync::mpsc::channel();
    let (answers, received) = std::sync::mpsc::channel();
    tools.use_tui(requests, received);
    tools.prompts.bind_context(Some(context));
    tools.mcp = Some(runtime);
    (tools, store, session, owner, guard, prompts, answers)
}
fn call_action(issue: &str) -> crate::tools::AgentAction {
    serde_json::from_value(
        json!({"action":"tool","tool":"mcp.issues.lookup","arguments":{"issue_key":issue}}),
    )
    .unwrap()
}
#[tokio::test]
async fn root_mcp_once_and_saved_tool_grants_dispatch_exactly_once_across_arguments() {
    for (mode, choice) in [(Mode::CallOk, 's'), (Mode::CallSse, 'p')] {
        let fake = Fake::new(mode);
        let root = tempfile::tempdir().unwrap();
        let (runtime, _) = executable_fixture(&fake, root.path()).await;
        let (mut tools, store, session, _owner, _guard, prompts, answers) =
            live_tools(root.path(), runtime);
        let reviewer = thread::spawn(move || {
            let request = prompts.recv_timeout(Duration::from_secs(2)).unwrap();
            assert_eq!(request.mode, crate::approval_prompt::ApprovalMode::Mcp);
            assert!(request.content.contains("GL-1"));
            answers.send(request.reply(choice.to_string())).unwrap();
            let confirmation = prompts.recv_timeout(Duration::from_secs(2)).unwrap();
            assert_eq!(
                confirmation.mode,
                crate::approval_prompt::ApprovalMode::ConfirmPersistent
            );
            answers.send(confirmation.reply("y")).unwrap();
            // Keep the receiver live: a spurious second prompt should fail this test.
            assert!(matches!(
                prompts.recv_timeout(Duration::from_millis(400)),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected
                    | std::sync::mpsc::RecvTimeoutError::Timeout)
            ));
        });
        let first = tools
            .call_journaled(&call_action("GL-1"), &store, &session, "work", None)
            .await
            .unwrap();
        assert!(!first.contains("discovery-secret"));
        assert!(first.contains("GL-1"));
        let receipt: Value = serde_json::from_str(&first).unwrap();
        assert!(!receipt["rpc_request_id"].is_null());
        assert_eq!(receipt["remote_cost"], "unknown");
        tools
            .call_journaled(&call_action("GL-2"), &store, &session, "work", None)
            .await
            .unwrap();
        let intents = store.mcp_intents().unwrap();
        assert_eq!(intents.len(), 2);
        assert!(intents
            .iter()
            .all(|i| i.state == crate::mcp_journal::State::ResultReceived));
        assert_ne!(intents[0].arguments_sha256, intents[1].arguments_sha256);
        assert_eq!(intents[0].tool, intents[1].tool);
        assert_eq!(
            fake.methods().iter().filter(|m| *m == "tools/call").count(),
            2
        );
        reviewer.join().unwrap();
    }
}
#[tokio::test]
async fn mcp_denial_invalid_schema_scope_change_and_stop_never_send_a_call() {
    for case in ["deny", "schema", "workflow", "stop", "registry", "drift"] {
        let fake = Fake::new(Mode::CallOk);
        let root = tempfile::tempdir().unwrap();
        let (runtime, _) = executable_fixture(&fake, root.path()).await;
        let (mut tools, store, session, _owner, _guard, prompts, answers) =
            live_tools(root.path(), runtime);
        let mut action = call_action("GL-1");
        if case == "schema" {
            action.arguments = Some(json!({"unexpected":1}));
        }
        if case == "workflow" {
            std::fs::write(
                root.path().join("workflows/demo/work.md"),
                "---\nid: work\ntools: [read]\nverification: {type: none}\n---\nWork\n",
            )
            .unwrap();
        }
        if case == "drift" {
            tools.mcp.as_ref().unwrap().connections["issues"]
                .client
                .budget
                .catalog_changed
                .store(true, Ordering::SeqCst);
        }
        let stop = tools.stop.clone();
        let path = root.path().join("host-mcp.yaml");
        let reviewer = thread::spawn(move || {
            if ["schema", "workflow", "drift"].contains(&case) {
                return;
            }
            let prompt = prompts.recv_timeout(Duration::from_secs(2)).unwrap();
            if case == "stop" {
                stop.store(true, Ordering::SeqCst);
            }
            if case == "registry" {
                let text = std::fs::read_to_string(&path)
                    .unwrap()
                    .replace("issue_get", "issue_changed");
                std::fs::write(path, text).unwrap();
            }
            let _ = answers.send(prompt.reply(if case == "deny" { "n" } else { "y" }));
        });
        assert!(
            tools
                .call_journaled(&action, &store, &session, "work", None)
                .await
                .is_err(),
            "{case}"
        );
        reviewer.join().unwrap();
        assert_eq!(
            fake.methods().iter().filter(|m| *m == "tools/call").count(),
            0,
            "{case}"
        );
        store.ensure_no_pending_mcp().unwrap();
        assert!(store.mcp_intents().unwrap().iter().all(|i| matches!(
            i.state,
            crate::mcp_journal::State::NotSent | crate::mcp_journal::State::Denied
        )));
    }
}
#[tokio::test]
async fn remote_tool_errors_are_evidence_but_lost_large_and_cancelled_replies_pause_without_replay()
{
    for mode in [
        Mode::CallError,
        Mode::CallDisconnect,
        Mode::CallLarge,
        Mode::CallHang,
    ] {
        let fake = Fake::new(mode);
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _) = executable_fixture(&fake, root.path()).await;
        if matches!(mode, Mode::CallHang) {
            runtime.connections.get_mut("issues").unwrap().call_ms = 20;
        }
        let (mut tools, store, session, _owner, _guard, prompts, answers) =
            live_tools(root.path(), runtime);
        let reviewer = thread::spawn(move || {
            let prompt = prompts.recv_timeout(Duration::from_secs(2)).unwrap();
            answers.send(prompt.reply("y")).unwrap();
        });
        let result = tools
            .call_journaled(&call_action("GL-1"), &store, &session, "work", None)
            .await;
        reviewer.join().unwrap();
        let intent = store.mcp_intents().unwrap().remove(0);
        if matches!(mode, Mode::CallError) {
            assert!(result.unwrap().contains("\"isError\":true"));
            assert_eq!(intent.state, crate::mcp_journal::State::ToolError);
            store.ensure_no_pending_mcp().unwrap();
        } else {
            assert!(result.is_err());
            assert_eq!(intent.state, crate::mcp_journal::State::OutcomeUnknown);
            assert!(store.ensure_no_pending_mcp().is_err());
        }
        assert_eq!(
            fake.methods().iter().filter(|m| *m == "tools/call").count(),
            1
        );
    }
}

#[tokio::test]
async fn in_flight_user_stop_cancels_locally_and_keeps_remote_outcome_unknown() {
    let fake = Fake::new(Mode::CallHang);
    let root = tempfile::tempdir().unwrap();
    let (runtime, _) = executable_fixture(&fake, root.path()).await;
    let (mut tools, store, session, _owner, _guard, prompts, answers) =
        live_tools(root.path(), runtime);
    let state = fake.state.clone();
    let stop = tools.stop.clone();
    let reviewer = thread::spawn(move || {
        let prompt = prompts.recv_timeout(Duration::from_secs(2)).unwrap();
        answers.send(prompt.reply("y")).unwrap();
        for _ in 0..200 {
            if state
                .requests
                .lock()
                .unwrap()
                .iter()
                .any(|r| r["method"] == "tools/call")
            {
                stop.store(true, Ordering::SeqCst);
                return;
            }
            thread::sleep(Duration::from_millis(2));
        }
        panic!("MCP request never reached fixture");
    });
    assert!(tools
        .call_journaled(&call_action("GL-1"), &store, &session, "work", None)
        .await
        .is_err());
    reviewer.join().unwrap();
    assert_eq!(
        store.mcp_intents().unwrap()[0].state,
        crate::mcp_journal::State::OutcomeUnknown
    );
    assert_eq!(
        fake.methods().iter().filter(|m| *m == "tools/call").count(),
        1
    );
    assert!(tools.mcp.as_ref().unwrap().connections.is_empty());
}

fn dispatch_context() -> (
    tempfile::TempDir,
    crate::store::Store,
    crate::session_execution::ExecutionOwner,
    crate::approval_context::Context,
    crate::approval_context::Guard,
) {
    let root = tempfile::tempdir().unwrap();
    let store = crate::store::Store::open(root.path()).unwrap();
    let session = store.create("demo", "transport guard", "work").unwrap();
    let owner = store.claim_execution(&session.id, None).unwrap();
    store
        .begin_attempt(&session, "work", "fixture", "unused")
        .unwrap();
    let (context, guard) = store.approval_context(&session, "work").unwrap();
    (root, store, owner, context, guard)
}
#[tokio::test]
async fn transport_call_permits_are_exact_and_consumed_once_even_without_sdk_retry_guarantees() {
    let fake = Fake::new(Mode::CallOk);
    let (_root, _store, _owner, context, _guard) = dispatch_context();
    let (_, client) = fake.setup();
    let params = json!({"name":"issue_get","arguments":{"issue_key":"approved"}});
    let message = |params: Value| {
        serde_json::from_value::<ClientJsonRpcMessage>(
            json!({"jsonrpc":"2.0","id":44,"method":"tools/call","params":params}),
        )
        .unwrap()
    };
    for actual in [
        json!({"name":"issue_get","arguments":{"issue_key":"changed"}}),
        json!({"name":"issue_get","arguments":{"issue_key":"approved"},"_meta":{"clientCapabilities":{"sampling":{}}}}),
    ] {
        *client.call.lock().unwrap() = Some(CallPermit {
            params: params.clone(),
            budget: Arc::new(Budget::default()),
            request_id: Default::default(),
            context: context.clone(),
            stop: Arc::new(AtomicBool::new(false)),
        });
        assert!(client
            .post(
                client.endpoint.clone(),
                message(actual),
                None,
                None,
                HashMap::new()
            )
            .await
            .is_err());
        assert!(fake.methods().is_empty());
    }
    let id = Arc::new(Mutex::new(None));
    *client.call.lock().unwrap() = Some(CallPermit {
        params: params.clone(),
        budget: Arc::new(Budget::default()),
        request_id: id.clone(),
        context: context.clone(),
        stop: Arc::new(AtomicBool::new(false)),
    });
    let mut actual = params.clone();
    actual["_meta"] = json!({"progressToken":3});
    client
        .post(
            client.endpoint.clone(),
            message(actual),
            None,
            None,
            HashMap::new(),
        )
        .await
        .unwrap();
    assert_eq!(*id.lock().unwrap(), Some(json!(44)));
    assert!(client
        .post(
            client.endpoint.clone(),
            message(params),
            None,
            None,
            HashMap::new()
        )
        .await
        .is_err());
    assert_eq!(
        fake.methods().iter().filter(|m| *m == "tools/call").count(),
        1
    );
}

#[tokio::test]
async fn tool_response_deadline_is_not_truncated_to_metadata_timeout() {
    let fake = Fake::new(Mode::CallHang);
    let (_root, _store, _owner, context, _guard) = dispatch_context();
    let (mut server, _) = fake.setup();
    server.timeouts.startup_ms = 100;
    server.timeouts.catalog_ms = 100;
    server.timeouts.call_ms = 1000;
    let mut client = Client::new(&server, Arc::new(Budget::default()), Secrets::default()).unwrap();
    client.endpoint = Arc::from(format!("http://{}/mcp", fake.address));
    let params = json!({"name":"issue_get","arguments":{"issue_key":"slow"}});
    *client.call.lock().unwrap() = Some(CallPermit {
        params: params.clone(),
        budget: Arc::new(Budget::default()),
        request_id: Default::default(),
        context,
        stop: Arc::new(AtomicBool::new(false)),
    });
    let message = serde_json::from_value::<ClientJsonRpcMessage>(
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":params}),
    )
    .unwrap();
    // The fixture waits 150 ms, longer than the metadata timeout but within call_ms.
    assert!(client
        .post(client.endpoint.clone(), message, None, None, HashMap::new())
        .await
        .is_ok());
}

#[tokio::test]
async fn user_mcp_rerun_has_new_intent_and_no_second_approval_even_for_a_closed_step() {
    let fake = Fake::new(Mode::CallOk);
    let root = tempfile::tempdir().unwrap();
    let (runtime, _) = executable_fixture(&fake, root.path()).await;
    let (mut tools, store, mut session, owner, guard, prompts, answers) =
        live_tools(root.path(), runtime);
    let action = call_action("GL-1");
    let request = store
        .event(
            &session,
            Some("work"),
            "tool.request",
            &serde_yaml::to_string(&action).unwrap(),
        )
        .unwrap();
    let reviewer = thread::spawn(move || {
        let prompt = prompts.recv_timeout(Duration::from_secs(2)).unwrap();
        answers.send(prompt.reply("y")).unwrap();
    });
    tools
        .call_journaled(&action, &store, &session, "work", Some(request))
        .await
        .unwrap();
    reviewer.join().unwrap();
    let source = store.mcp_rerun_source(&session, request).unwrap();
    store
        .event(&session, Some("work"), "step.completed", "fixture")
        .unwrap();
    session.current_step = "later".into();
    store.save(&session).unwrap();
    drop(guard);
    store.finish_execution(&session.id, &owner, None).unwrap();
    drop(owner);
    let owner = store
        .claim_tool_execution(&session.id, &session.active_branch)
        .unwrap();
    let (context, _guard) = store.mcp_rerun_context(&session, &source).unwrap();
    tools.prompts.bind_context(Some(context));
    let (runtime, _) = executable_fixture(&fake, root.path()).await;
    tools.mcp = Some(runtime);
    let new_request = store
        .event(
            &session,
            Some("work"),
            "tool.request",
            &serde_yaml::to_string(&action).unwrap(),
        )
        .unwrap();
    store
        .event(
            &session,
            Some("work"),
            "tool.rerun",
            &serde_json::to_string(&crate::tool_rerun::Link {
                source_request: request,
                request_event: new_request,
                initiator: "user".into(),
            })
            .unwrap(),
        )
        .unwrap();
    let mut target = session.clone();
    target.current_step = "work".into();
    // The TUI request receiver is closed: any unintended approval would fail.
    tools
        .call_user_requested(&action, &store, &target, "work", Some(new_request))
        .await
        .unwrap();
    let rerun = store.mcp_rerun_source(&session, new_request).unwrap();
    assert_ne!(rerun.id, source.id);
    assert_eq!(rerun.arguments, source.arguments);
    assert!(matches!(
        rerun.authorization,
        crate::mcp_journal::Authorization::UserRerun
    ));
    assert_eq!(
        fake.methods().iter().filter(|m| *m == "tools/call").count(),
        2
    );
    assert_eq!(store.session(&session.id).unwrap().current_step, "later");
    let context = store.mcp_context(&session, "work", 16000).unwrap();
    assert!(context.contains("GL-1"));
    assert!(context.contains("Do not repeat mutations"));
    let other = store.create("demo", "other goal", "work").unwrap();
    assert!(store.mcp_context(&other, "work", 16000).unwrap().is_empty());
    store.finish_execution(&session.id, &owner, None).unwrap();
}

#[tokio::test]
async fn mcp_rerun_refuses_changed_identity_and_arguments_without_network_effects() {
    let fake = Fake::new(Mode::CallOk);
    let root = tempfile::tempdir().unwrap();
    let (runtime, _) = executable_fixture(&fake, root.path()).await;
    let (mut tools, store, session, owner, guard, prompts, answers) =
        live_tools(root.path(), runtime);
    let action = call_action("GL-1");
    let request = store
        .event(
            &session,
            Some("work"),
            "tool.request",
            &serde_yaml::to_string(&action).unwrap(),
        )
        .unwrap();
    let reviewer = thread::spawn(move || {
        let prompt = prompts.recv_timeout(Duration::from_secs(2)).unwrap();
        answers.send(prompt.reply("y")).unwrap();
    });
    tools
        .call_journaled(&action, &store, &session, "work", Some(request))
        .await
        .unwrap();
    reviewer.join().unwrap();
    let source = store.mcp_rerun_source(&session, request).unwrap();
    drop(guard);
    store.finish_execution(&session.id, &owner, None).unwrap();
    drop(owner);
    let _owner = store
        .claim_tool_execution(&session.id, &session.active_branch)
        .unwrap();
    let (context, _guard) = store.mcp_rerun_context(&session, &source).unwrap();
    tools.prompts.bind_context(Some(context));
    for changed_args in [true, false] {
        let attempted = if changed_args {
            call_action("GL-2")
        } else {
            call_action("GL-1")
        };
        if !changed_args {
            tools
                .mcp
                .as_mut()
                .unwrap()
                .connections
                .get_mut("issues")
                .unwrap()
                .catalog["tools"][0]["definition_sha256"] = json!("c".repeat(64));
        }
        let next = store
            .event(
                &session,
                Some("work"),
                "tool.request",
                &serde_yaml::to_string(&attempted).unwrap(),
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
        assert!(tools
            .call_user_requested(&attempted, &store, &session, "work", Some(next))
            .await
            .is_err());
    }
    assert_eq!(
        fake.methods().iter().filter(|m| *m == "tools/call").count(),
        1
    );
    assert_eq!(store.mcp_intents().unwrap().len(), 1);
}

#[tokio::test]
async fn uncertain_mcp_call_requires_user_recovery_before_an_explicit_fresh_rerun() {
    let fake = Fake::new(Mode::CallDisconnectOnce);
    let root = tempfile::tempdir().unwrap();
    let (runtime, _) = executable_fixture(&fake, root.path()).await;
    let (mut tools, store, session, owner, guard, prompts, answers) =
        live_tools(root.path(), runtime);
    let action = call_action("GL-1");
    let request = store
        .event(
            &session,
            Some("work"),
            "tool.request",
            &serde_yaml::to_string(&action).unwrap(),
        )
        .unwrap();
    let reviewer = thread::spawn(move || {
        let prompt = prompts.recv_timeout(Duration::from_secs(2)).unwrap();
        answers.send(prompt.reply("y")).unwrap();
    });
    assert!(tools
        .call_journaled(&action, &store, &session, "work", Some(request))
        .await
        .is_err());
    reviewer.join().unwrap();
    assert!(store.mcp_rerun_source(&session, request).is_err());
    let original = store.mcp_intents().unwrap().remove(0);
    assert_eq!(original.state, crate::mcp_journal::State::OutcomeUnknown);
    drop(guard);
    store.finish_execution(&session.id, &owner, None).unwrap();
    drop(owner);
    assert!(store
        .claim_tool_execution(&session.id, &session.active_branch)
        .is_err());
    assert_eq!(
        fake.methods().iter().filter(|m| *m == "tools/call").count(),
        1
    );
    store
        .acknowledge_mcp(
            &original.id,
            "Checked remote service; explicitly repeat despite duplicate-effect risk",
        )
        .unwrap();
    let source = store.mcp_rerun_source(&session, request).unwrap();
    assert_eq!(source.state, crate::mcp_journal::State::Acknowledged);
    let owner = store
        .claim_tool_execution(&session.id, &session.active_branch)
        .unwrap();
    let (context, _guard) = store.mcp_rerun_context(&session, &source).unwrap();
    tools.prompts.bind_context(Some(context));
    let (runtime, _) = executable_fixture(&fake, root.path()).await;
    tools.mcp = Some(runtime);
    let next = store
        .event(
            &session,
            Some("work"),
            "tool.request",
            &serde_yaml::to_string(&action).unwrap(),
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
    tools
        .call_user_requested(&action, &store, &session, "work", Some(next))
        .await
        .unwrap();
    assert_eq!(
        store.mcp_rerun_source(&session, next).unwrap().state,
        crate::mcp_journal::State::ResultReceived
    );
    assert_eq!(
        fake.methods().iter().filter(|m| *m == "tools/call").count(),
        2
    );
    assert_eq!(
        store
            .db
            .query_row("SELECT count(*) FROM model_calls", [], |r| r
                .get::<_, usize>(0))
            .unwrap(),
        0
    );
    store.finish_execution(&session.id, &owner, None).unwrap();
}

#[tokio::test]
async fn queued_mcp_permit_cannot_send_after_stop_or_context_expiry() {
    for stopped in [true, false] {
        let fake = Fake::new(Mode::CallOk);
        let (_, client) = fake.setup();
        let (_root, _store, _owner, context, guard) = dispatch_context();
        let stop = Arc::new(AtomicBool::new(false));
        let params = json!({"name":"issue_get","arguments":{"issue_key":"approved"}});
        *client.call.lock().unwrap() = Some(CallPermit {
            params: params.clone(),
            budget: Arc::new(Budget::default()),
            request_id: Default::default(),
            context,
            stop: stop.clone(),
        });
        if stopped {
            stop.store(true, Ordering::SeqCst);
        } else {
            drop(guard);
        }
        let message = serde_json::from_value::<ClientJsonRpcMessage>(
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":params}),
        )
        .unwrap();
        let error = client
            .post(client.endpoint.clone(), message, None, None, HashMap::new())
            .await
            .unwrap_err();
        assert!(error.to_string().contains("before HTTP send"));
        assert!(client.call.lock().unwrap().is_none());
        assert!(fake.methods().is_empty());
    }
}
