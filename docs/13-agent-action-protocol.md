# Agent action protocol — authoritative field reference (current v0.1)

**Status:** documentation of the **currently implemented** model-to-harness YAML contract. This is the canonical **human-readable reference for agent responses**, not a second permitted YAML syntax. The runtime implementation remains the enforcement authority: [`src/tools.rs`](../src/tools.rs) (`AgentAction`, `parse_action`, `Tools::call`), [`src/activity_titles.rs`](../src/activity_titles.rs) (title validation), [`src/engine.rs`](../src/engine.rs) (action dispatch) and [`src/agent_protocol.rs`](../src/agent_protocol.rs) ([compiled coding-agent prompt](prompts/coding-agent-v1.md), tool examples and corrective feedback). If this file, the prompt and the parser disagree, **the running code determines what is accepted** and these sources should be reconciled.

Scope: *one model response describing one action*. This document is **not** the schema for `greenlight.yaml`, `workflows/*/workflow.yaml` or step Markdown frontmatter; those are independent authoring interfaces covered by [`02-workflow-format.md`](02-workflow-format.md) and the strict serde types in `src/config.rs`. The deviation detector's `detected`/`reason` response is likewise a separate internal schema.

## Registered MCP tools

A workflow-enabled registered external tool uses `action: tool`, its exact namespaced alias and an `arguments` object matching the advertised input schema:

```yaml
action: tool
tool: mcp.issues.lookup
arguments:
  issue_key: GL-022
```

