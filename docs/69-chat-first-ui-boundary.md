# Chat-first interaction and frontend/backend separation

Recorded 2026-12-12 from user feedback. This is the delivery contract for GL-038 and the product brief for GL-039, not a committed replacement layout. GL-037 was accepted and merged. The complete frontend now uses one injected application port, with neutral snapshots, shared terminal-independent formatting and fake-backed interaction/render coverage. R1–R8 implementation and final validation are recorded below; GL-039 remains the later frontend replacement. Delivery sections retain their historical scope/status at the time of each slice.

## Product direction — GL-039

The default interaction should be one conversation with the main agent plus actionable notifications. Greenlight remains an AI harness with enforced restrictions. Those restrictions should produce understandable requests, documents, results and optional graphs, rather than requiring users to operate the internal workflow machinery.

- Give the main agent a persistent, prominent conversation. Reuse the existing manager/coordinator and delivery machinery; this is not a request for a second planner or execution engine. The manager already answers, routes and clarifies messages; the missing work is a coherent primary conversation surface.
- Bring child questions, approvals, provider pauses and recovery needs to the user through notifications and contextual conversation cards. A notification retains the real asking agent and captured reply/decision target without requiring the user to navigate several process screens.
- Make reports, documents, diffs, graphs and source evidence available on demand from the conversation/result. Technical activity, provenance, IDs and pipeline controls remain optional inspection paths.
- Keep restrictions and execution decisions enforced in Rust. Clear language and simple navigation must not silently broaden permission scopes, replay a tool, approve a request or weaken verification. The user must still understand the specific decision when one is needed.
- Preserve drafts, agent/session identities, historical evidence and truthful queued/delivered status across views.

Acceptance scenario: describe a task, follow the main conversation, answer notifications, inspect the result and optionally open evidence. Ordinary work should not require knowledge of internal step IDs, agent profiles or pipeline navigation. Exact layout, main-agent authority and the mapping of inline notification replies remain design work; the current UI is a usable interim implementation.

## Post-review pending-interaction inventory

`Application::pending_interactions(scope, cursor)` now owns the saved Inbox projection. `None` scope reads project sessions through an indexed rowid keyset; a captured `Target` reads only its current branch. It returns plain `PendingInteraction` values for child questions/guidance, manager clarifications, recovery attention, unavailable state and another process's live ownership. Request IDs retain session/branch/question or checkpoint identity. A shared terminal-independent attention classifier supplies both the inventory and the existing TUI; widget colors and key actions remain in the frontend. This is a read-model extraction over existing records, not another scheduler or an authorization path.

Each call inspects at most **64 sessions** and returns at most **128 persisted entries**, including unavailable markers. One busy session can span pages. Opaque in-process cursors bind the scope and, when resuming within a session, a digest of its projected request identities/bodies. Changed within-session requests require Refresh rather than skipping entries against an obsolete offset. New activity in newer sessions does not invalidate browsing older sessions; Refresh starts again and includes newly created sessions. Each page is a current observation, not a frozen multi-page database snapshot. Concurrent database changes during a query reject the observation. Cursors are not persisted, remote transport contracts or grants.

`covers_scope` states whether all persisted candidates fit in this first page; `incomplete` flags read failures. A `LiveOwner` entry separately represents an unknown process-local decision count. Consumers must consider all three before claiming a complete count. Quiet pages can be empty while `next` still points to older sessions; that is not “no pending requests in the project.” Projection failures are isolated per session/query family, retain healthy requests and retry without a new database generation. Existing history/materialization limits still apply. The session/request limits bound enumeration and returned entries, not the cost of materializing a single permitted history; the review's R03/R07 read-path work remains.

The TUI adds **[>] Next requests**, **[<] Previous requests** and **[R] Refresh**. Counts describe the loaded page and this process's pending prompts, with `+?` for partial/unavailable coverage; they are not accumulated project totals. Live channels are overlaid by the owning frontend and remain reachable even if their session is on another page. Reading another process's ownership never manufactures its permission channel. Opening still delegates to existing scoped inspection/command handlers, which revalidate native authority before effects. Paging itself starts no worker, provider request, tool, approval or reply.

This addresses R02's session-age cutoff and the inventory-ownership portion of R08. It does not replace existing prose-based blocker classification or terminal-letter decision transport, optimize reviewer history loading, or implement GL-039's chat-first frontend.

## Post-review cross-session history working set

`Store::history` now retains a bounded collection rather than one session/branch slot. Entries share one local/peer SQLite revision; a changed revision clears the working set. Exact session and branch keys preserve fork/historical cutoffs, and returned `History` values retain their existing copy-on-write ownership. Arbitrary transaction-local reads still bypass both reuse and publication. A successful read is published only if its captured database revision remains current after the native read transaction. Errors never become successful cached histories.

Additional working-set admission is limited to 64 histories and an eight-MiB retained allocation estimate, further capped by `limits.materialized_bytes`. The original single most-recent materialization slot remains alongside it, including for large/overflow histories, so a long conversation does not lose its existing warm-read reuse. Shared `Arc` values do not duplicate event bodies when both tiers reference the same history. The estimate includes event-vector/string capacities, keys and metadata allowance. It is not a process RSS limit: callers may independently retain returned values, and native materialization has its own existing limits. Over-budget histories are returned exactly without truncation and may occupy only the original recent slot, not the additional working set. Overflow entries do not displace admitted entries, avoiding a sequential over-capacity sweep that reloads every session. Native row/count/body/byte preflight, lineage validation and transaction rules are unchanged. Cache state is connection-local and discardable; no schema or persisted format changes.

Inbox now passes each session's already loaded history to the shared manager-clarification parser. This makes its question/answer/automatic-routing facts use the same captured evidence as attention assembly, without another store history lookup. Standalone clarification queries still use the same parser over a native history read. Reviewer source-integrity/provenance checks, ownership, pending writes and native command authority remain separate fresh observations.

Native regressions count one materialization per admitted session across repeated project Inbox reads, check branch cutoffs and local/peer commits, preserve rollback isolation, and prove that owner loss remains visible without a database revision or history reload. Capacity tests cover sequential overflow, exact oversized histories and preserved most-recent large-history reuse. This removes cross-session cache thrashing, not cold full-history work or all repeated parsing. R03 remains open for measured manager clarification/control projection and cold Inbox attention reads; no whole-app latency claim is made.

## Post-review workflow and workspace observations

Workflow compilation now has an explicit reader context. Native `load_workflow`/`load_workflow_inner` construct an uncached reader and retain their existing safe-file/config/include validation behavior. The observation reader instead uses one freshly captured config snapshot during a compilation and records the actual requested workflow, imported review, child-definition and include sources with their read limits and content digests. No thread-local/global policy cache or whole-project scan is introduced. Its returned display definition contains only title, step IDs, objectives and output names; it cannot substitute for the executable `LoadedWorkflow` used by commands.

Every reuse reselects the workflow root, re-reads the config source, and safely re-reads every recorded dependency with its captured bound. Selected path/content changes, changed source limits, restored-mtime edits, missing/inaccessible/private/escaping sources, and changed imports/includes invalidate reuse. Failed compilations are not cached; repairing a missing include is retried without a database change. Capture is bounded to 1024 source paths (4096 bytes each), with at most eight admitted entries and a one-MiB display/source-metadata estimate per entry. Incomplete/large observations return their exact native-derived display data without retaining it. Once a capture is incomplete, further reads do not spend work hashing/tracking it.

Discovery still enumerates the selected directory each time, so additions/removals and private/legacy directory precedence remain visible in an empty project. Only successful compilation work is reused; child-only root probes and invalid definitions retry. Overflow entries compile uncached instead of evicting the whole working set on each over-capacity directory sweep. Removed workflow IDs are pruned after discovery; an unavailable listing clears those admitted entries. Session creation still validates native definitions again.

