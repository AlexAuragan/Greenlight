//! Shared request examples and actionable format-repair feedback. Never dispatches tools.
pub const READ_EXCERPT_HELP: &str = "When native read is enabled: add query: literal_text to search file contents under path: . or a subdirectory/file (case-sensitive literal text, no regex/shell; no input or line ranges with query). Search returns bounded JSON matches with paths, line numbers and source hashes. Check truncated/skipped/unreadable counters before claiming absence. Private/generated paths and symlinks are excluded. For a file excerpt, add start_line: 20 and end_line: 60 (1-based inclusive; at most 500 lines and 24000 content bytes). Missing start defaults to 1; missing end selects up to 200 lines. File excerpts return JSON with exact content, actual/requested ranges, total lines and a source SHA-256. Full reads without range fields stay plain text. The 100KB UTF-8 file limit still applies; ranges are not allowed on directories.";
pub const SYSTEM: &str = include_str!("../docs/prompts/coding-agent-v1.md");
pub fn tool_example(tool: &str) -> Option<&'static str> {
    match tool {
        "read" => Some("action: tool\ntool: read\npath: path/to/file"),
        "write" => Some(
            "action: tool\ntool: write\npath: path/to/file\ncontent: |\n  Replacement file content",
        ),
        "shell" => Some("action: tool\ntool: shell\ninput: pwd"),
        "prepare_check" => Some("action: tool\ntool: prepare_check\ninput: configured-recipe-name"),
        "check" => Some("action: tool\ntool: check\ninput: configured-recipe-name"),
        "web" => Some("action: tool\ntool: web\ninput: search terms"),
        _ => None,
    }
}
pub fn tool_help(tools: &[String]) -> String {
    let mut text = format!("Workflow-enabled tool names: {}. These are NOT action names.\nUse action: tool plus a separate tool: NAME field. Host permissions, path checks and sandbox restrictions still apply.\n",if tools.is_empty(){"none".into()}else{tools.join(", ")});
    for tool in tools {
        if let Some(example) = tool_example(tool) {
            text.push_str(&format!("\nIllustrative {tool} syntax; substitute your intended fields:\n```yaml\n{example}\n```\n"));
        }
    }
    if tools.iter().any(|t| t == "read") {
        text.push_str("\nNative file discovery: read with path: . recursively lists project paths without shell. To find filenames/paths, add input: clock (literal case-sensitive substring). Read a returned file path separately to inspect its contents. Directory listings are bounded and report truncation; narrow path/input when needed.\n");
        text.push_str(READ_EXCERPT_HELP);
    }
    if tools.iter().any(|t| t == "shell") {
        text.push_str("\nDepending on host policy, simple project inspection commands may run without a prompt against a bounded filtered snapshot: pwd, ls -a, cat FILE, head -n 20 FILE, wc -l FILE, grep -n -F PATTERN FILE, rg PATTERN DIRECTORY. Native read remains useful for project discovery. Supported 2–4-stage read-only pipelines (for example cat FILE | grep PATTERN | head -n 20) may use the same filtered snapshot, with stdin-only filters. Unsupported shell syntax, globs, metadata flags such as ls -l, unsupported options and private/outside paths retain exact-command approval. Do not add wrappers or operators to evade a restriction; snapshot limits require a narrower request or an explicit user rerun.\n");
    }
    text
}
/// Repair failures are bounded independently of productive agent/tool turns.
#[derive(Default)]
pub(crate) struct Repairs {
    recent: std::collections::VecDeque<bool>,
    consecutive: usize,
}
impl Repairs {
    pub fn record(&mut self, valid: bool) -> Option<String> {
        self.consecutive = if valid { 0 } else { self.consecutive + 1 };
        self.recent.push_back(valid);
        if self.recent.len() > 12 {
            self.recent.pop_front();
        }
        let failures = self.recent.iter().filter(|valid| !**valid).count();
        if !valid && (self.consecutive >= 3 || failures >= 6) {
            Some(format!("Action-format recovery paused after {} consecutive failures / {failures} failures in the last {} responses. No rejected action was executed. Review the recorded replies and model/protocol compatibility before continuing; valid workflow turns have no turn limit.", self.consecutive, self.recent.len()))
        } else {
            None
        }
    }
}

pub(crate) fn step_contract(step: &crate::config::Step) -> String {
    let deviations = step
        .deviations
        .iter()
        .map(|rule| rule.id.as_str())
        .collect::<Vec<_>>();
    format!("\nExecution contract · step {}\nRequired artifact outputs: {}\nAllowed deviation IDs: {}\nRegister required outputs with action: artifact, name: the exact output name, and content: the document. These are harness artifacts; no project file is required for them. Native write edits project source and does not register an artifact.\nAfter all required artifacts are registered, finish the step. A disabled native write tool does not prevent artifact registration. Report only a configured deviation for an actual blocker.\nFor a feature plan, trace the actual visible/used caller and constructor chain before proposing edits; distinguish unused instances from displayed ones. Recheck integration and required arguments against the approved plan before source writes. Earlier draft notes do not override source evidence or approved inputs.\n", step.id,
        serde_json::to_string(&step.outputs.required).unwrap(), serde_json::to_string(&deviations).unwrap())
}

