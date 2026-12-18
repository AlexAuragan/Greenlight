use super::*;
use crate::tools::{parse_action, Tools};
use std::{fs, os::unix::fs::symlink};
const REGISTRY:&str="servers:\n  issues:\n    transport: streamable_http\n    url: https://issues.example.com/mcp\n    auth: {bearer_env: MCP_ISSUES_TOKEN}\n    tools: {lookup: issue_get, comment: issue_add_comment}\n";
fn registry(root: &Path, text: &str) -> Result<Registry> {
    let path = root.join("mcp.yaml");
    fs::write(&path, text)?;
    Registry::load(&path)
}
fn project() -> Project {
    Project {
        tools: vec!["mcp.issues.lookup".into()],
    }
}
#[test]
fn registry_resolves_only_explicit_aliases_and_exposes_no_credential_values() {
    let root = tempfile::tempdir().unwrap();
    let registry = registry(root.path(), REGISTRY).unwrap();
    let bindings = registry.bindings(&project()).unwrap();
    assert_eq!(bindings[0]["tool"], "mcp.issues.lookup");
    assert_eq!(bindings[0]["external_tool"], "issue_get");
    assert_eq!(
        bindings[0]["credential_environment"],
        serde_json::json!(["MCP_ISSUES_TOKEN"])
    );
    assert_eq!(bindings[0]["timeouts"]["call_ms"], 120000);
    for name in ["mcp.other.lookup", "mcp.issues.missing"] {
        assert!(registry
            .bindings(&Project {
                tools: vec![name.into()]
            })
            .is_err());
    }
}
#[test]
fn registry_rejects_duplicate_bindings_unsafe_destinations_and_project_style_processes() {
    let root = tempfile::tempdir().unwrap();
    for url in [
        "http://127.0.0.1/mcp",
        "https://user:token@example.com/mcp",
        "https://example.com/mcp?token=secret",
        "https://example.com/mcp#fragment",
        "file:///tmp/server",
        "not a URL",
    ] {
        assert!(registry(
            root.path(),
            &REGISTRY.replace("https://issues.example.com/mcp", url)
        )
        .is_err());
    }
    for text in [
        REGISTRY.replace(
            "tools: {lookup: issue_get, comment: issue_add_comment}",
            "tools: {lookup: issue_get, lookup: other}",
        ),
        REGISTRY.replace(
            "auth: {bearer_env: MCP_ISSUES_TOKEN}",
            "auth: {bearer_env: TOKEN, env_headers: {X-Key: OTHER}}",
        ),
        REGISTRY.replace(
            "transport: streamable_http",
            "transport: stdio\n    command: [npx, remote-server]",
        ),
        format!("{REGISTRY}  issues:\n    transport: streamable_http\n"),
        REGISTRY.replace(
            "lookup: issue_get, comment: issue_add_comment",
            "lookup: issue_get, comment: issue_get",
        ),
    ] {
        assert!(registry(root.path(), &text).is_err());
    }
}
#[test]
fn registry_checks_header_credentials_timeout_caps_and_anchored_files() {
    let root = tempfile::tempdir().unwrap();
    let headers = REGISTRY.replace(
        "{bearer_env: MCP_ISSUES_TOKEN}",
        "{env_headers: {X-Api-Key: MCP_ISSUES_TOKEN}}",
    );
    assert!(registry(root.path(), &headers).is_ok());
    assert!(registry(
        root.path(),
        &REGISTRY.replace("{bearer_env: MCP_ISSUES_TOKEN}", "none")
    )
    .is_ok());
    for name in [
        "Host",
        "Content-Length",
        "Proxy-Authorization",
        "MCP-Session-Id",
        "X-Forwarded-Host",
    ] {
        assert!(registry(root.path(), &headers.replace("X-Api-Key", name)).is_err());
    }
    assert!(registry(
        root.path(),
        &headers.replace("X-Api-Key: MCP_ISSUES_TOKEN", "X-Key: TOKEN, x-key: OTHER")
    )
    .is_err());
    assert!(registry(
        root.path(),
        &REGISTRY.replace("MCP_ISSUES_TOKEN", "'not an env name'")
    )
    .is_err());
    for extra in [
        "    timeouts: {call_ms: 0}\n",
        "    timeouts: {call_ms: 600001}\n",
        "    timeouts: {catalog_ms: 30001}\n",
        "    timeouts: {startup_ms: 60001}\n",
    ] {
        assert!(registry(root.path(), &format!("{REGISTRY}{extra}")).is_err());
    }
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("real.yaml"), REGISTRY).unwrap();
    fs::remove_file(root.path().join("mcp.yaml")).unwrap();
    symlink(
        outside.path().join("real.yaml"),
        root.path().join("mcp.yaml"),
    )
    .unwrap();
    assert!(Registry::load(&root.path().join("mcp.yaml")).is_err());
    assert!(Registry::load(Path::new("relative.yaml")).is_err());
    fs::remove_file(root.path().join("mcp.yaml")).unwrap();
    fs::write(
        root.path().join("mcp.yaml"),
        "x".repeat(REGISTRY_BYTES as usize + 1),
    )
    .unwrap();
    assert!(Registry::load(&root.path().join("mcp.yaml")).is_err());
}
#[test]
fn project_accepts_only_bounded_alias_requests_not_servers_or_credentials() {
    project().validate().unwrap();
    for name in [
        "mcp.*.lookup",
        "mcp.issues.*",
        "mcp.issues.lookup.extra",
        "mcp.Issues.lookup",
        "mcp.issues.",
        "read",
        "mcp.issues.look/up",
    ] {
        assert!(Project {
            tools: vec![name.into()]
        }
        .validate()
        .is_err());
    }
    assert!(Project {
        tools: vec!["mcp.issues.lookup".into(); 2]
    }
    .validate()
    .is_err());
    assert!(Project {
        tools: (0..17).map(|i| format!("mcp.issues.tool{i}")).collect()
    }
    .validate()
    .is_err());
    for text in [
        "servers: {}",
        "tools: []\nurl: https://evil.example.com",
        "tools: []\ncommand: [npx, remote]",
        "tools: []\nheaders: {Authorization: TOKEN}",
    ] {
        assert!(serde_yaml::from_str::<Project>(text).is_err());
    }
}
#[test]
fn namespaced_action_preserves_typed_arguments_and_native_serialization() {
    let call=parse_action("action: tool\ntool: mcp.issues.lookup\narguments: {issue_key: GL-022, count: 2, nested: [true, null]}").unwrap();
    assert_eq!(call.arguments.as_ref().unwrap()["count"], 2);
    assert_eq!(
        call.arguments.as_ref().unwrap()["nested"],
        serde_json::json!([true, null])
    );
    let native = parse_action("action: tool\ntool: read\npath: source.txt").unwrap();
    assert!(serde_json::to_value(native)
        .unwrap()
        .get("arguments")
        .is_none());
    for text in [
        "action: tool\ntool: read\npath: .\narguments: {}",
        "action: finish\narguments: {}",
        "action: tool\ntool: mcp.issues.lookup\narguments: []",
        "action: tool\ntool: mcp.issues.lookup",
        "action: tool\ntool: mcp.issues.lookup\narguments: {}\npath: .",
        "action: tool\ntool: mcp.issues.*\narguments: {}",
    ] {
        assert!(parse_action(text).is_err());
    }
}
#[test]
fn arguments_reject_duplicates_deep_aliases_tags_nonfinite_and_oversized_values() {
    let prefix = "action: tool\ntool: mcp.issues.lookup\narguments: ";
    for args in [
        "{a: 1, a: 2}".to_owned(),
        "{x: .nan}".into(),
        "{x: .inf}".into(),
        "!custom {a: 1}".into(),
        format!("{{x: {}}}", "x".repeat(ARGUMENT_BYTES)),
        format!("{{x: {}0{}}}", "[".repeat(65), "]".repeat(65)),
        "{a: &loop [*loop]}".into(),
    ] {
        assert!(
            parse_action(&format!("{prefix}{args}")).is_err(),
            "accepted {args:.80}"
        );
    }
}
#[tokio::test]
async fn inspection_and_dispatch_contracts_never_connect_or_create_state() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("greenlight.yaml"),"provider: {model: unused, auth: none, base_url: 'http://127.0.0.1:9/v1', pricing_discovery: false}\nmcp: {tools: []}\n").unwrap();
    let inspection = inspect(root.path()).unwrap();
    assert_eq!(inspection["status"], "disabled");
    assert_eq!(inspection["runtime_enabled"], false);
    assert!(!root.path().join(".greenlight").exists());
    let server = registry(
        root.path(),
        &REGISTRY.replace(
            "https://issues.example.com/mcp",
            &format!("https://{}/mcp", listener.local_addr().unwrap()),
        ),
    )
    .unwrap();
    server.bindings(&project()).unwrap();
    let mut tools = Tools::new(root.path().into(), crate::config::Permissions::default()).unwrap();
    let call = parse_action("action: tool\ntool: mcp.issues.lookup\narguments: {}").unwrap();
    assert!(tools
        .call(&call)
        .await
        .unwrap_err()
        .to_string()
        .contains("no server contacted"));
    assert!(tools.decisions.is_empty());
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}
#[test]
fn root_workflow_can_request_mcp_but_children_cannot() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("workflows/demo")).unwrap();
    fs::write(
        root.path().join("greenlight.yaml"),
        "provider: {model: unused}\nmcp: {tools: [mcp.issues.lookup]}\n",
    )
    .unwrap();
    fs::write(
        root.path().join("workflows/demo/workflow.yaml"),
        "id: demo\ntitle: Demo\nstart: work\nsteps: [work]\n",
    )
    .unwrap();
    fs::write(
        root.path().join("workflows/demo/work.md"),
        "---\nid: work\ntools: [mcp.issues.lookup]\nverification: {type: none}\n---\nWork\n",
    )
    .unwrap();
    assert!(crate::config::load_config(root.path()).is_ok());
    assert!(crate::config::load_workflow(root.path(), "demo").is_ok());
    for usage in [
        crate::config::WorkflowUse::ExecutableChild,
        crate::config::WorkflowUse::ReviewImport,
    ] {
        assert!(crate::config::load_workflow_inner(root.path(), "demo", &[], usage).is_err());
    }
    assert!(serde_yaml::from_str::<Project>("tools: [mcp.issues.lookup]\nservers: {}").is_err());
    let child: crate::child_agent::Spec =
        serde_yaml::from_str("tools: [read, mcp.issues.lookup]").unwrap();
    assert!(child.validate().is_err());
}