Workspace projection is split into private recorded facts and a fresh live overlay. The bound application adapter may reuse one bounded recorded projection at a matching full session value, SQLite revision and validated display-definition revision. A known concurrent commit, transaction-local read, source failure, absent source revision or oversized record prevents reuse/publication. Historical definitions, input/approval receipts, verification and blockers retain their captured semantics. The overlay always checks owner liveness and pending writes again, applies the current-step state and recomputes the primary action; it never returns cached owner/grant availability. Both the scoped Workspace query and Inbox use this path. Native direct loads use the same projector without the adapter cache.

Regressions compare native/observed workspace fields, assert unchanged compile/build counts, observe owner loss at an unchanged DB revision, retain recorded attempt objectives through source edits, reject stale source after missing/private/out-of-root includes, retry repairs, and refuse transaction-local cache pollution. Large definitions retain exact content uncached, and an over-capacity discovery sweep preserves admitted reuse. There is no new persisted data/schema, scheduler, file watcher or summary-based command path. File I/O/integrity checks and native command revalidation remain deliberate; no whole-app speedup is claimed. Remaining R03 work is composite per-session/Inbox query reuse, not workflow/workspace/discovery parsing on an unchanged successful observation.

## Post-review observation refresh reuse

Catalog/viewer delivery at `342f040`; later workflow/workspace reuse is recorded above.

`LiveApplication` owns one transient catalog snapshot and one parsed viewer-settings entry. Catalog sessions/activity are SQLite-only observations keyed by the bound connection's local/peer revision. On a miss, one read transaction captures both lists; a concurrent commit prevents the result from being tagged current. Returned catalogs are owned clones, so frontend sorting/filtering cannot modify the stored observation. Transaction-local reads bypass and clear the entry; failed reads are not cached, and rolled-back rows never enter it.

Viewer configuration is reselected with the existing path-precedence rules and re-read through the same bounded anchored reader on every `project()` call. Only a matching selected path and content digest reuse parsed display settings. Equal-size edits with restored mtimes are observed, and newly preferred config paths are revalidated even if their bytes match. Missing/unsafe/oversized/invalid sources clear the viewer entry and return unknown configuration; parse errors/raw source are not exposed or cached. Failures retry without requiring a database change. Native `load_config` still reads/parses/validates freshly; the shared source/parser extraction is not a global policy cache.

The retained settings cover only viewer provider/model metadata, budgets, model roles and the manager flag. Credential display is resolved on each observation, and project ownership/OS locks, pending writes, MCP state and sandbox capabilities remain fresh. Entire `ProjectState`/workspace projections, workflow discovery, native authorization and worker settings are not cached here. Native commands retain their existing configuration/loading and revalidation semantics.

Test-only counters prove repeated unchanged catalog/config observations load/parse once. Native cases cover local/peer commits, caller-owned mutation, transaction rollback/read errors, same-size restored-mtime edits, path precedence, secret-bearing invalid configuration, symlink/oversized-source rejection and repair. Owner loss is visible without a database revision even while catalog/config entries are reused. Caches hold one entry each for the adapter lifetime; they create no persisted state, schema change, TTL, background watcher or worker. Source I/O and credential/liveness checks remain intentional. Remaining R03 work is workflow-definition/workspace rebuilding, empty-project discovery and composite per-session/Inbox read reuse; no whole-app latency claim is made.

## Post-review lightweight reviewer summaries

Delivery at `03c4335`; subsequent refresh reuse is documented above.

New checkpoint publication writes a discardable `checkpoint_summaries` row keyed by the exact source-blob hash. Its versioned payload contains checkpoint scope, job IDs, report-presence flags, exact outstanding questions, command-state flags and whether child projections exist. It contains no conversations, report bodies, command plans, permissions or executable checkpoint frames. The payload checksum detects damaged derived records, while publication couples the row and authoritative continuation/review reference in the same SQLite transaction. Existing projection-link transaction boundaries stay intact; ordinary validation keeps its prior read/cache behavior before the publication transaction begins. Oversized derived metadata is omitted rather than preventing a native checkpoint save.

Routine `Query::Reviewers`/Inbox discovery uses this metadata for newly published ordinary checkpoints. It still verifies the original anchored source bytes, size and checksum on every observation: blob I/O and hashing are retained, but native checkpoint/conversation decoding is avoided. Missing, damaged, unreadable, unsupported-version or over-budget derived records use the original native reader; they never imply an absent request or trigger a read-side repair. A missing or corrupt source remains an error. Existing checkpoints are not rewritten/backfilled on read, and older writers remain compatible by simply producing checkpoints without a summary row.

Native and summary reads share one status classifier over borrowed job facts. Status/error events, saved replies, queued guidance and OS-lock liveness are queried freshly; no live owner/grant/availability decision is cached in the row. Compacted groups always use native candidate/plan/provenance validation. Native inspections and commands do not consume summaries and revalidate their captured targets/authority through their existing paths. A summary is never converted into a synthetic executable checkpoint.

The index is derived private SQLite data, not a new audit/retention authority: deleting its rows only restores native reads; orphan summary rows do not make a checkpoint reachable. Legitimate native checkpoint publication can replace its own derived row; reads never mutate it. Checkpoint schemas, trace filenames/contents and recorded activity formats are unchanged. Existing stores gain the additional table on open, with no bulk migration.

Regressions assert zero native checkpoint decodes for fresh ordinary overview reads, including a large non-review pending frame before an archived group. They compare native/summary statuses and identities, test owner loss with no database revision, preserve one native/history validation for compacted groups, exercise legacy/damaged/unsupported/oversized fallbacks, refuse corrupt source evidence, and roll back a derived row when reference publication fails. R03 remains open for broader project/config/catalog refresh and measured cross-session reuse; the summary slice does not claim zero source I/O or an end-to-end speedup.

## Post-review reviewer control reads

Control-query delivery at `90a1384`; these native reads remain the inspection and compatibility fallback beneath the summary path above.

Current reviewer observation uses indexed, branch-visible newest-reference queries rather than loading history to find pointers. A workflow continuation search parses newer manager references with the same strict parser, stops at the first workflow checkpoint or explicit clear, and respects inherited fork cutoffs. Archived/historical lookup loads only the latest visible review-snapshot reference. Searches preflight payload length, enforce aggregate materialization and inspected-reference counts, and stop once the selected reference is known. A malformed newer reference is an error; an oversized old record behind the selected pointer is not read. No resource failure is reported as “no group.”

Ordinary groups then load only six host child-status event kinds in the captured step/attempt window and historical cutoff. A metadata preflight enforces count/body/materialization limits before those payloads are fetched. Unrelated model/tool/artifact bodies and statuses outside that window do not consume the control-query budget. The capture watermark still comes from all visible event metadata, not just status records. Existing latest-job status, reply/guidance addressing and ownership checks retain their behavior. The full-history inspector retains its original limits and exact bodies.

Selected checkpoint blobs keep their existing anchored-file, size, checksum and native serde-schema checks. Direct typed decoding removes an intermediate JSON tree, and selecting a pending parallel group moves its checkpoint instead of cloning its conversations. Compacted groups still take the single full-history validation path for memory/projection provenance; it is not replaced by a partial control history. Opening conversations and executing decisions continue through native validation and guards. There is no new persisted summary, checkpoint version, index, cache or scheduler in this slice.

These native reads require **zero full-history materializations** for ordinary groups and **one** for compacted groups. They still decode selected checkpoint frames; the summary path above removes that construction for newly published ordinary overview reads. Broader refresh/config invalidation remains open.

## Post-review reviewer observation

Initial transaction-reuse delivery at `45e6680`; the current ordinary-group path is described in the control-read section above.

