# Architecture, performance and mission review

Reviewed revision: **`67a00fa`**, after GL-038/R8 and before merging or implementing GL-039. This reviews the existing project, not just the last diff. The finding sections record that reviewed revision. The original review made no runtime changes; subsequent fixes are tracked below.

Greenlight's mission is a usable AI harness with explicit, fine-grained human control over consequential decisions. The backend/frontend boundary now works. The next useful work is to make the backend cheaper to observe and clearer about pending decisions, not to replace the engine or add a general framework.

**Original recommendation:** fix R01 before merging. Address R02's incomplete-count/coverage behavior promptly, then improve the pending-interaction API and observation path before the chat-first frontend. Stage storage/compatibility cleanup independently; do not make a new storage format a prerequisite for every UI improvement.

## Follow-up implementation status

- **R01 fixed for fresh executions:** `v2:` identities normalize only the selected private config file's budgets/formatting, retaining non-budget settings, default/named providers, source/workflow/permission checks and path identity. Real scripted workflow tests edit each supported config path on disk, reopen the worker and resume the exact messages/attempt without replaying the earlier tool. Unchanged legacy identities remain supported; legacy budget-file edits still fail closed with an explanatory diagnostic. Existing compaction/projection identities preserve their version.
- **R02 coverage addressed:** the backend now owns typed pending-request assembly and returns pages bounded to 64 inspected sessions/128 persisted entries. Visible next/previous controls reach older sessions and busy-session overflow; partial pages, read failures and other-process live decisions remain explicitly unknown. Real/fake regressions cover 129 sessions, a busy single session, scopes, answers, cursor drift, isolated failures and no effects. This is current paged observation over existing history, not an indexed/materialized notification table; R03 observation changes are summarized below; R07 resource work remains. [Contract](69-chat-first-ui-boundary.md#post-review-pending-interaction-inventory).
- **R08 inventory ownership addressed; remaining semantics open:** saved-request discovery no longer lives in the frontend. Shared attention classification is terminal-independent; existing prose comparisons and terminal-letter decision transport still require cleanup.
- **R03 targeted observation cleanup implemented:** bounded selected reference/status reads and derived reviewer summaries remove ordinary native-frame construction; fresh source integrity and compacted provenance remain. Catalog, viewer configuration and display-only workflow/workspace observations reuse unchanged recorded facts with fresh source/liveness overlays. Cold Inbox/workspace queries select exact required bodies plus explicit identity/kind markers; manager clarification/control reads avoid full conversations. Native transcripts and commands retain their existing evidence/authority paths. Work-count and equivalence regressions cover source/DB/transaction changes, failures and cold reads. [Current contract and intentional costs](69-chat-first-ui-boundary.md#post-review-selective-session-observations).
- **R05 targeted cleanup implemented:** new versioned checkpoint envelopes reference immutable message-prefix graphs, with inline legacy readers/fallback and fresh dependency validation. Shared messages are not re-embedded in each snapshot; native execution schemas, exact retries, source identities and policies remain intact. Storage/inspection/export readers share the codec; no migration/deletion/GC is introduced. Atomic publication, dispatch/root/child preparation reuse and grouped synchronization are also implemented below. R06 status is recorded below; R07–R10 remain as recorded. [Contract and limits](79-checkpoint-message-storage.md).
- **R05 grouped synchronization implemented:** exact message files share one directory barrier per plan/request group, while each new file remains fully synced before atomic rename. Child retained/prepared arrays keep their ordered references. Prefix/final-sync failures yield no successful reference event or HTTP dispatch; native retries verify complete orphan files afresh. Request/response/checkpoint barriers remain separate. Versioned checkpoint message references are implemented above. [Contract](35-conversation-dump.md#grouped-durability-confirmations).
- **R05 child planning/dispatch sharing implemented:** private actor/input capture owns exact stage-prepared values and shares encoded facts across planning, provenance, thresholds/size checks and actual sending. Distinct retained values remain explicit. Frozen members reuse unchanged input, while full chain archives and positive phase growth remain in the common limit policy. Compacted jobs recapture, and native authority/source/blob checks remain fresh. Grouped synchronization is implemented above; checkpoint references are implemented above. [Contract](72-context-measurement-and-compaction.md#child-planning-to-dispatch-reuse).
- **R05 root planning/dispatch sharing implemented:** one immutable boundary input supplies root provenance/plan publication, compaction/size checks and dispatch; actual compaction creates a new encoding. An either/raw-or-prepared request prevents mismatched input versions, while saved continuation values remain authoritative. Stored blobs and native publication scope are still freshly checked. Child sharing is implemented above; grouped synchronization is implemented above; checkpoint message references are implemented above. [Contract](72-context-measurement-and-compaction.md#root-planning-to-dispatch-reuse).
- **R05 dispatch encoding implemented; cross-boundary reuse remains:** a borrowed immutable prepared input shares compact array/message bytes and hashes between estimation, measurement and trace publication across automatic retries. Per-attempt metadata, pricing, reservations and native guards remain fresh. Root/child sharing is implemented above; grouped synchronization is implemented above; persisted checkpoint message references are implemented above. [Contract](72-context-measurement-and-compaction.md#dispatch-local-prepared-input-reuse).
- **R05 atomic initial publication implemented; duplication work remains:** trace/checkpoint blobs use the existing anchored atomic no-replace publisher, with verified existing-content reuse and synchronization before referring events. Isolated subprocesses cover handled partial writes and process death; concurrent publishers preserve complete private content. Corrupt existing blobs still fail closed. Prepared inputs, grouped synchronization is implemented above; checkpoint message references are implemented above. [Publication contract](35-conversation-dump.md#blob-publication-and-interrupted-writers).
- **R04 implemented:** validation reuses one captured manifest for omitted-file and fingerprint checks. Distinct consequential boundaries still revalidate freshly. This is a work-removal change, not a measured whole-app speedup.
- **R06 report construction removed:** request-only limits use status aggregation; token/cost enforcement and compact budget status stream validated ledger records into the existing budget rules. Detailed accounting stays explicit. All paths retain resource policies and reservation transaction scope. Linear scans remain an explicit cost, with no speedup or constant-time claim.
- **R07 inspector allocation order fixed:** borrowed projected fields and container slots are charged before any output clone. Reviewer rendering uses a bounded writer under the captured observation limit; branch reports and dump formatting/pretty JSON/fences are bounded before extension too. Exact data or explicit failure replaces late size checks; native evidence is unchanged.
- R08–R10 remain as recorded, except for the R08 inventory extraction above; targeted R05 work is implemented above. R03 cleanup is implemented without a whole-app latency claim; intentional native I/O and R07 materialization work remain explicit. The archived measurements and probe target revision `67a00fa`; their assertions deliberately describe pre-fix behavior and are not the current regression suite.

## Findings, ranked

| ID | Priority | Finding | Evidence |
| --- | --- | --- | --- |
| R01 | High: recovery correctness | A budget-only edit on disk prevents exact saved-request recovery, contrary to the documented contract | Reproduced through real Engine checkpoint/validation/reopen methods |
| R02 | High: mission/attention coverage | Project Inbox limits sessions before finding requests; older pending decisions can be omitted without an unknown-count badge | Deterministic source path; not a new 129-session integration run |
| R03 | Medium: performance | Reviewer observation loads full history repeatedly inside a transaction, bypassing the existing cache; lists need heavyweight execution frames | Measured scaling plus source trace |
| R04 | Medium: performance | One continuation validation scans and hashes the project twice | Verified call path; individual scan cost measured |
| R05 | Medium: storage/durability/work duplication | Growing conversations are duplicated in checkpoints; input publication repeats work and exposes the final blob name before a complete write | Measured growth/trace cost; publication ordering verified statically |
| R06 | Medium: performance | Every budgeted dispatch builds a complete usage report to enforce a limit | Measured aggregation scaling; source trace |
| R07 | Medium: resource accounting | Detailed inspection clones and formats data before checking its materialization budget | Verified allocation/check ordering; peak-memory impact not measured |
| R08 | Medium: backend API/UX flexibility | Semantic outcomes and pending actions still depend partly on prose, terminal keys and frontend reconstruction | Verified boundary/API and consumer paths |
| R09 | Medium: maintainability | Runtime phases, compatibility checks and service ownership are spread across overlapping structures/modules | Verified representations and call paths; design finding, not a proven invalid transition |
| R10 | Low: usability/documentation | Current overview documentation contradicts implemented capabilities and the new architecture | Verified README/architecture/index examples |

### R01 — Disk budget edits invalidate saved requests

Sources: [fingerprint construction](../src/continuation.rs#L207), [budget normalization](../src/continuation.rs#L244), [validation](../src/continuation.rs#L445), [scan scope](../src/workspace.rs#L45), [published contract](52-model-roles-and-session-budgets.md#session-wide-dispatch-budgets).

The fingerprint deliberately clears `checkpoint_config.budgets`, but it also includes `scan.files`. That scan includes `.greenlight/config.yaml` (and legacy root config files); only state, credentials and other excluded paths are omitted. Changing the budget therefore changes the raw config-file hash even when its semantic budget fields are excluded from the configuration hash.

Reproduction using a disposable initialized project:

1. Save a coding checkpoint and verify it can continue.
2. Increase only `engine.cfg.budgets.session.requests` in memory: validation succeeds.
3. Add that same budget to `.greenlight/config.yaml`, reopen Engine and validate the original checkpoint: validation fails with `Workspace, workflow or recorded inputs changed…`.

This explains why tests that only change in-memory configuration can pass while the real user flow fails. It forces a new attempt when the documented recovery is supposed to preserve messages, attempt and prior tool results. The probe does not send any model request or replay any tool.

**Simplification:** separate semantic execution identity from raw project-file observation. Normalize supported control/config paths consistently with the already-normalized configuration; keep the exact saved messages and provider/model/permission/workflow/input identity checks. Do not blanket-exclude arbitrary files or weaken source-drift checks. Version any fingerprint-algorithm change and preserve recovery of unchanged historical checkpoints; do not make all old saved requests fail merely by upgrading. If an old checkpoint lacks enough evidence to prove a budget-only change, retain it and explain that limitation rather than guessing. Add cold-reopen tests for both project-local and legacy config paths, budget-only edits, harmless formatting, and changes that must still invalidate the request. Decide explicitly whether harmless formatting is accepted; budget-only edits already have a stated contract.

### R02 — Inbox coverage is bounded by session age, not pending work

Sources: [session listing](../src/store.rs#L294), [project Inbox selection](../src/tui/inbox.rs#L90), [count completeness](../src/tui/inbox.rs#L38), [badge](../src/tui/view.rs#L351).

`Store::list` returns newest-created sessions first. Project Inbox truncates that list to 128 **before** discovering questions, clarifications and other requests. A pending question in an older session is therefore omitted if 128 newer sessions exist, regardless of whether those newer sessions need attention.

There is a visible limit note, so the truncation is not completely hidden. However, `availability_unknown()` only recognizes unavailable rows and specific text in the note; the limit note does not set that state. The tab badge can consequently look like a complete numeric count although coverage is partial. Also, a failed execution-state query for one session aborts the project load, while some other per-session failures are represented as unavailable rows.

**Simplification:** expose a backend pending-interaction query with explicit scope, pagination and completeness (`complete` / `partial` / `unavailable`). Select pending work before limiting the returned page; do not hydrate every completed session to discover that it has no request. Keep session-specific failures visible without hiding healthy sessions' requests. List ordering, grouping and colors remain presentation choices.

A small immediate fix can make limited coverage/counts truthful. A proper pending query should precede making notifications the primary interaction surface. Tests should include an old unanswered request beyond 128 newer sessions, a failing session beside a healthy one, and stable captured request identities across pages.

### R03 — Observation repeatedly reconstructs execution history

Sources: [reviewer snapshot](../src/parallel_review.rs#L1395), [pending continuation](../src/continuation.rs#L140), [history cache](../src/store.rs#L507), [refresh](../src/tui.rs#L537), [poll interval](../src/tui.rs#L1483), [catalog activity](../src/session_picker.rs#L83).

The history cache is real and useful: a warm cached read measured about **0.003 ms**. But `reviewer_snapshot_at` starts a read transaction, calls `pending_continuation` (which reads history), and then reads history again. `Store::history` intentionally bypasses its connection-level cache inside a transaction. Even a reviewer query for a session **without a review group** materializes full history twice.

Synthetic measurements for `Query::Reviewers`: **1.15 ms / 5.09 ms / 85.94 ms** at 100 / 1,000 / 10,000 approximately 500-byte events. These are isolated unoptimized-build averages. They establish scaling, not release latency or the full cost of an active child group.

The frontend also reloads project state/catalog and rebuilds the workspace projection on its 600 ms refresh path. That includes config/workflow reads even for unchanged sessions. Existing generation guards already avoid some activity, notification and usage work; the problem is incomplete invalidation/reuse, not an absence of caching. The history cache holds only one session/branch entry, which is also a poor fit for project-wide Inbox traversal.

**Simplification, in order:**

1. Find branch-visible continuation/review references using bounded metadata queries, then load the selected referenced frame only when needed.
2. Reuse one history value within a single consistent read transaction. Do not reuse stale connection-level cached rows inside arbitrary transactions merely to improve a benchmark.
3. Return a lightweight session/notification observation for routine refreshes. Load exact transcripts, large reports and native plans on explicit inspection.
4. Invalidate immutable evidence/config projections by their relevant revisions. Keep owner/request liveness checks fresh: filesystem/config and OS-lock changes are not all represented by SQLite's data revision.
5. Measure remaining synchronous work before considering a bounded background read worker. Threads should not hide unnecessary full-history work.

Useful acceptance checks count history materializations and workflow parses, rather than asserting brittle wall-clock limits on CI. Keep GL-025's separate input/stop/shutdown latency work; this probe did not measure it.

### R04 — Continuation validation hashes the same project twice

Sources: [omitted-file check](../src/continuation.rs#L478), [fingerprint scan](../src/continuation.rs#L212).

`validate_continuation` scans once to reject omitted files, then calls `continuation_fingerprint`, which scans again to compute the fingerprint. With 8,400,149 synthetic bytes in 86 files, one warm scan averaged **108 ms** in the unoptimized test build. Multiple distinct retry/ownership boundaries can legitimately require fresh validation; the duplication is inside each individual validation.

**Simplification:** capture one manifest per validation and use it for both completeness and digest input. Continue to recapture at separate consequential boundaries. This also makes the two checks refer to the same observation. Do not replace required source validation with “same mtime means safe,” skip hashing after native/manual edits, or remove approval-time rechecks. Full filesystem atomicity is still not promised.

### R05 — Store evidence once and reference it more often

Sources: [checkpoint frame and top-level messages](../src/continuation.rs#L14), [whole checkpoint publication](../src/continuation.rs#L148), [fresh coding frame](../src/engine.rs#L1720), [context plan publication](../src/context_plan.rs#L160), [request trace](../src/conversation_dump.rs#L80), [message publication](../src/conversation_dump.rs#L39), [context measurement](../src/context_measurement.rs#L57).

The existing content-addressed message store already deduplicates request prefixes. That is a good choice. However, a coding checkpoint embeds the message vector both in `Checkpoint.messages` and `Frame::Coding.messages`, and each growing checkpoint is serialized as a new whole blob. For an append-growing conversation, cumulative checkpoint storage is quadratic in turn count, even though the current input grows linearly.

A synthetic shape matching those two fields, with roughly 1 KiB added each turn, produced:

| Turns | Current message vector | Latest checkpoint | Sum of checkpoint JSON bytes |
| ---: | ---: | ---: | ---: |
| 8 | 8,573 B | 17,494 B | 80,256 B |
| 16 | 17,108 B | 34,565 B | 297,023 B |
| 32 | 34,180 B | 68,709 B | 1,140,287 B |
| 64 | 68,324 B | 136,997 B | 4,465,727 B |

These are serialized payload sizes, not a total disk-occupancy or real-workflow benchmark. Ordinary event/trace/SQLite overhead is additional.

There is repeated work around that data too. Root context-plan recording runs on fresh boundaries even with automatic compaction disabled, and publishes the message references. Request tracing publishes/checks the same messages again. Each `save_message` serializes/hashes, reads existing bytes to verify them when present, and syncs the directory even for an already-existing blob. Recording a 65-message synthetic trace took about **48.7 ms** initially and **10.3 ms** on repeated publication. Usage estimation, context measurement and planning also serialize the same prepared input separately.

At the reviewed revision there was also a durability inconsistency: `save_message` created the **final** content-addressed filename before writing/syncing its bytes. A write failure or process death can leave a partial final file. Later publication correctly refuses an existing blob whose bytes differ, so that name then blocks the same message/checkpoint rather than recovering automatically. Existing corruption tests cover the refusal, not atomic initial publication. The repository already has an anchored atomic no-replace publisher in `anchored_fs::Target::publish_new`; trace storage should reuse that primitive. This is a verified crash-window mechanism, not a process-death reproduction performed in this review. Do not repair it by silently overwriting corrupt referenced evidence.

**Simplification:** introduce one immutable, host-prepared input representation per fresh boundary, carrying canonical messages/digest and reusable trace references/measurement inputs. Keep request registration durable before HTTP dispatch. Use atomic no-replace blob publication and batch directory synchronization while preserving file durability and existing-content verification. Add failure/crash-boundary coverage for initial publication. Reuse the already computed evidence between the plan and the dispatch rather than deleting audit records.

In a later storage-version change, reference message blobs from checkpoints and keep only phase-specific state in the frame. Retain readers for existing checkpoints and exact retry behavior; do not turn recovery into replay. Retention/garbage collection must follow every checkpoint/plan/trace reference, including historical branches. The API still needs its full supported request payload: this finding concerns local duplicate work/storage, not a claim that resending chat context to a stateless provider is abnormal.

### R06 — Budget enforcement pays for a full accounting report

**Request-only slice implemented:** reservation uses a session-indexed SQLite aggregate over ledger statuses, excluding exactly `not-sent`. It does not construct calls, grouped reports or Rust payload vectors. All branches/purposes and separate retry IDs count; repeated finishes update the same row. The existing immediate transaction still covers checking and insertion. Ledger count/blob/materialization policy bounds remain enforced, and malformed JSON or missing/non-text status fails closed. Request-only checks intentionally do not validate unrelated token/pricing fields; detailed inspection and richer limits still deserialize the complete records.

**Token/cost slice implemented:** enforcement and the compact budget-status display aggregate one validated `Call` at a time in the same `created_event` order as full accounting. One accumulator owns the unchanged unknown/overflow/reservation/pricing rules. No per-model/per-attempt report groups, retained call vector, extra owned payload string or derived balance table is constructed. Full usage inspection still builds its detailed report. Shared session preflight preserves the original event/blob/materialization policy bounds before payload parsing; malformed records still fail closed, including `not-sent` rows. The immediate reservation transaction still encloses checking and insertion.

**R06's unnecessary full-report construction is fixed.** Both paths still scan O(N) ledger data (and richer limits still deserialize each record), so cumulative checking work can still grow quadratically across a long session. This is deliberately not a constant-time counter, a measured peak-RSS bound or a whole-app speedup claim. A transactionally maintained projection remains an optional future optimization if those scans become a measured bottleneck; no migration/cache invalidation/new balance authority is introduced here. The measurements below describe the original full-report path.


Sources: [reservation](../src/model_budget.rs#L166), [complete ledger read](../src/usage.rs#L707).

At review time, when any session budget was enabled, dispatch reservation called `usage_report`, deserialized every ledger payload and built grouped reports/call vectors before checking limits. Even a request-count-only budget took that path. The probe measured **2.03 ms / 20.28 ms / 105.41 ms** for 100 / 1,000 / 5,000 synthetic calls. Repeating an O(N) ledger reconstruction for every new call gives quadratic cumulative checking work. Its immediate transaction also holds the write lock while doing this work.

**Simplification:** start with a lightweight count query for request-only limits, using exactly the existing `not-sent`/failed/reserved semantics. For richer limits, use bounded aggregate reservation data or an idempotent materialized ledger projection updated in the same transaction. Keep full accounting as an explicit inspection query. Preserve unknown amounts, all-branch spending, failed dispatch reservations, captured pricing, concurrency exclusion and no double billing on repeated finish reports. No historical repricing and no “unknown = zero.”

This matters most in long sessions and concurrent observer/manager activity. It is not evidence that budget checks dominate ordinary short API runs.

### R07 — A materialization check should precede materialization

**Implemented:** reviewer projection first checks the lengths of exactly the fields it will clone, including identifiers, reports, errors, questions, workspace/stage/definition facts, command output and frozen-review member metadata. It also accounts for the projected struct/vector slots, with checked incremental charges. The complete borrowed preflight precedes any projection container allocation or field clone. Execution-only messages, prompts, plans and completed-stage archives are deliberately absent. This changes the accounting basis from diagnostic text length to the actual neutral response shape; it is not a process-RSS/capacity guarantee.

Reviewer presentation streams formatting through the existing bounded text builder, with no `format!` temporary for full evidence. Each observation carries its captured rendering bound; TUI failure is explicit and CLI uses its configured materialization bound. Diagnostic wording can affect whether a rendered string fits, but cannot change whether the structured projection fits. The existing list error excerpt remains a preview; selected evidence is exact or unavailable. No native records or action/permission identities are rewritten.

The nearby audit also replaced late checks in branch report/combined comparison output, and removed full temporary strings from dump text formatting. Pretty-printed message JSON now uses the bounded JSON writer; repeated Markdown fences are checked before construction. Dumps may explicitly refuse rendering when their pretty-printed message cannot fit the remaining output allowance, even for an excerpted preview. They never return a partial full export. Native snapshot parsing retains its existing independent limits. This fixes the reported projection/rendering sites; it does not claim that every application allocation has been audited or that peak RSS was measured.

Regression coverage rejects nineteen oversized projected field variants before the projection counter advances, retains exact question/report/error/command/member facts, excludes execution-only messages/prompts, checks container-slot bounds, UTF-8 byte boundaries, early formatting abort, bounded pretty JSON and fence-size overflow. Existing native/fake UI, archived-snapshot and dump/branch cases cover integration.

Source: [detailed inspector](../src/application_inspectors.rs#L193).

At review time, `reviewer_inspection` cloned the full structured result first. The caller then constructed full diagnostic strings with `display` and only afterward charged their size to the materialization budget. The returned result is refused when it exceeds that charge, but the limit did not prevent the earlier clones/string allocations. This includes code from the latest R8 change; functional tests did not establish a peak-allocation bound. Similar “format then check” sites deserve a focused audit.

**Simplification:** charge/check borrowed field lengths before cloning and use bounded writers when formatting evidence. Materialization accounting should cover the returned structured fields directly, not depend on rendering a CLI/TUI diagnostic. Keep exact evidence or return an explicit unavailable result; do not silently truncate authoritative records. Changing diagnostic wording should not change whether the same structured backend result fits its budget. Peak memory was not measured, and this review does not claim an observed OOM or a sandbox resource-limit bypass.

### R08 — Replace semantic text/key coupling with domain decisions

Sources: [command status parsing](../src/engine.rs#L1481), [verification status parsing](../src/engine.rs#L2170), [attention classification](../src/tui/attention.rs#L203), [approval modes/replies](../src/approval_prompt.rs#L21), [worker transport](../src/tui_actions.rs#L67), [query/result enums](../src/application.rs#L129).

Root command execution/verification tests a formatted `exit_code: 0` prefix, although child commands and named checks already use richer result objects. Attention classification compares English blocker strings, including text containing UI directions. Approval choices and replies are represented partly as terminal letters (`y`, `n`, etc.). These are maintainability and presentation-flexibility problems; this review has not demonstrated forged command success or an authorization bypass.

The application facade correctly captures command targets, uses owned snapshots and preserves native guards. However, the frontend still assembles the pending-request inventory and decides which recovery actions to offer from multiple lower-level facts. Replacing the frontend is possible now; implementing a consistently simple interface still requires too much harness knowledge in that frontend.

**Simplification:** reuse typed command/check receipts; carry a stable blocker/recovery kind separately from exact diagnostic prose; offer typed semantic decisions with explicit scope/evidence/completeness. Translate keys only at CLI/TUI edges. Keep local live approvals distinct from durable questions, historical evidence and requests owned by another process. A notification from an observer must not manufacture a live reply channel or authorize takeover.

A small application read model could offer session observation, pending interactions and lazily loaded interaction details. Existing scoped commands remain the execution path. “Available action” is advice; the backend still revalidates the captured target and authority on submission. Avoid replacing the query enum with a trait or wrapper for every button merely to eliminate variant matching.

### R09 — Narrow ownership and model runtime phases explicitly

Sources: [Engine](../src/engine.rs#L37), [Store](../src/store.rs#L124), [child state](../src/child_agent.rs#L117), [checkpoint version selection](../src/continuation.rs#L371), [guidance compatibility](../src/reviewer_guidance.rs#L48), [question compatibility](../src/child_question.rs#L45).

The source files usually have useful domain names, but responsibilities are less separate than the file count suggests. Store and Engine are extended across many modules. Engine includes orchestration, dispatch/accounting/retry, verification, action execution and checkpoint handling; Store extensions include persistence, control policy, projections and filesystem mutation. Reading one type declaration does not reveal the full ownership surface.

`child_agent::State` also represents mutually constrained phases through optional question/command/review/pending/draft fields plus flags/source progress. Existing validation and extensive tests protect those combinations, but the type allows combinations that consumers must interpret. Checkpoint version selection is a long feature-dependent branch; accepted numeric ranges are repeated in multiple modules. Adding a child capability requires knowing all of those sites.

**Simplification:** keep the existing database and engine. Establish explicit ownership for execution orchestration, model dispatch, request/continuation persistence, observation queries and workspace effects. Extract a service only when it owns a real cohesive operation; don't scatter the engine into tiny one-use functions or create a generic repository for each table. `tui_actions` can become a frontend-neutral execution/interaction module when its contract is cleaned up; renaming alone would not solve the ownership problem.

Use a validated internal phase enum for child execution, with pure transition/compatibility logic and an effectful orchestration shell. Consolidate required checkpoint-version/capability calculation and compatibility helpers where semantics actually match. Keep profile-specific policy and legacy refusal behavior distinct. A validated runtime view over the existing serialized format is a safer first step than immediately migrating every stored checkpoint. No invalid child transition was reproduced in this review.

### R10 — Overview docs need a small accuracy pass

Sources: [README caveats](../README.md#caveats-read-before-use), [architecture diagram/module list](04-architecture.md), [documentation index](README.md#decisions-future-work-and-validation).

The README says no parallel/subworkflow execution and no provider-specific reasoning parameters while later sections and runtime code support bounded child workflows and a reasoning-effort setting. The architecture diagram still shows a direct TUI → Engine path; its module description says manager routing execution does not exist yet. The index says confirmed manager restart/live delivery remain open while the manager runtime guide describes their implementation.

**Simplification:** maintain one concise current capability/architecture overview, link detailed historical delivery evidence, and distinguish implemented bounded support from broader unsupported cases. This is user-facing correctness: users should not need to reconcile conflicting milestones to know what they can do. Do not rewrite every historical delivery note as though it described today's version.

## Which design patterns are worthwhile?

| Pattern | Current position | Proportional application |
| --- | --- | --- |
| Ports and adapters / application service | Already present and useful after GL-038 | Preserve the boundary; improve its semantic read models and neutral decisions. No HTTP service or crate split is needed to do that. |
| Materialized read models / CQRS | Event history and accounting exist; readers often rebuild everything | Add lightweight, rebuildable notification/session/accounting projections. Command validation still reads authoritative state; a cached read model is never a grant. |
| Immutable prepared input / value object | Current borrowed `ModelRequest` carries messages but work is recomputed | Prepare identity, serialization and evidence references once per admitted fresh boundary; preserve exact retry input and secret separation. |
| Unit of work / durable intent | Already used for SQLite publication and native writes | Reuse one read snapshot within a query and one durability batch for related trace publication. Preserve write intent, sync ordering and no-dispatch-before-evidence invariants. |
| Explicit state machine + functional core | `Frame`, `StageKind` and typed outcomes are good starts | Express child phases, blocker kinds and compatible checkpoint features directly; keep side effects in the orchestration layer. |
| Typed result / decision objects | Provider failures and named-check receipts already do this well | Extend the same approach to root command outcomes and semantic user decisions; don't parse display prose as status. |

I would **not** add a generic event-bus framework, dependency-injection container, strategy trait for every tool, repository trait for every table, or a second workflow engine. Nor would I merge root/child execution loops wholesale: their different tool/approval profiles are intentional. Shared syntax/dispatch/evidence primitives are useful; a “universal agent” with many permission flags would be harder to audit.

## Role separation: what to keep and what to clarify

| Responsibility | Assessment | Recommended owner |
| --- | --- | --- |
| Provider transport, retries and captured credentials | Substantially separated; typed failures are useful | Provider transport plus central dispatch/accounting service |
| Execution ownership, native writes, guarded imports/restores | Strong explicit boundaries and durable intent; complexity serves control | Existing native execution/workspace services; keep rechecks at consequential boundaries |
| Exact transcripts, artifacts, branch ancestry and usage | Correct mission fit; heavy reads/storage duplication need attention | Persistence and cheap observation projections, with exact bodies loaded on demand |
| Session/notification inventory and recovery meaning | Too much assembled by the frontend | Application read models with scoped identities and typed completeness/recovery |
| Grouping, colors, focus, draft editing and terminal keys | Properly presentation work | Frontend; don't move layout/grouping preferences into execution policy |
| Child lifecycle and compatibility | Domain split exists, state ownership remains scattered | Validated child-phase/continuation domain logic under the existing supervisor |
| Large current TUI files | Clunky, but their replacement is planned | Avoid a broad cleanup of disposable layout code before GL-039; fix backend semantics and preserve reusable interaction tests |

## Mission adherence

The core direction is sound. Explicit permissions, scoped source access, pinned human approvals, exact retry without tool replay, private child proposals, guarded imports/reverts and truthful verification/accounting all help the user control AI decisions. Exact evidence is a product feature, not disposable debug noise. The separation now lets the interface hide mechanics without discarding those controls.

The main mismatch is that the user is still expected to operate technical workflow machinery to obtain the benefits. The backend needs to answer “what needs my decision, what would it authorize, what happened, and what can I safely do next?” directly. R02/R08 matter more to that goal than more screen styling or another execution capability.

Keep nested/parallel workflows, model routing and MCP as optional advanced capabilities. They serve real use cases, but should not add setup/decision burden to the default journey. Keep experimental compaction off by default under its existing quality/economics gate. Further local-model tuning, automatic compaction policy, remote decisions, additional integrations and richer branch visualization should not precede the basic conversation → decision → evidence → result loop. This is a prioritization recommendation, not a proposal to delete supported advanced workflows.

Fine-grained decision control is also not a claim of comprehensive OS isolation. Existing resource/secret-handling limits and the GL-023 work remain relevant; this review neither reran the live sandbox matrix nor established stronger isolation guarantees.

## Proposed delivery order

1. **Recovery correctness before merge:** fix R01 with real config-file edit/reopen tests. Make R02's partial counts explicit and preserve healthy requests when another session is unavailable.
2. **Backend preparation for GL-039:** introduce a small pending-interaction/observation model, bounded pending-work pagination and typed blocker/decision results. Test old pending requests and exact decision targets with both real and fake adapters. Keep the existing command and ownership paths.
3. **Stop repeated observation work:** one transaction-local history materialization, bounded reference queries, one scan per validation, relevant generation/config/liveness invalidation. Measure work counts and GL-025 UI latency before adding concurrency.
4. **Reduce durable-input/accounting duplication:** share prepared-input artifacts and batch trace durability; use lightweight budget aggregates. Treat checkpoint-format/reference changes and retention as their own compatibility-reviewed delivery.
5. **Maintenance:** narrow runtime ownership/phase/version logic and update the overview docs. Add pre-allocation materialization checks without weakening exact-evidence semantics. Avoid a large current-TUI rewrite while doing backend cleanup.

No honest basis exists here for promising an 80% whole-app speedup. We did find avoidable full-history reconstruction, repeated hashing and duplicate durable input work; removing those is a better first investment than a faster hash algorithm, a different language or broad parallelization.

## Review evidence and limits

- Source review of execution/continuation, application reads/commands, persistence/accounting, reviewer/child state, ownership/native effects, provider dispatch and TUI observation/Inbox paths, checked against runtime/design/planning docs. This is not a line-by-line audit of every file or a complete security audit.
- Three disposable native review probes completed successfully. Their success means reproduction/measurement completed; one explicitly asserts the existing budget-recovery defect. No paid inference, external services, model downloads or sandbox/tool execution occurred.
- [Machine-readable measurements](benchmarks/gl038-architecture-review.json) and [diagnostic probe source](benchmarks/gl038-architecture-review-probe.rs) are retained. The source is not registered in the normal test suite. To reproduce, register it as a `#[cfg(test)]` module from `src/main.rs` **in a throwaway checkout of `67a00fa` with the archived probe copied in**, run `cargo test --locked --offline review_probe -- --nocapture --test-threads=1`, then remove that temporary declaration. Use this temporary declaration:

  ```rust
  #[cfg(test)]
  #[path = "../docs/benchmarks/gl038-architecture-review-probe.rs"]
  mod review_probe;
  ```

  The probe asserts pre-fix behavior. Current regressions live in `continuation_identity_tests.rs` and the normal Inbox/compaction tests; do not register this archived diagnostic probe in the current suite.
- Rust 1.100.0, unoptimized test profile with debug information, one Linux x86_64 container, warm local synthetic data. Reported latencies are averages from small repetition counts, not p50/p95 distributions, release benchmarks or an optimized-before/after comparison. Source mechanisms and exact byte counts provide stronger evidence than extrapolated speedup percentages.
- Runtime files were restored after the probes. The previous revision's 1,016 ordinary-test/Clippy/MSRV validation remains recorded in `06-validation.md`; this review did not rerun or expand that whole-suite claim. Baseline passing tests did not cover the demonstrated on-disk recovery flow.
- No production fixes, provider/configuration changes, merge or deployment were performed as part of this review. Proposed work above is a review result, not a completed backlog item.
