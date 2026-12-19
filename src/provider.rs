#[path = "provider_stream.rs"]
pub mod stream;
use crate::config::ProviderConfig;
use crate::provider_failure::{Failure, Kind};
use anyhow::Result;
use reqwest::Client;
use serde_json::{json, Value};
use std::sync::{atomic::AtomicBool, Arc};

#[derive(Clone)]
pub struct Provider {
    client: Client,
    credential: crate::credentials::Credential,
    pub cfg: ProviderConfig,
    pub retry_cancel: Arc<AtomicBool>,
    pub live: Option<stream::Preview>,
    #[cfg(test)]
    pub script: Option<std::sync::Arc<std::sync::Mutex<Script>>>,
}
#[cfg(test)]
type ScriptResponder = fn(&[Value]) -> std::result::Result<String, String>;

#[cfg(test)]
#[derive(Default)]
pub struct Script {
    pub responder: Option<ScriptResponder>,
    pub responses: std::collections::VecDeque<Result<String, String>>,
    pub requests: Vec<Vec<Value>>,
    pub usages: std::collections::VecDeque<Option<Value>>,
    pub completions: std::collections::VecDeque<Completion>,
    pub delay: Option<std::time::Duration>,
    pub active: usize,
    pub peak: usize,
}
/// Safe, ephemeral UI metadata; never includes the full key or URL credentials.
#[derive(Clone, Debug)]
pub(crate) struct ConnectionInfo {
    profile: String,
    auth: crate::config::ProviderAuth,
    pub endpoint: String,
    pub model: String,
    pub service_tier: Option<String>,
    pub credential: crate::credentials::Summary,
}
impl ConnectionInfo {
    pub fn current(cfg: &ProviderConfig) -> Self {
        Self::new(
            cfg,
            crate::credentials::Credential::for_provider(cfg).summary,
        )
    }
    fn new(cfg: &ProviderConfig, credential: crate::credentials::Summary) -> Self {
        Self {
            profile: cfg.profile_name.as_deref().unwrap_or("default").into(),
            auth: cfg.auth,
            endpoint: reqwest::Url::parse(&cfg.base_url)
                .ok()
                .filter(|url| matches!(url.scheme(), "https" | "http") && url.host_str().is_some())
                .map(|url| url.origin().ascii_serialization())
                .unwrap_or_else(|| "[invalid endpoint]".into()),
            model: cfg.model.clone(),
            service_tier: cfg.service_tier.clone(),
            credential,
        }
    }
    pub fn text(&self) -> String {
        if self.auth == crate::config::ProviderAuth::None {
            return format!("Provider profile: {}\nEndpoint origin: {}\nConfigured default model: {}\nAuthentication: no API key (auth: none)\nThis transport loads or sends no API key.\nProvider settings are captured at startup; restart after changing them.", self.profile, self.endpoint, self.model);
        }
        format!("Provider profile: {}\nEndpoint origin: {}\nConfigured default model: {}\nRequested service tier: {}\nAPI-key variable: {}\nAPI key: {}\nCredential source: {}\n\nPrecedence: inherited environment > .greenlight/.env > project .env.\nAn existing empty variable also overrides files.\nCredentials are loaded at process startup; editing .env does not reload them.\nRestart Greenlight after changing keys. A paused retry retains its captured key.\nOnly the first/last five characters are shown; short keys stay fully hidden.",
            self.profile, self.endpoint, self.model, self.service_tier.as_deref().unwrap_or("provider default"), self.credential.name, self.credential.masked, self.credential.source)
    }
}