/// The rejected assistant message is already retained in the conversation/history.
/// Return the exact bounded validation error, not another copy of the system prompt.
pub(crate) fn format_error(error: &anyhow::Error) -> String {
    let detail = format!("{error:#}");
    let mut excerpt = detail.chars().take(1200).collect::<String>();
    if excerpt.len() < detail.len() {
        excerpt.push_str(" [error excerpt; original response remains recorded]");
    }
    format!("Invalid YAML action (protocol format error): {excerpt}\nThe entire response was rejected: no action from it was executed and no artifact was stored by it. Rejected before tool dispatch; no tool was attempted. Earlier accepted results remain recorded; this error does not reset progress. This is NOT evidence that tools are unavailable.\nReturn exactly one valid YAML action, with no commentary or additional actions. Do not change the intended arguments or bypass a denial.")
}
pub fn correction(error: &anyhow::Error, tools: &[String]) -> String {
    format!(
        "{}\nWorkflow-enabled tool names: {}. Tool names belong under tool:, not action:.",
        format_error(error),
        if tools.is_empty() {
            "none".into()
        } else {
            tools.join(", ")
        }
    )
}

/// Registration state comes from the host, never from rejected assistant prose.
pub(crate) fn artifact_status(required: &[String], registered: &[String]) -> String {
    let pending = required
        .iter()
        .filter(|name| !registered.contains(name))
        .collect::<Vec<_>>();
    let accepted = required
        .iter()
        .filter(|name| registered.contains(name))
        .collect::<Vec<_>>();
    let next = if pending.is_empty() {
        "Required artifacts are registered. Finish only when the task is complete."
    } else {
        "Finish is unavailable while required artifacts are pending. When a document is ready, send only one action: artifact with its exact name and content. Wait for the host acknowledgement, then finish in a later response. Do not combine artifact and finish."
    };
    format!("Host artifact state: registered required outputs = {}; pending required outputs = {}. {next}", serde_json::to_string(&accepted).unwrap(), serde_json::to_string(&pending).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repairs_bound_failures_without_limiting_productive_turns() {
        let mut repairs = Repairs::default();
        for _ in 0..1000 {
            assert!(repairs.record(true).is_none());
        }
        assert!(repairs.record(false).is_none());
        assert!(repairs.record(false).is_none());
        assert!(repairs
            .record(false)
            .unwrap()
            .contains("No rejected action was executed"));
        let mut repairs = Repairs::default();
        for _ in 0..5 {
            assert!(repairs.record(false).is_none());
            assert!(repairs.record(true).is_none());
        }
        assert!(repairs.record(false).is_some());
    }
    #[test]
    fn every_prompt_example_is_a_separate_accepted_mapping() {
        let examples = SYSTEM
            .split("```yaml\n")
            .skip(1)
            .map(|text| text.split("```").next().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(examples.len(), 8);
        for example in examples {
            crate::tools::parse_action(example).unwrap();
        }
        let child = crate::child_agent::SYSTEM
            .split("```yaml\n")
            .skip(1)
            .map(|text| text.split("```").next().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(child.len(), 4);
        let state = crate::child_agent::State {
            draft: Some("Example report".into()),
            ..Default::default()
        };
        for example in child {
            crate::child_agent::parse(example, "declared-output.md", &state).unwrap();
        }
        for tool in ["read", "write", "shell", "web"] {
            let example = tool_example(tool).unwrap();
            assert!(SYSTEM.contains(example));
            let parsed = crate::tools::parse_action(example).unwrap();
            assert_eq!(parsed.action, "tool");
            assert_eq!(parsed.tool.as_deref(), Some(tool));
        }
    }
    #[test]
    fn context_examples_are_scoped_to_workflow_tools() {
        let help = tool_help(&["read".into()]);
        assert!(help.contains("tool: read"));
        assert!(help.contains("start_line: 20"));
        assert!(!help.contains("tool: shell"));
        assert!(!help.contains("tool: write"));
        let help = tool_help(&[]);
        assert!(help.contains("tool names: none"));
        assert!(!help.contains("```yaml"));
    }
    #[test]
    fn tool_named_actions_remain_invalid_and_receive_specific_corrections() {
        for tool in ["read", "write", "shell", "web"] {
            let error = crate::tools::parse_action(&format!("action: {tool}")).unwrap_err();
            assert!(error.to_string().contains(tool_example(tool).unwrap()));
            let reply = correction(&error, &[tool.into()]);
            assert!(reply.contains("no tool was attempted"));
            assert!(reply.contains("NOT evidence that tools are unavailable"));
        }
    }
}
