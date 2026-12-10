# Executable child contract — GL-021, version 1

Implemented on `feat/reviewer-guidance`, pending merge. This is the contract for the delivered bounded profiles, backed by [runnable workflow files](../examples/gl021/README.md) and scripted acceptance. It does not declare GL-021 complete, remove isolated editing/imports from its scope, or substitute a smoke test for the remaining cleanup/writer acceptance. Configuration/action details remain in [the executable-child guide](64-executable-read-agents.md).

## Declarations and outputs

The ordinary parent starts an executable child through a named task in a `parallel_review` step. A task without `agent` remains a frozen Markdown reviewer; existing review-only imports retain their own contract and cannot acquire executable capabilities.

```yaml
# Parent step front matter, after kind: parallel_review / tools: [] /
# verification: {type: none}
review:
  tasks:
    - id: correctness
      prompt: Gather cited evidence and report correctness risks.
      output: correctness.md
      agent: {workflow: gl021-worker}
    - id: safety
      prompt: Report safety risks and uncertainty from supplied evidence.
      output: safety.md
      agent: {workflow: gl021-worker}
```

A reusable definition resolves to an acyclic success chain of declared stages. Inputs select earlier logical steps only; `previous` means the previous logical step, and human gates have no output. Nested wrappers inherit only their selected caller reports and namespace intermediate steps/reports. Their final export is the only output selected by following outer steps. The enclosing child publishes only its final mapped report, never intermediate reports. All required root children must retain reports before the parent publishes the batch and advances.

| Child stage | Accepted behavior | Local output and authority |
| --- | --- | --- |
| `agent`, `tools: [read]` | One YAML `tool: read`, `artifact`, `finish` or `ask_user` action at a time | One declared report; native project read subject to policy, anchored paths, privacy and resource checks |
| `agent`, `tools: []` | YAML report/question actions | One declared report; no tool adapter, including no native reads |
| `command`, `tools: [shell]` | Exactly the configured command; no model interpolation | One captured stdout/stderr report after exit zero; exact shell policy/approval and existing sandbox apply |
| `human`, no tools | Explicit decision on exact selected input snapshots | No output or inference; approval does not certify a later report, edit or measured result |
| `review`, no tools | 2–4 independent immutable supplied-evidence-only Markdown requests | One bounded advice bundle; no tool interpreter, additional files, imports or executable member agents |
| `child_workflow`, no tools | Static reference to another allowed chain | One explicit final export; qualified steps/private intermediate reports, no extra Engine, lease or worker pool |

Every stage requires explicit/inherited `verification: {type: none}`. A child chain ends with an agent report. Native checks, network tools, arbitrary shell actions from agents, live-project writes, branching/deviations and model-selected delegation are not accepted profiles. A static command can collect an exit status, but that is not automatic verification of the user's goal. Parent workflow verification remains separate. Unsupported declarations fail before inference; no model text can upgrade a capability.

## Identity, scheduling and ownership

| Identity or bound | Contract |
| --- | --- |
| Parent identity | Real project/session, active branch, parent workflow/step and durable parent attempt UUID |
| Child attempt binding | Parent attempt UUID plus declared task ID; independent saved child state, not a second session or a separate top-level `step_attempts` row |
| Live child execution | A fresh run UUID on each live continuation, bound to the current parent owner |
| Stage | Current resolved/qualified child step, with independent conversation and retained completed-stage history |
| Approval | Actual parent workflow/step/attempt plus qualified child origin, fresh scope/request IDs and revocable owner-bound lifetime; provenance alone grants no permission |
| User question | A fresh question UUID bound to session/branch/parent attempt/child; a literal reply cannot answer another question or become a workflow command |
| Root fan-out | 2–4 declared tasks, at most two scheduled child jobs at a time |
| Physical inference | At most two locally active review-purpose requests across those jobs and their internal review groups; released before provider retry waits |
| Static chain/reference bounds | At most sixteen expanded stages; parent plus at most three referenced definitions along a path; cycles refused |
| Names and prompts | Qualified step IDs fit 64 bytes; wrapper namespaces fit 1–16 ASCII alphanumeric/hyphen/underscore bytes; expanded stage prompts fit 8192 UTF-8 bytes |
| Shared capacity | Every actual model attempt, including failures/retries, enters the parent's usage/pricing/budget ledger; no separate child allowance or model-response-count cutoff |
| Steering inbox | Up to eight guidance messages per parent review-group attempt; each is 1–8192 bytes. A question reply is 1–32768 bytes, with one queued reply per question |