pub struct Completion {
    pub failure: Option<Failure>,
    pub content: std::result::Result<String, String>,
    pub raw_usage: Option<Value>,
    pub response_id: Option<String>,
    pub response_model: Option<String>,
    pub finish_reason: Option<String>,
}
impl Completion {
    pub(crate) fn parse(status: u16, body: &str) -> Result<Self> {
        let v: Value = if (200..300).contains(&status) {
            serde_json::from_str(body).map_err(|_| Failure {
                billing_uncertain: true,
                ..Failure::local(Kind::Protocol)
            })?
        } else {
            serde_json::from_str(body).unwrap_or_else(|_| json!({"message":body}))
        };
        let mut failure = if !(200..300).contains(&status)
            || v.get("error").is_some_and(|error| !error.is_null())
        {
            Some(Failure::http(status, &v, None))
        } else if v["choices"][0]["message"]["content"].as_str().is_none() {
            Some(Failure {
                billing_uncertain: true,
                ..Failure::local(Kind::Protocol)
            })
        } else {
            None
        };
        if let Some(failure) = &mut failure {
            if v.get("usage").is_some_and(|usage| !usage.is_null()) {
                failure.retryable = false;
                failure.billing_uncertain = true;
            }
        }
        let content = if let Some(failure) = &failure {
            Err(failure.to_string())
        } else {
            Ok(v["choices"][0]["message"]["content"]
                .as_str()
                .unwrap()
                .to_owned())
        };
        Ok(Self {
            failure,
            content,
            raw_usage: v.get("usage").cloned(),
            response_id: v["id"].as_str().map(str::to_owned),
            response_model: v["model"].as_str().map(str::to_owned),
            finish_reason: v["choices"][0]["finish_reason"].as_str().map(str::to_owned),
        })
    }
}
async fn read_body(
    mut response: reqwest::Response,
    inference: bool,
    secret: &str,
) -> Result<String> {
    let headers = response.headers().clone();
    let status = response.status().as_u16();
    let failed = |bytes: &[u8], reason: &str| Failure {
        billing_uncertain: inference,
        status: Some(status),
        diagnostic: Some(crate::provider_diagnostic::Diagnostic::capture(
            &format!(
                "{reason}\nPartial response body:\n{}",
                String::from_utf8_lossy(bytes)
            ),
            &headers,
            secret,
        )),
        ..Failure::local(Kind::Protocol)
    };
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| {
        failed(
            &bytes,
            &format!(
                "Response body read failed: {}",
                Failure::transport(&error)
                    .diagnostic
                    .map(|d| d.body)
                    .unwrap_or_default()
            ),
        )
    })? {
        if bytes.len() + chunk.len() > 8 * 1024 * 1024 {
            return Err(failed(&bytes, "Response exceeded 8 MiB limit").into());
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes)
        .map_err(|error| failed(error.as_bytes(), "Response was not valid UTF-8").into())
}

