# Code review

## GL-021 child review-group review — 2026-12-09

`child_review` adds a frozen request/result barrier to the existing child stage machine. Each member keeps its own messages/model/report/error, and result admission merges only that member into the latest selected child before the existing atomic checkpoint save. Confirmed members survive failed siblings and stage-transition failures. A complete group produces one bounded, deterministic advice bundle; no model text is executed and no partial bundle publishes. The dispatcher owns two cancellable review-purpose inference slots shared across root jobs and nested groups, releasing each before retry waits and rechecking Stop after queueing. `ChildRun` centralizes the existing revocable scope shared by command/review host stages. Host results recorded at a guidance pause use a host-evidence user message, not a synthetic assistant response. Review-only imports and ordinary parent steps cannot acquire the child-only group profile. Optional metadata is omitted for old frames; schema 13 binds new plans.

## GL-021 nested executable-definition review — 2026-12-09

Definition compilation now lives in `child_workflow`; `child_agent` retains action/conversation/runtime state. Explicit loader-use variants replace a review-import boolean so executable-only wrappers cannot enter ordinary workflows or review-only imports. A nested wrapper compiles into the existing child's bounded stage plan with qualified IDs and reports, rather than a mutable Engine clone, a second scheduler or parent-step expansion. Logical outer-step exports are distinct from concrete stage identities. Selected caller inputs are inherited inside one invocation; nested internal selectors and final exports are mapped explicitly. Optional original leaf provenance preserves local output aliases without authorizing foreign artifacts. Host export-mapping headers are rebased at each nesting level so models see the current qualified alias rather than an obsolete intermediate one. New metadata is omitted for old plans; schema 12 marks nested plans. Existing ownership, per-stage adapter/grant expiry, atomic transitions, shared dispatch budgets and addressed questions/guidance are reused.

## GL-021 static child-command review — 2026-12-09

Commands are declared host stages in the existing sequential child state, not an added model tool or copied Engine. The lifecycle monitor observes scoped revocation as well as local/parent Stop. A shared snapshot continuation predicate hides the action for uncertain outcomes and rejects its keyboard route while retaining inspection. The read adapter and command authorization share scoped `Tools` construction, with each caller reducing policy and using an empty process-grant set. Only the exact resolved command is authorized; the production runner always uses Sandbox and joins owned cleanup on Stop. Intent/result saves use the existing atomic child-turn boundary. Confirmed successes can advance without execution; confirmed nonzero exits pause and retry only on explicit continuation; missing results refuse replay. Command history/provenance is distinct from model conversation and does not fabricate inference usage. Schema 11 binds the new resolved stages without changing old plans. Group errors now carry a child-execution context rather than falsely labelling every storage/command failure as a model-request failure; genuine model failures retain their central typed context.

## GL-021 tool-free child-stage review — 2026-12-09

Tool-free execution is a declared agent-stage profile within the existing child state machine. `StageKind::ToolFreeAgent` is retained in the resolved plan; the configuration kind remains `agent` with `tools: []`. The same transition, report, question and guidance boundaries are reused. The runner constructs no native-read adapter for this profile, and action parsing rejects every tool action before dispatch. Profile-specific initial/transition/repair prompts prevent advertising unavailable tools. Schema 10 and a conditional prompt fingerprint bind the new semantics while preserving existing frames. No second scheduler, Engine copy, permission bypass or shared mutable tool adapter is introduced. The parent-Stop acceptance test now derives expected sibling work from its saved checkpoint instead of assuming the sibling always finishes before cancellation; completed child stages must still never replay.

## GL-021 mixed child recovery review — 2026-12-09

Combined acceptance confirms that pending child replies and guidance survive reopening independently of sibling provider failures, and are acknowledged only by the selected recipient. Source drift is refused before dispatch; confirmed reads and completed child reports are reused. Publication fault injection exposed a runtime/database mismatch: the supervisor switched to `Verify` before its transaction committed and kept that frame if checkpoint saving or commit failed. The publication boundary now restores the original child frame on either failure, following the existing child-transition/reply rollback pattern. No new state machine, schema or permission mechanism is introduced. Tests cover both continuation orders and both late publication failure points, including a reopen with zero new child calls.