The parent holds the sole project/session execution ownership. Children borrow constrained adapters and revocable contexts; no child receives a mutable parent Engine or unrestricted Tools. A child's process grants expire with its execution/stage scope; one child's reply, once grant or persistent-confirmation request cannot settle another's prompt. Persistent user grants keep their declared scope and never override a deny policy.

Parent Stop invalidates future child work; selected-child Stop addresses only that child's live run. In-flight model calls finish local usage/trace handling and owned command processes are joined for cleanup. Remote processing/billing can remain uncertain after cancellation. Unconfirmed sandbox cleanup retains the existing recovery/quarantine blocker; a released ordinary owner record does not mean the project is safe to execute again.

## Lifecycle and durability

```mermaid
stateDiagram-v2
    [*] --> Prepared: validate declarations and bind inputs
    Prepared --> Running: parent ownership and fresh child scope
    Running --> Waiting: permission, human gate or user question
    Waiting --> Running: valid live decision
    Waiting --> Paused: Stop, decline or owner expiry
    Waiting --> Prepared: scoped reply and explicit continuation
    Running --> Paused: Stop, provider failure or budget blocker
    Paused --> Prepared: explicit continuation and drift validation
    Running --> Uncertain: command intent without confirmed result
    Uncertain --> ReplayRefused: inspect evidence and resolve recovery
    ReplayRefused --> [*]: old continuation does not execute
    Running --> Retained: final declared report saved
    Retained --> Published: all required siblings retained and context unchanged
    Published --> [*]: parent consumes exact published versions
```

A prepared request stays immutable in flight. Confirmed model/tool results, drafts, completed stages, reviewer results and pending questions are checkpointed at their existing atomic boundaries. Replies and guidance have durable inbox records; applying and acknowledging them shares the child checkpoint transaction. Publication of required root reports and the verification continuation is transactional. A failed save/commit restores the live supervisor frame as well as rolling back database changes.

Continuation revalidates the actual branch/attempt, definition/includes, approved inputs, ownership and relevant project source. It reuses confirmed reads, completed stages, reviewers and sibling reports. Unanswered old permissions are never replayed as decisions: a new live request needs fresh scoped authorization unless an applicable persistent policy/grant already authorizes it.

A confirmed nonzero command exit is retained and blocks the child; explicit continuation may retry that command after authorization. A command intent with no confirmed result is uncertain, including when result persistence failed. It refuses replay. Inspect its evidence and sandbox recovery state; resolve uncertainty before deliberately starting a fresh attempt. There is no exactly-once remote inference or sandbox-cache-effect guarantee.

Guidance targets the whole selected child and grants no tools. Agent guidance applies at safe boundaries. Static commands remain unchanged. Review requests freeze at group preparation; later guidance stays recorded and reaches the consumer agent without rewriting those requests or regenerating retained reviews. Completed human gates approve their pinned input versions, not later outputs.

## Explicit source-only workspace preparation

For an idle, current, unfinished executable child, a user can now prepare and inspect a retained private source copy:

```sh
greenlight child-workspace-prepare SESSION CHILD
greenlight child-workspace-show SESSION WORKSPACE_ID
greenlight child-workspace-discard SESSION WORKSPACE_ID --yes
```

The prepare command is explicit approval to capture the permitted source set. It acquires project/session control, validates the saved checkpoint before and after bounded capture, and records the session, branch, parent step, attempt, child, checkpoint, source/configuration fingerprint and preparing control token. The control token is provenance, not reusable authority. Each copy has a fresh identity and its own files; original Git, private settings/state, credentials and generated dependencies follow shared snapshot exclusions. A host history event authenticates the private manifest's digest. Tampered/unpublished receipts, cross-session/branch references, invalid IDs and stale source are refused.

This increment is source-only staging: preparing a copy does not retarget a child's reads or enable a write tool, process execution or live import. Existing continuation behavior remains unchanged. Inspection reports whether the retained copy still matches its baseline; manual changes in the copy are not verified or imported. Runtime selection of the copy and the narrow write adapter remain GL21-F work.