This alias/argument example is illustrative, not a built-in tool. `arguments` is valid only for namespaced MCP calls; native `input`, `path`, range/query, content/artifact and deviation fields are invalid on these calls. Typed JSON-compatible arguments are bounded to 16 KiB/depth 64 before schema validation. Root project/workflow registration, live ownership, host approval and transport/ledger limits all apply. Server descriptions, annotations and results are untrusted data; remote effects are not native project edits or verification. See [MCP configuration, runtime and remaining work](75-mcp-capability-and-permission-design.md#mcp-3b-delivery--guarded-root-workflow-tools).


## 1. Wire format and validation

- Each coding-agent response describes **one YAML mapping**. The prompt requests a plain mapping or one `yaml` / `yml` fence without surrounding prose. The runtime also recognizes an unlabeled fence. For compatibility, the runtime can extract one unambiguous fenced mapping surrounded by ordinary commentary; it never searches prose for a bare action. The YAML parser also accepts its JSON-compatible mapping syntax, but a `json` fence is not part of the contract.
- `action` is required. It must be one of **`tool`**, **`artifact`**, **`deviation`**, **`finish`**. There is no fifth action called `thought`, `plan`, `message` or `progress`.
- All other defined properties are optional **strings at deserialization time**. The parser checks required tool/action fields before dispatch: nonempty tool/path/input/name/deviation ID where applicable, and present content for writes/artifacts (empty content is allowed). Host policies, paths and workflow enablement are still checked by their normal handlers. `activity_title` also enforces the bounded plain-text rules in section 4 during parsing; non-string values are rejected rather than coerced.
- **Unknown property names are rejected** by `serde(deny_unknown_fields)`. Currently, extra *known* property names on the wrong action type may deserialize but be ignored (for example, `tool: read` on a `finish`). **Do not rely on this**. A stricter action-specific union/schema is a future compatibility improvement.
- Fences close on their own unindented delimiter line. Indented fences inside YAML literal file/artifact content remain data. Multiple fenced blocks, action-like mappings outside the fence, multiple YAML documents and unfinished thought/analysis wrappers around an action are rejected as ambiguous. Raw responses remain recorded unchanged; only the selected mapping is dispatched.
- A malformed/unknown action produces a recorded `protocol.error`; the model is asked to emit a valid action. There is no fixed response-count cutoff; cancellation and provider failures still stop execution. Missing required fields now enter the same correction path before any tool dispatch. Corrections distinguish format rejection from authorization/execution failures, recommend literal block scalars for colon-containing/multiline strings, and bound echoed error detail while retaining the full original response.
- There is **no protocol version field** currently. `schema_version`, `title`, `confidence`, `reasoning`, etc. are **not accepted**. The optional `activity_title` annotation is supported as specified below.

### Complete list of currently permitted top-level fields

| Field | YAML type | Required where? | Implemented meaning |
| --- | --- | --- | --- |
| `action` | string | **Every response** | Discriminator: `tool`, `artifact`, `deviation` or `finish` |
| `activity_title` | string or null | Optional on **any action** | Bounded model-authored intent annotation, never permission or proof of execution; see section 4 |
| `tool` | string | `action: tool` | Tool name: `read`, `write`, `shell`, `web`; also must be enabled by the step and host policy |
| `input` | string | Required for shell/web; optional directory-read filter | Exact shell command, web-search query, or literal directory-path substring filter |
| `path` | string | `tool: read` or `tool: write` | Project-relative file or directory path (`.` for root on reads), subject to path checks |
| `content` | string | `tool: write` or `action: artifact` | Full replacement file content for a native write, or the complete registered artifact body |
| `name` | string | `action: artifact` | Session artifact name (relative name/path with no `..` or absolute components) |
| `summary` | string | Optional for `finish`, `deviation` | Human-readable completion summary or blocker/evidence narrative; an omitted value becomes empty in current handling |
| `deviation_id` | string | `action: deviation` | Named deviation; it should match a configured rule for normal handling |

**Only these nine keys are currently recognized.** Requiredness in the table is **semantic**, not an independent per-action serde schema.

For directory discovery through `read`, including filtering, privacy rules and limits, see [native file discovery](36-native-file-discovery.md).

## 2. Actions

### 2.1 Tool requests

**Read a file**:

```yaml
action: tool
tool: read
path: src/lib.rs
```

Reads a UTF-8 file under the project root, up to 100,000 bytes. Permission defaults to `allow` for read but can be configured otherwise. Sensitive paths and traversal are restricted.

**Write a file**:

```yaml
action: tool
tool: write
path: src/lib.rs
content: |
  pub fn answer() -> u32 {
      42
  }
```

`content` is the **complete new file**, not a patch. The write is limited to 100,000 bytes, existing parent directories and checked project-relative paths. The harness compares old/new content, previews a diff, asks permission when policy requires, and rechecks for concurrent changes before applying. It durably records original/intended contents before atomic replacement and completes the journal before returning success. Interrupted writes require explicit `recover-writes` reconciliation; conflicts preserve manual edits and block execution. See [native edit history](07-edit-history.md). Explicit restore operations retain separate crash-consistency limitations.

**Run a command**:

```yaml
action: tool
tool: shell
input: cargo test
```

The exact command goes through an approval policy and the mandatory Bubblewrap sandbox: project files mounted read-only, no network and private HOME. A shell command cannot be used to modify project source and will not be captured as a native edit.

**Web search**:

```yaml
action: tool
tool: web
input: Rust serde_yaml deny_unknown_fields
```

Uses the configured Brave Search API (requires its API key), independently permissioned, with returned text treated as untrusted.

**Common semantics:** the step must enable the selected tool; configured `deny` wins over saved approvals; `ask` requests a decision. Tool responses and failures are recorded and sent back to the model as facts. `tool` actions do **not** complete a workflow step.

### 2.2 Register an artifact

```yaml
action: artifact
name: investigation.md
content: |
  # Investigation

  Root cause: ...
  Evidence: ...
```

Registers a named, versioned **session artifact** with the current producing step and branch. This is **not** a filesystem write. The content can be multiline Markdown. The name must be safe and relative. The registered body is limited by `session.max_artifact_bytes` (100,000 bytes by default). Registering an artifact does not advance the workflow; a `finish` action is still necessary.

The store syncs the immutable blob before publishing its artifact database record and `artifact.created` event together in a SQLite transaction. Failed publication does not leave a success event. A crash before commit may leave an unreferenced blob; cleanup and repair of older inconsistent histories remain separate work.

### 2.3 Report a deviation

```yaml
action: deviation
deviation_id: architectural_blocker
summary: |
  The approved approach cannot satisfy the step.
  Evidence: ...
  Options: ...
```

The model reports a blocker; **it does not choose** whether to retry, jump or stop. The engine looks up `deviation_id` among the step's declared deviation rules, optionally runs an independent detector, then applies the configured `pause`, bounded `retry` or `goto`. An unconfigured ID is reported as an unconfigured deviation and blocks the step. `summary` is optional to the parser but should provide evidence and options.

Each report invokes its configured detector at most once. An accepted report is routed without rechecking. A rejected report is logged and returned to the same agent conversation without routing; malformed responses or detector failures block. Rules without detector prompts do not make a detector request. See [deviation detection](01-execution-contract.md#deviation-detection).

### 2.4 Finish the current step

```yaml
action: finish
summary: |
  Implementation complete; see implementation-report.md.
```

Requests completion of **the current step only**. The harness checks that every required output artifact was registered **during the current step run** and runs the resolved verification policy. Failure becomes a deviation/blocker, not successful completion. If checks pass, the harness records `step.completed` and follows the workflow's declared `transitions.success`, if any. The model's `summary` is **not verification evidence** by itself.

## 3. What the model does *not* control through these fields

| Concern | Actual owner |
| --- | --- |
| Next step, branch, retry count, goto target | Workflow definition and Rust engine; not `finish.summary` or a model-invented `next_step` |
| Tool availability | Workflow/step `tools` and runtime permission policy |
| Approval lifetime or global grants | Human decision plus permission store; not an action-provided `approval_scope` |
| Required artifacts and verification | Step/workflow configuration and harness |
| Agent/harness model choice | Provider config, step override and CLI, not a response `model` field |
| Direct source modifications | The permissioned native `write` tool; `artifact` only stores registered content |
| Restart, restore or fork | Explicit CLI/TUI control paths with safety checks; no arbitrary `action: restart` |

## 4. Optional activity title (implemented)

Any coding-agent action may include a concise, model-authored description of intent. Existing responses that omit it remain valid and keep the existing factual activity cards. There is no additional model request or summarizer. Verification and deviation-detector responses retain their separate schemas.

Example:

```yaml
action: tool
activity_title: Exploring call sites
tool: read
path: src/lib.rs
```

- Omission or YAML `null` means no annotation. A supplied value must be a string; numbers, booleans, collections and duplicate keys are invalid.
- Trim surrounding whitespace, then require **1–80 Unicode scalar values** (not bytes or terminal columns). Empty/whitespace-only titles are invalid. Titles render literally, without Markdown interpretation.
- Reject control characters (including tabs, newlines, ANSI/OSC and C1 controls), soft hyphen, Arabic letter mark, Mongolian vowel separator, U+200B–U+200F (including zero-width joiners), U+2028–U+202E, U+2060–U+206F and U+FEFF. Validation rejects the action instead of silently rewriting the title; the normal `protocol.error` retry consumes a turn. Raw model output remains recorded for audit and terminal-safe inspection.
- After parsing and input-approval checks, record a distinct **`activity.title`** JSON event with `model_event` (the exact `model.output` event ID) and normalized `title`. Record it **before action dispatch**, so it can appear while approval is pending or even when the requested tool is denied or fails. A later recording/action failure does not retroactively turn intent into execution.
- The default TUI shows **Agent intent · Exploring call sites**, with an informational tone and a model-authored/not-execution-evidence label. Enter expands the annotation and original model response. Full/raw history retains both original records. `F` can match titles. Copy/editor exports include the recorded response when expanding the card.
- Validate annotation links against branch-visible responses, action/title agreement, step/order, attempt/fork boundaries and duplicate sources. Invalid links stay visible as diagnostics. No backfill is inferred from old raw model output.
- The annotation never grants tools, writes, workflow transitions or verification success. It is excluded from selected verifier/detector evidence. Factual tool, artifact and verification cards remain separate, including when an agent claims “All tests passed.”
- Keep `action` limited to **one operation per response**. A step may accumulate successive titled responses as work progresses; there is no separate title action, multi-action phase protocol or independently timed phase lifecycle.

## 5. Related but separate YAML interfaces

| YAML surface | Implemented schema / reference | Difference |
| --- | --- | --- |
| Root `greenlight.yaml` | `Config`, `ProviderConfig`, `SessionConfig`, `Permissions`, `Notifications` in [`config.rs`](../src/config.rs) | Configures default provider, budgets, policies and notifications |
| Workflow `workflow.yaml` | `Workflow`, `StepDefaults` in [`config.rs`](../src/config.rs); [workflow format](02-workflow-format.md) | Declares graph, start and defaults |
| Step Markdown frontmatter | `Step`, `Inputs`, `Outputs`, `Verify`, `Deviation`, `Transition` in [`config.rs`](../src/config.rs); [workflow format](02-workflow-format.md) | Defines step kind, selected artifacts, constraints, verification, deviations and transitions |
| Deviation detector result | `Detection { detected: bool, reason: String }` in [`engine.rs`](../src/engine.rs) | Internal response from an independent check, **not** a coding-agent action |
| Agent action response | `AgentAction` in [`tools.rs`](../src/tools.rs); **this document** | Requests exactly one runtime operation or step completion/deviation |

## 6. Maintenance rules for a genuine ground truth

The [manager JSON interface](20-conversational-coordinator.md#manager-output-contract) is separately validated by the [read-only Q&A runtime](21-manager-qa.md). Its `schema_version`, `snapshot_id`, `step_id`, `answer` and `forward` fields/actions are not new accepted coding-agent YAML. A manager forward is currently an unexecuted proposal. Do not reuse the manager prompt as the coding prompt.

1. **Update this document in the same PR as any field or action semantics change**; document whether the field is required, ignored on other actions and visible in history.
2. Keep the engine's `PROTOCOL` prompt and `AgentAction` aligned. Ideally generate the prompt from a shared protocol declaration, or add tests that compare a canonical fixture/table to the accepted parser fields.
3. Add success/failure fixtures for each action and invalid combinations: unknown keys, missing required fields, wrong tool, wrong types, extra fence commentary and invalid paths.
4. Favor a tagged per-action enum or explicit post-deserialization validation if we later need to reject action-inapplicable known fields; **do not** quietly tighten parsing without compatibility tests.
5. Distinguish **documented/implemented** from **proposed** extensions. The runtime remains the executable authority while this file provides the stable human-facing contract.

## Format rejection is not tool unavailability

`action: read`, `action: write`, `action: shell` and `action: web` are rejected. They are not aliases that the harness silently executes. A request must use `action: tool` and the separate `tool` field, with its required path/input/content fields. The compiled prompt shows separate complete YAML examples, and step context repeats examples only for workflow-enabled tools.

Format feedback states that the rejected response attempted no tool, supplies the valid action names and a tool-specific syntax example, and asks for the original intended fields. A corrected request still goes through the step allowlist, host policy, approvals, private-path checks and sandbox. A disabled tool is a workflow restriction; denial is an authorization decision; execution errors can reflect paths, credentials or the sandbox. An execution error must not claim that nothing ran if it may have started. None of these establishes that all tools are missing.

Previous model-authored artifacts claiming only `artifact` and `finish` exist are not authoritative capability declarations. Historical artifacts are retained unchanged; the current protocol and recorded outcomes govern a new attempt.


## Bounded recovery and context

Malformed action replies pause the attempt after three consecutive failures, or six failures among the latest twelve replies. Rejected actions never dispatch tools. Valid turns have no count limit. A leading orphan `</think>`, `</analysis>` or `</reasoning>` marker may precede an explicit YAML fence; unfinished thinking blocks and ambiguous multiple actions remain rejected.

Each step receives the exact required artifact names and configured deviation IDs. Required reports use `action: artifact`, including when native project writes are disabled. On another attempt, up to three latest same-step artifacts can be supplied as unapproved draft references, with at most 24,000 bytes of bodies within the assembled-context budget. These references neither satisfy new outputs nor transfer approvals. Recorded native-write paths are hints to reread current files, not evidence of their current contents.

`session.max_conversation_bytes` defaults to 256,000 bytes and must be positive. Before each coding-agent request, the runtime checks the serialized message list and pauses if it exceeds this budget. This is a byte guard, not a token count or adaptive compaction. Increase the configured budget or reduce inputs before starting another attempt. Artifacts, history and already-applied edits survive these pauses; pausing does not roll back source changes.

## Project inspection profile

Simple supported shell calls can use GL-012's [project inspection profile](46-project-inspection-permissions.md) when enabled by host policy. These run as fixed argument vectors in a filtered temporary view inside Bubblewrap. Workflow tool enablement, sensitive-path checks and explicit denies remain authoritative. Unsupported forms retain exact-command approval; no command-name or prefix grant is introduced.


## Rejected batches and artifact registration

A rejected response has no effects: none of its actions run and none of its artifacts are stored. Earlier accepted actions remain recorded; rejection does not reset work. Root and child correction feedback includes the host's registered/pending required outputs. Assistant prose claiming registration, including text from a rejected response, does not alter that state.

Submit one artifact action, wait for host acknowledgement, then finish in a later response. A root finish with missing required outputs receives the same bounded format/contract recovery allowance. Repeated premature finishes stop through the existing `missing_artifact` deviation path after recovery is exhausted; configured detectors/routing still apply. The parser never splits a multi-action response or executes its first block automatically. Permissions, required outputs and verification remain enforced.