Reviewer reads retain one SQLite read transaction and fresh OS-lock ownership checks. Within that transaction, pending-checkpoint lookup, status assembly and compacted-child link/candidate/plan/provenance checks consume the same branch-visible history value, including accounting-call visibility. The usage ledger keeps its original limits, filtering and aggregation; visibility derives event IDs from the borrowed history rather than materializing it again. Historical display borrows event bodies from that retained snapshot. Existing direct validation entry points still obtain their own authoritative history; the new shared-history paths are internal helpers for an already captured read scope. Arbitrary transaction-local rows are never installed in the connection-wide cache. This is explicit read-snapshot reuse, not a second cache with weaker invalidation.

A covering `events(session, branch, kind, id)` index allows metadata-only checks for relevant continuation/review references, respecting ancestor fork and requested historical cutoffs. With no relevant references, reviewer observation returns no group without loading unrelated event bodies, even when full-history inspection would exceed its body/materialization limit. A visible malformed reference is still an error, and stale branches and invalid capture cutoffs are rejected. Adding the index requires a one-time index build on existing stores; no event/checkpoint format is rewritten.

Regression counters assert zero full-history materializations for absence and one for current, archived and compacted-child groups, including a warm connection cache. Read observations change no events/decisions or database generation. Existing native validation, projection provenance, drift/refusal and CLI policy tests remain authoritative. The counters are test-only, with no production telemetry or timing threshold.

This initial transaction-reuse delivery was extended by the control reads above. Selected execution-frame decoding and broader refresh/config invalidation remain open; the single-session history cache, model dispatch, authorization and command handlers are unchanged. Neither delivery claims an end-to-end or release-mode speedup.

## Initial separation audit — GL-038

Historical baseline before R1–R8. The delivery records and acceptance matrix below describe the current implementation:

| Area | Observed state | Follow-up |
| --- | --- | --- |
| Engine, continuation, parallel-review and Store modules | The checked authority modules do not import the TUI/Ratatui; CLI and TUI share execution rules | Preserve this direction and enforce the import boundary |
| `src/application.rs`, `src/tui_actions.rs` | Injectable query/command port delegates workspace commands to the original typed worker/approval transport | Migrate other domain command families without another scheduler |
| `src/tui/compose.rs`, `src/tui/progress.rs`, `src/tui/inbox.rs` | Session/history, request overviews and child-chat records come through the application port; grouping consumes plain snapshots | Remaining opening/decision handlers and inspector snapshots still need migration |
| `src/tui.rs` and action handlers | Frontend coordinates Store reads, workers and presentation state together | Make a small application boundary injectable instead of binding every UI test to a real Store/Engine |
| `src/workspace_view.rs` | Ratatui width dependency removed; existing neutral Unicode width utility preserves layout calculations | Remaining shortcut/presentation labels should not define backend commands |
| Existing TUI tests | Real-adapter coverage retained; activity grouping/navigation also has a plain-snapshot fixture that creates no Store or database | Expand fake-adapter interaction/render coverage and command assertions |

This is a focused inspection, not proof that every module is already decoupled. Renaming files alone will not satisfy GL-038.

## First delivery: backend query ownership

All three audited production SQL sites are out of the frontend. The remaining `.db` uses under `src/tui/` are test-only fault injection, not application reads/mutations.

| Backend query | Plain result | Scope and errors |
| --- | --- | --- |
| `Store::attempt_window(session, attempt)` | Optional start and exclusive next-start event IDs | Current session/branch/step only. Legacy untyped child records may follow an ended attempt until the next same-step attempt; `end_event` is not a substitute. Missing/foreign targets return None; database failures propagate. |
| Existing `Store::attempts(session)` | Owned attempt records | Bounded branch lineage with fork cutoffs and inherited-partial state. Activity grouping receives these records, not a Store or SQL cursor. |
| `Store::event_location(session, event)` | Branch and raw timestamp | Visible session lineage and ancestor cutoffs; hidden/foreign/unknown records fail. The event body is not loaded, including when it exceeds the body limit. Workspace presentation formats the returned timestamp. |

The legacy-chat fallback now explicitly requires the selected step as well as session/branch identity. Typed historical records keep their existing exact-attempt selection. A time window for legacy untyped records is a fallback, not proof of child run/stage identity; the future conversation port must retain typed identities and uncertainty. Query failures no longer silently become empty grouping/chat state. These are read boundaries; execution, permission, retry and worker transport rules are unchanged.

`App::rebuild_progress` accepts Session, AttemptInfo records and history values. A deterministic fixture constructs those values directly, groups interleaved questioning/working agents, distinguishes response-format errors from tool failures, drills into a group, preserves reading scope across refresh and clears it on a branch change. It opens no database, starts no worker and uses no provider. This fixture isolates one view; the application port below adds injectable real/fake consumers, not a fully migrated frontend.

## Injectable application port — first consumers

`application::Application` has synchronous scoped `query` and `submit` operations plus project-bound `project`, `workflows`, `sessions` and `generation` reads and `create_session` persistence; project discovery does not invent a session/branch target. `LiveApplication` binds an existing Store/project; `FakeApplication` supplies owned fixture values and records commands, holding channel endpoints for deterministic worker completion. There is no new HTTP service, scheduler or injection framework. The historical `tui_actions` module name remains, but its worker transport is toolkit-independent and is reused unchanged.

| Surface | Current contract |
| --- | --- |
| `Target` | Captured session ID and active branch; the real adapter resolves fresh storage state and refuses a changed branch. Historical read families will need explicit contracts rather than silently changing this target. |
| Query families | Bounded attempts and event metadata, full/preview history, execution/workspace projections, current reviewer overview, captured child conversation, session usage/accounting, artifact metadata/versions/bodies/notes/provenance, draft preparation facts and native edit facts. Legacy attempt windows are now internal to conversation projection, so the redundant public window query was removed. Existing Store scope/lineage/resource/error rules remain authoritative. Queries do not start a worker or dispatch provider/tool work. |
| `Snapshot` | Owned plain value plus target and connection-local read generation. Consumers check target and expected value family before consumption; activity loading retains the previous model on failure. The generation is not a durable revision, an atomic composite snapshot or a command grant. The existing whole-refresh generation remains captured before loading dependent views. |
| Command families | Artifact revision/comment publication retains exact source, latest-version guard and literal content. Workspace prepare/bind/import/discard retains checkpoint, child, workspace, head, selected files, choice and discard stamp. Child replies/guidance retain attempt/agent/question or checkpoint identity and literal text. Reviewer continuation carries checkpoint/agent identity. Commands never replace captured values with the latest selection. |
| Real command execution | Fresh branch preflight, then native persistence (`Saved`) or the original worker (`Worker`). Workers retain native owner/checkpoint/head/stamp/permission checks after dispatch; preflight and continuation hints are not authorization. The project root comes from the bound backend Store, not a frontend-supplied command path. |

Activity loading, session discovery, full/preview history, Inbox/request overviews, child conversations and workspace projections use the real port. Activity loading also accepts the fake port directly. Workspace confirmation accepts either port: size/running-work/conflict-choice controls stay in presentation; submission goes through the backend. Immediate submission rejection retains the frozen confirmation for inspection; it does not start a worker, retarget or retry automatically. An asynchronous worker failure still follows the existing outcome path.

Pure fixtures verify activity reads emit no commands, wrong-scope/type snapshots leave the prior view intact, backend query errors propagate, competing copies require explicit choice, and emitted workspace commands retain exact copy/head/files/branch. Fake channels report completion without a thread or database. Real-adapter tests exercise scoped reads, foreign/stale scope, storage errors, unchanged read history and the original worker's invalid-checkpoint rejection without model dispatch.

The full TUI still constructs real adapters at these migrated call sites and calls Store for remaining inspections, command opening/revalidation and project/configuration metadata. This is not yet a whole-application fake frontend. Remaining snapshot consumers, command families, presentation labels and the broader interaction/render scenarios below are required before GL-038 closes.

## Session, history and request read-model delivery

