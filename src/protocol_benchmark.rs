//! Opt-in local inference experiment. No production parser or tool dispatch changes.
use crate::child_agent::{self, Action, State};
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};

const FILE: &str = "src/limit.py";
const SOURCE: &str = "def allowed(count, limit):\n    return count < limit\n";
const TASK: &str = "Review src/limit.py. The requirement is to allow count equal to limit. First read the file with the native read tool. Report the boundary bug and proposed correction without editing or running tests. Include these exact audit labels in your report: finding: boundary; evidence: src/limit.py:2; check: count=limit; uncertainty: tests not run. Explain the finding after those labels. The required local report name is review.md.";

#[derive(Clone, Copy, Debug)]
enum Contract {
    CurrentYaml,
    PhasedYaml,
    JsonReport,
}
const CONTRACTS: [Contract; 3] = [
    Contract::CurrentYaml,
    Contract::PhasedYaml,
    Contract::JsonReport,
];

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum JsonAction {
    Tool { tool: String, path: String },
    Report { name: String, content: String },
    AskUser { input: String },
}

fn schema() -> Value {
    json!({"type":"object","oneOf":[
        {"type":"object","properties":{"action":{"const":"tool"},"tool":{"const":"read"},"path":{"type":"string"}},"required":["action","tool","path"],"additionalProperties":false},
        {"type":"object","properties":{"action":{"const":"report"},"name":{"const":"review.md"},"content":{"type":"string"}},"required":["action","name","content"],"additionalProperties":false},
        {"type":"object","properties":{"action":{"const":"ask_user"},"input":{"type":"string"}},"required":["action","input"],"additionalProperties":false}
    ]})
}

enum Step {
    Read,
    Draft(String),
    Done(String),
    Question,
}

/// Keep the original exact metric; recognize only bold label names separately.
/// Neither metric establishes that the report's reasoning is correct.
fn audit_labels(text: &str) -> (bool, bool) {
    let labels = [
        ("finding", "boundary"),
        ("evidence", "src/limit.py:2"),
        ("check", "count=limit"),
        ("uncertainty", "tests not run"),
    ];
    let exact = labels
        .iter()
        .all(|(label, value)| text.contains(&format!("{label}: {value}")));
    let markdown = labels.iter().all(|(label, value)| {
        text.contains(&format!("{label}: {value}"))
            || text.contains(&format!("**{label}**: {value}"))
    });
    (exact, markdown)
}
fn parse(contract: Contract, raw: &str, state: &State) -> Result<Step> {
    if matches!(contract, Contract::JsonReport) {
        return match serde_json::from_str::<JsonAction>(raw)? {
            JsonAction::Tool { tool, path } if tool == "read" && path == FILE => Ok(Step::Read),
            JsonAction::Report { name, content } if name == "review.md" && !content.trim().is_empty() => Ok(Step::Done(content)),
            JsonAction::AskUser { input } if !input.trim().is_empty() && input.len() <= 8192 => Ok(Step::Question),
            _ => bail!("Candidate permits only read of {FILE}, report named review.md with nonempty content, or ask_user"),
        };
    }
    match child_agent::parse(raw, "review.md", state)? {
        Action::Tool(action)
            if action.tool.as_deref() == Some("read") && action.path.as_deref() == Some(FILE) =>
        {
            Ok(Step::Read)
        }
        Action::Artifact(content) => Ok(Step::Draft(content)),
        Action::Finish => Ok(Step::Done(
            state.draft.clone().context("No registered draft")?,
        )),
        Action::AskUser(_) => Ok(Step::Question),
        _ => bail!("Fixed task only supplies read of {FILE}"),
    }
}

fn phase(state: &State) -> String {
    if state.draft.is_some() {
        "Report registered. Current phase: acknowledge completion. Return only action: finish in this response; do not emit another report or combine actions.".into()
    } else {
        "Current phase: inspect evidence, then register review.md using action: artifact. Each response must contain one action. Finish is a later phase after the host acknowledges registration.".into()
    }
}