impl Provider {
    #[cfg(test)]
    pub(crate) fn set_test_client(&mut self, client: Client) {
        self.client = client;
    }
    pub fn new(cfg: ProviderConfig) -> Self {
        // TODO(GL-041): support bounded host CA trust captured before project
        // dotenv; the current public roots exclude managed proxy/private CAs.
        Self {
            client: Client::builder()
                .timeout(std::time::Duration::from_secs(120))
                .connect_timeout(std::time::Duration::from_secs(10))
                .redirect(reqwest::redirect::Policy::none())
                // The engine owns retries and records each dispatch in the usage ledger.
                .retry(reqwest::retry::never())
                .build()
                .expect("HTTP client configuration is valid"),
            credential: crate::credentials::Credential::for_provider(&cfg),
            cfg,
            retry_cancel: Arc::new(AtomicBool::new(false)),
            live: None,
            #[cfg(test)]
            script: None,
        }
    }
    fn key(&self) -> Result<&str> {
        if self.cfg.auth == crate::config::ProviderAuth::None {
            return Ok("");
        }
        self.credential
            .value()
            .ok_or_else(|| Failure::local(Kind::Credentials).into())
    }
    pub(crate) fn connection_info(&self) -> ConnectionInfo {
        ConnectionInfo::new(&self.cfg, self.credential.summary.clone())
    }
    fn redact_diagnostic(&self, diagnostic: &mut crate::provider_diagnostic::Diagnostic) {
        diagnostic.redact_key(self.credential.value().unwrap_or(""));
        if let Ok(url) = reqwest::Url::parse(&self.cfg.base_url) {
            diagnostic.redact_key(url.username());
            diagnostic.redact_key(url.password().unwrap_or(""));
            for (key, value) in url.query_pairs() {
                if ["key", "token", "secret", "signature", "password"]
                    .iter()
                    .any(|name| key.to_ascii_lowercase().contains(name))
                {
                    diagnostic.redact_key(&value);
                }
            }
        }
    }
    pub async fn complete(&self, model: &str, messages: &[Value]) -> Result<Completion> {
        if let Some(live) = &self.live {
            live.lock().unwrap().start(model);
        }
        let mut result = tokio::select! {
            biased;
            _ = crate::provider_failure::cancelled(&self.retry_cancel) => {
                let mut failure = Failure::local(Kind::Cancelled);
                // Dropping the HTTP future stops local work, not remote billing.
                failure.billing_uncertain = true;
                Err(failure.into())
            }
            result = self.complete_inner(model, messages) => result,
        };
        if let Err(error) = &mut result {
            if let Some(failure) = error.downcast_mut::<Failure>() {
                if let Some(diagnostic) = &mut failure.diagnostic {
                    self.redact_diagnostic(diagnostic);
                }
            }
        }
        if let Ok(completion) = &mut result {
            if let Some(diagnostic) = completion
                .failure
                .as_mut()
                .and_then(|failure| failure.diagnostic.as_mut())
            {
                self.redact_diagnostic(diagnostic);
            }
        }
        if let Some(live) = &self.live {
            live.lock().unwrap().state =
                if self.retry_cancel.load(std::sync::atomic::Ordering::SeqCst) {
                    "Stopped · remote processing/billing may be uncertain"
                } else if result.as_ref().is_ok_and(|c| c.failure.is_none()) {
                    "Response complete · validating action"
                } else {
                    "Request failed · inspect diagnostic/history"
                }
                .into();
        }
        result
    }
    async fn complete_inner(&self, model: &str, messages: &[Value]) -> Result<Completion> {
        #[cfg(test)]
        if let Some(script) = &self.script {
            struct Active(std::sync::Arc<std::sync::Mutex<Script>>);
            impl Drop for Active {
                fn drop(&mut self) {
                    if let Ok(mut state) = self.0.lock() {
                        state.active -= 1;
                    }
                }
            }
            let delay = {
                let mut state = script.lock().unwrap();
                state.active += 1;
                state.peak = state.peak.max(state.active);
                state.requests.push(messages.to_vec());
                state.delay
            };
            let _active = Active(script.clone());
            if let Some(delay) = delay {
                tokio::time::sleep(delay).await;
            }
            let mut script = script.lock().unwrap();
            if let Some(completion) = script.completions.pop_front() {
                return Ok(completion);
            }
            let usage = script.usages.pop_front().flatten();
            let content = match script.responder {
                Some(responder) => responder(messages),
                None => script
                    .responses
                    .pop_front()
                    .unwrap_or_else(|| Err("unexpected provider call".into())),
            }
            .map_err(anyhow::Error::msg)?;
            return Ok(Completion {
                failure: None,
                content: Ok(content),
                raw_usage: usage,
                response_id: None,
                response_model: None,
                finish_reason: None,
            });
        }
        let mut data = json!({"model":model,"messages":messages,"max_tokens":self.cfg.max_tokens,"stream":self.live.is_some()});
        if let Some(tier) = &self.cfg.service_tier {
            data["service_tier"] = json!(tier);
        }
        if let Some(effort) = &self.cfg.reasoning_effort {
            data["reasoning_effort"] = json!(effort);
        }
        if self.live.is_some() {
            data["stream_options"] = json!({"include_usage":true});
        }
        let mut request = self
            .client
            .post(format!(
                "{}/chat/completions",
                self.cfg.base_url.trim_end_matches('/')
            ))
            .json(&data);
        let key = self.key()?;
        if !key.is_empty() {
            request = request.bearer_auth(key);
        }
        let r = request
            .send()
            .await
            .map_err(|error| Failure::transport(&error))?;
        let status = r.status();
        let headers = r.headers().clone();
        let retry = crate::provider_failure::retry_after(
            r.headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok()),
        );
        if status.is_success()
            && r.headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| {
                    v.split(';')
                        .next()
                        .is_some_and(|t| t.trim().eq_ignore_ascii_case("text/event-stream"))
                })
        {
            if let Some(live) = &self.live {
                let mut completion = stream::read(r, live, self.key()?).await;
                if let Some(failure) = &mut completion.failure {
                    if let Some(diagnostic) = &mut failure.diagnostic {
                        let evidence = crate::provider_diagnostic::Diagnostic::capture(
                            &diagnostic.body,
                            &headers,
                            self.key()?,
                        );
                        let truncated = diagnostic.truncated;
                        *diagnostic = evidence;
                        diagnostic.truncated |= truncated;
                    }
                }
                return Ok(completion);
            }
        }
        let body = read_body(r, true, self.key()?).await?;
        let mut completion = Completion::parse(status.as_u16(), &body).map_err(|error| {
            if let Some(failure) = error.downcast_ref::<Failure>() {
                let mut failure = failure.clone();
                failure.status = Some(status.as_u16());
                failure.diagnostic = Some(crate::provider_diagnostic::Diagnostic::capture(
                    &body,
                    &headers,
                    self.credential.value().unwrap_or(""),
                ));
                anyhow::Error::new(failure)
            } else {
                error
            }
        })?;
        if let Some(failure) = &mut completion.failure {
            failure.retry_after_seconds = retry;
            failure.diagnostic = Some(crate::provider_diagnostic::Diagnostic::capture(
                &body,
                &headers,
                self.key()?,
            ));
            if status.as_u16() == 429
                && failure.kind == Kind::RateLimit
                && !failure.billing_uncertain
                && reqwest::Url::parse(&self.cfg.base_url)
                    .ok()
                    .is_some_and(|url| url.host_str() == Some("api.deepinfra.com"))
            {
                failure.retryable = true;
            }
            completion.content = Err(failure.to_string());
        }
        Ok(completion)
    }
    pub async fn models(&self) -> Result<Vec<String>> {
        let mut result = self.models_inner().await;
        if let Err(error) = &mut result {
            if let Some(diagnostic) = error
                .downcast_mut::<Failure>()
                .and_then(|failure| failure.diagnostic.as_mut())
            {
                self.redact_diagnostic(diagnostic);
            }
        }
        result
    }
    async fn models_inner(&self) -> Result<Vec<String>> {
        let mut request = self.client.get(format!(
            "{}/models",
            self.cfg.base_url.trim_end_matches('/')
        ));
        let key = self.key()?;
        if !key.is_empty() {
            request = request.bearer_auth(key);
        }
        let r = request.send().await.map_err(|error| {
            let mut failure = Failure::transport(&error);
            failure.billing_uncertain = false;
            failure
        })?;
        let status = r.status();
        let headers = r.headers().clone();
        let retry = crate::provider_failure::retry_after(
            r.headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok()),
        );
        let body = read_body(r, false, self.key()?).await?;
        let v: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({"message":body}));
        if !status.is_success() {
            let mut failure = Failure::http(status.as_u16(), &v, retry);
            failure.billing_uncertain = false;
            failure.diagnostic = Some(crate::provider_diagnostic::Diagnostic::capture(
                &body,
                &headers,
                self.key()?,
            ));
            return Err(failure.into());
        }
        let ids = v["data"]
            .as_array()
            .ok_or_else(|| Failure {
                status: Some(status.as_u16()),
                diagnostic: Some(crate::provider_diagnostic::Diagnostic::capture(
                    &body,
                    &headers,
                    self.credential.value().unwrap_or(""),
                )),
                ..Failure::local(Kind::Protocol)
            })?
            .iter()
            .filter_map(|m| m["id"].as_str().map(str::to_owned))
            .collect();
        Ok(ids)
    }
}

