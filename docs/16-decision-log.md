# Greenlight decisions

These are settled product/runtime decisions, consolidated on 2026-11-19. Current behavior is described by [runtime documentation](README.md); unfinished work belongs in the [canonical backlog](../TODO.md). Completed planning documents and superseded studies are recoverable from Git rather than duplicated here.

## D-001 — The harness owns execution facts and control

Rust owns tool enablement, permissions, transitions, verification and execution ownership. Model intent, prose and completion claims are not evidence that a command ran, a check passed or the user's goal was achieved. A justified stop is valid; the objective is not unconditional completion.

## D-002 — Native journal and explicit, limited restoration

Native writes retain immutable before/after content and durable intents before atomic file replacement. Recovery reconciles interruptions explicitly. Restore/fork/revert recheck journal coverage and current files; they do not claim arbitrary manual/shell/external changes or atomic multi-file rollback. Git checkpoints remain user-owned. See [edit history](07-edit-history.md) and [restore](09-workspace-restore.md).

## D-003 — Measure workspace drift before expanding rollback

Step-boundary hashes, scan metrics and native-journal correlation are implemented. They distinguish explained, unexplained and coverage-unknown changes without identifying the editor or storing arbitrary file bodies. Broader byte snapshots/rollback remain conditional on measured need. See [recording](14-workspace-recording.md).

## D-004 — Compact, explicit interaction and semantic colors

Keep the session sidebar hidden and composer closed by default. Enter/click explicitly opens an inspector, which then follows deliberate selection. Preserve scoped memory-only drafts and reading positions. Use arrows and Tab; `k` stops execution. Require no function keys. `h` opens Help where its layer permits it. Page/navigation keys remain optional alternatives, not requirements.

Blue identifies user input, cyan focus/active controls, neutral text model output, green recorded positive outcomes, amber attention and red errors/destructive actions. Active view and keyboard focus are distinct. Keep controls contextual, their shortcuts truthful, and important decision consequences visible. See [the TUI guide](11-tui.md).

## D-005 — Bounded documents and exact version evidence

The Markdown subset, raw view, version history/provenance and adjacent-version diffs are implemented. Preserve original source; escape terminal controls and label clipped previews. Copy/export can retain the full selected evidence. Pin human approvals and consumer context to immutable artifact versions; do not substitute latest-by-name content into historical claims. Full CommonMark, images and editable artifact import are separate scope.

## D-006 — Saved permission scope differs from pending decisions

Once, process, project and global grants have distinct lifetimes and remain subject to configured deny. Broad project/global grants require explicit confirmation. A durable session-scoped grant is still TODO. Unanswered approvals belong to a live worker, expire on loss/recovery and are never replayed. Execution uses OS locks and owner records; observation does not imply control. See [approvals](08-persistent-approvals.md).

## D-007 — Project-local Greenlight state with guarded legacy support

Initialize `.greenlight/` per project; local settings, workflows, instructions and private state stay separate from the installed binary. Native read/write scope is the selected project root. Legacy config/instructions and `.stepwright/state` remain supported with explicit conflict checks. Initialization/upgrades preserve user-edited project files. See [projects](22-installation-and-projects.md) and [migration](15-name-migration.md).

## D-008 — Activity titles are optional intent, not outcomes

Validated coding-agent `activity_title` annotations are implemented. They link to the original response and remain distinct from factual tool/verification cards. They add no inference call, execution authority or separate phase lifecycle. Summarization is optional future work, not a prerequisite for readable activity. See [the action protocol](13-agent-action-protocol.md).

## D-009 — Manager questions do not execute routes

Grounded read-only Q&A, bounded snapshots, citations and unexecuted forward proposals are implemented. The manager can reuse the provider/model and requires no second subscription. Direct step instructions and manager questions have explicit recipients. Project TODO progress and pipeline progress are separate evidence. Executing targeted delivery/restart and a durable owner-bound inbox remain governed by the unfinished [coordinator contract](20-conversational-coordinator.md). See [current manager behavior](21-manager-qa.md).