The project catalog returns owned sessions/activity metadata; sorting, selection and discovery-error presentation stay in the frontend. `HistoryView` distinguishes complete history, explicitly bounded previews with their limit reason, and ordinary query failure. Only native typed resource-limit failures produce previews. Preview construction uses the original backend limits and exact-body access remains guarded. Inbox discovery treats incomplete history as request availability unknown, not an empty/complete request list.

Current reviewer overviews contain agent/checkpoint/attempt/question identities, recorded status, report presence and input-needed flags; they expose no executable continuation frame. Backend projection owns current-question and paused-child classification. The normal question banner and Inbox loader consume the same facts. Local live approval channels remain with the owning frontend; remote-owner decisions remain explicitly unavailable. Manager clarification presentation still reduces recorded history and is a remaining projection cleanup.

Child-chat queries validate the current group, attempt and agent, then return neutral typed entries with source event IDs: questions, human messages with delivery state, tool requests/results, response-format errors and recorded visible model responses. Backend selection retains typed attempt identities and the documented legacy time-window fallback. Code fences, bubble labels, colors and the existing nine-message/64-KiB preview behavior stay in presentation; no model-authored text becomes execution authority.

Question replies retain attempt/agent/question identity across unrelated sibling checkpoint progress, matching native reply validation. Guidance stays pinned to its captured checkpoint. Changed question IDs, completed jobs, foreign attempts and changed branch/group state fail without retargeting. The returned question text comes from saved backend state, not caller-provided text. Reading adds no model/tool request or answer event.

Fake-backed fixtures now load and render an Inbox with two waiting agents at narrow/wide sizes, preserve drafts across query failures, show unknown availability for incomplete history, and render child-chat delivery/failure/question entries without a Store or worker. Wrong-question data leaves the previous conversation intact. Real-adapter tests exercise history budget previews versus corruption, filtering of foreign-attempt evidence, stable questions across checkpoint progress and guidance/stale-question refusal. Existing opening/decision guards remain native and are not bypassed by these read models.

### Child decisions and accounting delivery

The command port now accepts captured child replies/guidance and explicit reviewer continuation. `Submission::Saved` is distinct from `Submission::Worker`: persistence succeeds independently of a later continuation attempt. The real adapter delegates saving to native question/attempt/agent checks and checkpoint-pinned guidance checks. A continuation hint only describes saved state; the existing worker revalidates ownership and checkpoint before execution. Replies remain literal, including slash-prefixed text and whitespace. Rejected saves retain drafts; successful saves clear them even if continuation cannot start, preventing misleading duplicate-send advice.

Usage/accounting inspections use a session/branch-scoped query and retain selection by exact request ID. Missing requests are not replaced with the latest request. Fake-backed tests cover rejected saves, successful saves followed by continuation failure, guidance without automatic continuation and mismatched accounting scope. Real-adapter tests retain question identity across sibling progress, reject stale guidance and save literal answers without inference.

### Artifact and native-edit inspection delivery

The artifact browser now lives in presentation (`tui/artifact_browser.rs`). It consumes scoped metadata, version-list, exact-body, comments and provenance queries; native storage still owns lineage visibility, blob limits and source records. Provenance requests carry a name/event identity, never a caller-supplied storage version. Diff formatting and the existing 256 KiB per-version diff cap stay in presentation. Browser refresh preserves its captured event selection and leaves the previous version list intact if that event disappears; changed session/branch or mismatched body identity fails without substituting a latest body. Artifact lists, selected bodies, final-report reads and artifact-draft source loading use the same query port. Checkpoint approval and artifact-write guards remain native and are not replaced by inspection queries.

Native-edit aggregation now lives in `edit_review`: ordered before/after chains, history gaps, revision IDs, write counts and exact `edits.kept` markers are backend facts read in one database transaction. The TUI consumes the owned snapshot and retains file selection, overview/hunk state, labels and diff formatting. This query does not stage, accept or revert anything. Restore previews and decisions still require migration; grouped historical review is covered below.

Fake fixtures exercise exact artifact diff endpoints, identity/scope rejection, selection after failed refresh and native-file selection across reordered lists without a Store or worker. Real-adapter parity covers original versions despite replacements, foreign/name rejection, unchanged history and kept/gapped edit chains. Existing branch cutoff, body-limit, provenance, immutable-version and guarded undo regressions continue to run.

### Grouped historical edit inspection delivery

Grouped review now travels through `Query::GroupedEdits` as an owned snapshot. Native storage retains the transaction, lineage cutoff, durable attempt attribution, separate user-rerun/restore groups, continuity facts and materialization limits. Its diff formatting, explanatory labels and rendering budget enforcement live in `tui/grouped_edits.rs`; backend production code no longer formats grouped-review text. The consumer verifies both envelope and embedded session/branch scope. Reading and rendering neither stage changes nor authorize a restore.

The snapshot remains immutable until explicitly reopened: later journal writes cannot rewrite an open historical diff. Fake-backed rendering covers both step/attempt grouping and scope rejection without Store/worker dependencies. Real-adapter tests retain read-only history, distinguish fresh reads from frozen snapshots, reject a stale branch and preserve inherited fork cutoffs. The original grouping, unknown attribution, interrupted history, missing-body and rendering-limit cases remain in the full suite.

The reviewer inspector migration below replaces the executable snapshot and its coupled consumers with neutral data and captured commands. Native checkpoint validation and archived state remain backend-owned.

### Neutral reviewer inspection and controls delivery

Reviewer inspector data in the TUI no longer contains `parallel_review::Snapshot`, executable checkpoint frames, agent messages or prepared tool plans. `ReviewerInspection` carries checkpoint/attempt identity, status/report/question data, stage/workspace identifiers, command uncertainty and captured capability facts. The adapter owns the projection and charges its retained diagnostic/report text against the materialization budget. Inspector rendering and selection stay in presentation; existing detailed diagnostic wording remains backend-generated and is part of the remaining shared-label cleanup.

Inspector loading, Inbox/question opening, activity drill-in, forensic conversation details and workspace capability discovery all use this contract. Consumers verify session/branch identity and complete per-agent arrays. A capability describes captured state; it never grants execution permission. Native stop validation and reviewer continuation are explicit adapter commands. Retry rejection retains inspection and drafts; command uncertainty remains non-replayable. Workspace continuation uses the same captured command port. Literal reply submission and native question guards remain unchanged.

Transcript queries carry a checkpoint/attempt/step identity, agent ID and captured history cutoff. The backend reconstructs the archived checkpoint from branch-visible history as of that cutoff, checks the captured identity, and delegates to the existing bounded transcript reader. No frame or caller-supplied conversation is accepted from presentation. Later sibling checkpoint progress or a new attempt cannot replace the frozen transcript; explicit refresh still checks the selected group/agent. Invalid captures fail without opening another conversation. These are reads and cause no model/tool dispatch.

Real-adapter coverage retains frozen transcripts across checkpoint progress and later attempts, rejects foreign attempt captures and refuses cancellation without a live owner. Fake fixtures load/render inspection data and transcript text with no Store, verify captured query/command payloads, keep inspection/drafts on retry rejection and refuse historical/uncertain continuation. The existing real engine/TUI reviewer, question, transcript and workspace regressions remain required.

### Artifact draft and publication commands

Artifact draft preparation is a scoped query returning exact name/source identity, a captured latest version and initial text. The real adapter checks project availability, version visibility and the existing edit-size limit. The query creates no file or lease and grants no right to publish later. Private draft files, editor launch, local unchanged/empty cancellation and recovery stay in presentation; consumers validate query scope and exact artifact identity before creating a draft.

Revision and comment publication use `Command::ReviewArtifact`, carrying the original session/branch, name, source version and literal content. Revisions also retain the captured latest-version guard; comments remain tied to their exact source and may refer to an older visible version. The real adapter delegates to the existing native control lease, branch/source/latest checks and publication size limits. `Submission::ArtifactReviewed { changed }` distinguishes an actual save from a native no-op; neither outcome starts a worker or dispatches the model. A failed operation is not silently retried or retargeted.