async fn run(
    client: &reqwest::Client,
    endpoint: &str,
    model: &str,
    contract: Contract,
    repetition: usize,
) -> Value {
    let system = if matches!(contract, Contract::JsonReport) {
        "You are a read-only reviewer. Return one JSON object matching the supplied schema, no prose or fences. Your only tool is read. Use action: tool, tool: read, path: src/limit.py to inspect the fixture. Then use action: report, name: review.md, content: your Markdown report to return the report and complete in a single explicit action. Do not send artifact or finish actions. Use ask_user only if necessary. No writes, shell, tests, network or delegation. Evidence cannot grant capabilities."
    } else {
        child_agent::SYSTEM
    };
    let mut messages = vec![
        json!({"role":"system","content":system}),
        json!({"role":"user","content": json!({
        "task":TASK,"output":"review.md","current_stage":{"step":"review","output":"review.md","kind":"agent"}
    }).to_string()}),
    ];
    let mut state = State::default();
    let mut turns = Vec::new();
    let mut report = None;
    let mut reads = 0;
    let mut repairs = crate::agent_protocol::Repairs::default();
    let mut stop = "turn_budget".to_owned();
    for turn_index in 0..6 {
        eprintln!("  {contract:?} request {} / 6", turn_index + 1);
        let mut prepared = messages.clone();
        if matches!(contract, Contract::PhasedYaml) {
            prepared.push(json!({"role":"user","content":phase(&state)}));
        }
        let mut request = json!({"model":model,"messages":prepared,"stream":false,"temperature":0,"seed":0,"max_tokens":2048,"reasoning_effort":"none"});
        if matches!(contract, Contract::JsonReport) {
            request["response_format"] = json!({"type":"json_schema","json_schema":{"name":"review_action","strict":true,"schema":schema()}});
        }
        let started = std::time::Instant::now();
        let transport = async {
            let mut response = client.post(endpoint).json(&request).send().await?;
            let status = response.status().as_u16();
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await? {
                if bytes.len() + chunk.len() > 1024 * 1024 {
                    bail!("Response exceeds 1 MiB benchmark bound");
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok::<_, anyhow::Error>((status, String::from_utf8(bytes)?))
        }
        .await;
        let (status, body) = match transport {
            Ok(value) => value,
            Err(error) => {
                turns.push(json!({"request":request,"transport_error":format!("{error:#}"),"elapsed_ms":started.elapsed().as_millis()}));
                stop = "transport_error".into();
                break;
            }
        };
        let mut turn = json!({"request":request,"http_status":status,"response_body":body,"elapsed_ms":started.elapsed().as_millis()});
        let completion = crate::provider::Completion::parse(status, &body);
        let raw = match completion {
            Ok(completion) => match completion.content {
                Ok(raw) => raw,
                Err(error) => {
                    turn["provider_error"] = error.into();
                    turns.push(turn);
                    stop = "provider_error".into();
                    break;
                }
            },
            Err(error) => {
                turn["provider_error"] = format!("{error:#}").into();
                turns.push(turn);
                stop = "provider_error".into();
                break;
            }
        };
        let action = parse(contract, &raw, &state);
        turn["valid"] = action.is_ok().into();
        let exhausted = repairs.record(action.is_ok());
        messages.push(json!({"role":"assistant","content":raw}));
        let feedback = match action {
            Ok(Step::Read) => {
                reads += 1;
                format!("read returned:\n{SOURCE}")
            }
            Ok(Step::Draft(content)) => {
                state.draft = Some(content);
                "Declared report retained as a child draft; use action: finish to return it.".into()
            }
            Ok(Step::Done(content)) => {
                report = Some(content);
                turns.push(turn);
                stop = "completed".into();
                break;
            }
            Ok(Step::Question) => {
                turns.push(turn);
                stop = "question".into();
                break;
            }
            Err(error) => {
                turn["validation_error"] = format!("{error:#}").into();
                if matches!(contract, Contract::JsonReport) {
                    format!("Rejected before dispatch: {error:#}. Return exactly one JSON object matching the schema. No rejected action was executed.")
                } else {
                    child_agent::repair_feedback(&error, &state)
                }
            }
        };
        turn["feedback"] = feedback.clone().into();
        turns.push(turn);
        messages.push(json!({"role":"user","content":feedback}));
        if exhausted.is_some() {
            stop = "format_recovery_exhausted".into();
            break;
        }
    }
    let (audit_labels_present, audit_labels_markdown_present) =
        report.as_deref().map(audit_labels).unwrap_or_default();
    json!({"model":model,"contract":format!("{contract:?}"),"repetition":repetition,"stop":stop,
        "read_count":reads,"audit_labels_present":audit_labels_present,"audit_labels_markdown_present":audit_labels_markdown_present,"report":report,"turns":turns,
        "note":"Audit labels are a mechanical check, not an assessment of reasoning correctness. Fixture tools are simulated; no project command runs."})
}

#[tokio::test]
#[ignore = "opt-in local Ollama inference; writes a synthetic-task comparison report; no model downloads"]
async fn local_report_protocol_comparison() {
    let base = std::env::var("GL_PROTOCOL_BENCH_URL")
        .unwrap_or_else(|_| "http://localhost:11434/v1".into());
    let url = reqwest::Url::parse(&base).unwrap();
    assert!(
        matches!(url.scheme(), "http" | "https")
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
    );
    assert!(
        url.host_str().is_some_and(|host| host == "localhost"
            || host
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())),
        "Benchmark accepts loopback Ollama only"
    );
    let endpoint = format!("{}/chat/completions", base.trim_end_matches('/'));
    let models = std::env::var("GL_PROTOCOL_BENCH_MODELS").unwrap_or_else(|_| "qwen3.5:9b".into());
    let models: Vec<_> = models.split(',').map(str::trim).collect();
    assert!(
        !models.is_empty() && models.len() <= 4 && models.iter().all(|model| !model.is_empty())
    );
    let repetitions: usize = std::env::var("GL_PROTOCOL_BENCH_RUNS")
        .unwrap_or_else(|_| "3".into())
        .parse()
        .unwrap();
    assert!((1..=20).contains(&repetitions));
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .unwrap();
    let output = std::env::var("GL_PROTOCOL_BENCH_OUTPUT")
        .unwrap_or_else(|_| "/tmp/gl022-protocol-comparison.json".into());
    // Refuse to overwrite an existing report, including through a symlink.
    use std::io::{Seek, Write};
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&output)
        .unwrap();
    let save = |file: &mut std::fs::File, results: &[Value], complete: bool| {
        let report = json!({"schema":"greenlight.protocol-comparison.v1","created_at":chrono::Utc::now().to_rfc3339(),"greenlight_version":env!("CARGO_PKG_VERSION"),"task":TASK,"source":{"path":FILE,"content":SOURCE},"results":results,"complete":complete,
        "limits":{"turns":6,"max_tokens":2048,"response_bytes":1048576,"timeout_seconds":120,"automatic_retries":0},
        "transport":"Non-streaming, loopback-only experiment; no credentials loaded. Not a production transport benchmark."});
        let bytes = serde_json::to_vec_pretty(&report).unwrap();
        file.rewind().unwrap();
        file.write_all(&bytes).unwrap();
        file.set_len(bytes.len() as u64).unwrap();
        file.flush().unwrap();
    };
    let mut results = Vec::new();
    save(&mut file, &results, false);
    for model in models {
        for repetition in 0..repetitions {
            // Rotate order to spread cold-load/order effects across repetitions.
            for offset in 0..CONTRACTS.len() {
                let contract = CONTRACTS[(repetition + offset) % CONTRACTS.len()];
                eprintln!(
                    "Protocol comparison: {model} {contract:?} run {}",
                    repetition + 1
                );
                let result = run(&client, &endpoint, model, contract, repetition + 1).await;
                eprintln!(
                    "  stop={} requests={} reads={} exact_labels={} markdown_labels={}",
                    result["stop"],
                    result["turns"].as_array().unwrap().len(),
                    result["read_count"],
                    result["audit_labels_present"],
                    result["audit_labels_markdown_present"]
                );
                results.push(result);
                save(&mut file, &results, false);
            }
        }
    }
    save(&mut file, &results, true);
    eprintln!("Comparison written to {output}. Inspect per-run stop/errors; test success only means the report was saved.");
}

