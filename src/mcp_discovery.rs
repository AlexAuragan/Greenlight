//! Explicit, metadata-only MCP discovery. No tool execution or model dispatch.
use super::{Auth, Registry, Server};
use anyhow::{bail, Context, Result};
use futures_util::{stream::BoxStream, StreamExt};
use http::{HeaderName, HeaderValue};
use rmcp::{
    model::{ClientConfig, ClientJsonRpcMessage, PaginatedRequestParams, ProtocolVersion},
    transport::{
        common::client_side_sse::NeverRetry,
        streamable_http_client::{
            SseError, StreamableHttpClient, StreamableHttpClientTransportConfig,
            StreamableHttpError, StreamableHttpPostResponse,
        },
        StreamableHttpClientTransport,
    },
    ServiceExt,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
const WIRE_BYTES: usize = 256 * 1024;
const FRAME_BYTES: usize = 32 * 1024;
const EXPOSED_BYTES: usize = 64 * 1024;
type HttpError = StreamableHttpError<io::Error>;
#[derive(Default)]
struct Budget {
    wire: AtomicUsize,
    events: AtomicUsize,
    requests: AtomicUsize,
    catalog_changed: AtomicBool,
    diagnostic: Mutex<Option<String>>,
}
impl Budget {
    fn remember(&self, text: String) {
        let mut diagnostic = self.diagnostic.lock().unwrap();
        if diagnostic.is_none() {
            let short: String = text.chars().take(4096).collect();
            *diagnostic = Some(if text.chars().count() > 4096 {
                format!("{short} [transport diagnostic truncated]")
            } else {
                short
            });
        }
    }
}
struct Handler {
    budget: Arc<Budget>,
}
// Roots remain part of the deliberately supported 2025-11-25 protocol.
#[allow(deprecated)]
impl rmcp::ClientHandler for Handler {
    fn get_info(&self) -> ClientConfig {
        let mut info = ClientConfig::default();
        info.protocol_version = ProtocolVersion::V_2025_11_25;
        info
    }
    async fn list_roots(
        &self,
        _context: rmcp::service::RequestContext<rmcp::RoleClient>,
    ) -> std::result::Result<rmcp::model::ListRootsResult, rmcp::ErrorData> {
        Err(rmcp::ErrorData::method_not_found::<
            rmcp::model::ListRootsRequestMethod,
        >())
    }
    async fn on_tool_list_changed(
        &self,
        _context: rmcp::service::NotificationContext<rmcp::RoleClient>,
    ) {
        self.budget.catalog_changed.store(true, Ordering::SeqCst);
    }
}
fn charge(counter: &AtomicUsize, amount: usize, limit: usize) -> io::Result<()> {
    let mut used = counter.load(Ordering::SeqCst);
    loop {
        let next = used
            .checked_add(amount)
            .filter(|next| *next <= limit)
            .ok_or_else(|| io::Error::other("MCP discovery resource limit exceeded"))?;
        match counter.compare_exchange_weak(used, next, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return Ok(()),
            Err(actual) => used = actual,
        }
    }
}
#[derive(Default)]
struct FrameBudget {
    bytes: usize,
    line: usize,
    cr: bool,
    blank: bool,
}
impl FrameBudget {
    fn observe(&mut self, chunk: &[u8]) -> io::Result<()> {
        for &byte in chunk {
            if self.cr {
                self.cr = false;
                if byte == b'\n' {
                    if self.blank {
                        self.bytes = 0;
                    } else {
                        self.bytes += 1;
                    }
                    if self.bytes > FRAME_BYTES {
                        return Err(io::Error::other("MCP raw SSE frame exceeds 32 KiB"));
                    }
                    continue;
                }
            }
            self.bytes += 1;
            if self.bytes > FRAME_BYTES {
                return Err(io::Error::other("MCP raw SSE frame exceeds 32 KiB"));
            }
            if byte == b'\r' || byte == b'\n' {
                self.blank = self.line == 0;
                self.line = 0;
                if self.blank {
                    self.bytes = 0;
                }
                self.cr = byte == b'\r';
            } else {
                self.line += 1;
            }
        }
        Ok(())
    }
}
#[derive(Clone, Default)]
struct Secrets(Arc<Mutex<Vec<String>>>);
impl Secrets {
    fn add(&self, value: String) {
        let mut values = self.0.lock().unwrap();
        if !values.contains(&value) {
            values.push(value);
        }
    }
    fn text(&self, text: &str) -> String {
        let mut out = text.to_owned();
        let mut values = self.0.lock().unwrap().clone();
        values.sort_by_key(|v| std::cmp::Reverse(v.len()));
        for value in values {
            if !value.is_empty() {
                out = out.replace(&value, "[redacted]");
            }
        }
        out
    }
    fn json(&self, value: &mut Value) -> bool {
        let mut changed = false;
        match value {
            Value::String(text) => {
                let clean = self.text(text);
                changed = clean != *text;
                *text = clean;
            }
            Value::Array(values) => {
                for value in values {
                    changed |= self.json(value);
                }
            }
            Value::Object(map) => {
                let old = std::mem::take(map);
                for (key, mut value) in old {
                    let clean = self.text(&key);
                    changed |= clean != key;
                    changed |= self.json(&mut value);
                    map.insert(clean, value);
                }
            }
            _ => {}
        }
        changed
    }
}
struct CallPermit {
    params: Value,
    budget: Arc<Budget>,
    request_id: Arc<Mutex<Option<Value>>>,
    context: crate::approval_context::Context,
    stop: Arc<AtomicBool>,
}
#[derive(Clone)]
struct Client {
    http: reqwest::Client,
    endpoint: Arc<str>,
    headers: http::HeaderMap,
    budget: Arc<Budget>,
    secrets: Secrets,
    call: Arc<Mutex<Option<CallPermit>>>,
}
impl Client {
    fn http_builder(server: &Server) -> reqwest::ClientBuilder {
        reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_millis(
                server
                    .timeouts
                    .startup_ms
                    .max(server.timeouts.catalog_ms)
                    .max(server.timeouts.call_ms),
            ))
            .connect_timeout(Duration::from_secs(5))
    }

    fn new(server: &Server, budget: Arc<Budget>, secrets: Secrets) -> Result<Self> {
        Self::new_using(server, budget, secrets, |name| Ok(std::env::var(name)?))
    }
    fn new_using(
        server: &Server,
        budget: Arc<Budget>,
        secrets: Secrets,
        lookup: impl Fn(&str) -> Result<String>,
    ) -> Result<Self> {
        let mut headers = http::HeaderMap::new();
        let mut add = |name: &str, env: &str, bearer: bool| -> Result<()> {
            let value = lookup(env).with_context(|| {
                format!(
                    "MCP credential environment {env} is unset/non-UTF-8; OAuth is not supported"
                )
            })?;
            if value.trim().is_empty() || value.len() > 4096 {
                bail!("MCP credential must be nonempty and at most 4096 bytes");
            }
            let text = if bearer {
                format!("Bearer {value}")
            } else {
                value.clone()
            };
            let mut header = HeaderValue::from_str(&text)
                .map_err(|_| anyhow::anyhow!("Invalid MCP credential header value"))?;
            header.set_sensitive(true);
            headers.insert(HeaderName::from_bytes(name.as_bytes())?, header);
            secrets.add(value);
            secrets.add(text);
            Ok(())
        };
        match &server.auth {
            Auth::None(_) => {}
            Auth::Bearer(auth) => add("authorization", &auth.bearer_env, true)?,
            Auth::Headers(auth) => {
                for (name, env) in &auth.env_headers {
                    add(name, env, false)?;
                }
            }
        }
        if headers
            .iter()
            .map(|(_, v)| v.as_bytes().len())
            .sum::<usize>()
            > 16 * 1024
        {
            bail!("MCP credential headers exceed 16 KiB");
        }
        Ok(Self {
            http: Self::http_builder(server).build()?,
            endpoint: Arc::from(server.endpoint()?.as_str()),
            headers,
            budget,
            secrets,
            call: Default::default(),
        })
    }
    async fn post(
        &self,
        uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session: Option<Arc<str>>,
        auth: Option<String>,
        custom: HashMap<HeaderName, HeaderValue>,
    ) -> std::result::Result<StreamableHttpPostResponse, HttpError> {
        if uri != self.endpoint || auth.is_some() {
            return Err(io::Error::other("MCP destination/auth binding changed").into());
        }
        charge(&self.budget.requests, 1, 256)?;
        let value = serde_json::to_value(&message)?;
        let effectful = value.get("method").and_then(Value::as_str) == Some("tools/call");
        let mut call_guard = None;
        let budget = if effectful {
            let permit = self.call.lock().unwrap().take().ok_or_else(|| {
                io::Error::other(
                    "MCP discovery refuses non-metadata RPC methods; no call authorization",
                )
            })?;
            let mut actual = value
                .get("params")
                .cloned()
                .ok_or_else(|| io::Error::other("Missing MCP call params"))?;
            // rmcp adds a progress token to every request. It is correlation data,
            // never extra tool arguments or authority to change the approved call.
            if let Some(meta) = actual
                .as_object_mut()
                .and_then(|object| object.remove("_meta"))
            {
                let valid = meta.as_object().is_some_and(|meta| {
                    meta.len() == 1
                        && meta
                            .get("progressToken")
                            .is_some_and(|token| token.is_string() || token.is_number())
                });
                if !valid || crate::resource_limits::json_bytes(&meta, 1024).is_err() {
                    return Err(io::Error::other("Unexpected MCP call metadata").into());
                }
            }
            if actual != permit.params {
                return Err(io::Error::other(
                    "MCP call authorization does not match exact request",
                )
                .into());
            }
            *permit.request_id.lock().unwrap() = value.get("id").cloned();
            call_guard = Some((permit.context, permit.stop));
            permit.budget
        } else {
            self.budget.clone()
        };
        crate::resource_limits::json_bytes(&value, 16 * 1024 + if effectful { 1024 } else { 0 })
            .map_err(|_| io::Error::other("MCP outbound metadata exceeds 16 KiB"))?;
        if let Some(method) = value.get("method").and_then(Value::as_str) {
            if ![
                "initialize",
                "notifications/initialized",
                "notifications/cancelled",
                "tools/list",
            ]
            .contains(&method)
                && !effectful
            {
                return Err(
                    io::Error::other("MCP discovery refuses non-metadata RPC methods").into(),
                );
            }
        } else if value.get("error").is_none() && value.get("result").is_none() {
            return Err(io::Error::other("Invalid MCP control response").into());
        }
        let mut request = self
            .http
            .post(self.endpoint.as_ref())
            .headers(self.headers.clone())
            .header("accept", "application/json, text/event-stream")
            .json(&message);
        if let Some(session) = session {
            request = request.header("mcp-session-id", session.as_ref());
        }
        for (name, value) in custom {
            if name.as_str() != "mcp-protocol-version" {
                return Err(io::Error::other("Unexpected MCP protocol header").into());
            }
            request = request.header(name, value);
        }
        // The SDK may queue a request after the backend's durable boundary.
        // Recheck the live execution capability immediately before transport send.
        if let Some((context, stop)) = call_guard {
            if stop.load(Ordering::SeqCst) || !context.is_live() || context.origin().child.is_some()
            {
                return Err(io::Error::other(
                    "MCP stopped or root context expired before HTTP send",
                )
                .into());
            }
        }
        let mut response = request
            .send()
            .await
            .map_err(|e| io::Error::other(e.to_string()))?;
        let status = response.status();
        if !status.is_success() {
            let mut prefix = vec![];
            let mut truncated = false;
            while let Some(chunk) = response
                .chunk()
                .await
                .map_err(|e| io::Error::other(e.to_string()))?
            {
                charge(&budget.wire, chunk.len(), WIRE_BYTES)?;
                let remaining = 4096 - prefix.len();
                prefix.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
                if chunk.len() >= remaining {
                    truncated = true;
                    break;
                }
            }
            let diagnostic = self.secrets.text(&String::from_utf8_lossy(&prefix));
            return Err(io::Error::other(format!(
                "MCP HTTP {status}; captured diagnostic {}{}",
                serde_json::to_string(&diagnostic)?,
                if truncated {
                    " (prefix limited to 4096 bytes)"
                } else {
                    ""
                }
            ))
            .into());
        }
        if status == reqwest::StatusCode::ACCEPTED {
            return Ok(StreamableHttpPostResponse::Accepted);
        }
        let session = response
            .headers()
            .get("mcp-session-id")
            .map(|v| v.to_str().map(str::to_owned))
            .transpose()
            .map_err(|_| io::Error::other("Invalid MCP session header"))?;
        if let Some(id) = &session {
            if id.is_empty() || id.len() > 1024 || !id.bytes().all(|c| (0x21..=0x7e).contains(&c)) {
                return Err(io::Error::other("Invalid MCP session header").into());
            }
            self.secrets.add(id.clone());
        }
        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if content_type == "text/event-stream" {
            let wire_budget = budget.clone();
            let mut frames = FrameBudget::default();
            let bytes = response.bytes_stream().map(move |chunk| {
                let chunk = chunk.map_err(|e| io::Error::other(e.to_string()))?;
                charge(&wire_budget.wire, chunk.len(), WIRE_BYTES)?;
                frames.observe(&chunk)?;
                Ok::<_, io::Error>(chunk)
            });
            let diagnostics = self.budget.clone();
            let secrets = self.secrets.clone();
            let stream = sse_stream::SseStream::from_bytes_stream(bytes)
                .map(move |event| {
                    let checked = event.and_then(|event| {
                        charge(&budget.events, 1, 256).map_err(|e| SseError::Body(Box::new(e)))?;
                        let size = event.data.as_ref().map_or(0, String::len)
                            + event.id.as_ref().map_or(0, String::len)
                            + event.event.as_ref().map_or(0, String::len);
                        if size > FRAME_BYTES {
                            return Err(SseError::Body(Box::new(io::Error::other(
                                "MCP SSE event exceeds 32 KiB",
                            ))));
                        }
                        Ok(event)
                    });
                    if let Err(error) = &checked {
                        diagnostics.remember(secrets.text(&error.to_string()));
                    }
                    checked
                })
                .boxed();
            return Ok(StreamableHttpPostResponse::Sse(stream, session));
        }
        if content_type != "application/json" {
            return Err(io::Error::other("Unsupported MCP metadata content type").into());
        }
        let mut body = vec![];
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| io::Error::other(e.to_string()))?
        {
            charge(&budget.wire, chunk.len(), WIRE_BYTES)?;
            body.extend_from_slice(&chunk);
        }
        Ok(StreamableHttpPostResponse::Json(
            serde_json::from_slice(&body)?,
            session,
        ))
    }
}
impl StreamableHttpClient for Client {
    type Error = io::Error;
    async fn post_message(
        &self,
        uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session: Option<Arc<str>>,
        auth: Option<String>,
        headers: HashMap<HeaderName, HeaderValue>,
    ) -> std::result::Result<StreamableHttpPostResponse, HttpError> {
        let result = self.post(uri, message, session, auth, headers).await;
        if let Err(error) = &result {
            self.budget.remember(self.secrets.text(&error.to_string()));
        }
        result
    }
    async fn delete_session(
        &self,
        _uri: Arc<str>,
        _session: Arc<str>,
        _auth: Option<String>,
        _headers: HashMap<HeaderName, HeaderValue>,
    ) -> std::result::Result<(), HttpError> {
        Err(StreamableHttpError::ServerDoesNotSupportDeleteSession)
    }
    async fn get_stream(
        &self,
        _uri: Arc<str>,
        _session: Option<Arc<str>>,
        _last: Option<String>,
        _auth: Option<String>,
        _headers: HashMap<HeaderName, HeaderValue>,
    ) -> std::result::Result<
        BoxStream<'static, std::result::Result<sse_stream::Sse, SseError>>,
        HttpError,
    > {
        Err(StreamableHttpError::ServerDoesNotSupportSse)
    }
}
fn check_schema(schema: &Value) -> Result<jsonschema::Validator> {
    crate::resource_limits::json_bytes(schema, 16 * 1024)?;
    if schema.get("type").and_then(Value::as_str) != Some("object") {
        bail!("MCP input schema must declare type: object");
    }
    if schema
        .get("$schema")
        .is_some_and(|v| v.as_str() != Some("https://json-schema.org/draft/2020-12/schema"))
    {
        bail!("MCP supports draft 2020-12 schemas only");
    }
    let mut pending = vec![(schema, 0)];
    let mut nodes = 0;
    while let Some((value, depth)) = pending.pop() {
        nodes += 1;
        if depth > 64 || nodes > 4096 {
            bail!("MCP schema complexity exceeds bounds");
        }
        match value {
            Value::Object(map) => {
                for value in map.values() {
                    pending.push((value, depth + 1));
                }
            }
            Value::Array(values) => {
                for value in values {
                    pending.push((value, depth + 1));
                }
            }
            _ => {}
        }
    }
    jsonschema::options()
        .with_draft(jsonschema::Draft::Draft202012)
        .offline()
        .with_pattern_options(
            jsonschema::PatternOptions::fancy_regex()
                .backtrack_limit(10000)
                .size_limit(1024 * 1024),
        )
        .build(schema)
        .map_err(|_| {
            anyhow::anyhow!("Invalid/unsupported MCP JSON Schema (external retrieval disabled)")
        })
}
struct Connection {
    service: rmcp::service::RunningService<rmcp::RoleClient, Handler>,
    catalog: Value,
    client: Client,
    _cancel: tokio_util::sync::DropGuard,
    call_ms: u64,
}
impl Connection {
    async fn close(self) -> Result<()> {
        tokio::time::timeout(Duration::from_secs(2), self.service.cancel())
            .await
            .context("MCP client cleanup timed out")??;
        Ok(())
    }
}
async fn catalog(
    client: Client,
    server: &Server,
    bindings: &[(String, String)],
    seen: &mut usize,
) -> Result<Value> {
    let connection = connect(client, server, bindings, seen).await?;
    let result = connection.catalog.clone();
    connection.close().await?;
    Ok(result)
}
async fn connect(
    client: Client,
    server: &Server,
    bindings: &[(String, String)],
    seen: &mut usize,
) -> Result<Connection> {
    let mut config = StreamableHttpClientTransportConfig::with_uri(client.endpoint.clone())
        .max_concurrent_requests(1)
        .reinit_on_expired_session(false)
        .max_json_response_size(WIRE_BYTES)
        .max_sse_event_size(FRAME_BYTES)
        .max_error_response_size(4096);
    config.retry_config = Arc::new(NeverRetry::default());
    config.channel_buffer_capacity = 8;
    let transport = StreamableHttpClientTransport::with_client(client.clone(), config);
    let token = tokio_util::sync::CancellationToken::new();
    let _cancel = token.clone().drop_guard();
    let handler = Handler {
        budget: client.budget.clone(),
    };
    let service = tokio::time::timeout(
        Duration::from_millis(server.timeouts.startup_ms),
        handler.serve_with_ct(transport, token),
    )
    .await
    .context("MCP initialization timed out")??;
    let peer = service
        .peer_info()
        .context("Missing MCP server initialization")?;
    if peer.protocol_version != ProtocolVersion::V_2025_11_25 {
        bail!("MCP discovery currently supports protocol 2025-11-25 only");
    }
    if peer.capabilities.tools.is_none() {
        bail!("MCP server did not declare tools capability");
    }
    let mut tools = BTreeMap::new();
    let mut cursor = None;
    let mut cursors = BTreeSet::new();
    let mut pages = 0;
    loop {
        pages += 1;
        if pages > 8 {
            bail!("MCP catalog exceeds 8 pages");
        }
        let page = tokio::time::timeout(
            Duration::from_millis(server.timeouts.catalog_ms),
            service.list_tools(
                cursor
                    .clone()
                    .map(|cursor| PaginatedRequestParams::default().with_cursor(Some(cursor))),
            ),
        )
        .await
        .context("MCP catalog timed out")??;
        for tool in page.tools {
            *seen += 1;
            if *seen > 128 {
                bail!("MCP catalog exceeds 128 tools");
            }
            let name = tool.name.to_string();
            if name.is_empty()
                || name.len() > 128
                || name.chars().any(|c| c.is_control() || c.is_whitespace())
                || tools.contains_key(&name)
            {
                bail!("Invalid/duplicate MCP server tool name");
            }
            let descriptor = serde_json::to_value(&tool)?;
            // Disabled tools are counted but their schemas/descriptions are not exposed.
            if bindings.iter().any(|(_, external)| external == &name) {
                check_schema(&descriptor["inputSchema"])?;
            }
            tools.insert(name, descriptor);
        }
        cursor = page.next_cursor;
        if let Some(next) = &cursor {
            if next.len() > 1024 || !cursors.insert(next.clone()) {
                bail!("Invalid/repeated MCP catalog cursor");
            }
        } else {
            break;
        }
    }
    if client.budget.catalog_changed.load(Ordering::SeqCst) {
        bail!("MCP tool catalog changed during discovery; run discovery again explicitly");
    }
    let mut enabled = vec![];
    for (alias, external) in bindings {
        let descriptor = tools
            .get(external)
            .with_context(|| format!("Registered MCP tool {external} was not advertised"))?;
        let registration = json!({
            "endpoint":client.endpoint.as_ref(), "alias":alias,
            "external_tool":external, "credential_sources":server.credential_sources()?,
        });
        enabled.push(json!({
            "alias":alias, "definition":descriptor,
            "definition_sha256":format!("{:x}",Sha256::digest(serde_json::to_vec(descriptor)?)),
            "registration_sha256":format!("{:x}",Sha256::digest(serde_json::to_vec(&registration)?)),
            "schema_validated":true,
            "authority":"Untrusted tool description/schema; annotations do not grant permission.",
        }));
    }
    let result = json!({
        "endpoint":client.endpoint.as_ref(), "protocol_version":peer.protocol_version,
        "server_info":peer.server_info, "tools":enabled, "pages":pages,
        "advertised_tools":tools.len(),
        "catalog_sha256":format!("{:x}",Sha256::digest(serde_json::to_vec(&tools)?)),
    });
    crate::resource_limits::json_bytes(&result, EXPOSED_BYTES)?;
    Ok(Connection {
        service,
        catalog: result,
        client,
        _cancel,
        call_ms: server.timeouts.call_ms,
    })
}
pub(crate) async fn discover(root: &Path) -> Result<Value> {
    let cfg = crate::config::load_config(root)?;
    let project = cfg.mcp.unwrap_or_default();
    if project.tools.is_empty() {
        return Ok(json!({"status":"disabled","runtime_execution_enabled":false,"servers":[]}));
    }
    let registry = Registry::load(&super::registry_path()?)?;
    registry.bindings(&project)?;
    let mut grouped: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for name in &project.tools {
        let (server, tool) = super::tool_name(name)?;
        grouped
            .entry(server.into())
            .or_default()
            .push((name.clone(), registry.servers[server].tools[tool].clone()));
    }
    let secrets = Secrets::default();
    let budget = Arc::new(Budget::default());
    let mut clients = vec![];
    // Resolve all required credentials before the first connection; project dotenv is skipped by CLI.
    for (name, bindings) in grouped {
        clients.push((
            name.clone(),
            bindings,
            Client::new(&registry.servers[&name], budget.clone(), secrets.clone())?,
        ));
    }
    let collected = tokio::time::timeout(Duration::from_secs(120), async {
        let mut servers = vec![];
        let mut seen = 0;
        for (name, bindings, client) in clients {
            let data = catalog(client, &registry.servers[&name], &bindings, &mut seen).await?;
            servers.push(json!({"server":name,"catalog":data}));
        }
        Ok::<_,anyhow::Error>(json!({
            "status":"discovered", "runtime_execution_enabled":false, "servers":servers,
            "wire_bytes":budget.wire.load(Ordering::SeqCst),
            "sse_events":budget.events.load(Ordering::SeqCst),
            "metadata_requests":budget.requests.load(Ordering::SeqCst),
            "limits":{"wire_bytes":WIRE_BYTES,"exposed_bytes":EXPOSED_BYTES,"sse_frame_bytes":FRAME_BYTES,"sse_events":256,"tools":128,"pages_per_server":8,"total_seconds":120},
            "note":"Explicit metadata discovery only; no tool calls, grants, model requests, server instructions or embedded resource fetching.",
        }))
    }).await;
    match collected {
        Ok(Ok(mut report)) => {
            let redacted = secrets.json(&mut report);
            report["redacted"] = json!(redacted);
            crate::resource_limits::json_bytes(&report, EXPOSED_BYTES)?;
            Ok(report)
        }
        result => {
            let text = match result {
                Ok(Err(e)) => format!("{e:#}"),
                Err(_) => "MCP discovery exceeded 120-second total deadline".into(),
                _ => unreachable!(),
            };
            let text = if let Some(evidence) = budget.diagnostic.lock().unwrap().as_ref() {
                format!("{text}\nCaptured transport evidence: {evidence}")
            } else {
                text
            };
            let text = secrets.text(&text);
            let bounded: String = text.chars().take(16384).collect();
            bail!(
                "{}{}",
                bounded,
                if text.chars().count() > 16384 {
                    " [diagnostic truncated]"
                } else {
                    ""
                }
            );
        }
    }
}
#[cfg(test)]
#[path = "mcp_discovery_tests.rs"]
mod tests;

#[path = "mcp_runtime.rs"]
pub(super) mod runtime;