Failed captures discard only their own inactive unpublished temporary copy. A crash or uncertain publication can leave an orphan; no automatic orphan cleanup or inferred execution authorization is provided. Published copies are retained for review across reopening. Explicit discard requires idle project/session control and confirmed sandbox cleanup, records a tombstone before removing the copy, and preserves provenance in history. If removal fails, the workspace remains invalidated and the command reports the retained-files error. No process may currently attach to these source-only copies; the future writer executor must add its own workspace-use binding before that changes.

## Interaction and current CLI limits

The child inspector shows current step/status/profile and saved reports/errors. `[v] Child conversation` opens a frozen capture of saved conversations, host stages, reviewer requests, tool results and correlated provider records; `[R]` explicitly refreshes it. Missing records are labelled unavailable, never invented as reasoning or successful execution.

The TUI exposes selected-child Stop, Continue, Guide and question Reply actions. An idle TUI reply send starts selected-child continuation; a reply sent while other work is active queues for explicit continuation. Other child drafts/progress remain scoped. Permission and human-decision modals are independent of navigation and freeform replies.

CLI inspection/control includes `reviewers SESSION --job CHILD --conversation`, `stop-reviewer`, `guide-reviewer`, `continue-reviewer` and `reply-child SESSION CHILD QUESTION --message-file FILE`. CLI reply only queues literal text; it does not dispatch. Live permission and human-gate decisions also work through an interactive Unix terminal (stdin and stderr must be terminals, with normal line input). Each foreground prompt identifies its workflow, parent step and qualified child/stage; human gates display their exact saved documents. Type one displayed key followed by Enter. Only one prompt reads input at a time; queued and active waits observe Stop/context expiry. Controls in displayed evidence are escaped, and typeahead/partial input is discarded at each decision boundary. Invalid choices do not become denials; disconnect/closed input records no decision. Another terminal can use the existing selected-child Stop command; Ctrl-C exits the CLI process. Noninteractive human-gate plans and command-ask plans refuse before dispatch; noninteractive native reads still require explicit read allow/deny policy. Freeform question replies remain explicit saved-question commands, separate from permission decisions.

## Source and workspace policy

Parent goal, project instructions, selected artifacts and explicitly supplied parent evidence are context. Native reads stay inside the permitted project and deny known private-state/credential paths and path/symlink escapes. Static commands use the existing read-only project sandbox, with no inherited credentials/network/host user services and an existing writable cache. That sandbox is not a general isolated writing workspace or an offline dependency-installed verification environment.

Source checks happen at execution boundaries; read-only children do not have an atomic whole-project source snapshot. Concurrent manual changes can block continuation/publication. No current child profile may mutate live project source or import proposed edits. Source restore, command cache effects and branch pointers are separate facts.

For GL21-F, any future writing child must use its own bounded approved source snapshot/workspace with private-state/credential exclusions. Proposals and verification evidence stay reviewable without touching live source. Only the parent may import user-selected changes through guarded native journal operations, checking live preimages and preserving unrelated user edits. Conflicting proposals and uncertain cleanup must block the affected import; whole-workspace atomic rollback is not promised. These are frozen constraints for F, **not an implementation or scope cut**. Workspace formats, writable adapters and import/conflict UI remain to implement.

## Acceptance and remaining work

The [actual example files](../examples/gl021/README.md) drive `child_contract_tests`, with real project reads, reversed independent permission/human decisions, independent review requests, a durable literal question reply, guidance, source-drift refusal, reopening without repeated work and final parent consumption. The separate profile suites cover Stop, provider failures, shared budgets, stale/private scope and command intent/result failures. All scripted providers use no paid inference.

The [completion plan](63-gl021-completion-plan.md) remains authoritative. Isolated writing/workspace-drift/import/conflict/cleanup work, and final review/merge remain open. Current command lifecycle acceptance now includes abrupt parent exit, real process cleanup, a missing-completion-evidence quarantine fixture, explicit recovery without execution and refusal of uncertain replay. The initial Bubblewrap UID-map failure came from Codex's outer command sandbox. The real child start/selected-Stop and privacy-isolation smokes now pass outside that outer sandbox with Greenlight isolation still enabled; no host fallback was used. Full durable approval-coverage reporting remains the separately tracked GL-026 rather than a new gate silently added here.
