//! Real CLI recovery keeps an uncertain legacy call out of the rerun path.
use rusqlite::{params, Connection};
use serde_json::json;
use std::{fs, process::Command};
#[test]
fn cli_mcp_recovery_is_explicit_and_never_guesses_a_legacy_request_binding() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("workflows/demo")).unwrap();
    fs::write(root.path().join("greenlight.yaml"),"provider: {model: unused, auth: none, base_url: 'http://127.0.0.1:1/v1'}\nmcp: {tools: [mcp.issues.lookup]}\n").unwrap();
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
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_greenlight"))
            .arg("--root")
            .arg(root.path())
            .args(args)
            .env("HOME", root.path().join("home"))
            .env("XDG_CONFIG_HOME", root.path().join("host-config"))
            .output()
            .unwrap()
    };
    assert!(run(&["mcp-outcomes"]).status.success());
    let db = Connection::open(root.path().join(".greenlight/state/history.db")).unwrap();
    let session = uuid::Uuid::new_v4().to_string();
    let branch = uuid::Uuid::new_v4().to_string();
    let intent = uuid::Uuid::new_v4().to_string();
    db.execute(
        "INSERT INTO sessions VALUES (?1,'demo','goal',?2,'work','blocked')",
        params![session, branch],
    )
    .unwrap();
    db.execute(
        "INSERT INTO branches VALUES (?1,?2,NULL,NULL)",
        params![branch, session],
    )
    .unwrap();
    db.execute(
        "INSERT INTO events(session,branch,step,kind,data) VALUES (?1,?2,'work','tool.request',?3)",
        params![
            session,
            branch,
            "action: tool\ntool: mcp.issues.lookup\narguments: {}\n"
        ],
    )
    .unwrap();
    let request = db.last_insert_rowid().to_string();
    let payload = json!({"id":intent,"session":session,"branch":branch,"step":"work","attempt":uuid::Uuid::new_v4().to_string(),"tool":{"alias":"mcp.issues.lookup","registration_sha256":"a".repeat(64),"definition_sha256":"b".repeat(64)},"arguments":{},"arguments_sha256":"c".repeat(64),"authorization":"once","state":"outcome_unknown","evidence":{"error":"Lost reply after send"}});
    db.execute(
        "INSERT INTO mcp_intents VALUES (?1,?2,?3,'outcome_unknown',?4)",
        params![intent, session, branch, payload.to_string()],
    )
    .unwrap();
    let report = run(&["mcp-outcomes", "--text"]);
    assert!(report.status.success());
    assert!(String::from_utf8_lossy(&report.stdout).contains("UNCERTAIN"));
    let blocked = run(&["rerun-tool", &session, "--request", &request]);
    assert!(!blocked.status.success());
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("Unresolved MCP"));
    assert!(run(&[
        "mcp-acknowledge",
        &intent,
        "--note",
        "Checked remote service; no automatic replay"
    ])
    .status
    .success());
    let legacy = run(&["rerun-tool", &session, "--request", &request]);
    assert!(!legacy.status.success());
    assert!(String::from_utf8_lossy(&legacy.stderr).contains("no durable request link"));
    assert_eq!(
        db.query_row("SELECT count(*) FROM model_calls", [], |r| r
            .get::<_, usize>(0))
            .unwrap(),
        0
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM events WHERE kind='tool.rerun'",
            [],
            |r| r.get::<_, usize>(0)
        )
        .unwrap(),
        0
    );
    assert_eq!(
        db.query_row("SELECT state FROM mcp_intents WHERE id=?1", [intent], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "acknowledged"
    );
}
