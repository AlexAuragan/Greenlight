use super::*;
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
                        }else if matches!(mode,Mode::Sse){response(&mut stream,"200 OK","text/event-stream",&format!("data: {message}\r\n\r\n"),session);}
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