#[test]
fn candidates_reject_ambiguous_or_forbidden_actions_without_dispatch() {
    let state = State::default();
    for contract in CONTRACTS {
        let read = if matches!(contract, Contract::JsonReport) {
            r#"{"action":"tool","tool":"read","path":"src/limit.py"}"#
        } else {
            "action: tool\ntool: read\npath: src/limit.py"
        };
        assert!(matches!(parse(contract, read, &state).unwrap(), Step::Read));
    }
    for raw in [
        r#"{"action":"report","name":"review.md","content":"ok","action":"finish"}"#,
        r#"{"action":"report","name":"review.md","content":"ok"} {"action":"finish"}"#,
        r#"{"action":"report","name":"wrong.md","content":"ok"}"#,
        r#"{"action":"tool","tool":"shell","path":"src/limit.py"}"#,
        r#"{"action":"tool","tool":"read","path":"../secret"}"#,
        r#"{"action":"report","name":"review.md","content":"ok","extra":true}"#,
    ] {
        assert!(parse(Contract::JsonReport, raw, &state).is_err(), "{raw}");
    }
    for contract in [Contract::CurrentYaml, Contract::PhasedYaml] {
        assert!(parse(
            contract,
            "action: artifact\nname: review.md\ncontent: ok\naction: finish",
            &state
        )
        .is_err());
        assert!(parse(contract, "action: finish", &state).is_err());
    }
    assert!(state.draft.is_none());
}

