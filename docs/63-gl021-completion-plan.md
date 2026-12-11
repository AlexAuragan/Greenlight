# GL-021 completion checklist

Status checked 2026-12-11. The delivered bounded profiles now have a [versioned execution contract](65-child-execution-contract.md) and a [runnable end-to-end example](../examples/gl021/README.md). Checked boxes mean implemented on the pending branch, not merged or completion of GL-021. This consolidates the work already implemented and the remaining scope; it does not change runtime behavior or approve a scope reduction.

The original backlog at `6b0db87` said: **“Parallel/subworkflow orchestration with explicit session ownership and approval routing.”** It had no concrete acceptance criteria. Subsequent implementation notes expanded the remaining work to include general tool-using children, child steering, recovery and isolated parallel editing. GL-021 is therefore an epic spanning several features. The declared bounded child profiles, contract and current-profile lifecycle acceptance are now implemented. Private inline writer copies and CLI proposal review are implemented. Guarded CLI imports/conflicts and partial-failure acceptance are now implemented. TUI workspace controls now carry captured identities/heads through explicit selection and confirmation. Remaining work is final integration review/merge.

## Completed work

| Delivered | State | Reference |
| --- | --- | --- |
| Bounded parallel report reviewers, frozen inputs, shared budgets and atomic report publication | Merged into master | [Review groups](60-parallel-review-orchestration.md) |
| Reviewer inspection, selected continuation, sibling-result reuse and addressed cancellation | Merged into master | [Reviewer controls](60-parallel-review-orchestration.md#reviewer-panel-and-selective-continuation--2026-12-03) |
| Namespaced reusable review imports and sequential review chains with human gates | Merged into master | [Imports](61-nested-review-workflows.md), [chains](62-sequential-review-workflows.md) |
| Durable targeted reviewer guidance, applied at safe boundaries | Implemented; pending merge | `627e58e` |
| Request-bound replies and separate persistent-grant confirmation identities | Implemented; pending merge | `14f6631` |
| Bounded private reply mailboxes, independent cancellation and FIFO popup expiry | Implemented; pending merge | `4d39469` |
| Revocable parent/child approval contexts, real workflow binding and requester labels | Implemented; pending merge | `e3388bb` |

The pending implementation follow-ups are on `feat/reviewer-guidance`. A subsequent [structural cleanup](code-review.md#gl-021-structural-cleanup--2026-12-09) separates prompt transport, tool policy and reviewer supervision. Cleanup validation: **650 ordinary Rust tests passed**, twelve opt-in tests ignored; strict Clippy, formatting and locked offline build passed. That validates the implemented slices; it does not demonstrate executable child workflows.

- [ ] Review and merge the implemented follow-ups and cleanup as a coherent increment. This documentation pass does not perform that merge.

## Executable-child milestone — 2026-12-09

Implemented, pending merge: [declared read agents](64-executable-read-agents.md). A named child runs a real native project read, retains its own action conversation/draft, returns its declared report, and the next parent agent consumes it. Two-child permission waits, selective/parent cancellation, fresh authorization after reopening, saved-read reuse, shared budgets and finish-time guidance are covered by synthetic acceptance. The parent keeps the sole project lease. Existing review-only workflow imports still reject executable agents.

- [x] Deliver the first real-tool/returned-artifact/parent-consumption milestone in B + C.
- [x] Exercise two read-agent children with independent conversations and permission waits.
- [x] Support reusable single-agent child workflow references, child-relative prompt includes, explicit local-to-parent report mapping, model precedence and retained definition provenance. Bounded sequential read-agent chains are now implemented; broader executable step combinations remain open.
- [x] Execute bounded sequential read-agent steps within a child, with declared local input selection, independent conversations/models, atomic saved transitions, per-step approval scopes, guidance and later-step continuation. Only the final report is exported to the parent.
- [x] Support static human gates inside child chains, with exact snapshot review, scoped concurrent decisions, atomic approval/transition, decline/Stop/fresh continuation and downstream decision provenance. An attached TUI or interactive Unix terminal handles decisions.
- [x] Support model-triggered child questions, literal question-bound replies, durable pause/reopen/acknowledgement, explicit CLI replies and visible scoped TUI reply controls. Idle TUI replies continue the selected child; replies during active work queue for explicit continuation.
- [x] Implement static sandbox command stages in child chains, with exact scoped approvals, saved host output/provenance, explicit nonzero-exit retries and refusal to replay uncertain intents. Scripted acceptance passes; the opt-in real command start/selected-Stop smokes now pass outside Codex's outer command sandbox with Greenlight isolation enabled. Broader acceptance and isolated-editing packages remain open.
- [x] Support bounded static sequential child_workflow references, with qualified stage/report identities, explicit local export/input mapping, retained leaf provenance, schema-bound recovery and unchanged parent scheduling/ownership. This delivers bounded sequential references; child review-group stages remain open.
- [x] Support supplied-evidence-only review groups inside child chains, with independent frozen members, one bundled local report, confirmed-member reuse, nested provenance and shared two-request scheduling. Review groups have no tools/files/imports; guidance after preparation is retained for their consumer agent.
- [x] Support explicit tool-free agent stages in reusable child workflows, with supplied-evidence-only prompts, runtime tool rejection, per-stage capability transitions, human gates/questions and schema-bound continuation. Broader acceptance and isolated-editing packages remain open.
- [x] Add a read-only selected-child conversation view in TUI/CLI, with complete saved step/tool messages, scoped raw provider returns/diagnostics, explicit queued-input labels and frozen refresh boundaries.
- [x] Exercise mixed read-agent recovery in both selected-child continuation orders: confirmed tool results, a pending question/reply, sibling provider failure, addressed guidance, source-drift refusal and atomic final publication. Checkpoint/commit failure restores the in-memory supervisor as well as rolling back database changes; reopened publication dispatches no child again. This covers the read-agent profile, not the broader E/G scope.
- [x] Deliver bounded declared read/tool-free agent, command, human, review-group and static nested-reference profiles.
- [ ] Complete the remaining isolated editing/workspace-drift/import acceptance and final review/merge packages below. Their unchecked boxes continue to describe the full acceptance requirement; the delivered profiles do not close GL-021.

## Remaining work under the current expanded scope

These are fixed work packages. A newly discovered prerequisite belongs under one of these packages; a new completion requirement must be added explicitly rather than silently extending GL-021.

### GL21-A — Freeze the executable-child contract

- [x] Specify static child-workflow declarations, allowed step kinds, input/output mapping and configuration validation. Keep read-only review imports distinct from true runtime child execution.
- [x] Fix parent/child identities, concurrency/depth bounds, shared budget behavior and required-child completion/failure rules. Preserve one parent project lease, existing session budgets and explicit workflow retry policies; add no arbitrary model-response count cutoff.
- [x] Declare child source/artifact access and tool profiles. A child cannot broaden parent policy, inherit unrestricted mutable capabilities or grant itself authority through model text.
- [x] Document workspace and editing policy. Inline writers can edit explicitly approved private copies; no child can write live source. Parent-owned guarded imports are delivered in F.

**Acceptance:** one short configuration example and lifecycle/state diagram describe start, wait, failure, cancellation, continuation, completion and output publication. Existing approval/context primitives are reused. **Delivered:** [contract v1](65-child-execution-contract.md), including capability/identity/bounds tables, lifecycle diagram and workspace policy, plus the tested opt-in example.

### GL21-B — Implement actual child execution

- [x] Add a runtime child boundary with independent child run/attempt/step state and coding/tool conversations. Do not clone the parent's mutable Engine/frame or merely relax the review-import validator.
- [x] Run a declared child agent through a real permitted tool call, produce an artifact and return its declared outputs to the parent. Namespace identities and preserve exact output provenance. Implemented for inline agents, reusable definitions and sequential read-agent children; broader step combinations remain below.
- [x] Support the agreed agent/command/human/review step combinations, nested child references and bounded parallel scheduling. Reject unsupported graphs before inference.
- [x] Keep all physical model dispatches in the parent's shared usage/budget ledger. Make parent dependencies and required-child barriers explicit; incomplete children cannot produce parent success. Covered for declared read agents.

**Acceptance:** a scripted model drives an executable child, which reads project evidence through its actual tool adapter and returns an artifact consumed by the parent. A two-child case proves real overlap and independent state. **Delivered for the declared bounded profiles:** child attempt identity is the parent attempt plus task ID, with a fresh live run UUID and independent qualified stage/history; no second session/Engine or top-level child attempt row is invented. The sample and profile suites cover returned-parent consumption and overlap.

### GL21-C — Connect child tools to scoped ownership and approvals

- [x] Create child tool adapters with explicitly constrained filesystem, shell/network and verification authority. Bind every executable child to the active parent owner and its own live run context.
- [x] Require scoped approval endpoints for child requests, with child/step/run provenance; preserve exact-command, persistent-confirmation and human input-version checks.
- [x] Connect parent Stop, child Stop and owner/context expiry to request, tool and approval cancellation. Wait for owned processes and cleanup; retain recovery/quarantine state when cleanup is uncertain.
- [x] Prevent stale replies after retry/restart/branch or owner changes, and prevent grants or prompts from leaking between children. No host fallback or approval bypass.

**Acceptance:** two children can wait for different permissions; deciding one never authorizes or denies the other. Cancelling one expires only its request. Ending the parent invalidates both and releases ownership only after cleanup is confirmed.

Adapter/request isolation and lifecycle acceptance are delivered for the current read-only/tool-free/static-command profiles. Real command start/selected-Stop and abrupt parent-exit cleanup pass. The crash case preserves the child intent and sibling report, verifies recovery/claims remain blocked by missing cleanup evidence, then refuses uncertain replay after explicit recovery. The missing-evidence lease is an injected fixture after real process cleanup; supervisor timeout/quarantine and ownership-retention tests exercise the common lower layer. Native writer permission/Stop and uncertain write-boundary acceptance is delivered; current-profile import/conflict/cleanup acceptance is also delivered; TUI integration is delivered; final integration review/merge is recorded below. Stronger durable approval-coverage reporting remains GL-026.

### GL21-D — Make child interaction usable in the TUI and CLI

- [x] Show each child's current step/status plus selected saved model/tool output and recorded diagnostics for the implemented read-agent/human/question profiles. [Conversation reader](64-executable-read-agents.md#inspect-one-childs-full-recorded-conversation); live token streaming remains optional.
- [x] Provide explicit parent/child message recipients and safe-boundary guidance for tool-running children. Keep in-flight requests immutable and retain undelivered guidance visibly.
- [x] Wire child inspection, stop and explicit continuation/retry into actual child execution. Preserve scoped drafts, sibling progress and branch/run bindings.
- [x] Present child-specific permission and user-question waits clearly, with truthful contextual actions. Expose equivalent inspection/control through the CLI.

**Acceptance:** from the TUI a user can identify which child is asking, answer it, inspect another child's failure, stop a selected child and continue its unfinished work without guessing technical IDs. Basic selected-child output is sufficient; a new streaming dashboard is unnecessary.

D is delivered for the current profiles: CLI inspection, Stop/Continue, guidance and literal question replies are joined by live native-read, exact-command and human-gate decisions on an interactive Unix terminal. Prompts are serialized, labelled by workflow/step/child, bound to revocable contexts and cancellable while queued or reading. Saved human-review documents are displayed with terminal controls escaped. Input is flushed at decision boundaries; invalid/unavailable keys, disconnects and cancellation cannot approve a sibling. Noninteractive gated/command-ask plans still refuse before inference. Real pseudo-terminal tests drive the runnable example through both reads and both gates to its saved literal-question pause; the exact-command test uses scripted process output. No paid inference or new execution authority is introduced.

### GL21-E — Make child execution durable and recoverable

- [x] Persist parent coordination and each child's confirmed conversation/tool-result boundaries, retained outputs, pending work and completion state.
- [x] Reopen and explicitly continue unfinished children without rerunning completed siblings or replaying confirmed tool side effects. Keep unanswered permissions unreplayable.
- [x] Validate configuration, approved inputs, ownership and relevant live/child-workspace drift before continuation. Preserve the distinction between permitted child edits and unrelated external changes.
- [x] Handle provider failures/backoff, budget blockers, user-input pauses, host crashes and uncertain tool effects per child. Keep accounting uncertainty and cleanup failures explicit; require deliberate handling of ambiguous side effects.

**Acceptance:** stop/reopen/retry scenarios preserve a completed sibling, reuse a confirmed tool result, refuse a changed input and never report an incomplete required child as successful. Provider requests already processed remotely may still have uncertain billing; no exactly-once remote-execution promise.

Read-only configuration/input/source drift, provider/budget/question recovery and child-command parent-exit/uncertain-intent recovery are covered. Private inline writers now detect copied-source/mode/progress/directory-identity drift and refuse unknown write-boundary replay. E3 now includes guarded-import live preimages/modes, confirmed proposal heads and explicit competing-proposal choice, preserving unrelated live edits. Real process cleanup is observed after abrupt subprocess exit; injected missing evidence must continue to quarantine recovery. Remote inference remains potentially processed/billed without a complete response; no exactly-once promise is added. Native intent/origin recovery and partial-import acceptance now cover the current writer/import profiles.

### GL21-F — Isolated parallel editing and guarded imports

This is in the **current expanded backlog**, although the original one-line GL-021 did not explicitly require parallel writers. The earlier suggestion to separate it was not adopted; its bounded implementation remains in GL-021.

- [x] Give writing children separate approved source snapshots/workspaces with bounded capture, private-state/credential exclusions and clear provenance. Reuse existing [isolated verification](54-isolated-verification.md) machinery where appropriate; do not assume it is already a general child executor.
- [x] Retain each child's edits and relevant verification evidence for review without mutating the live project. State supported add/edit/delete/file-type behavior and reject unsupported changes explicitly.
- [x] Import user-selected changes through the parent's guarded native journal, rechecking live preimages and recording the originating child/run. Preserve unrelated user edits.
- [x] Detect conflicting proposals and external drift. Explain the conflict and support user selection/manual resolution; automatic three-way merging is not required. Report partial import/cancellation failures accurately and clean up only confirmed-inactive workspaces.

F1/F2 are delivered for the declared inline `tools: [read, write]` profile: each child pauses without inference until explicit CLI/TUI prepare/bind, then reads/edits its own authenticated copy through a narrow adapter. Add/edit supports non-executable regular UTF-8 files (100KB and existing parent directories); unsupported types/actions are refused. A retained baseline and display-only escaped CLI diff keep proposals reviewable. The parent lease, revocable child context, fresh grants and joined approval wait cover use/cleanup; checkpoint-pinned progress heads and directory identity detect manual/cross-scope/uncertain state before inference or replay. Confirmed edits and sibling reports survive reopen; no live writes/checks occur. Reusable/nested writers remain unsupported; CLI/TUI prepare/bind/diff controls are delivered. F3/F4 now provide CLI per-file imports with mandatory reviewed heads, live preimage/mode checks, explicit competing-proposal selection and durable child/run provenance attached to each native intent. Unrelated user edits survive; identical proposals are not conflicts; unknown peers fail closed unless explicitly withdrawn. Partial/cancelled/uncertain imports retain truthful intent-based status and never imply batch rollback or automatic replay. TUI workspace review/selection/import/conflict/status controls now preserve captured identities/heads, with separate confirmation and explicit refresh. **Next bounded milestone:** final integration review, then explicit merge. See the [workspace/writer contract](65-child-execution-contract.md#private-child-workspaces-and-inline-writers) and [guarded import contract](65-child-execution-contract.md#guarded-live-imports-and-competing-proposals).

**Acceptance:** two writing children edit independent copies. A user can review/import an uncontested file; competing edits or a later user edit are refused safely. Imports remain guarded per-file operations, with no new atomic whole-workspace rollback claim. Child/model completion and measured verification remain separate facts.

### GL21-G — End-to-end acceptance, review and merge

- [x] Add scripted/loopback end-to-end coverage combining child tools, simultaneous approvals, human questions, guidance, stop, failures, budgets, continuation and output publication.
- [x] Exercise malicious/stale scope, private/outside-project access, sibling isolation and uncertain cleanup. Cover editing/import cases if F stays in GL-021.
- [x] Run a small real sandbox child smoke on a supported host. Child command startup, selected-Stop cleanup/refusal of uncertain replay, and base sandbox privacy checks pass on the Cloud computer outside Codex's outer command sandbox. Greenlight Bubblewrap remains enabled; no paid model traffic or host fallback.
- [ ] Review the final implementation, update configuration/TUI/CLI examples and recovery guidance, complete the project checks, and merge. Mark GL-021 complete only against the agreed packages and acceptance criteria.

**Acceptance:** a documented sample workflow is usable from configuration through child execution, user decisions, interruption/reopening and final parent results; all required checks pass and remaining exclusions are stated plainly. Current-profile adversarial scope, writing/import boundaries and command uncertainty are covered; G2 is accepted for the supported profiles. G4 still requires final integration review and merge.

## Implementation order and the next visible milestone

1. **Delivered, pending merge:** bounded child runtime, scoped adapters/requests, nested definitions, all declared stage profiles, contract v1 and the runnable acceptance example. See A/B and the checked portions of C/D/E/G.
2. **Delivered, pending merge:** C3/E4 lifecycle/uncertainty acceptance for the current profiles, including real child parent-exit cleanup and quarantine/recovery refusal. G3's command and selected-Stop smoke is complete; Codex's outer command sandbox caused the earlier UID-map failure.
3. **Delivered, pending merge:** D4 live CLI decisions for interactive Unix terminals, with real pseudo-terminal acceptance for child reads, human gates and command approval.
4. **Delivered, pending merge:** F1–F4 for private inline writers and CLI prepare/bind/diff/conflict/import/status/discard, including related E3/G2 drift/partial-failure/quarantine acceptance. TUI controls now carry captured proposal heads through explicit user selection/confirmation. **Next:** final integration review.
5. Review the complete agreed implementation, finish G and merge. The remaining merge checkbox still requires an explicit merge request; this documentation does not perform it.

Approval IDs, mailboxes and revocable contexts are available now. Further approval infrastructure should be justified by a concrete failing executable-child scenario in B/C.

## Scope decision

The earlier recommendation to separate isolated writing into another feature was not adopted. F1–F4 are now delivered for supported inline profiles and CLI controls; TUI workspace controls are delivered; final review/merge remain in scope. No scope cut is assumed.

## Optional extensions, not new completion gates

These do not have to be implemented to close the bounded orchestration scope:

- Model-invented or unlimited dynamic delegation/recursive spawning.
- Automatic Git commits/merges, a full three-way conflict editor or automatic conflict resolution.
- Arbitrary shared live-project writers or whole-workspace atomic rollback.
- A dedicated multicolumn live-streaming dashboard for every child; basic selected-child output/status suffices.
- Remote/mobile decisions, notifications, themes and keybindings (GL-024), broad profiling/accessibility work (GL-025), or extra sandbox resource accounting (GL-023).
- A new persisted approval-provenance feature beyond execution evidence needed for child correctness (GL-026 remains separately tracked).
