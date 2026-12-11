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

## Private child workspaces and inline writers

For an idle, current, unfinished executable child, a user can now prepare and inspect a retained private source copy:

```sh
greenlight child-workspace-prepare SESSION CHILD
greenlight child-workspace-show SESSION WORKSPACE_ID
greenlight child-workspace-discard SESSION WORKSPACE_ID --yes
```

The prepare command is explicit approval to capture the permitted source set. It acquires project/session control, validates the saved checkpoint before and after bounded capture, and records the session, branch, parent step, attempt, child, checkpoint, source/configuration fingerprint and preparing control token. The control token is provenance, not reusable authority. Each copy has a fresh identity and its own files; original Git, private settings/state, credentials and generated dependencies follow shared snapshot exclusions. A host history event authenticates the private manifest's digest. Tampered/unpublished receipts, cross-session/branch references, invalid IDs and stale source are refused.

Preparation alone is source-only staging. To declare an inline writer in a parent task, use:

```yaml
agent:
  tools: [read, write]
```

This bounded writer profile pauses before its first inference request until the user prepares and explicitly binds its copy:

```sh
greenlight child-workspace-bind SESSION CHILD WORKSPACE_ID
greenlight continue-reviewer SESSION CHILD
greenlight child-workspace-diff SESSION WORKSPACE_ID
```

Prepare and bind each child's copy in that order; binding advances the saved checkpoint identity, so copies prepared against an older checkpoint cannot be newly bound. The original attempt, messages and siblings are preserved. Binding requires an unstarted inline writer and an unchanged authenticated copy. Read-only children cannot gain writes through binding, and reusable/nested writer definitions are not supported in this increment. Preparation/binding/diff review are available in the CLI and TUI; child permission/Stop/Continue/conversation controls remain independent.

Bound native reads and writes address only that child's private source directory. The parent's existing read/write policy still applies, through fresh scoped grants and cancellable/joined permission waits. Supported proposals are additions/edits of regular non-executable UTF-8 files up to 100KB with existing parent directories. The model response/conversation limits may impose smaller effective bounds. Deletion, chmod/executable-file edits, binary edits, directory creation, private/outside/sibling paths, symlinks, shell/check execution and delegation are refused. Adding or editing a script's text cannot execute it; no project code is run by this profile. `artifact` still stores only the declared report.

A separate retained baseline supplies review diffs. The checkpoint binds the workspace ID, source directory device/inode and digest of its progress manifest. The adapter checks copy contents/modes, excluded-path additions and progress before inference/tool actions and after provider returns; writes recheck after permission. A write advances private file/progress state before its conversation checkpoint commits. A crash or failed checkpoint in between produces a head/preimage mismatch and stops before further inference or replay; no exactly-once or automatic rollback claim is made. Inspect uncertain files and start a fresh attempt/workspace. Reopening after a confirmed write reuses it and retains sibling progress.

`child-workspace-show` distinguishes unbound staging from bound proposals. `child-workspace-diff` displays current copy changes against the authenticated baseline, including any manual edits; it escapes terminal controls and is a display diff, not an export for applying directly. Deletion/binary/executable/oversized changes are labelled unsupported. No changes are imported, no checks are implied, and child completion establishes no measured improvement. Guarded imports and conflict selection are described below.

Failed captures discard only their own inactive unpublished temporary copy. A crash or uncertain publication can leave an orphan; no automatic orphan cleanup or inferred execution authorization is provided. Published copies are retained for review across reopening. Explicit discard requires idle project/session control and confirmed sandbox cleanup, records a tombstone before removing the copy, and preserves provenance in history. If removal fails, the workspace remains invalidated and the command reports the retained-files error. No child subprocess may attach to these copies. Native adapter use is covered by the parent project/session lease and joined blocking tasks, so discard cannot run concurrently with a live writer. Unknown cleanup retains/quarantines ownership as before.

## Guarded live imports and competing proposals

Only the user can import private proposals; no model tool or workflow-completion action performs an import. Prepare/bind/Continue and review diffs first, then compare the retained group's confirmed proposals:

```sh
greenlight child-workspace-diff SESSION WORKSPACE_ID
greenlight child-workspace-conflicts SESSION WORKSPACE_ID
# Copy the confirmed proposal head printed by conflicts:
greenlight child-workspace-import SESSION WORKSPACE_ID --head HEAD --file path/to/file
# Repeat --file to select additional files (1..32 distinct literal paths).
```