#[cfg(test)]
mod failure_tests {
    use super::*;
    #[test]
    fn protocol_errors_and_non_json_http_errors_are_safe() {
        let error = Completion::parse(200, "fixture-secret not JSON")
            .err()
            .unwrap();
        assert!(!error.to_string().contains("fixture-secret"));
        assert!(error.downcast_ref::<Failure>().unwrap().billing_uncertain);
        let completion = Completion::parse(502, "<html>fixture-secret</html>").unwrap();
        assert_eq!(completion.failure.unwrap().kind, Kind::Unavailable);
        assert!(!completion.content.unwrap_err().contains("fixture-secret"));
        let completion = Completion::parse(
            429,
            r#"{"error":{"code":"rate_limit_exceeded"},"usage":{"completion_tokens":2}}"#,
        )
        .unwrap();
        let failure = completion.failure.unwrap();
        assert!(!failure.retryable);
        assert!(failure.billing_uncertain);
    }
    #[test]
    fn missing_credentials_produce_safe_local_guidance() {
        let cfg: ProviderConfig = serde_yaml::from_str(&format!(
            "model: fixture\napi_key_env: GREENLIGHT_MISSING_{}\n",
            uuid::Uuid::new_v4().simple()
        ))
        .unwrap();
        let provider = Provider::new(cfg);
        let error = provider.key().unwrap_err();
        assert_eq!(
            error.downcast_ref::<Failure>().unwrap().kind,
            Kind::Credentials
        );
        assert!(error.to_string().contains("environment variable"));
    }
}