## GL-021 child conversation reader review — 2026-12-09

`child_conversation` is a read-only bounded projection of a captured child snapshot and scoped records. Model request attribution requires both the immutable context's child ID and the ledger attempt; event adjacency is insufficient. Event reads stop at the snapshot's cutoff and any next attempt, while allowing reply/guidance inbox events after a paused attempt's end marker. Saved messages, completed child steps, returned-but-unprocessed text, queued input and raw retained provider diagnostics have distinct labels; missing response blobs never silently reuse a report as raw response evidence. The TUI caches the opened body, reloads only on explicit Refresh and refuses to retarget across attempts. No schema, dispatcher, approval or tool policy changes are needed. Seven tests cover scope, provenance, resource limits and presentation boundaries; 694 ordinary tests pass.

## GL-021 child question/reply review — 2026-12-09

Questions are durable child-local pause state rather than freeform permission replies or uncancellable stdin waits. `child_question` validates session/branch/attempt/child/question identity and stores bounded literal replies in an inbox; owner continuation applies and acknowledges each reply transactionally with in-memory rollback. Sibling progress may change the global checkpoint without changing the addressed question. Successful replies retain real event references; source fingerprints and request budgets still control dispatch. The TUI uses explicit question-bearing recipient targets, preserving stale drafts and keeping guidance separate. Idle sends use the existing selected-child runner; active-worker sends only queue. The CLI has a bounded UTF-8 reply-file entry point. New question actions stay child-only, and question/answer frames require schema 9. Seven new cases exercise persistence, scope and UI boundaries; no tool authority follows from reply content.

## GL-021 executable-child human gate review — 2026-12-09

Child stages now use an explicit Agent/Human enum with compatible Agent defaults. The supervisor handles human waits through the existing scoped prompt/reply transport, off the async scheduler, and joins the wait before ownership cleanup. `child_gate` owns immutable review snapshot construction and validation, shared by backend and TUI. Snapshots bind exact child-local input bodies/question/state to parent owner/attempt/run, rejecting settled/replaced requests while allowing independent sibling progress. A new typed human-review kind avoids passing local reports through the parent artifact-version validator or fabricating artifact records. Human approval and step advance share the existing immediate safe-boundary transaction with guidance admission and in-memory rollback. Completed human steps contain a real decision-event reference and no invented model response/usage. CLI gated groups refuse before dispatch until cancellable terminal interaction is designed. Freeform model questions and broader step profiles remain explicitly open.

## GL-021 sequential executable child review — 2026-12-09

A bounded immutable stage plan is resolved in `child_agent`; each step owns an independent conversation and model, while earlier reports/conversations remain in the child's persisted state. The original parent frame owns scheduling and budgets. The existing transactional safe-boundary supervisor now uses an explicit update enum for report return versus child advance, preventing queued guidance from racing the step transition. Transition rollback retains the saved finish and restores the in-memory frame. Per-step scopes expire before fresh adapters/grants are created. Declared child input selectors control local report visibility; earlier model/tool conversations are retained for recovery, not appended to later model context. Only the final output crosses the parent's required-child barrier. Whole-chain retained state is byte-bounded, and all future resolved stage definitions participate in the original fingerprint. Inline schema 5/single-step schema 6 behavior remains available; chain state requires schema 7. Eight new acceptance cases cover persistence, permission, guidance, budget and data-flow boundaries; broader child step kinds and editing remain in the canonical checklist.

## GL-021 reusable child-definition review — 2026-12-09

Static resolution belongs to `child_agent`, using the existing workflow loader, cycle/depth checks and anchored include rendering. It validates one read-agent step and records definition identity/output provenance without expanding parent steps or cloning an Engine. The runtime adapter and scheduler are unchanged. Each instance maps its definition's single local artifact into its own declared parent output; an arbitrary name cannot write another child's result. Resolved instructions/model participate in the existing fingerprint. Source metadata persists in schema-6 child state; inline schema-5 state remains compatible, and guidance preserves the newer schema. Broader executable graphs/tool profiles remain explicit exclusions in the canonical checklist. Three new scripted/real-read regressions pass with the existing suite: 663 ordinary tests, twelve opt-in tests ignored.