Import requires an idle project/session, confirmed sandbox cleanup, an authenticated workspace selected by the latest saved state of its original child group, a matching attempt/configuration fingerprint and the exact `--head`. It rechecks copy contents/modes, immutable baseline, source-directory identity and checkpoint-pinned progress. Manual/unpublished/uncertain copies are reviewable with diff but cannot bypass that confirmation. A changed head requires another review. Retained earlier groups remain importable after the pipeline advances to a later group/attempt; same-branch identity and live preimages still apply. Conflicts are compared among siblings of the selected recorded group. The per-workspace aggregate proposal evidence budget is 4 MiB; source/UTF-8/file-type limits still apply.

The full file selection is checked before its first mutation. Each selected file must be a supported pending addition/edit whose live text preimage and non-executable status still match the retained baseline. Newly created live files, symlinks, executable-mode drift and later user edits refuse the selection. Unrelated live files/edits remain untouched; imports do not demand an unchanged whole project. Native write rechecks preimages and executable constraints at its durable intent and replacement boundaries.

Different confirmed proposals for a selected path are reported with their children/workspace IDs. Byte-identical proposals against the same preimage are not conflicts. To choose the selected workspace over competing proposals, review their diffs and explicitly add `--choose-conflicts`; this never bypasses live drift, an unknown peer state or a stale head. An explicitly discarded peer copy is withdrawn; a missing/tampered/uncertain peer is not silently ignored. Choosing a different proposal after one was already imported still fails its old live preimage. Use manual resolution/new attempts rather than automatically overwriting the first choice. No three-way merge is performed.

Each file uses the parent's existing native journal, so ordinary Edits/diff/guarded restore controls apply. The native write intent and its `file.write-origin` association commit together before mutation. The association retains the workspace, child, original attempt, confirmed workspace head/run and import selection ID. `workspace_run` identifies the confirmed run that produced the selected snapshot head; the child's conversation retains earlier writes too. No extra inference or verification is performed, and imports require fresh validation. Pending child continuations can be invalidated by the resulting live-source change.

Inspect results, including after any error:

```sh
greenlight child-import-status SESSION WORKSPACE_ID
```

Status reads a consistent journal snapshot and distinguishes completed, cancelled, pending and unattempted files for each selection. A selection without its final summary is labelled incomplete/summary-unavailable; per-file intents remain authoritative. Files commit independently. If a later file fails or cancellation is observed before the next file, earlier completed files stay imported; there is no batch rollback. A current file may have changed before its journal completion failed. Use `recover-writes` to reconcile pending intents, then inspect status before explicitly selecting remaining files. Reconciliation preserves the originating child association. Completed paths cannot be imported again from the same workspace, even if a summary failed or a user later restores their old contents; use a fresh attempt/workspace when a new application is intended. Copies stay retained until explicit guarded discard.

### TUI workspace controls

Open **More → [w] Workspaces** to browse retained copies. From **Reviewers**, select an eligible unstarted inline writer and press **[w] Workspaces**, then **[p] Prepare copy**. Preparation captures its checkpoint; **[b] Bind copy** is a separate confirmation, followed by explicit **[t] Continue child**. Preparation and binding dispatch no model request. The page labels copies by child, step, ordinal and creation time; internal identities remain in explicit status evidence.

Arrows select a copy; **Enter/click** opens its frozen file list and then a diff. **Space** selects individual files (none initially), and **[i] Review import** captures the exact workspace, proposal head and selected paths. Competing proposals list the other child names and require **[o] Choose this copy** before **[y] Confirm** or a fresh Confirm click. Enter never applies a mutation. **[n]/Esc** cancels; **[h] Help** owns input above confirmation. Permission/human decisions retain priority. Confirming a conflicting copy cannot bypass live drift or head validation.

The compact footer shows immediate actions; **More** contains additional contextual controls. **[u] Import status** reads durable results; **[R] Refresh** deliberately clears file selections and captured heads. Passive polling never recaptures a reviewed proposal. Session/branch changes clear the review and confirmation. All mutations run in the existing worker under parent control and revalidate the captured scope; no new scheduler or authority is introduced. Errors return to the review/status page. Successful imports appear in the native Edits tab.