#[cfg(test)]
mod http_tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    pub(super) fn mock(
        status: u16,
        body: &str,
        header: &str,
    ) -> (Provider, String, std::thread::JoinHandle<Vec<u8>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let body = body.to_string();
        let header = header.to_string();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                .unwrap();
            let mut request = Vec::new();
            let mut buffer = [0u8; 1024];
            loop {
                let n = socket.read(&mut buffer).unwrap();
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..n]);
                if let Some(end) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&request[..end]).to_ascii_lowercase();
                    let length = head
                        .lines()
                        .find_map(|line| {
                            line.strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    if request.len() >= end + 4 + length {
                        break;
                    }
                }
            }
            let response=format!("HTTP/1.1 {status} Mock\r\nContent-Length: {}\r\nConnection: close\r\n{header}\r\n{body}",body.len());
            socket.write_all(response.as_bytes()).unwrap();
            request
        });
        let name = format!("GREENLIGHT_TEST_KEY_{}", uuid::Uuid::new_v4().simple());
        std::env::set_var(&name, "fixture-key");
        let cfg: ProviderConfig = serde_yaml::from_str(&format!(
            "model: fixture\nbase_url: http://{address}/v1\napi_key_env: {name}\n"
        ))
        .unwrap();
        let mut provider = Provider::new(cfg);
        provider.client = Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(3))
            .build()
            .unwrap();
        (provider, name, server)
    }
    #[tokio::test]
    async fn actual_http_response_preserves_retry_after_and_hides_error_body() {
        let (provider, key, server) = mock(
            429,
            r#"{"error":{"code":"rate_limit_exceeded","message":"fixture-key fixture-secret"}}"#,
            "Retry-After: 7\r\n",
        );
        let completion = provider.complete("fixture", &[]).await.unwrap();
        let failure = completion.failure.unwrap();
        assert_eq!(failure.retry_after_seconds, Some(7));
        assert!(failure.retryable);
        assert!(!completion.content.unwrap_err().contains("fixture-key"));
        server.join().unwrap();
        std::env::remove_var(key);
    }
    #[tokio::test]
    async fn models_endpoint_classifies_non_json_auth_errors_without_echoing_them() {
        let (provider, key, server) = mock(401, "fixture-key fixture-secret", "");
        let error = provider.models().await.unwrap_err();
        assert_eq!(
            error.downcast_ref::<Failure>().unwrap().kind,
            Kind::Credentials
        );
        assert!(!error.to_string().contains("fixture-key"));
        server.join().unwrap();
        std::env::remove_var(key);
    }
    #[tokio::test]
    async fn http_stream_updates_preview_before_completion_and_keeps_usage() {
        let body = concat!(
            "data: {\"id\":\"stream-1\",\"model\":\"fixture\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"action: done\"},\"finish_reason\":null}]}\n\n",
            "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":20,\"completion_tokens\":3,\"prompt_tokens_details\":{\"cached_tokens\":5}}}\n\n",
            "data: [DONE]\n\n"
        );
        let (mut provider, key, server) = mock(200, body, "Content-Type: text/event-stream\r\n");
        let preview = stream::Preview::default();
        provider.live = Some(preview.clone());
        let completion = provider.complete("fixture", &[]).await.unwrap();
        assert_eq!(preview.lock().unwrap().text, "action: done");
        assert_eq!(completion.content.unwrap(), "action: done");
        assert_eq!(completion.raw_usage.unwrap()["completion_tokens"], 3);
        server.join().unwrap();
        std::env::remove_var(key);
    }
    #[tokio::test]
    async fn truncated_http_stream_is_billing_uncertain_and_preserves_reported_usage() {
        let (mut provider, key, server) = mock(
            200,
            "data: {\"choices\":[],\"usage\":{\"completion_tokens\":3}}\n\n",
            "Content-Type: text/event-stream\r\n",
        );
        provider.live = Some(stream::Preview::default());
        let completion = provider.complete("fixture", &[]).await.unwrap();
        let failure = completion.failure.unwrap();
        assert!(!failure.retryable);
        assert!(failure.billing_uncertain);
        assert!(completion.content.is_err());
        assert_eq!(completion.raw_usage.unwrap()["completion_tokens"], 3);
        server.join().unwrap();
        std::env::remove_var(key);
    }
    #[tokio::test]
    async fn chat_transport_sends_one_openai_compatible_request_in_both_modes() {
        for streaming in [false, true] {
            let (mut provider, key, server) = mock(
                200,
                r#"{"choices":[{"message":{"content":"fixture"}}]}"#,
                "Content-Type: application/json\r\n",
            );
            if streaming {
                provider.live = Some(stream::Preview::default());
            }
            let messages = vec![
                json!({"role":"system", "content":"fixture protocol"}),
                json!({"role":"user", "content":"café fixture"}),
            ];
            std::env::set_var(&key, "replacement-after-provider-start");
            provider.complete("fixture/model", &messages).await.unwrap();
            let request = server.join().unwrap();
            let end = request
                .windows(4)
                .position(|part| part == b"\r\n\r\n")
                .unwrap();
            let headers = String::from_utf8_lossy(&request[..end]).to_ascii_lowercase();
            assert!(headers.starts_with("post /v1/chat/completions http/1.1"));
            assert!(headers.contains("authorization: bearer fixture-key"));
            assert!(headers.contains("content-type: application/json"));
            let body: Value = serde_json::from_slice(&request[end + 4..]).unwrap();
            assert_eq!(body["model"], "fixture/model");
            assert_eq!(body["messages"], json!(messages));
            assert_eq!(body["max_tokens"], 4096);
            assert_eq!(body["stream"], streaming);
            if streaming {
                assert_eq!(body["stream_options"], json!({"include_usage":true}));
            } else {
                assert!(body.get("stream_options").is_none());
            }
            assert!(
                body.get("n").is_none(),
                "do not request multiple completions per turn"
            );
            std::env::remove_var(key);
        }
    }

    #[tokio::test]
    async fn ollama_keyless_transport_supports_models_chat_stream_usage_and_errors_without_env_auth(
    ) {
        for mode in ["models", "chat", "stream", "error"] {
            let body = match mode {
                "models" => r#"{"data":[{"id":"qwen3.5:9b"}]}"#,
                "chat" => r#"{"model":"qwen3.5:9b","choices":[{"message":{"content":"action: finish"}}],"usage":{"prompt_tokens":12,"completion_tokens":4}}"#,
                "stream" => concat!(
                    "data: {\"model\":\"qwen3.5:9b\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"action: finish\"},\"finish_reason\":null}]}\n\n",
                    "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":12,\"completion_tokens\":4}}\n\n",
                    "data: [DONE]\n\n"
                ),
                _ => r#"{"error":{"message":"model 'missing' not found","type":"api_error"}}"#,
            };
            let (original, name, server) = mock(
                if mode == "error" { 404 } else { 200 },
                body,
                if mode == "stream" {
                    "Content-Type: text/event-stream\r\n"
                } else {
                    "Content-Type: application/json\r\n"
                },
            );
            // The named environment variable contains a real sentinel key. Explicit
            // keyless construction must neither capture it nor send an auth header.
            let mut cfg = original.cfg.clone();
            cfg.auth = crate::config::ProviderAuth::None;
            cfg.reasoning_effort = Some("none".into());
            let mut provider = Provider::new(cfg);
            provider.client = original.client.clone();
            assert!(provider.credential.value().is_none());
            assert!(provider.connection_info().text().contains("auth: none"));
            if mode == "models" {
                assert_eq!(provider.models().await.unwrap(), vec!["qwen3.5:9b"]);
            } else {
                if mode == "stream" {
                    provider.live = Some(stream::Preview::default());
                }
                let result = provider
                    .complete("qwen3.5:9b", &[json!({"role":"user","content":"test"})])
                    .await
                    .unwrap();
                if mode == "error" {
                    assert!(result.content.is_err());
                    let diagnostic = result.failure.unwrap().diagnostic.unwrap();
                    assert!(format!("{diagnostic:?}").contains("not found"));
                } else {
                    assert_eq!(result.content.unwrap(), "action: finish");
                    let usage = result.raw_usage.unwrap();
                    assert_eq!(usage["prompt_tokens"], 12);
                    assert_eq!(usage["completion_tokens"], 4);
                }
            }
            let request = String::from_utf8(server.join().unwrap()).unwrap();
            assert!(!request.to_ascii_lowercase().contains("authorization:"));
            assert!(!request.contains("fixture-key"));
            if mode != "models" {
                let payload: Value =
                    serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
                assert_eq!(payload["reasoning_effort"], "none");
                assert_eq!(payload["model"], "qwen3.5:9b");
                assert_eq!(payload["stream"], mode == "stream");
            }
            std::env::remove_var(name);
        }
    }
}