## GL-021 executable read-agent review — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge. The concrete child runtime reuses the parent supervisor/lease and shared physical-dispatch ledger. `child_agent` owns the fixed profile/action contract and per-child persisted pending-response/draft state. `ChildReader` exposes only native read with the parent's anchored directory, original read policy and a fresh child-scoped approval endpoint; it cannot expose the parent's Engine or process grants. Read workers are joined before scope/ownership release. Child state/result events and checkpoints commit together with rollback of in-memory changes; sibling state is reloaded when replacing one child. Completed reads survive ordinary continuation; an unfinished saved read can repeat only after explicit continuation with fresh authorization. Finish-time guidance clears the pending finish and preserves protocol-shaped assistant history, so a saved finish cannot skip revised inference.

Review limitations remain explicit in the [runtime contract](64-executable-read-agents.md): only one agent step per declared child and only native project read; report-only imports stay tool-free; CLI `ask` refuses concurrent terminal waits; generalized child graphs, richer output/tool-rerun integration and editing/import recovery are still tracked in GL-021. The source-scan drift guard remains conservative. Tests use child-aware responders rather than assuming concurrent response order. A pre-existing pipeline cleanup test now allows startup time in its test deadline; its two-stage cancellation/reaping checks remain intact and include failure diagnostics. Full verification: 660 ordinary tests passed with both default concurrency and four test threads; twelve opt-in tests ignored. Strict all-target Clippy and formatting pass.


Current disposition (2026-12-09): GL-021 reviewer guidance, scoped approvals, structural cleanup and executable read agents are implemented on `feat/reviewer-guidance`, pending merge. The earlier sandbox stack is merged into `master`; earlier dated review notes retain their original scope/status.


## GL-021 structural cleanup — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge. Moved the human prompt protocol and waiting lifecycle out of Tools into `approval_prompt`, with the mailbox router as an internal submodule. Engine human-review/retry/context calls now use the explicit prompt endpoint; tool policy and IO stay in Tools. Answer normalization is shared by the router and waiter, and registration has one explicit optional-context API.

Moved ordinary reviewer result acceptance/checkpointing out of the optional guidance module into the review supervisor. Replaced the guidance-pause error marker and boolean transition result with explicit control outcomes, preserving saved frame/event shapes. Consolidated duplicate source reads and validation, and moved large reviewer fixtures to an adjacent test module. The extended guidance regression proves later batches settle and all four required reports publish after explicit continuation.