Editor failure and save failure still retain private recovery drafts. Native ownership-cleanup errors can occur after persistence, so the existing diagnostic continues to advise inspecting saved history before retrying. Read-only refresh/reader failures after a confirmed save remain reported separately. Fake fixtures exercise draft preparation/publication without Store or worker dependencies, preserve literal fields and private drafts on rejection, and keep unchanged/blank drafts from emitting commands. Real-adapter parity covers original versions, stale latest/branch checks, exact comments, native no-op outcomes and unchanged history on rejected saves.

### Project ownership and viewer metadata delivery

The project-bound `Application::project` read supplies pending MCP state, ownership availability, the state-directory display path, sandbox capability text and a restricted viewer-configuration projection. It does not invent a session/branch target for an empty project. Only configured model/role names, budget settings, the manager-enabled flag and existing masked `ConnectionInfo` cross this boundary. Raw provider/project configuration, full credentials and configuration parse-error excerpts do not. Invalid configuration is represented as unavailable; it never creates fallback settings or enables the manager.

The TUI no longer reads project ownership, pending MCP status or viewer configuration directly during refresh. Its empty-project configuration hint uses the same observed availability, and technical details consume the projected directory/capability values. A failed project read leaves the previous view intact and propagates the error; a reported ownership-observation failure remains visibly unavailable, with native execution guards authoritative. Reads start no worker, acquire no execution ownership and grant no permission. These observations are not an atomic settings revision; config files are re-read rather than cached by database generation.

The existing provider screen still prefers an active worker's captured connection and key summary, including paused retries, over current viewer settings. Metadata refresh does not reload worker credentials or substitute another process's key. Native project ownership and config selection remain in the backend; drafts, focus, notices and presentation stay in the TUI. Real/fake regressions cover empty-session loading, live ownership, unchanged history, config-file refresh, absent settings and masked/origin-only provider data.

Remaining execution/decision commands and further technical/history inspection remain separate migration work. Whole-frontend injection and shared-label/import-boundary cleanup are still required before GL-038 closes.

### Workflow discovery, creation and initial startup delivery

Project-bound `Application::workflows` returns owned workflow choices, including invalid/child-only diagnostics. Selection, goal editing and form errors now live in `tui/creation::Form`; `session_picker` retains native discovery and validated persistence functions without frontend form state. Empty-project setup hints use the adapter catalog. No root path, loaded workflow definition or tool plan comes from presentation when creating a session.

`Application::create_session` persists a ready session using the bound project, reloading the selected root workflow at submission, rejecting invalid/child-only definitions, trimming the goal as before and retaining pending-write guards. It does not start execution. `Command::StartSession` separately carries the saved session/branch and start step. The adapter preflights availability; the existing worker transport calls the shared engine lifecycle with a created-session claim that rechecks branch/step/ready state under native project/session locks before publishing ownership. No second scheduler or permission mechanism was added.

Creation rejection keeps the workflow/goal draft. Once persistence succeeds, a refresh or startup rejection reports the saved session as created but not started, rather than inviting duplicate creation. Explicit startup retry addresses the saved target; local active work prevents another dispatch. A busy project still allows saving the ready session and blocks its startup, matching previous behavior. Editor/back/cancel behavior and goal restoration remain presentation-owned.

Real/fake adapter tests cover changed definitions after discovery, empty/literal goals, read-only catalogs, ready-state persistence without attempts, stale claim rejection with no ownership/history publication, project-busy startup and captured startup payloads. Existing child-only discovery and TUI creation/navigation regressions remain required. Remaining execution/decision commands, further inspections, whole-frontend injection and shared-label/import-boundary cleanup keep GL-038 open.

### Owner and MCP recovery controls delivery

`Command::RecoverOwner` carries the selected session/branch and returns the native recovery message without a worker. Native recovery retains project/session locking, live-owner refusal, quarantine/token checks, grant preservation and manager-route invalidation. The selected-branch guard runs inside those locks before any recovery mutation, closing the preflight race. The CLI's existing unscoped recovery entry point retains its behavior. Owner recovery never starts or resumes execution, reconciles source writes or acknowledges a remote outcome; native no-op recovery also remains a no-op.

Project-bound MCP report and acknowledgement methods retain the exact intent ID and note, delegating to the existing native journal/control lease. No session target is invented for the project-wide ledger. Acknowledgement settles only the native recovery record; it neither replays a call nor certifies remote success. Active local work blocks the UI acknowledgement path, and native ownership, note-size, UUID and terminal-state checks remain authoritative. Menu report reading preserves drafts; explicit slash-command reading clears its own command text as before.

Button and slash owner-recovery paths use the same adapter command. A completed recovery or acknowledgement remains distinct from a later view-refresh/report failure, preventing incorrect retry advice. Refused acknowledgements preserve command drafts. Project-owner navigation also observes ownership through the project read adapter and starts no work. Real/fake tests cover live/stale owner refusal, unchanged history on refusal/no-op, durable interrupted ownership, unresolved/dispatched MCP outcomes, non-replay evidence and saved-note/report-failure feedback.

The restart/restore migration below replaces native plans and guided route objects in presentation while preserving preview identity, live-file validation and explicit confirmation. Remaining commands/inspections, whole-frontend injection and shared-label/import-boundary cleanup keep GL-038 open.

### Restart review and confirmation delivery

The TUI now holds a plain `RestartReview` (captured target/candidate, preview text and change stamps), not a native restore plan or manager route. Candidate discovery, ordinary preview and manager-guided preview use scoped adapter queries. Preparing/cancelling a review performs no restore, fork or model dispatch. Live workspace scan warnings remain advisory: untracked/manual files are not included in the restore merely because they appear in the warning.

Confirmation reconstructs the native restore plan in the bound backend and compares the reviewed structural stamp, including candidate step/event and the plan's history cutoff/current/desired images. Guided confirmation additionally compares the captured route identity/original, route stamp and native control fingerprint. Stamps detect changed review data; they are not permission or authorization tokens. Native project ownership, branch/history/file checks, write locks, restore journaling and guarded fork publication remain authoritative and repeat validation at mutation time. Ordinary forensic restore remains available without requiring an intact workflow catalog, preserving existing recovery behavior.

`Submission::Restarted` returns the confirmed session and optional queued guided delivery. Ordinary restarts stop after restore/fork and still require an explicit instruction/resume. Guided startup is a separate captured `ContinueRoute` command; a startup rejection is reported as restart confirmed/original queued, never as an unsaved proposal. Native attempt/route inclusion guards retain literal delivery to the selected new target. Refresh failure is likewise separate from successful confirmation. Partial native restore/fork failures retain their original diagnostics and inspection requirements.

Real/fake tests cover changed files/history/candidate data, explicit confirmation, stale scope without replacing the open preview, original delivery on only the new target and queued-route startup rejection. Existing cancellation, historical retry, manual-file preservation and partial-restore journal failure regressions remain required. Remaining resume/decision commands, technical/history inspections, whole-frontend injection and shared-label/import-boundary cleanup keep GL-038 open.

### Step resume, explicit rerun and accepted-route startup delivery

`Command::ResumeStep` carries the captured session/branch, selected step and literal instruction. The backend performs the existing ready/blocked, project/pending-write and idle-owner preflight. The worker repeats branch/step/state validation inside the shared native execution-claim locks before ownership or instruction publication. Initial-start claims still require ready state; ordinary selected resume retains ready/blocked behavior. CLI engine execution remains unchanged, and the generic unscoped worker factory is now test-only.

The TUI clears a step draft only after receiving a worker and retains the exact instruction in its scoped restoration history. Immediate rejection keeps both the draft and prior instruction history. Local active work prevents another dispatch. As before, receiving a worker means startup was requested, not proof of request inclusion or successful tool execution; asynchronous errors use the existing lifecycle and the retained instruction remains available for review.