**[x] Discard copy** requires its own confirmation with captured permitted-source bytes and directory identity. Late changes refuse rather than deleting an unreviewed copy. Excluded/unsupported source entries prevent this bounded confirmation; inspect them and use the explicit CLI discard if appropriate. Discard never reverts live imports. Discarded copies with import history remain visible for read-only status; untrusted metadata is visible with mutations disabled. Per-file partial success and uncertain writes retain the CLI recovery rules above; no batch rollback is implied.

## Interaction and current CLI limits

The child inspector shows current step/status/profile and saved reports/errors. `[v] Child conversation` opens a frozen capture of saved conversations, host stages, reviewer requests, tool results and correlated provider records; `[R]` explicitly refreshes it. Missing records are labelled unavailable, never invented as reasoning or successful execution.

The TUI exposes selected-child Stop, Continue, Guide and question Reply actions. An idle TUI reply send starts selected-child continuation; a reply sent while other work is active queues for explicit continuation. Other child drafts/progress remain scoped. Permission and human-decision modals are independent of navigation and freeform replies.

CLI inspection/control includes `reviewers SESSION --job CHILD --conversation`, `stop-reviewer`, `guide-reviewer`, `continue-reviewer` and `reply-child SESSION CHILD QUESTION --message-file FILE`. CLI reply only queues literal text; it does not dispatch. Live permission and human-gate decisions also work through an interactive Unix terminal (stdin and stderr must be terminals, with normal line input). Each foreground prompt identifies its workflow, parent step and qualified child/stage; human gates display their exact saved documents. Type one displayed key followed by Enter. Only one prompt reads input at a time; queued and active waits observe Stop/context expiry. Controls in displayed evidence are escaped, and typeahead/partial input is discarded at each decision boundary. Invalid choices do not become denials; disconnect/closed input records no decision. Another terminal can use the existing selected-child Stop command; Ctrl-C exits the CLI process. Noninteractive human-gate plans and command-ask plans refuse before dispatch; noninteractive native reads still require explicit read allow/deny policy. Freeform question replies remain explicit saved-question commands, separate from permission decisions.

## Source and workspace policy

Parent goal, project instructions, selected artifacts and explicitly supplied parent evidence are context. Native reads stay inside the permitted project and deny known private-state/credential paths and path/symlink escapes. Static commands use the existing read-only project sandbox, with no inherited credentials/network/host user services and an existing writable cache. That sandbox is not a general isolated writing workspace or an offline dependency-installed verification environment.

Source checks happen at execution boundaries; read-only children do not have an atomic whole-project source snapshot. Concurrent manual changes can block continuation/publication. No current child profile may mutate live project source or import proposed edits. Source restore, command cache effects and branch pointers are separate facts.

Inline writing children use separate bounded approved copies as described above; every live-project writer remains the parent. User-selected live imports now use the native journal, rechecking live preimages, preserving unrelated user edits, explaining competing proposals and accounting for partial failures as described above. Whole-workspace atomic rollback is not promised.

## Acceptance and remaining work

The [actual example files](../examples/gl021/README.md) drive `child_contract_tests`, with real project reads, reversed independent permission/human decisions, independent review requests, a durable literal question reply, guidance, source-drift refusal, reopening without repeated work and final parent consumption. The separate profile suites cover Stop, provider failures, shared budgets, stale/private scope and command intent/result failures. All scripted providers use no paid inference.

The [completion plan](63-gl021-completion-plan.md) remains authoritative. Guarded CLI import/conflict handling and current-profile adversarial import acceptance are delivered. TUI workspace controls are delivered; final review/merge remain open. Private inline writing and CLI diff review are delivered. Current command lifecycle acceptance now includes abrupt parent exit, real process cleanup, a missing-completion-evidence quarantine fixture, explicit recovery without execution and refusal of uncertain replay. The initial Bubblewrap UID-map failure came from Codex's outer command sandbox. The real child start/selected-Stop and privacy-isolation smokes now pass outside that outer sandbox with Greenlight isolation still enabled; no host fallback was used. Full durable approval-coverage reporting remains the separately tracked GL-026 rather than a new gate silently added here.