## D-010 — Live preview is not live instruction delivery

Streaming previews are ephemeral and unvalidated; only a complete response reaches action dispatch. Stopping future provider requests is implemented; an in-flight request or tool may finish. Durable live steering, mid-run queues and cross-process continuation remain TODO. Never acknowledge delivery or cancellation that did not occur.

## D-011 — Review applied edits without inventing staging

All files/per-file views, Tab cycling, Keep markers and guarded revert are implemented. Keep records review of a native revision; files are already applied. It neither stages Git changes nor grants permissions, certifies correctness or protects an outdated revision after further edits. Drift/stale previews block destructive application. More grouped review is future work, not an automatic new staging engine.

## D-012 — User-owned Git and first-class artifacts

Do not auto-commit by default. Artifacts are immutable, branch-aware documents and are not necessarily source files. External editor review uses a read-only temporary snapshot; edits are not imported automatically. Explicit registration creates a new artifact version. See [persistence](03-persistence.md) and [TUI exports](11-tui.md#reading-state-filtering-and-export).

## D-013 — Inspect recorded conversations without inventing reasoning

Branch-scoped dumps preserve original events and exact new prepared messages with content-addressed deduplication. Bounded previews and complete local Markdown/JSON exports distinguish parser rejection, tool failure, nonzero exits and missing outcomes. Legacy gaps and ephemeral buffers remain explicit; private reasoning is never reconstructed. See [dumps](35-conversation-dump.md).

## D-014 — Dismissing a tool-permission popup sends no decision

A modal tool/grant popup captures its valid decision keys; Esc hides it and leaves the worker waiting. `[a] Review permission` reopens it. Background clicks, unrelated shortcuts and permission keys outside the popup cannot answer it. Human checkpoints retain their separate evidence review and decline controls; Help/reader layers never authorize a decision. See [current controls](11-tui.md).

## D-015 — Retrying a provider request differs from continuing a step

Live workflow Retry request retains the prepared messages, call frame, attempt and branch without replaying tools. Stop for now ends that continuation; Esc hides it. Honor remaining provider cooldowns and preserve per-dispatch usage and uncertain billing. Continue step for an already-stopped run starts a fresh attempt and may run earlier tools again. Tool-operation retry and durable/manager continuations remain TODO. See [provider recovery](19-provider-failures.md).

## D-016 — Discover within the project and repair envelopes without guessing

Directory reads reuse the existing read policy and return bounded project-relative paths/substring matches. Reject absolute paths, parent traversal and symlink escapes; omit private state/settings, known secrets and caches. Regular file reads have a bounded size/allocation. See [file discovery](36-native-file-discovery.md).

Accept one unambiguous fenced action with ordinary surrounding commentary, preserve literal content and original raw output, and reject multiple actions or unfinished thought/analysis envelopes. Missing required fields enter protocol correction before dispatch. Repair never rewrites commands, grants tools or bypasses workflow/host policy.

## Accounting and pricing

Input, cached-input and output usage is recorded per physical request, with source/unknown labels and immutable rate snapshots. Retries incur separate records; inherited branch evidence does not create another charge. tiktoken estimates are qualified; absent rates/cache data are not zero. DeepInfra discovery, explicit overrides, context tiers and cache-creation rates are implemented. Invoice reconciliation, broader provider adapters and budgets remain separate. See [accounting](18-token-usage-and-pricing.md).


## 2026-11-19 — Explicit stop key and arrow navigation

Use arrows for list/reader navigation; remove j/k aliases, retaining semantic controls such as h Help and m Markdown/raw. Reserve k for Stop and keep q exclusively Quit. Text editors and decision layers own their input. Stop cancels local provider work, retry waits, web requests and sandboxed commands, releases hidden unanswered prompts without inventing an approval decision, and checks again before dispatching a returned model action. Already-applied edits remain and synchronous journaled writes finish safely. Remote processing/billing and partial command effects can remain unknown. Continue starts a new attempt.

Historical tool reruns remain GL-001: normal failures go back to the model; an explicit user rerun should append a linked user-requested execution/result using the original arguments without another approval prompt, while preserving project/tool boundaries. Do not automatically replay tools.


## 2026-11-19 — User-requested tool executions

Implement GL-001 as an explicit rerun of a selected historical call, not an automatic pause/retry loop. Stop execution first. The Run tool again action authorizes only that exact invocation without another approval or saved grant; current tool/project boundaries remain. Append a new request/result and user provenance linked to the original. Reuse execution ownership and native journaling, never replay after crashes automatically, and provide bounded results to a fresh attempt. Completed sessions return to blocked review after reruns; no new verification/completion is implied. See [tool rerun contract](37-tool-reruns.md).


## 2026-11-19 — Durable provider continuations

Provider calls publish versioned immutable checkpoint blobs through branch-visible continuation state events. Save exact messages, model, attempt, execution phase, completed verification checks and manager interaction/snapshot identity; keep credentials and unanswered approvals out of checkpoints. Retry explicitly, reload credentials on restart, retain Retry-After and physical-request accounting, and validate project hashes, configuration, inputs, branch, attempt and checkpoint identity under ownership. Preserve failed/corrupt checkpoints without silently starting fresh work. Resume coding/verification/detector phases without replaying earlier tools/checks; manager recovery is independently locked and read-only. Fresh instructions intentionally discard the workflow checkpoint and create a new attempt. See [provider continuations](38-provider-continuations.md).


## 2026-11-20 — DeepInfra capacity responses and inspectable API errors

Provider support identified the reported 429s as shared model-pool Model busy responses, not the account concurrency ceiling. The earlier parser missed that phrase and discarded response text, so old exact wording cannot be recovered. Recognize busy/capacity responses and allow up to five sequential attempts with 1/2/4/8-second jittered exponential backoff, respecting Retry-After. DeepInfra unknown non-billing 429s use the ordinary bounded retry budget; other providers retain explicit classification. Never auto-retry quota/billing or usage-bearing/uncertain processed responses. Keep the concise safe advice, while separately persisting bounded redacted body/request-ID diagnostics for Provider details, individual requests and conversation exports. Add opt-in service_tier: priority without changing defaults or applying standard-tier price estimates to priority billing.


## 2026-11-20 — GL-002 recovery review

Revalidate saved requests after waiting, not just before cooldown: project files or session state can change during a pause. Apply the same guard to manual and automatic retries, retain the old checkpoint on refusal, and show a saved-cooldown waiting card. Re-read persisted session identity/step/goal during validation. Report malformed checkpoint metadata without terminating the TUI or hiding raw history; validate workflow and manager slots independently. A child-process regression exercises dotenv credential reload, exact messages, unchanged attempt identity and no repeated tools.


## 2026-11-21 — Recovery branch pre-merge validation

Review GL-001/002, stop controls and provider capacity/diagnostic changes together. A native TUI smoke fixture caught diagnostics appended after the decision-help delimiter, which the popup intentionally trims. Keep diagnostics before that final delimiter and test that provider-supplied decision-like text remains evidence rather than a control. Retain stable backlog IDs; GL-004 approval-save serialization was already completed.


## 2026-11-21 — GL-003 descriptor-anchored file access

Replace check-then-open path IO with a small Linux directory-capability layer using openat/O_NOFOLLOW and pinned file descriptors. Inspect O_PATH handles before reading regular files; publish mutations relative to pinned parents, verify published inode identity, retain write intents on uncertainty, and refuse changed parent bindings around journaled writes/restores. Route includes, discovery/workspace scans, state blobs, exports, approval saves and locks through that layer. Preserve SQLite descriptor paths with a narrow VFS pathname adapter; default SQLite canonicalization would otherwise undo the anchor. Bubblewrap receives project/cache descriptors using bind-fd options. Existing privacy/approval/sandbox policy remains; no unsafe fallback. Native race/SQLite tests pass, while this cloud environment blocks the optional live sandbox test at its read-only UID-map interface. GL-027 usability work remains deferred.


## D-017 — Exclusive project execution (2026-11-22)

One workflow/tool rerun or workspace control scope owns a project at a time. Ownership spans inference, verification, transitions and approval/input/retry waits. Read-only inspection and manager questions remain available. A busy result never queues work; goals/drafts remain reviewable. Durable owner records require explicit crash recovery, and restore plus fork publication shares one lease. See [project coordination](41-project-execution-coordination.md). Parallel orchestration remains separate work.

## D-018 — External file bodies remain opt-in future work (2026-11-22)

GL-011 confirms that hashes cannot recover external preimages, but after-step changed-file capture cannot recover those preimages either. Keep bounded hash auditing, native-write snapshots and overwrite protection; do not introduce implicit whole-project body retention or broader restore claims. A future implementation requires a concrete recovery case, explicit narrow opt-in, aggregate quotas, privacy/cache exclusions, stable captures and reference-aware retention. See the [evaluation and measured baseline](45-file-body-snapshot-evaluation.md). No runtime/schema/provider behavior changes in this decision.

## D-019 — Auto-approve a bounded project-inspection language (2026-11-22)

GL-012 uses a static supported argv/option subset, fixed system executables and private filtered per-command views inside the existing sandbox. It does not turn shell strings into prefix/wildcard grants. Preserve explicit policy/grant/rerun semantics; reject private/outside/parent paths from automatic classification, and retain exact approval for shell syntax/unsupported forms. Temporary inspection views do not become persistent recovery snapshots. Metadata-dependent commands remain approved through the original path rather than reporting staged metadata as original. See [inspection permissions](46-project-inspection-permissions.md); safe pipelines remain GL-031.

## 2026-11-23 — Merge supervised review and inspection stack

Merged GL-009 through GL-017, the GL-031 design and GL-032 implementation into `master` after review and 546 passing serial tests. Preserve existing grant/deny precedence and explicit user control; summaries, grouped review and role/budget defaults remain optional. Corrected artifact review feedback for post-publication ownership-cleanup failure. GL-027 and GL-033 remain deferred sandbox work, and live namespace validation is still host-blocked.

## 2026-11-28 — Close the functional sandbox-validation slice

Accept the user-host v4 direct-fetch smoke as supplied compatible-host evidence, keeping the earlier cloud DNS failures and v3 Python-wheel failure intact. GL-035 completion means reviewed functional containment/offline dependency/result-integrity coverage, not every proposed performance metric. Move interactive/non-verification profiling into GL-025 and supported exclusive whole-tree memory/write accounting into GL-023, with explicit acceptance details in TODO. The current non-delegated cloud cannot supply trustworthy exclusive peak accounting; child RSS/block counters/final cache footprints remain narrower observations. Original Git semantics remain GL-020. See the [closure rationale and evidence](57-sandbox-validation-review.md).

Merged GL-027/033/034/035/036 into `master` by fast-forward after 597 passing ordinary tests, two selected passing live Bubblewrap integrations, strict Clippy, formatting and locked offline build. Final post-merge changes only synchronize documentation status; the tested runtime code is unchanged.

## 2026-11-28 — Keep guarded per-file restoration after GL-018 assessment

Do not add full-workspace body collection or atomic multi-file rollback without a concrete recovery case that justifies it. Existing preflight/drift/ownership checks and partial-failure refusal remain the contract. Make preview and error guidance explicit, retain confirmed-versus-uncertain mutation distinctions, and cover both middle-file journaling failure and final completion-publication failure. Successful earlier writes remain applied; compensation is another fallible mutation and can overwrite external work. See the [assessment and reopen criteria](58-restore-failure-assessment.md).

## 2026-11-28 — Preserve interrupted coding boundaries (GL-019)

Reuse the existing cancellation token, exact-request checkpoints and accepted manager-guidance inbox. Preserve a completed tool outcome before stopping at the next coding boundary, or retain a completed response whose action has not started. Consume the saved response slot before processing its action so it cannot silently replay after an action crash, and use updated context for the next inference. Require clean write/sandbox state before saving; retain ownership, drift and permission checks on explicit continuation. Rename the workflow control to Continue saved work because resending inference is not always the next action. Live queued guidance remains owner/attempt-bound; no new general tool replay or concurrent worker protocol is introduced.

## 2026-11-28 — Observe Git identity and export native journal patches (GL-020)

Use direct bounded anchored metadata reads rather than invoking Git against repository configuration/hooks/filters. Checkpoints record identity/hash observations, not Git commits/index backups or external bodies. Checkpoint-relative text patches validate the first native preimage and continuous native history, preserve absence/empty/EOF distinctions and quote paths for Git. Export to a new private file without staging/applying or changing restore authority. Linked-worktree/gitfile metadata outside the project and original index/worktree equivalence remain unsupported, explicitly labelled. See [contract and commands](59-git-checkpoints-and-native-patches.md).

## 2026-12-03 — Begin parallel orchestration with tool-free review groups

Keep one parent execution lease. Use two concurrent report requests at a time with fixed inputs, bounded task count, shared physical-dispatch budgets and version-3 parent continuation frames. Persist accepted sibling results independently; publish all reports and the completion continuation together. Tool-like responses are advisory text, not executable actions, and reviewers have no approval channel. Existing input/permission gates, queue targets, drift refusal and uncertain billing remain explicit. GL-021 stays open for subworkflows, addressed child UI/approval transport and isolated editing/import policy. See the [contract and remaining gates](60-parallel-review-orchestration.md).

## 2026-12-03 — Address reviewer inspection and selective continuation

Publish a branch-visible group snapshot reference alongside each durable parallel continuation. Inspect retained reports/status without inference, and bind a selected retry to the saved checkpoint ID plus task ID under the original project/session lease. Stale or completed selections start no model call. Run only the chosen unfinished reviewer; keep the parent paused when siblings remain, and discard that invocation's selection before entering later workflow groups. Within a group preserve selection during updates; do not silently rebind an old reader to a new attempt. This adds neither live per-child cancellation nor tool approval authority. See [reviewer controls](60-parallel-review-orchestration.md#reviewer-panel-and-selective-continuation--2026-12-03).

## 2026-12-03 — Address live reviewer cancellation without cancelling siblings

Use a producer-only control request bound to the current parent owner, attempt, task and fresh run nonce. The live parent keeps execution authority and cancels only the target's local provider token, while the existing shared token remains group Stop. Settle the dispatch's usage/trace record; never drop the accounting future to pretend a remote request was free/cancelled. Completion can win, and billing remains uncertain. Intentional local child stops keep other eligible work running and leave the incomplete group available for explicit continuation. Old intentions cannot stop a later retry; queued/retained/stale/unsupported targets refuse the request. No child tool or permission authority is added.


## 2026-12-03 — Compose nested review workflows before granting child execution

Expand review-only imports at configuration load into bounded, namespaced leaf tasks under the existing parent lease, budget and completion barrier. Resolve child policy includes at their origin, keep child source inputs scoped to their descendants, and bind continuation to the originally compiled policy before dispatch. Reject cycles, oversized expansion and executable or independently routed child workflows. This reuses durable report/control semantics without introducing another owner or approval channel. General multi-step/executable subworkflows and isolated editing remain GL-021 work. See [nested review workflows](61-nested-review-workflows.md).


## 2026-12-03 — Inline sequential review children into the parent graph

Compile a bounded acyclic chain of review-only steps rather than create recursive executors or another ownership protocol. Namespace step/report identities, map control entry and final-report return separately, and resolve policy includes at their origin. Explicit parent inputs enter the first group; child inputs can select only earlier child reports. Existing human version gates, parent dispatch accounting, per-group atomic publication and saved-reviewer continuation remain in force. Earlier completed groups persist when later work pauses. Reject executable children and ambiguous/oversized graphs before inference; tool-capable subworkflows remain a separate GL-021 gate. See [sequential review subworkflows](62-sequential-review-workflows.md).


## 2026-12-03 — Keep imported human review decisions in the parent transport

Permit optional tool-free human gates inside sequential review imports, with no report outputs and a required final review group. Namespace their inputs and control edges like other imported steps. The existing parent human-review popup and exact-version manifest bind each decision to its gate/attempt; the parent lease remains held while waiting. Decline or cancellation holds the current gate without replaying completed reviews. Stop saves no unanswered decision, and a new run creates a fresh transport rather than consuming a late answer. Concurrent child tool approvals and executable children remain separate GL-021 work. See [imported human gates](62-sequential-review-workflows.md#human-gates-inside-the-child).


## 2026-12-03 — Merge the bounded orchestration slice while keeping GL-021 open

Merge the reviewed GL-018–020 recovery/Git work and completed GL-021 read-only orchestration without claiming general multi-agent execution. Parallel reports, nested imports, sequential review chains and optional internal human gates retain one parent owner and normal accounting/approval checks. Keep executable/general subworkflows, live steering, addressed child tool approvals and isolated editing/import policy in the open backlog rather than treat this merge as GL-021 completion. See the [merge validation](06-validation.md#recovery-and-read-only-orchestration-merge--2026-12-03).


## 2026-12-09 — Apply reviewer guidance at saved conversation boundaries

Record explicit reviewer-addressed user instructions under the parent attempt, not through the coding-step inbox or an in-flight message mutation. Before first dispatch consume queued notes; after a returned request retain its report as conversation context, attach FIFO guidance and pause for explicit continuation. Siblings remain independent and follow-ups share the session budget. Queue acceptance and application are durable transactions bound to checkpoint/attempt, with in-memory rollback on checkpoint failure. Version-4 checkpoints make old binaries refuse unsupported control intents; version-3 history remains readable. No retained final report is overwritten, no extra source/tool authority is granted, and generic tool-capable child steering remains GL-021 work. See [the guidance contract](60-parallel-review-orchestration.md#targeted-reviewer-guidance--2026-12-09).


## 2026-12-09 — Bind TUI decisions to individual live requests

Replace bare answer strings with a typed reply carrying the displayed prompt's fresh request UUID. Validate identity and allowed mode options in the worker, including a separate UUID for persistent-grant confirmation; ignore stale answers and recheck cancellation after reception. Keep IDs/replies in memory, preserve existing permission/input checks and terminal behavior, and leave unanswered decisions unreplayable. This prepares GL-021 without claiming concurrent child routing or broader execution authority. Richer persisted decision provenance remains GL-026 work. See [the approval transport contract](08-persistent-approvals.md#request-bound-tui-replies--2026-12-09).


## 2026-12-09 — Give each pending TUI request a private reply mailbox

A shared response receiver cannot safely serve concurrent waiters: one worker could consume and discard another's addressed decision. Route replies through a bounded registry into private one-reply mailboxes, preserving per-request mode and cancellation checks. Registration guards expire prompts and remove routes; frontend closure expires all outstanding requests. Keep the existing FIFO foreground channel and one popup, skipping expired requests without recording a denial, and discard a key belonging to an expired stored prompt. Clone only the prompt transport, not mutable execution capabilities. Workflow-child origin/ownership/cancellation wiring remains a separate GL-021 requirement. See [the mailbox contract](08-persistent-approvals.md#concurrent-reply-mailboxes--2026-12-09).


## 2026-12-09 — Bind approval context to revocable step and owner lifetimes

Create approval contexts only from the owning Store and active workflow attempt, using immutable origin metadata, weak owner references and scope guards. Bind real TUI workflow prompts, allow separately named child scopes, and validate human-review manifests against their origin. Expire scopes before ending/blocking a step and before cleanup/notifications; owner release revokes even if an owner object remains allocated. Display readable requester labels while keeping technical identities private. Contexts label and invalidate approvals; they do not carry execution authority or enable tools in a child. The future child adapter must enforce scope, cancellation and workspace boundaries explicitly. See [the context contract](08-persistent-approvals.md#revocable-workflow-and-child-context--2026-12-09).

## GL-021 accepted bounded orchestration — 2026-12-11

Merged the declared child runtime, scoped approvals/questions/guidance, durable continuation and private inline writers with CLI/TUI guarded imports into `master`. The [completion record](63-gl021-completion-plan.md) closes packages A–G against tested audit/writer examples and lifecycle/import acceptance. Preserve one parent project owner, constrained child adapters and explicit user selection of live imports. Dynamic graphs, reusable/nested writers, automatic merging and batch rollback are optional future expansions, not implied capabilities. Broader sandbox resources, UX profiling and approval provenance stay GL-023/025/026. Final review corrected a misleading no-child-tests completion claim; command results and verification remain separate evidence.


## 2026-12-15 — MCP grants cover server/tool pairs across arguments

User decision: do not whitelist each argument variation. The planned MCP choices are allow once, allow this tool for the workflow session, always allow this tool for the project, and deny. Session/project grants apply to one registered server/tool across schema-valid arguments; arguments remain visible and recorded. Destination/tool-definition changes require renewed review. Workflow scope, explicit denies, project/session separation and uncertain-outcome recovery remain enforced. This supersedes the earlier exact-argument/process-grant proposal; it does not enable MCP execution. See [the revised contract](75-mcp-capability-and-permission-design.md#permissions-and-effects).

## D-020 — Compaction remains an explicit experiment

The bounded API evaluation is sufficient to choose the current delivery policy: **keep root/read-agent compaction off by default and enable it only through explicit independent project settings**. It is not general semantic-quality acceptance. Existing explicit settings remain effective; no migration disables them. Provider/model roles remain user-selected, with no automatic replacement or fallback. See the [policy and reopening criteria](72-context-measurement-and-compaction.md#current-delivery-policy) and [incident evidence](73-context-compaction-evaluation.md#incident-style-api-trial).

A summary is a lossy model interpretation, not execution authority. Exact originals, host receipts, protected instructions, unchanged retries and provenance stay authoritative. Normal provider termination and supported summaries do not ensure every fact survives into the working agent's final answer; the incident probe demonstrated that distinction. Captured token reductions do not imply lower cost after cache changes and compactor output, or compensate for a reporting loss.

Do not make another local model sweep, prompt expansion or repetition of the same synthetic task a prerequisite for unrelated delivery. A future automatic policy requires a separately scoped representative/context-pressure evaluation and explicit acceptance criteria; repeated active compaction requires its own lifecycle design. Indexing remains conditional on measured retrieval need. Provider host trust has its own contract (GL-041); GL-038 remains the backend-boundary prerequisite for larger UI work. GL-022 remains open; this decision does not claim general compaction acceptance.

## D-021 — Provider trust comes from host startup

Capture inherited `SSL_CERT_FILE` before project dotenv and freeze the parsed certificates or loading failure. Missing host trust remains missing; project settings cannot fill it later. Default/routed inference, model discovery and public pricing use the same bounded additive roots. Invalid host bundles fail provider construction; certificate and hostname validation remain enabled. Changing the bundle requires restart. See [the transport contract and actual CLI TLS checks](77-provider-host-trust.md).