#[cfg(test)]
mod stop_tests {
    use super::*;
    #[tokio::test]
    async fn stop_returns_before_http_response_and_marks_billing_uncertain() {
        use std::io::Read;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (sent, received) = tokio::sync::oneshot::channel();
        let (finished, finish) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                .unwrap();
            let mut buffer = [0; 4096];
            assert!(socket.read(&mut buffer).unwrap() > 0);
            sent.send(()).unwrap();
            // No response is sent until the client has reported cancellation.
            finish
                .recv_timeout(std::time::Duration::from_secs(3))
                .unwrap();
        });
        let name = format!("GREENLIGHT_STOP_TEST_{}", uuid::Uuid::new_v4().simple());
        std::env::set_var(&name, "fixture-key");
        let cfg = serde_yaml::from_str(&format!(
            "model: fixture\nbase_url: http://{address}/v1\napi_key_env: {name}\n"
        ))
        .unwrap();
        let mut provider = Provider::new(cfg);
        provider.client = Client::builder().no_proxy().build().unwrap();
        let cancel = provider.retry_cancel.clone();
        let trigger = tokio::spawn(async move {
            received.await.unwrap();
            cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        let error = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            provider.complete("fixture", &[]),
        )
        .await
        .unwrap()
        .err()
        .expect("request should be cancelled");
        let failure = error.downcast_ref::<Failure>().unwrap();
        assert_eq!(failure.kind, Kind::Cancelled);
        assert!(failure.billing_uncertain);
        trigger.await.unwrap();
        finished.send(()).unwrap();
        server.join().unwrap();
        std::env::remove_var(name);
    }
}