Explicit tool rerun submits only the original recorded request ID and captured target. Native preflight retains idle/project/pending-write/MCP guards and immutable branch-visible request validation. The existing rerun engine rechecks ownership, branch, tool/profile/check/MCP identities and recorded arguments; the frontend supplies no replacement arguments or permission decisions. A refused submission leaves the selected evidence and drafts intact. Fake worker metadata distinguishes reruns from workspace operations.

Newly accepted current-step manager routes now start through the existing `ContinueRoute` command. The original remains durably saved if startup is refused; the UI no longer turns an immediate startup error into misleading unsaved-delivery feedback. Native route/attempt inclusion checks and separate tool approvals remain authoritative. Saved-workflow/saved-manager request retries are not changed here: they need their own captured checkpoint contract. Remaining decisions/inspections, whole-frontend injection and shared-label/import-boundary cleanup keep GL-038 open.

### Remaining GL-038 delivery

- [x] Move audited production SQL into guarded backend queries; consume plain attempt records in activity grouping.
- [x] Remove Ratatui from the shared workspace projection's width calculations using the existing neutral Unicode utility.
- [x] Introduce the reusable injectable application query/command port with scoped read snapshots, workspace commands and first real/fake consumers, reusing existing worker/native guards.
- [x] Feed project session discovery, full/preview history, workspace state, current reviewer/Inbox and child-chat loading through owned read models, with fake-backed Inbox rendering and captured question identities.
- [x] Move child reply/guidance and automatic continuation decisions plus accounting inspections through the port, distinguishing saved input from worker startup.
- [x] Move artifact browsing and native-edit fact aggregation through scoped queries; keep browser/diff/navigation state in presentation.
- [x] Route immutable grouped historical edit snapshots through the port and move their formatting into presentation.
- [x] Replace executable reviewer snapshots with neutral inspection data; migrate their question/transcript/workspace/stop/retry consumers and preserve archived conversation identity.
- [x] Route artifact draft preparation and literal revision/comment publication through the adapter, retaining native no-op, ownership and recovery semantics.
- [x] Move project ownership/pending-MCP observation and restricted viewer settings/directory/capability metadata behind a project-level read, usable without a selected session.
- [x] Move workflow catalogs and validated session persistence to project-bound adapter methods, keep form state in presentation, and submit captured initial startup separately with native locked target checks.
- [x] Route selected owner recovery and project-bound MCP report/acknowledgement through the adapter, retaining native locks and non-replay semantics plus saved-versus-refresh feedback.
- [x] Move ordinary/guided restart previews and confirmation through scoped queries/commands; keep native plans backend-owned, revalidate reviewed contents, and separate confirmed fork/queued delivery from startup.
- [x] Move selected step resume, explicit recorded-tool rerun and accepted current-route startup through captured commands; retain drafts on rejection and repeat selected resume checks under native claim locks.
The remaining scope is the following fixed checklist. These are work packages, not estimates of commits or equal amounts of effort. Future status updates should name their IDs rather than only saying GL-038 remains open. Any additional scope must be identified explicitly.

- [x] **R1 — Saved-request retry** — Move workflow and manager saved-request retry through captured checkpoint/attempt/purpose identities. Retain the same prepared messages and completed tool results; reject changed checkpoints without starting a replacement attempt.
- [x] **R2 — Manager conversation and delivery decisions** — Move manager worker startup, clarification discovery/replies, route acceptance/withdrawal and continuation after guidance behind the adapter. Keep originals durable and distinguish saved messages from failed startup.
- [x] **R3 — Human-checkpoint validation** — Move remaining session/branch/owner/attempt, pinned-input manifest and exact-document checks out of the TUI. Keep decision keys, focus and presentation in the UI and preserve existing expiry/recheck transport.
- [x] **R4 — Edit keep/revert decisions** — Move Keep recording and revision/revert invalidation (current unkeep behavior) and selected/all-file revert preview/confirmation behind the adapter. Remove native restore plans from edit UI state; preserve revision/cutoff, write-lock, drift and partial-failure checks.
- [x] **R5 — Remaining inspections and navigation rechecks** — Migrate exact event bodies, technical/provider historical evidence, branch comparisons/latest summaries, remaining workspace-history reads and session/Inbox opening revalidation. Reads must retain exact selection and report unavailable evidence without dispatch.
- [x] **R6 — Export and Git-checkpoint commands** — Move native patch/verification export, stored-text saving and Git-checkpoint operations behind backend commands. Clipboard/editor interaction stays in presentation; native path, size, ownership and publication guards remain authoritative.
- [x] **R7 — Whole-frontend injection** — Inject one bound application adapter at the TUI entry point instead of constructing LiveApplication throughout handlers. Production presentation must no longer instantiate Engine, read Store or enforce execution/storage policy.
- [x] **R8 — Boundary cleanup and acceptance tests** — Finish shared presentation-label separation; enforce backend/presentation import direction and prohibit direct backend access in UI handlers. Run complete fake-backed interaction/render flows without SQLite, credentials, inference or real tools, alongside real-adapter/CLI policy regressions. Cover running work, multiple notifications, expiry, provider failures, stale replies/confirmations, drafts and narrow/wide layouts.

**GL-038 / R1–R8 is complete on `feat/api-context-evaluation`, not yet merged.** All 1,016 ordinary tests, strict Clippy, formatting and actual Rust 1.89.0 all-target compilation pass. The fake-backed whole-frontend flows use the existing application contract without changing or duplicating backend policy. GL-039's chat redesign and merging remain separate.

## Boundary to establish

Use a small ports-and-adapters boundary in the existing process:

1. **Backend/application:** own execution, storage, provider calls, tool/permission policy, ownership, branching, continuation, verification and audit evidence. Accept domain commands and return structured results/snapshots/events.
2. **Presentation:** own navigation, focus, drafts, scrolling, layout, colors, terminal input and optional clipboard/editor adapters. Map UI actions to backend commands; do not make execution rules depend on view state, a shortcut or widget text.
3. **Application adapter:** expose the existing operations and typed request/reply transport to both the real UI and deterministic test fakes. A generic query/command boundary is preferable to a separate one-use wrapper for every button.

Snapshots should describe sessions, the main conversation, agents, pending requests, reports/edits and recorded outcomes without Ratatui widgets, terminal geometry, SQLite cursors or borrowed engine internals. Commands retain exact session/branch/attempt/request identities. Stale or invalid commands are rejected by the backend, irrespective of how a frontend renders them. Navigation and reading snapshots do not dispatch provider/tool work.

No network service, HTTP protocol, new dependency-injection framework or multi-crate rewrite is required merely to create this boundary. Split crates only if it improves enforceability and stays proportionate.

## Delivery order and acceptance

GL-038 precedes GL-039 implementation and further large UI experiments. Start by moving the direct TUI SQL queries into existing backend queries and documenting the query/command contract. Then make the adapter injectable, separate presentation formatting, and port a representative set of UI fixtures before expanding the refactor.

Keep three test layers:

- Backend policy/state tests run without a terminal or frontend state.
- Pure UI interaction/render tests run on fixture snapshots plus a fake command sink, without SQLite, provider credentials, inference or real tools. Cover running work, multiple notifications, permission expiry, provider failures, stale replies, drafts and narrow/wide layouts; assert emitted commands as well as images.
- Real-adapter integration tests verify CLI/TUI parity, persistence, scoped decisions and ownership/recovery protections.

Done means we can change a layout or test a chat-first prototype by substituting the frontend/fake adapter, without changing execution policy or duplicating runtime state. No engine behavior change should be bundled merely to make a UI experiment pass.

## Relationship to GL-022