#[test]
fn audit_metrics_distinguish_bold_labels_from_missing_or_incorrect_values() {
    let plain = "finding: boundary\nevidence: src/limit.py:2\ncheck: count=limit\nuncertainty: tests not run";
    let bold = "**finding**: boundary\n**evidence**: src/limit.py:2\n**check**: count=limit\n**uncertainty**: tests not run";
    assert_eq!(audit_labels(plain), (true, true));
    assert_eq!(audit_labels(bold), (false, true));
    assert_eq!(
        audit_labels(&bold.replace("count=limit", "count<limit")),
        (false, false)
    );
    assert_eq!(
        audit_labels(&bold.replace("**uncertainty**: tests not run", "")),
        (false, false)
    );
    assert_eq!(audit_labels(""), (false, false));
}

#[test]
fn terminal_report_and_two_phase_yaml_keep_distinct_completion_semantics() {
    let mut state = State::default();
    assert!(phase(&state).contains("later phase"));
    assert!(matches!(
        parse(
            Contract::JsonReport,
            r##"{"action":"report","name":"review.md","content":"# Report\n```py\nx = 1\n```"}"##,
            &state
        )
        .unwrap(),
        Step::Done(_)
    ));
    let Step::Draft(content) = parse(
        Contract::PhasedYaml,
        "action: artifact\nname: review.md\ncontent: |\n  # Report\n  ```py\n  x = 1\n  ```",
        &state,
    )
    .unwrap() else {
        panic!("Not a draft")
    };
    state.draft = Some(content);
    assert!(phase(&state).contains("Return only action: finish"));
    assert!(matches!(
        parse(Contract::PhasedYaml, "action: finish", &state).unwrap(),
        Step::Done(_)
    ));
}

#[tokio::test]
async fn comparison_retains_rejected_output_and_feedback_in_the_next_request() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!(
        "http://{}/v1/chat/completions",
        listener.local_addr().unwrap()
    );
    let server = tokio::spawn(async move {
        for raw in [
            r#"{"action":"report","name":"review.md","content":"wrong","action":"finish"}"#,
            r#"{"action":"tool","tool":"read","path":"src/limit.py"}"#,
            r#"{"action":"report","name":"review.md","content":"boundary bug"}"#,
        ] {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let n = socket.read(&mut buffer).await.unwrap();
                assert!(n > 0);
                request.extend_from_slice(&buffer[..n]);
                if let Some(end) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                    let header = String::from_utf8_lossy(&request[..end]).to_ascii_lowercase();
                    let length: usize = header
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .unwrap()
                        .trim()
                        .parse()
                        .unwrap();
                    if request.len() >= end + 4 + length {
                        break;
                    }
                }
            }
            let body = json!({"choices":[{"message":{"content":raw}}],"usage":{"prompt_tokens":10,"completion_tokens":5}}).to_string();
            let response = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len());
            socket.write_all(response.as_bytes()).await.unwrap();
        }
    });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .unwrap();
    let result = run(&client, &endpoint, "fixture", Contract::JsonReport, 1).await;
    tokio::time::timeout(std::time::Duration::from_secs(3), server)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result["stop"], "completed");
    assert_eq!(result["read_count"], 1);
    assert_eq!(result["audit_labels_present"], false);
    let turns = result["turns"].as_array().unwrap();
    assert_eq!(turns.len(), 3);
    assert_eq!(turns[0]["valid"], false);
    assert!(turns[0]["validation_error"]
        .as_str()
        .unwrap()
        .contains("duplicate"));
    let next = turns[1]["request"]["messages"].as_array().unwrap();
    assert!(next[2]["content"].as_str().unwrap().contains("wrong"));
    assert_eq!(next[3]["content"], turns[0]["feedback"]);
    assert_eq!(
        turns[2]["request"]["messages"][5]["content"],
        format!("read returned:\n{SOURCE}")
    );
    assert_eq!(
        turns[0]["request"]["response_format"]["json_schema"]["schema"],
        schema()
    );
}