Fixed one failure-path oversight: if the reply registry becomes unavailable, broker exit now closes outstanding mailboxes instead of leaving workers waiting on a live sender. A fault-injection regression verifies disconnect/expiry without authorization. **650 ordinary tests pass**, twelve opt-in tests ignored; strict Clippy, formatting and locked offline build pass. No paid provider request is made. This pass does not implement executable children or change the GL-021 completion boundary. See [the module map](04-architecture.md#orchestration-boundaries--2026-12-09).

## GL-035 measurement/evidence review — 2026-11-28

Reviewed fixture measurement forwarding, uncertain-cleanup retention, recorded report claims and host capability assumptions. Fixed discarded shell observations and unconditional test-link removal on cleanup-incomplete. The [acceptance matrix](57-sandbox-validation-review.md) separates successful provisioned subsets from the native run's unavailable tools, direct DNS failure and remaining UI/aggregate-accounting measurements. It also corrects the assumption that the outer wrapper's read-only cgroup mount describes the actual benchmark path. This is a scoped review; it does not approve merging the whole sandbox stack or close GL-035.

This review prioritizes readable control flow, shared safety policies and concrete failure cases. It is not an exhaustive security audit or a redesign of the engine/TUI.

## Changes

- Normalize Rust formatting across the project and document editor conventions.
- Flatten provider retry error handling and project-instruction fallback; inline one-use workflow digest and fence-closing logic. Retain helpers that encapsulate shared policy, schemas or transport boundaries.
- Apply project privacy and canonical root checks to workflow definitions, step files, prompt includes and project instructions. Outside/private symlink targets cannot become model instructions through these loaders.
- Reject cyclic and cross-session branch ancestry instead of looping or accepting corrupt lineage.
- Distinguish closed CLI input and absent affirmative authorization from an explicit human denial.
- Share exact UTF-8 snapshots between native writes, recovery and restore, bounded to 20 MiB per existing file. Oversized files require manual handling; replacement content retains its 100 KB limit. Snapshot errors happen before mutation.
- Sync trace blob directory entries before publishing their references.

## Deferred findings

[GL-028](../TODO.md) implements runtime project-level coordination on its review branch, following the [GL-007 contract](41-project-execution-coordination.md). GL-003 descriptor anchoring and GL-005 read budgets/caching are merged into `master`; see [anchored file access](39-anchored-file-access.md) and [resource budgets](40-resource-budgets.md). GL-001/GL-002 reruns and durable continuations, GL-004 approval-store locking and GL-006 typed actions are implemented. These changes preserve explicit side-effect and recovery semantics.

## Readability conventions

Use standard rustfmt. Prefer early exits and local variables over nested success/error branches. Keep one-use logic local when it makes the caller easier to read; retain a helper when it names a substantial operation or enforces a shared boundary. Avoid hiding a single expression behind a forwarding function. Keep persisted schemas, factual verification and model-authored claims distinct.

Validation results are recorded in [validation](06-validation.md). Existing terminal snapshots must remain unchanged for this cleanup.

## Design-pattern follow-up

Use the [architecture pattern notes](04-architecture.md#patterns-used-to-keep-the-implementation-local) for the implemented command registry, decision input ownership, transactions and serialized approval updates. Tests exercise concurrent processes, injected SQL/commit failures and keyboard/direct-action parity. Existing 80×24 result/artifact captures remain unchanged.

## Coordination and coordinator branch review — 2026-11-22

Reviewed the six commits from current `master` to `cd9e421`, focusing on ownership and recovery boundaries rather than adding another abstraction layer. The project observation guard is released before session/native-write locks and executing transactions; the execution lease remains held during provider/tool/approval waits. Owner capability and token checks remain required for mutations, while live producers only append validated control metadata.

Guidance retains immutable originals and linked clarification turns, binds to one branch/attempt, and records inclusion with the prepared request before HTTP dispatch. Withdrawal cannot retract an included request. A saved retry reuses its frozen context; undelivered instructions hold progression for explicit review instead of rewriting the recorded outcome. Restart confirmation revalidates the proposal/checkpoint and atomically publishes the new branch/binding after guarded restoration, with explicit partial-failure reporting.

TUI checks cover explicit read-only versus Conversation recipients, cancellation, stale state, session navigation, filtered activity, new drafts and approval priority. No additional blocking issue was found in the reviewed paths. Historical validation notes were clarified to avoid implying that later GL-008 slices are still missing. Current checks and known implementation limits are recorded in [validation](06-validation.md); this review does not merge or publish the branch.

## Sandbox stack closure — 2026-11-28

Reviewed supervisor lifetime/control pipe and quarantine, bounded pipeline results, pinned direct HTTPS transport/staging, recipe binding and copied-source/native import guards. No new blocker was found in these scoped paths. The final parallel suite exposed a fixture lock-release timing assumption; explicit unlock makes the intended recovery state deterministic without changing runtime recovery. Removed one duplicated edit-overflow assignment and a permanent TODO-status claim from benchmark errors. Final functional evidence, measured limits and deliberate GL-023/GL-025 follow-ups are recorded in the [acceptance review](57-sandbox-validation-review.md) and [validation results](06-validation.md). This is not an exhaustive application security audit.