Provider routing, bounded retrieval and guarded root MCP work are implemented. The bounded API compaction evidence supports the current [experimental opt-in policy](72-context-measurement-and-compaction.md#current-delivery-policy), not general quality/default-trigger acceptance. Provider host trust (GL-041) is implemented separately. Further repetitions of synthetic compaction trials do not block GL-038; indexing remains conditional on measured retrieval need. The frontend/backend boundary must be established before the GL-039 redesign.

## R1 delivery — captured saved-request retry

The goal is to replace the frontend while retaining the existing backend. The application port separates frontend state and interaction from engine ownership, persistence and execution policy. It does not replace the engine.

Workflow and manager retries now query a plain saved-request identity (session, branch, step, attempt, checkpoint ID, purpose and durable reference), then submit that exact capture. Messages, continuation frames and completed tool results stay in the backend. A changed capture is rejected before startup and rechecked under the existing workflow-owner or manager lock; no replacement attempt is selected. Existing native continuation validation and execution cleanup remain authoritative. Manager retries retain independent background execution and require explicit acceptance of forwarding.

Fake-backed controls exercise both retry transports without Store or inference, preserve drafts and reject unavailable snapshots. Scripted engine tests verify stale capture refusal and exact original request reuse. Remaining work is R2–R8 above; whole-frontend injection is still R7.

## R2 delivery — manager conversations and delivery decisions

Manager questions and linked clarification replies now submit through the application adapter with captured session/branch identity and literal text. The original is saved before inference; a failed routing-intent write is returned as saved-but-not-started, and worker/configuration failure retains durable originals. Manager and optional-summary worker startup live with the toolkit-independent transports. Coding execution remains independent.

Inbox and reply opening share a backend clarification projection, including answered status and the original conversation-versus-read-only routing mode. Exact manager/summary result reads and current-branch route reads use typed queries. Route acceptance, withdrawal and continuation after guidance delegate to the same native transaction/owner/workflow controls as CLI. Guidance continuation captures the specific hold event, step and attempt and rechecks it under project control. Accepting a route is separate from starting its captured worker; refusal to start and failure to refresh do not erase or misreport saved delivery. Restart proposals still require the existing guarded review.

Real tests cover read-only clarification discovery, immutable reply threading, foreign/stale targets, failure after saving without inference, withdrawal and exact guidance-hold continuation. Fake controls cover literal drafts, partial saving, worker metadata, reply focus/routing mode, captured holds and accepted-but-not-started delivery. Existing scripted manager, live-owner, cancellation and navigation tests remain in place.

R3–R8 remain. In particular, the polling/bootstrap wrappers still open Store and construct live adapters; injecting one adapter through the entire frontend remains R7. Presentation labels and import enforcement remain R8. This delivery does not claim complete frontend separation or introduce the GL-039 chat redesign.

## R3 delivery — human-checkpoint validation

Human checkpoint observations now use a typed application query carrying the captured review and local worker-session observation. Backend validation owns current session/branch/step and live-owner checks, active-attempt matching, complete pinned-input manifest matching, exact recorded bodies and current artifact-version checks. Child checkpoint validation delegates to the existing native child-review validator. Step-result verdicts retain their separate semantics.

A successful query is only a fresh observation, not an approval grant. The local worker-session ID describes the available reply transport, not an execution capability. The original request-ID-bound reply channel, expiry and post-decision engine rechecks remain authoritative. Readers still display the original captured evidence; unavailable/changed inputs disable approval without substituting new documents. Decline remains available. Decision keys, reader/help layers, focus, selection, text and rendering remain presentation concerns.

Real-adapter tests exercise scope/worker/attempt/manifest/body/selection errors without writes, distinguish step-result and child contracts, and reject newer documents/expired owners. A Store-free fixture drives reader/back/decision controls through backend responses, preserves exact evidence and request IDs, blocks approval on error and still sends an explicit decline. Existing real checkpoint UI and engine tests retain the expiry/recheck behavior.

R4–R8 remain: edit decisions; remaining inspections/navigation rechecks; exports/Git checkpoints; whole-frontend injection; boundary cleanup/import enforcement. Live adapters are still constructed at production call sites pending R7. The existing backend is preserved, and GL-039's replacement frontend remains separate.

## R4 delivery — edit keep/revert decisions

Keep recording and selected/all-file revert preview, freshness checks and confirmation now cross typed application queries/commands. Capture includes session/branch, history cutoff and exact recorded file revisions/bodies. Keep remains review intent: it grants no tool permission, verification or Git operation. Its existing invalidation when a recorded revision changes, a file is reverted or the branch changes is preserved; there was no separate Unkeep action to migrate.

Native keep validation owns idle-session/write locks, pending-write refusal, exact snapshot selection, history-gap and bounded on-disk snapshot checks. Keep-all validates the complete selection before saving one review event; a selected file remains independent of unrelated file drift.

Edit UI state now holds only plain selection, checkpoint, review fingerprint and preview text. The backend reconstructs the native restore plan on confirmation and compares reviewed contents before calling the existing guarded restore path. History/branch, native write locks, pending-write state, disk drift and partial-restore journaling/diagnostics remain enforced by the backend. Confirmation is workspace-only: no fork or automatic resume. Readers and keyboard/cancellation state stay in presentation.

Real-adapter and existing TUI regressions cover frozen revisions/cutoffs, selected/all scopes, stale confirmations, retained manual work, ownership/write contention, keep invalidation, missing journal snapshots and partial failures. Fake controls exercise immutable preview/command capture, preview expiry, saved Keep outcomes and partial-failure reporting without Store or filesystem writes.

R5–R8 remain: remaining inspections/navigation rechecks; exports/Git checkpoints; whole-frontend injection; presentation-label/import-boundary cleanup and full fake-backed acceptance. The existing backend remains in place for the later GL-039 frontend replacement.

## R5 delivery — remaining inspections and navigation rechecks

Exact selected event bodies, technical attempt/definition/request evidence, provider failures, budgets, latest summaries, recorded branch comparisons, conversation dumps and manager-context previews now use typed application queries. Historical provider inspection resolves the selected call in the session ledger and reads that call's branch, while the current-provider view reads current-branch evidence. A missing call, missing body, changed attempt or unavailable history is an error/unavailable state, never another request or a current viewer credential. Budget observations use the limits already captured for the view; they do not reread raw configuration or change enforcement limits.

Workspace-copy rows, receipt/history reduction, bind/continuation observations, proposal/status reads and discard-copy stamps are backend-owned. Existing native inspection ownership and import/discard guards remain in place. Frontend code retains row selection, preview formatting and local interaction state. The unused event-location application variant was removed after its last production consumer moved into the backend; native event-location checks remain.

Candidate/session and Inbox opening revalidate captured session/branch identities through the adapter. Child/question opening also checks the current group, attempt and exact question in the backend. Root bootstrap and manager-poll Store construction remain explicit R7 work; this delivery does not claim whole-frontend injection. Notification transport liveness stays with the existing local request channels.

Real/fake tests cover exact body loading, scoped session values, stale/foreign attempts/questions, historical request failures across forks, excluded late-parent events, missing-call refusal, read-only inspection history and unchanged dispatch counts. Existing real technical/provider, navigation, workspace, dump and partial-history tests remain in place. R6–R8 remain: exports/Git checkpoints, whole-frontend injection, and shared-label/import-boundary cleanup with full fake-backed acceptance. The backend remains in place for the later frontend replacement.

## R6 delivery — export and Git-checkpoint commands

Native patch and verification exports and Git-checkpoint observations now submit captured session/branch commands through the application adapter. The live adapter derives the project root and delegates to the existing native export/checkpoint implementations. Native lineage, ownership, pending-write, Git identity, size and publication checks remain authoritative. Checkpoints observe Git/workspace identity; they do not execute Git, commit, stage or roll back files.

Stored text and rendered frozen conversation dumps use a project-bound `save_text` command method, since help/diagnostic snapshots do not require a selected session. The frontend chooses the already-visible text and display label. The backend chooses fixed export kinds, generated filenames and destination directories, checks current blob/export byte limits, and publishes through anchored non-overwriting atomic publication. No caller-supplied path is accepted. Frozen dump rendering retains its captured size guard, and saving never reloads a newer conversation.

Clipboard/editor adapters, code selection, text rendering and user notices remain in presentation. A failed save retains the current code/text selection; no saved text is executed. Real/fake regressions cover literal UTF-8/whitespace, frozen snapshots after branch progress, stale scoped commands, active-owner refusal, unchanged Git index/HEAD, oversized/symlink publication refusal, no partial outputs and no added model dispatch.

R7–R8 remain: inject one bound adapter through the entire frontend (including bootstrap and manager polling), then finish shared presentation-label/import-boundary cleanup and full fake-backed acceptance flows. The existing backend remains in place for the later frontend replacement.

## R7 delivery — one injected frontend adapter

CLI composition now checks the terminal before opening storage, canonicalizes the project, constructs one Store/live application adapter and passes the adapter to the frontend entry point. Production UI initialization, event/key/action handlers, refresh, timer polling and nested readers all accept the same application port. They no longer construct Store/Engine/live adapters or read database/storage methods directly. Native fixtures compose live adapters explicitly; fake consumers need no SQLite, credentials or tools.

Bootstrap uses a project-bound initial-session lookup and backend project write-state observation. Unknown initial IDs still fail before UI initialization; pending-write errors remain recovery feedback rather than a frontend mutation policy. Domain commands retain native guards. Root paths passed to presentation are display/interaction context, not command authority; native command roots remain backend-bound.

Manager polling now uses the supplied adapter and its captured session/branch/result identity. Background transport no longer carries a root path for presentation to reopen. Cancellation, cross-session results, optional summaries, literal drafts and explicit-versus-automatic delivery semantics remain unchanged. Two remaining direct reads found by the trait-only compilation pass—recorded edit diff selection and grouped-progress exact event bodies—now use scoped queries as well.

Store-free bootstrap/render and manager-poll tests cover absent session lookup, write-status feedback, narrow/wide rendering, captured results, cross-session results, failure feedback and draft retention. A real CLI regression ensures noninteractive TUI refusal precedes storage initialization. Existing real lifecycle, manager, permission, recovery, editor and ownership tests remain intact. R8 remains: finish shared presentation-label separation, enforce import/boundary direction in tests and run comprehensive fake-backed interaction/render acceptance flows. No GL-039 layout redesign is included.


## R8a delivery — neutral status and architecture tripwires

Workspace markers, action/attempt labels, width-dependent steppers, context text, restart-choice labels and route/manager/summary formatting now live in `workspace_presentation`; reviewer labels and the shared CLI diagnostic formatter live in `reviewer_presentation`. These are terminal-independent formatters of existing observations. Native workspace/reviewer projection modules retain their data and state derivation. No stored checkpoint schema or scheduler changes.

Reviewer status is a typed `ReviewerStatus` plus queued-guidance count, through the native snapshot and application inspectors. Question discovery/opening and reply/continue selection use the typed state; UI colors also match typed variants. A label suffix previously made `Waiting for your reply · 1 guidance queued` fail an exact text comparison, hiding the still-unanswered question or refusing navigation. A scripted native regression queues guidance for an unanswered child, then reads the same question through reviewer, conversation and Inbox queries without any additional model dispatch. Existing status wording and native authority checks are preserved.

`tests/application_boundary.rs` parses Rust items and checks production frontend paths/imports for Store, Engine, live adapters, SQL and native worker factories (including renamed/grouped imports), while permitting owned DTOs and request/worker transport handles. Backend modules cannot import terminal presentation. The checks skip exact `cfg(test)` items, rather than truncating a source file at its first test block; scanner regressions cover production following a test-only block. This is an architecture tripwire, not a compiler visibility/security boundary: it does not expand arbitrary macros or establish a multi-crate capability sandbox. Main remains the composition root; shared terminal-independent document formatting is allowed.

A fake-backed flow uses real UI timer/key/render methods with owned session observations and local channels: running work, two queued requests, provider retry, dismiss/reopen without a decision, exact request-ID reply, worker disconnect, rejected late input, preserved literal draft and narrow/wide rendering. The small-terminal guard is explicitly checked. It opens no Store, starts no fake/native worker, invokes no provider/tool and creates no project files.

## R8b delivery — structured detailed reviewer inspection

The inspector now contains owned profile, declared-command, independent-member, command-result, nested-definition, source and progress observations. It contains neither formatted detail strings nor executable checkpoint frames. One shared terminal-independent formatter renders CLI and TUI diagnostics. Historical scope selects the read-only heading/action structurally; it never replaces strings inside a saved question or report. A fake regression places the old UI action/heading strings verbatim inside a question and verifies historical inspection preserves that evidence. Existing diagnostic/report materialization charging is retained, and native source/attempt/ownership/continuation checks remain authoritative.

Native route, manager and summary formatters no longer pass plain text through a Ratatui `Text` value. Bounded Unicode/control-character previewing is shared in `text_preview`; Markdown wraps the resulting plain text in terminal widgets. Existing bounds, escaping and source preservation tests still exercise the same implementation.

## R8c acceptance matrix

All UI cases below use the production controller/render methods and an injected fake adapter. Fixtures explicitly supply owned query values, log every query/command and use channel endpoints without starting native worker threads. Keyed repeatable fixture values supplement queued fault responses; the fake contains no SQL, scheduler, provider/tool execution or duplicate permission policy.

| Acceptance condition | Fake interaction/render proof | Native adapter/CLI proof |
| --- | --- | --- |
| Bootstrap, missing session and unavailable project state | `injected_bootstrap_renders_without_storage_and_reports_backend_write_observations`; combined Inbox flow initializes through the same entry method | Noninteractive TUI refuses before storage initialization; project metadata/creation/recovery adapter tests |
| Running work, queued decisions and provider failure | `injected_running_permissions_and_provider_retry_render_and_route_without_native_services`: two queued prompts, provider retry, dismiss/reopen, request-ID reply, worker disconnect and late-key refusal | Saved-provider retry and approval-router scope/expiry tests; existing provider failure/CLI trust regressions |
| Multiple notifications and exact child conversation | `initialize_inbox_chat_stale_reply_and_scoped_continuation_use_one_fake_adapter`: startup → two questions → Inbox → Enter → focused child chat | Native question/read/Inbox scope tests; queued-guidance regression preserves an unanswered question and performs no additional dispatch |
| Literal reply, stale refusal and explicit continuation | The combined flow rejects a stale save with draft intact, then captures the exact reply and only its returned continuation target | Native child-message persistence, sibling progress, exact attempts/questions and continuation guards |
| Stale confirmations and failed edits | `fake_edit_decisions_preserve_captured_selection_and_keep_revert_failure_visible`: proposed preview and invalidated preview rendered at narrow/wide sizes; no command on expiry; exact captured command on explicit confirm | `application_edit_decisions_freeze_revisions_and_rebuild_only_the_reviewed_revert`, native drift/partial-restore/Keep regressions |
| Drafts and rendering | Combined reply flow retains the main-step draft; retry/permission flow retains literal input; 48×24 and 120×32 renders, plus 48×18 decision blocking | Existing navigation/editor/Unicode/approval lifecycle tests retained |
| Import direction and no native access in handlers | Syntax-parsed checks reject native constructors/worker factories in production UI, terminal imports in backend and storage/widgets in shared formatters; scanner fixtures cover aliases and code after test items | Main alone composes the production UI adapter; established policy tests remain the authority |

This completes the intended in-process ports/adapters boundary, not a multi-crate capability sandbox or proof about generated macro expansions. Typed backend diagnostic/evidence documents and existing request-ID-bound transports are intentionally reusable across frontends. No second scheduler or HTTP service was added. GL-039 can replace the frontend while retaining these backend operations. Final locked-suite/lint/MSRV results are recorded in [validation](06-validation.md).