#[cfg(test)]
mod diagnostic_tests {
    use super::*;
    #[tokio::test]
    async fn busy_response_retains_support_details_and_redacts_the_actual_key() {
        let (provider, key, server) = super::http_tests::mock(
            429,
            r#"{"detail":"Model busy","message":"upstream rejected fixture-key","api_key":"another-key"}"#,
            "X-Request-ID: support-123\r\nSet-Cookie: private-cookie\r\n",
        );
        let failure = provider
            .complete("fixture", &[])
            .await
            .unwrap()
            .failure
            .unwrap();
        assert_eq!(
            failure.limit_reason,
            Some(crate::provider_failure::LimitReason::Capacity)
        );
        assert!(failure.retryable);
        let json = serde_json::to_string(&failure).unwrap();
        assert!(json.contains("Model busy"));
        assert!(json.contains("support-123"));
        for secret in ["fixture-key", "another-key", "private-cookie"] {
            assert!(!json.contains(secret));
        }
        assert!(failure
            .retry_prompt("fixture")
            .contains("Provider response/error"));
        server.join().unwrap();
        std::env::remove_var(key);
    }
    #[tokio::test]
    async fn priority_is_sent_only_when_explicitly_configured() {
        for priority in [false, true] {
            let (mut provider, key, server) =
                super::http_tests::mock(200, r#"{"choices":[{"message":{"content":"done"}}]}"#, "");
            if priority {
                provider.cfg.service_tier = Some("priority".into());
            }
            provider.complete("fixture", &[]).await.unwrap();
            let bytes = server.join().unwrap();
            let start = bytes
                .windows(4)
                .position(|part| part == b"\r\n\r\n")
                .unwrap()
                + 4;
            let request: Value = serde_json::from_slice(&bytes[start..]).unwrap();
            assert_eq!(
                request.get("service_tier").and_then(Value::as_str),
                priority.then_some("priority")
            );
            std::env::remove_var(key);
        }
    }
    #[tokio::test]
    async fn malformed_success_response_keeps_the_original_response_for_inspection() {
        let (provider, key, server) = super::http_tests::mock(
            200,
            "upstream bad JSON fixture-key",
            "X-Request-ID: malformed-123\r\n",
        );
        let error = provider.complete("fixture", &[]).await.err().unwrap();
        let failure = error.downcast_ref::<Failure>().unwrap();
        assert_eq!(failure.kind, Kind::Protocol);
        let diagnostic = failure.diagnostic.as_ref().unwrap().text();
        assert!(diagnostic.contains("upstream bad JSON"));
        assert!(diagnostic.contains("malformed-123"));
        assert!(!diagnostic.contains("fixture-key"));
        server.join().unwrap();
        std::env::remove_var(key);
    }
}

#[cfg(test)]
mod deepinfra_policy_tests {
    use super::*;
    #[tokio::test]
    async fn unspecified_429_is_retryable_for_deepinfra_but_not_other_providers() {
        for deepinfra in [false, true] {
            let (mut provider, key, server) =
                super::http_tests::mock(429, r#"{"detail":"upstream capacity rejection"}"#, "");
            if deepinfra {
                let mut url = reqwest::Url::parse(&provider.cfg.base_url).unwrap();
                let address: std::net::SocketAddr = format!("127.0.0.1:{}", url.port().unwrap())
                    .parse()
                    .unwrap();
                url.set_host(Some("api.deepinfra.com")).unwrap();
                provider.cfg.base_url = url.to_string();
                provider.client = Client::builder()
                    .no_proxy()
                    .resolve("api.deepinfra.com", address)
                    .build()
                    .unwrap();
            }
            let failure = provider
                .complete("fixture", &[])
                .await
                .unwrap()
                .failure
                .unwrap();
            assert_eq!(failure.retryable, deepinfra);
            server.join().unwrap();
            std::env::remove_var(key);
        }
    }
    #[tokio::test]
    async fn plain_text_model_busy_is_recognized_and_preserved() {
        let (provider, key, server) = super::http_tests::mock(429, "Model busy", "");
        let failure = provider
            .complete("fixture", &[])
            .await
            .unwrap()
            .failure
            .unwrap();
        assert_eq!(
            failure.limit_reason,
            Some(crate::provider_failure::LimitReason::Capacity)
        );
        assert_eq!(failure.diagnostic.unwrap().body, "Model busy");
        server.join().unwrap();
        std::env::remove_var(key);
    }
}

#[cfg(test)]
mod profile_http_tests {
    use super::*;
    #[tokio::test]
    async fn selected_profile_owns_model_listing_authentication_and_display() {
        for keyless in [true, false] {
            let (mock, key, server) =
                super::http_tests::mock(200, r#"{"data":[{"id":"local-model"}]}"#, "");
            let root = tempfile::tempdir().unwrap();
            std::fs::write(root.path().join("greenlight.yaml"), format!("provider:\n  model: default-model\n  base_url: http://127.0.0.1:9/v1\n  api_key_env: UNUSED_DEFAULT_KEY\nprovider_profile: selected\nprovider_profiles:\n  selected:\n    model: local-model\n    base_url: {}\n    auth: {}\n    api_key_env: {key}\n", mock.cfg.base_url, if keyless { "none" } else { "bearer" })).unwrap();
            let cfg = crate::config::load_config(root.path()).unwrap();
            let mut provider = Provider::new(cfg.provider);
            provider.client = Client::builder()
                .no_proxy()
                .timeout(std::time::Duration::from_secs(3))
                .build()
                .unwrap();
            assert_eq!(provider.models().await.unwrap(), ["local-model"]);
            let request = String::from_utf8(server.join().unwrap())
                .unwrap()
                .to_ascii_lowercase();
            assert!(request.starts_with("get /v1/models"));
            assert_eq!(
                request.contains("authorization: bearer fixture-key"),
                !keyless
            );
            assert!(!request.contains("unused_default_key"));
            let text = provider.connection_info().text();
            assert!(text.contains("Provider profile: selected"));
            assert!(text.contains("Configured default model: local-model"));
            assert!(!text.contains("fixture-key"));
            std::env::remove_var(key);
        }
    }
}

#[cfg(test)]
mod routed_http_tests {
    use super::*;
    #[tokio::test]
    async fn routed_http_requests_keep_same_model_credentials_and_startup_settings_separate() {
        let response = r#"{"choices":[{"message":{"content":"done"}}]}"#;
        let (default, default_key, default_server) = super::http_tests::mock(200, response, "");
        let (remote, remote_key, remote_server) = super::http_tests::mock(200, response, "");
        std::env::set_var(&default_key, "default-fixture-key");
        std::env::set_var(&remote_key, "role-fixture-key");
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("greenlight.yaml"), format!("provider:\n  model: same-model\n  base_url: {}\n  api_key_env: {default_key}\nprovider_profiles:\n  remote:\n    model: same-model\n    auth: bearer\n    base_url: {}\n    api_key_env: {remote_key}\nprovider_roles:\n  coding: remote\n", default.cfg.base_url, remote.cfg.base_url)).unwrap();
        let mut engine = crate::engine::Engine::open(root.path()).unwrap();
        engine.provider.client = Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(3))
            .build()
            .unwrap();
        for transport in engine.provider_transports.values_mut() {
            transport.client = Client::builder()
                .no_proxy()
                .timeout(std::time::Duration::from_secs(3))
                .build()
                .unwrap();
        }
        std::env::set_var(&default_key, "changed-default-key");
        std::env::set_var(&remote_key, "changed-role-key");
        let preview = Arc::new(std::sync::Mutex::new(stream::LiveOutput::default()));
        engine.provider.live = Some(preview.clone());
        let s = engine.store.create("demo", "route test", "work").unwrap();
        engine
            .store
            .begin_attempt(&s, "work", "fixture", "same-model")
            .unwrap();
        assert_eq!(
            engine
                .dispatch_model_call(&s, "work", "coding", "same-model", &[], None)
                .await
                .unwrap(),
            "done"
        );
        assert!(preview
            .lock()
            .unwrap()
            .connection
            .as_ref()
            .unwrap()
            .text()
            .contains("Provider profile: remote"));
        assert_eq!(
            engine
                .dispatch_model_call(&s, "work", "manager", "same-model", &[], None)
                .await
                .unwrap(),
            "done"
        );
        let role_request = String::from_utf8(remote_server.join().unwrap()).unwrap();
        let default_request = String::from_utf8(default_server.join().unwrap()).unwrap();
        assert!(role_request.contains("Bearer role-fixture-key"));
        assert!(!role_request.contains("default-fixture-key"));
        assert!(default_request.contains("Bearer default-fixture-key"));
        assert!(!default_request.contains("role-fixture-key"));
        assert!(!role_request.contains("changed-role-key"));
        assert!(!default_request.contains("changed-default-key"));
        let calls = engine
            .store
            .usage_report(&s, crate::usage::Scope::Session)
            .unwrap()
            .calls;
        assert_eq!(calls[0].provider_profile.as_deref(), Some("remote"));
        assert_ne!(calls[0].provider, calls[1].provider);
        assert!(calls.iter().all(|call| call.model == "same-model"));
        std::env::remove_var(default_key);
        std::env::remove_var(remote_key);
    }
}

#[cfg(test)]
#[test]
fn completion_retains_reported_finish_reason_without_guessing_absent_values() {
    for reason in [
        serde_json::Value::Null,
        json!("stop"),
        json!("length"),
        json!("content_filter"),
        json!("future_reason"),
    ] {
        let completion = Completion::parse(
            200,
            &json!({"choices":[{"message":{"content":"partial"},"finish_reason":reason}]})
                .to_string(),
        )
        .unwrap();
        assert_eq!(completion.finish_reason.as_deref(), reason.as_str());
        assert_eq!(completion.content.unwrap(), "partial");
    }
}
