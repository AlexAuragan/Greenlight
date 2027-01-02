## Post-review inspector allocation order and bounded rendering

**Verification:** 1089 ordinary tests pass (1077 unit, six source-boundary checks, six real-CLI integrations); nineteen opt-in tests remain ignored. Strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation pass. No inference or merge is included.

Reviewer inspections now preflight borrowed projected fields and container slots before any output clone or vector allocation. Accounting follows the neutral response shape rather than CLI/TUI diagnostic text. Returned snapshots carry their rendering bound, and the shared formatter streams into bounded text without constructing full evidence strings first. Oversized evidence is explicitly unavailable; native records, questions and action identities are unchanged.

The adjacent audit replaces late text checks in branch comparisons and removes full formatting/pretty-JSON/fence temporaries from dump rendering. Pretty JSON is bounded before extension; an excerpted dump preview can now refuse a message that cannot fit the remaining rendering allowance. Existing native snapshot limits remain independent. This is not a peak-RSS measurement or a claim that every application allocation is bounded.

Five new regressions cover nineteen oversized field variants before projection, exact retained facts, excluded execution-only data, container overhead, UTF-8 boundaries, aborted formatting, pretty JSON and fence overflow. Existing native/fake UI, archived inspector, conversation export and branch cases retain integration coverage. [Review scope](78-architecture-and-mission-review.md#r07--a-materialization-check-should-precede-materialization).

## Post-review budget enforcement without full reports

Request-count-only budgets now use a session-indexed SQL aggregate over ledger status instead of constructing the full accounting report. All branches and purposes count, retries retain separate dispatch IDs, `not-sent` is excluded, and repeated finishes do not add charges. Checking and insertion remain inside the existing immediate transaction. Ledger count/blob/materialization policy limits are retained; malformed JSON or missing/non-text status blocks dispatch. Only the status is interpreted on this path; unrelated token/pricing payload validation remains with full accounting.

Token/cost enforcement and compact budget status now stream validated calls in accounting order through one budget accumulator. The usage module owns SQL and bounded record reading; the budget module owns reservation, unknown-value, overflow and pricing policy. Shared preflight preserves event/blob/materialization policy bounds before parsing. No per-model/per-attempt grouping, retained call vector, extra owned payload string or derived balance table is needed. Detailed usage inspection remains unchanged.

Five regressions cover request-count/report parity, all-branch/status/retry behavior, exact token/cost decision boundaries, unknown/foreign-currency/priority/model-mismatch history, repeated finishes, integer/floating overflow, corrupt/limited ledgers, and independent-connection contention on each limit. The three new streaming cases extend the two prior request-only cases. Full ledger validation remains active for richer budgets, including excluded `not-sent` rows. The targeted R06 full-report construction issue is fixed. O(N) scans and richer-record deserialization remain an explicit cost, with no constant-time, peak-RSS or whole-app speedup claim. No migration, balance cache, inference or merge is included.

**Verification:** 1084 ordinary tests pass (1072 unit, six source-boundary checks, six real-CLI integrations); nineteen opt-in tests remain ignored. Strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation pass.

## Post-review versioned checkpoint message storage

A dedicated storage codec now publishes immutable message-prefix graphs plus a small native-metadata envelope. All native checkpoint reads share dual-format loading; existing inline records remain unchanged, and bounded preparation can retain inline storage for legacy-valid data. Every new dependency is verified under explicit limits, native schemas/policies remain intact, and publication I/O failures never fall back to another record. Reviewer summaries verify graph closure without native frame construction; raw message loading does not interpret checkpoint-shaped user content.

Child compaction retains the exact recorded supervisor reference, including older inline sources. Full supervisor exports retain actual stored hashes and reachable node/payload values. Native decode instrumentation now counts previously untracked source-frame conversions as well as overview decoding; compacted coverage counts all three native reads instead of hiding two. No source checks were removed. Seven new storage regressions plus the existing compatibility/recovery/permission suite validate the format. [Contract, costs, bounds and retention roots](79-checkpoint-message-storage.md). R05 targeted work is implemented; no garbage collection, provider inference or merge is included.

**Verification:** 1079 ordinary tests pass (1067 unit, six boundary checks, six real-CLI integrations), plus strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation; nineteen opt-in cases remain ignored. Seven new storage/export/publication cases and the existing full recovery/compatibility/permission matrix pass. No inference or merge is included.

## Post-review grouped publication durability

The anchored filesystem publisher now supports immutable leaf-file groups with one directory barrier after all data-synced no-replace publications/verified existing content. The public single-file API retains immediate durability; unsynced operations remain private to the group implementation. Staging cleanup joins the group barrier, including concurrent publication losers. A touched prefix still attempts synchronization on failure, and no caller receives successful references if any item/barrier fails.

Trace and plan publication share the group helper; child retained/prepared arrays retain their original ordering under one confirmation. Request and response remain separate barriers, with durable request registration before HTTP and existing no-replay rules after uncertain dispatch. Four native regressions plus extended concurrent-publisher work counts cover grouped reference identity, real final fsync failure, partial/error/empty paths and failed-barrier-before-HTTP/retry behavior. [Contract](35-conversation-dump.md#grouped-durability-confirmations). R05 now remains open for checkpoint message-reference storage. No schema migration, inference or merge is included.

**Verification:** 1072 ordinary tests pass (1060 unit, six boundary checks, six real-CLI integrations), plus strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation; nineteen opt-in cases remain ignored. Four new filesystem/grouped-reference/native-dispatch cases and extended concurrent-publisher work counts pass with existing recovery/trace/permission checks. No inference or merge is included.

## Post-review child planning-to-dispatch preparation

Child capture now pairs its validated actor with an immutable owned encoding of the exact stage-prepared values. The plan, provenance, threshold/current-size checks and actual dispatch share those facts. Distinct retained messages remain separate; identical frozen/retained input shares one encoding/publication within a plan. Compaction recaptures changed jobs, and native scope/owner/source/retry checks and request-time blob verification remain fresh. No persisted cache or schema/phase transformation changes.

The common byte policy still counts whole chain state and archived messages/reports, plus positive phase growth. Native mutation/recovery checks keep the same policy; a prepared current request cannot replace the chain bound. Two new native lifetime/size regressions and extended sibling/frozen-member work counts protect the change. [Contract and remaining synchronization/storage R05 scope](72-context-measurement-and-compaction.md#child-planning-to-dispatch-reuse). No inference, format migration or merge is included.

**Verification:** 1068 ordinary tests pass (1056 unit, six boundary checks, six real-CLI integrations), plus strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation; nineteen opt-in cases remain ignored. Owned-input lifetime and full-chain/phase bounds pass alongside extended sibling/frozen-member work counts and native compaction/recovery/dispatch checks. No inference or merge is included.

## Post-review root planning-to-dispatch preparation

The fresh root boundary now carries one immutable prepared input through provenance, advisory plan publication, byte/compaction checks and dispatch. Compaction that changes values constructs a new input. A request represents either raw values or their matching prepared encoding, avoiding two independent message versions. The common request router retains provider selection/failure behavior; saved continuations select validated saved values ahead of caller preparation.

Plan and request publication share the encoded-message publisher but independently revalidate stored content and native authority. Existing schemas, checkpoint recovery, guidance admission, limits and provider envelopes remain unchanged. Two new native tests cover corrupted-after-plan blob refusal and saved-input priority; extended root on/off comparisons assert construction work and plan/request/measurement identity. [Contract and remaining child/sync/storage R05 scope](72-context-measurement-and-compaction.md#root-planning-to-dispatch-reuse). No inference, format migration or merge is included.

**Verification:** 1066 ordinary tests pass (1054 unit, six boundary checks, six real-CLI integrations), plus strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation; nineteen opt-in cases remain ignored. Prepared-plan integrity/authority and saved-input-priority cases pass alongside extended root compaction/work-count and existing recovery/dispatch checks. No inference or merge is included.

## Post-review dispatch-local prepared input reuse

One immutable borrowed encoding now supplies the dispatcher’s usage estimate, context-measurement facts and exact trace message slices/hashes. Its array encoding is byte-compatible with existing compact serde messages; no raw messages or role/measurement semantics change. The automatic retry loop retains this representation, while provider metadata/pricing, estimates, call IDs/reservations, permission/retry checks and durable registration remain per-attempt. Existing blob verification, resource bounds and publication ordering remain in the shared private publisher.

Two new native regressions cover independent encoding/hash equivalence, Unicode/empty/non-role values, changed inputs, exact references and partial-publication/resource refusal. The existing scripted retry regression additionally counts one preparation across two calls and compares original/dispatched/measured identity. [Contract and remaining R05 work](72-context-measurement-and-compaction.md#dispatch-local-prepared-input-reuse). Root/child plans, provenance and byte guards still prepare independently; cross-boundary reuse, synchronization batching and checkpoint message references remain open. No global cache, format migration, inference or merge is included.

**Verification:** 1064 ordinary tests pass (1052 unit, six boundary checks, six real-CLI integrations), plus strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation; nineteen opt-in cases remain ignored. Two new native encoding/trace regressions and extended retry construction counting pass alongside existing dispatch/recovery/accounting checks. No inference or merge is included.

## Post-review atomic trace/checkpoint publication

`save_message` now reuses the anchored atomic no-replace publisher instead of creating the final hash path before writing. A private staging file is fully written/synced before rename and parent synchronization. Existing matching bytes retain a fast verified read/sync path; a publication loser verifies the winning complete blob without replacement. Corrupt/symlink/oversized targets remain errors. No hash, JSON, filename, checkpoint format or model-dispatch ordering changes.

Two native regressions cover real OS-limited partial writes, handled cleanup, process death before publication, successful retry despite an orphan staging file, concurrent writers, private mode and stable reused inode/mtime. No production fault-injection hooks were added. [Contract and limitations](35-conversation-dump.md#blob-publication-and-interrupted-writers). R05 remains open for shared prepared inputs, batched synchronization and versioned checkpoint message references; no automatic corruption repair/garbage collection or merge is included.

**Verification:** 1062 ordinary tests pass (1050 unit, six boundary checks, six real-CLI integrations), plus strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation; nineteen opt-in cases remain ignored. Real partial-write failure/process-death and concurrent-writer cases pass alongside existing corruption/permission/recovery checks. No inference or merge is included.

## Post-review selective session observations

Cold Inbox/workspace observations now use bounded indexed required-body/marker records rather than full conversations. Read dependencies live beside their existing classifiers; exact bodies retain native size/count/byte checks, while marker bodies are deliberately absent. Standalone manager clarifications select only their three kinds. Manager control fingerprints aggregate the same visible evidence IDs in SQL, avoiding a second full-history materialization during context capture. No marker projection becomes native `History`, an executable checkpoint or a decision authority.

Current branch/fork cutoffs, transaction-local reads, malformed/oversized required bodies, partial Inbox failures, native command validation and liveness/integrity checks retain their semantics. Exact history caching remains independent; ordinary Inbox regression now asserts zero full-history reads even on cold reopen. [Current R03 contract and deliberate remaining I/O](69-chat-first-ui-boundary.md#post-review-selective-session-observations). The targeted R03 cleanup is implemented; storage/accounting/resource/API review findings remain separate.

**Verification:** 1060 ordinary tests pass (1048 unit, six boundary checks, six real-CLI integrations), plus strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation; nineteen opt-in cases remain ignored. Five new native regressions cover selected/full equivalence, cold notification visibility, resource refusal, branch/transaction semantics and metadata fingerprint identity. No inference or merge is included.

## Post-review cross-session history reuse

The existing store history cache now has a bounded admitted working set beside its original recent-materialization slot. Repeated project Inbox scans no longer replace the only entry for each successive session, while large conversations preserve their original warm-read reuse. Working-set admission uses event/string allocation estimates, a 64-entry/eight-MiB bound capped by the materialization limit, and stable admission rather than over-capacity scan eviction. One shared local/peer revision invalidates both tiers; session/branch keys retain lineage cutoffs. Transaction-local reads bypass both reuse and publication; failed reads are not retained.

Inbox clarification projection borrows its already captured history through the same parser used by standalone reads. Native transaction/preflight/provenance checks, source integrity, owner liveness and command decisions remain authoritative. New tests count cross-session work, exercise branch cutoffs/rollback/local and peer commits, and keep owner loss and answers visible. [Contract and remaining cold-read/control R03 scope](69-chat-first-ui-boundary.md#post-review-cross-session-history-working-set). No scheduler, schema or persisted format change.

**Verification:** 1055 ordinary tests pass (1043 unit, six boundary checks, six real-CLI integrations), plus strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation; nineteen opt-in cases remain ignored. Three new native regressions cover repeated Inbox work, branch/transaction invalidation, bounded admission and large-history reuse. No inference or merge is included.

## Post-review workflow/workspace observation reuse

An explicit workflow reader carries source and include reads through the existing compiler, review expansion and child-definition resolution. Native execution constructs its uncached context; observation compilation captures one config snapshot and bounded actual source dependencies. The retained definition is display-only, with fresh path/content/privacy/limit validation before reuse. No ambient read hooks or whole-project scan are involved. Failed/oversized/incomplete observations remain uncached and exact; directory membership stays fresh. Capacity admission retains its working set instead of making an over-capacity discovery sweep thrash, and removed IDs are pruned.

Recorded workspace facts now have a separate private lifetime from owner/write/action overlays. The adapter may reuse one bounded record at the same session, DB and validated definition revisions; known commits, transactional reads and source failures do not publish reusable records. Every returned workspace still observes live ownership/pending writes and recomputes its current-step state/action. Scoped queries and Inbox share this path, while native direct loading uses the same projector without caching. [Contract and remaining composite-read R03 scope](69-chat-first-ui-boundary.md#post-review-workflow-and-workspace-observations). No native command/permission/checkpoint format or persisted cache changes.

**Verification:** 1052 ordinary tests pass (1040 unit, six boundary checks, six real-CLI integrations), plus strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation; nineteen opt-in tests remain ignored. Six native regressions cover source, directory, capacity, transaction and liveness invalidation. No inference or merge is included.

## Post-review catalog and viewer-configuration refresh reuse

The bound application adapter now reuses the SQL-only session/activity catalog at an unchanged local/peer SQLite revision. Misses capture both lists in one read snapshot; caller-owned clones prevent frontend mutation of the entry, and failed/transaction-local reads never populate it. Viewer settings re-read the selected source through the original bounded anchored path rules each time, reusing parsing only at an unchanged path/content digest. Errors clear the observation without exposing source excerpts. Native configuration loads remain fresh through the same extracted parser.

Credential display, ownership locks, pending writes/MCP state and sandbox observations are still read each call. There is no cached project/workspace authority, TTL or background watcher. Native tests cover unchanged work counts, restored-mtime same-size edits, selected path changes, secret-bearing invalid source, symlink/oversize rejection and recovery, local/peer commits, rollback/read errors and lock loss without a database revision. [Contract](69-chat-first-ui-boundary.md#post-review-observation-refresh-reuse). Remaining R03 scope is workflow-definition/workspace rebuilding, empty-project discovery and composite per-session/Inbox read reuse.

**Verification:** 1046 ordinary tests pass (1034 unit, six boundary checks, six real-CLI integrations), plus strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation; nineteen opt-in tests remain ignored. Six native cache regressions cover source/DB/transaction/liveness invalidation and error recovery. No provider inference, persistent cache/schema change or merge is included.

## Post-review lightweight reviewer summaries

Checkpoint publication now atomically indexes bounded, versioned derived facts beside the authoritative reference. Routine reviewer/Inbox lists use those facts without constructing native conversations or executable frames. Source blob bytes remain anchored, bounded and checksummed on every observation; metadata also has its own checksum. Missing, damaged, unsupported or oversized metadata uses native reads without migration/backfill. Projection-bearing groups and all native inspections/commands keep their existing full validation paths.

A shared borrowed-facts classifier replaces duplicate status logic. Live ownership, reply/guidance queues and status evidence remain fresh; no authority or live decision channel is cached. Ordinary pre-publication validation retains its previous transaction/cache behavior, avoiding a write-side history regression. The derived table is discardable and adds no activity records, checkpoint schema or summary-based command path. [Contract and limitations](69-chat-first-ui-boundary.md#post-review-lightweight-reviewer-summaries). R03's remaining work is broader refresh/config/catalog invalidation and measured cross-session reuse.

**Verification:** 1040 ordinary tests pass (1028 unit, six boundary checks, six real-CLI integrations), plus strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation. Nineteen opt-in tests remain ignored. New native regressions cover summary/native equivalence, fresh liveness, source integrity, legacy/damaged/unsupported/oversized fallbacks and atomic publication failure; compacted overview reads retain one native decode/history read. No merge or paid inference is included.

## Post-review reviewer controls: select records before materializing

Delivery at `90a1384`, retained as the native inspection/fallback path.

Reviewer observation now finds the newest workflow continuation/clear or archived group reference through the covering event-kind index. It shares the strict continuation parser, respects fork/historical cutoffs, and applies payload/count/materialization bounds before fetching required reference bodies. Ordinary groups read only the six relevant host status kinds in the captured step-attempt window. Status inference, addressed replies/guidance, owner liveness and native decision guards retain their existing policy. Unrelated output bodies cannot exhaust a control query; required-record failures remain errors.

Verified anchored checkpoint bytes decode directly into the native type without an intermediate full JSON tree. Pending group selection moves the checkpoint, eliminating a conversation clone. Current and archived ordinary groups require zero full-history reads; compacted groups keep one for all provenance checks. Capture watermarks still include unrelated visible events. R03 remains open for lightweight validated checkpoint summaries and broader refresh invalidation; a selected native frame is still decoded. [Detailed scope](69-chat-first-ui-boundary.md#post-review-reviewer-control-reads).

**Verification:** 1036 ordinary tests pass (1024 unit, six architecture checks, six real-CLI integrations), plus strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation. Nineteen opt-in cases remain ignored. Regressions cover pointer/parser equivalence, required-record limits, unrelated oversized outputs, current/historical capture identity and zero ordinary/one compacted-group full-history reads. No merge or paid inference is included.

## Post-review reviewer observation: remove repeated work

Initial delivery at `45e6680`; subsequent control and summary slices above extend it.

Reviewer reads now share one transaction-local history through pending-reference lookup, status assembly and compacted-child candidate/plan/provenance checks. Historical lists borrow event bodies. A covering event-kind index supplies branch/cutoff-aware absence checks before any body materialization. There is no transaction-cache relaxation, scheduler, decision-policy change or new notification table; existing stores build the additional index once on open.

Native regressions assert zero materializations for a no-group session with 10,000 unrelated events and one for current, archived and projected groups, including a warmed connection cache. Branch fork cutoffs, stale sessions, invalid capture ranges and malformed visible references preserve refusal behavior. R03's duplicate reads are addressed; bounded selected-reference/lightweight group loading and broader refresh invalidation remain open. [Contract](69-chat-first-ui-boundary.md#post-review-reviewer-observation).

**Verification:** 1032 ordinary tests (1020 unit, six architecture checks, six real-CLI integrations), strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation pass; nineteen opt-in cases remain ignored. No inference or external-service run is required. Accounting-call visibility shares the captured history while preserving existing ledger limits, filtering and aggregation.

## Post-review pending-request inventory and pagination

Saved Inbox assembly now belongs to the application backend. A shared terminal-independent attention classifier supplies the backend and TUI; frontend code retains rendering, local live channels and native-command delegation. Project discovery uses indexed session keysets, not an unbounded session catalog or a permanent age cutoff. Calls inspect at most 64 sessions and return at most 128 persisted entries; busy-session overflow uses a scope/digest-bound cursor. Native guards remain authoritative on opening/submission. No database schema, scheduler, provider/tool execution or approval policy changed.

Inbox exposes next/previous/refresh controls and honest page counts, including empty-but-partial pages. Newer-session activity does not restart older-page browsing; changed request lists within a partly consumed session require Refresh. Per-session failures retain healthy requests and retry at the same generation. Local live prompts stay reachable across pages, while another process's decision channels remain unknown. [Full contract and remaining limits](69-chat-first-ui-boundary.md#post-review-pending-interaction-inventory). R02 coverage and the inventory part of R08 are addressed; R03/R07 observation cost and the rest of R08 remain open. No merge is included.

**Verification:** 1029 ordinary tests (1017 unit, six architecture checks, six real-CLI integrations), strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation pass; nineteen opt-in tests remain ignored. New regressions use native disposable stores and Store-free adapters, with no paid inference or external service calls.

## First post-review fixes — budget identity and Inbox safeguards

Fresh saved requests use a versioned `v2:` input fingerprint. Only the selected, model-private configuration file is normalized to parsed settings with budgets removed; the default provider is explicitly included even when a named profile is selected. Runtime settings and fresh disk settings both remain bound, so live workers cannot hide permission/model changes behind frozen configuration. Inactive configuration files, path precedence, workflow/source/control records and provider settings retain drift checks. Legacy digest construction remains exact, unknown versions fail closed, and root/child compaction/projections preserve their captured identity version. A legacy raw-config mismatch now explains why an edited old checkpoint needs its original configuration or a fresh attempt. No checkpoint schema or stored record is rewritten on read.

One workspace manifest now feeds both completeness and digest validation within a continuation check; distinct ownership/retry boundaries still observe fresh state. Inbox records capped coverage independently of prose, shows `+?`, isolates failed execution/clarification reads per session and invalidates cached generations on read failures, including failed forced catalog refresh. Known requests and identity-based selection survive without allowing a failed row to retarget a sibling.

**1025 ordinary tests pass** (1013 unit, six boundary checks and six real-CLI integrations; nineteen opt-in cases ignored), with strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation. New tests cover real disk edits/reopen/no-replay across all three config paths, meaningful config/provider/permission/source changes, legacy/unknown identities, legacy root/child projections, 129-session partial counts, isolated failures and recovery without a commit. No inference or external-service test was needed. R01 and the duplicate scan in R04 are addressed; R02 remains only mitigated until bounded backend pending-request inventory replaces the session-age cap. Other review findings and merging remain separate.

## Overall architecture and mission review after GL-038

[Full review of revision `67a00fa`](78-architecture-and-mission-review.md) records ten ranked findings and a staged cleanup plan. A native disposable probe confirms budget-only config-file edits invalidate saved requests although an in-memory budget increase is accepted; this contradicts the documented exact-retry contract. Project Inbox also limits the newest sessions before discovering pending work and does not mark that limit as incomplete in its badge. These findings are not fixed by this review.

Other findings concern transaction-local repeated history materialization, duplicate project scans, whole-conversation checkpoint growth/repeated input publication, full-ledger budget checks, pre-allocation accounting, typed semantic decisions, runtime ownership/compatibility and stale overview documentation. [Synthetic measurements and scope](benchmarks/gl038-architecture-review.json) and an unregistered diagnostic probe are retained. The existing ports/adapters boundary is useful; the recommendation is focused backend cleanup rather than a replacement engine or a generic framework. Runtime source is unchanged, and no merge was performed.

## GL-038 R8 boundary acceptance

Reviewer state now carries a neutral status and queued-guidance count. Backend question reads and frontend reply routing match that status, fixing the case where a display suffix hid an unanswered question. Detailed reviewer inspection returns owned profile/command/review/definition/progress observations, not preformatted UI text or executable continuation frames. One shared CLI/TUI formatter uses captured scope flags; historical views no longer replace strings inside quoted question/report content. Existing diagnostic/report charging, native continuation and command authorization remain in the backend.

Workspace/restart/route/manager/summary formatting is separate from state/storage modules. Bounded control-character/plain-text previewing is shared without Ratatui; Markdown is a terminal wrapper. Syntax-parsed architecture checks catch production UI native constructors/worker factories and backend terminal imports, including code after test items and renamed/grouped imports. They are maintenance tripwires, not compiler visibility isolation or a macro-expanding security sandbox. The only added direct dependency is test-only syn, already in the lockfile graph; production dependencies are unchanged.

The fake adapter now supports explicitly keyed, repeatable owned read fixtures as well as queued fault responses. Combined production-controller/render flows exercise startup, two questions, Inbox/chat, exact literal replies, stale saves, returned continuation identity, provider retry/queued permission transport, worker loss, late-key refusal, scoped drafts and narrow/wide layouts. They use no Store, credentials, inference or native worker/tool execution. A literal-label regression ensures historical rendering cannot rewrite source content. Existing real-adapter/CLI tests retain policy and persistence authority. The [acceptance matrix](69-chat-first-ui-boundary.md#r8c-acceptance-matrix) records the cases and limits; 1,016 ordinary tests, strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation pass. Nineteen opt-in cases remain ignored. GL-038 is complete on the feature branch. No GL-039 redesign or merge is included.

## GL-038 R7 frontend injection

The CLI constructs one bound live adapter, and the complete presentation call graph uses the application trait, including startup and manager timer polling. No production UI handler opens Store/Engine or constructs a live adapter. Initial-session lookup and pending-write observations come from the backend; request/command authority remains native. Manager transport roots were removed, preventing presentation from reopening a separate backend. Exact diff/progress reads found during trait-only compilation now use scoped queries. Legacy native fixtures explicitly compose adapters; new startup/render/poll fixtures use only plain models/channels. Formal import enforcement, remaining shared labels and full fake-backed acceptance remain R8.

## GL-038 R6 explicit export commands

The TUI no longer chooses export filenames/directories or calls native export/Git operations directly. Session-scoped commands retain captured branches and delegate to native patch/verification/checkpoint implementations. Project-bound stored-text publication preserves sessionless help/diagnostic exports, applies current byte limits and uses anchored atomic non-overwriting publication. Frozen conversations are rendered from their captured snapshot and are not refreshed during saving. Clipboard/editor handling stays in presentation. Tests preserve literal selections, refusal feedback, Git identity and no-execution/no-inference semantics.

## GL-038 R5 inspection queries

Remaining exact-event, technical/provider historical evidence, summary/comparison/dump/context and workspace-copy reads now delegate to the application port. Historical failure lookup binds a verified session call ID to its recorded branch; missing calls and failed reads never select another request. Technical evidence checks the captured attempt against the current recorded projection. Workspace receipt/history reduction and child/question opening checks moved out of presentation. Scoped session rechecks preserve the captured branch before opening. Native metadata/inspection guards remain authoritative; bootstrap/poll adapter construction remains R7, and presentation labels remain R8.

## GL-038 R4 edit decisions

Keep and revert controls now consume the application port. Native Keep owns revision/cutoff, idle-session/write-lock, selection and live-byte checks; captured review intent still invalidates on later recorded revisions/restores. The UI stores plain review facts rather than RestorePlan. Revert confirmation rebuilds and compares the backend plan before using the existing native ownership/drift/write-journal path, preserving partial-failure reporting and no-replay/no-fork semantics. Production call sites still construct live adapters pending R7.

## GL-038 R3 human-checkpoint observations

The TUI no longer reads Store to validate human checkpoints. A typed application query delegates session/owner/attempt, manifest and exact-version checks to backend code; child reviews use the native validator. Review snapshots and artifact records support value equality for exact query fixtures, without changing persistence. Validation is read-only and never grants approval. The existing request-bound transport and engine rechecks remain intact; presentation keeps reader/key/focus state and immutable evidence. Whole-frontend adapter injection remains R7.

## GL-038 R2 manager commands

Manager/summary startup and result reads, clarification discovery and reply persistence, route acceptance/withdrawal and exact guidance-hold continuation now cross the application adapter. Literal originals stay durable before inference; partial routing-intent failure and accepted-but-not-started delivery are distinct results. Scoped native entrypoints retain transaction/owner/definition guards, with exact hold identity rechecked under project control. CLI keeps its existing APIs and engine. Polling/bootstrap still instantiate live adapters pending R7; no whole-frontend decoupling claim is made.

## GL-038 R1 saved-request retry

Saved-request identity is queried separately from executable continuation data. The adapter rejects replacement slots before worker startup; native workflow-owner and manager locks repeat capture checks before execution. Exact original messages, frames and completed tool results stay backend-owned. Workflow cleanup reuses the existing claimed-execution lifecycle; manager retry stays independent and does not auto-accept forwarding. Toolkit-independent manager transport now lives with the other worker transports. Whole-frontend injection and remaining manager commands are explicitly deferred to R7 and R2 respectively.

# Code review

## GL-038 session/history and request read models

Project discovery and read generations now have explicit application methods rather than fake session targets. Scoped queries provide history, execution/workspace facts, reviewer overviews and child conversations. The backend decides complete versus resource-limited preview; corrupt/unavailable data stays an error. Inbox consumes only complete request history and marks partial evidence unavailable. Native body/lineage limits remain unchanged.

Child request DTOs contain plain recorded facts and exact identities rather than executable continuation frames. Backend chat projection owns attempt/job selection and delivery/error classification; presentation retains bubble labels, code formatting and preview layout. The internal legacy window replaces the now-unused public window query. Question identity follows native attempt/job/question rules across sibling checkpoint changes; guidance remains checkpoint-pinned. No query sends a reply or dispatches work.

Pure fixtures now render the actual Inbox at two terminal sizes and exercise child-chat rendering/draft retention without Store, files or workers. A real scripted two-agent run verifies current targets, foreign-attempt filtering, stale-question/guidance refusal and no additional inference from reads. Manager clarification reduction, inspector/opening paths and remaining command families are still migration work; no complete frontend separation is claimed. [Contract and remaining work](69-chat-first-ui-boundary.md#session-history-and-request-read-model-delivery).

## GL-038 initial application port

One small `Application` trait exposes typed queries and commands. The live adapter resolves captured session/branch identity, returns owned read models with connection-local generation metadata and delegates workspace mutations to the original worker. It derives the command project from its Store. Native worker checks still close races after preflight; query generations are not permission or write-authority tokens. No second scheduler, raw SQL callback or generic arbitrary-function command is introduced.

Activity, legacy-chat window and workspace-metadata consumers use this port. Workspace confirmation can submit through a fake command sink without Store/Engine, preserving exact import head/files/choice; immediate rejection keeps the captured confirmation rather than silently retargeting. The fixture retains worker channels and can emit completion deterministically, without spawning threads. A real-adapter regression confirms stale branches fail before dispatch and invalid captured child/checkpoint identity is still rejected by the existing worker with no model request.

Scope is deliberately explicit: many TUI Store dependencies remain; the whole application is not yet fake-backed, other command families are not ported and no broader UI redesign is included. [Port contract and remaining acceptance](69-chat-first-ui-boundary.md#injectable-application-port--first-consumers).

## GL-038 first query boundary

Production SQL in child chat, activity grouping and workspace rows now delegates to Store. Attempt-window lookup uses explicit session/branch/current-step scope and preserves the legacy exclusive next-same-step boundary, rather than incorrectly using end_event for late replies. Event metadata validates session lineage/fork cutoffs and does not materialize event bodies. Grouping reuses existing bounded lineage-aware attempts instead of a separate session-wide SQL scan. Database errors propagate instead of silently appearing as empty data.

Activity grouping takes plain Session/AttemptInfo/history values; its new fixture opens no Store, starts no worker and exercises interleaved questions/tool work, format-error versus tool-failure counts, navigation, refresh and branch changes. Shared workspace width calculations now use the existing Unicode utility without importing Ratatui. Permissions, worker commands and execution policy are unchanged. This is the first slice: broad Store dependencies and presentation labels remain, and the injectable query/command port plus fake command sink are still GL-038 work. [Contract and remaining steps](69-chat-first-ui-boundary.md#first-delivery-backend-query-ownership).

## GL-041 frozen provider host trust

A small startup snapshot replaces two inconsistent paths: inference ignored `SSL_CERT_FILE`, while pricing reread mutable ambient trust after dotenv. CLI startup and the dotenv boundary capture host roots once; provider/pricing construction only consumes that snapshot. Absent capture uses built-in public roots, not a late environment lookup. The private API-evaluation adapter is removed, so API trials now exercise production TLS setup. Provider construction returns a contextual error instead of panicking on invalid user-supplied roots; named transports propagate the same failure.

The loader requires an absolute regular file and bounds actual reads to 1 MiB, allowing host-selected symlinks but using nonblocking open/type checks to refuse FIFOs. Parsed roots/loading errors are frozen, including when files are deleted/fixed later. Certificate material stays out of configuration and traces. Real CLI TLS subprocesses cover default/routed trust and hostname/dotenv rejection; isolated subprocesses cover recapture and file mutation, and malformed DER fails even alongside valid certificates. The only added direct dependency is test-only tokio-rustls, already present in the lockfile's reqwest graph; no production dependency/version change. Public test fixtures are deliberately loopback-only and never installed into system trust.

## Incident-style compaction evaluation

The API collector now has an explicit `incident` scenario; default/local audit fixtures remain unchanged. The source mixes ordinary observations with one failed module, one missing-evidence module, an unconfirmed cause and a requested-but-unrecorded rerun. A later source supersedes the provisional release and distinguishes a supplied historical unit result from an unrun integration check. Incident rows are bounded to 312..400 so neither exception can disappear through test configuration. Goals name fields without supplying their values; within-pair source/goal hashes remain equal.

New deterministic coverage uses the real root controller/projection, builds extracts only from supplied source lines, verifies both exceptions and uncertainty survive, and keeps the later correction outside the early memory. Probe checks fail on missing fields or specific contradictory labels. They remain mechanical probes, not a semantic verifier. No production prompt, tool permission, dispatch budget, serving-window setting or default trigger changes.

## Provider termination and grouped source summaries

Provider finish reasons now flow through streaming/nonstreaming completions, backward-compatible dispatch accounting, conversation response events and TUI request details. Missing historic/provider values remain unknown. Compactor generation rejects reported non-`stop` termination before publication, independent of whether usage is available; the output-cap fallback remains conservative even for `stop`. Exact returned text and accounting remain available. Worker action/retry policy is unchanged.

Prompt 6 (root/child schemas 13/14) keeps task-free source input and asks for grouped observations in at most 16 flat bullets. Projection enforces the count as well as existing shape, size, reduction and provenance limits. This is a versioned contract, not an edit to historic hashes: schemas 1–12 still reconstruct exact original prompts, and root/child prompt-5 reopen regressions cover both bounded and full selections. Grouping factuality remains a manual/live evaluation gate; no automatic compaction was enabled.

## Scale-trial comparability and conservative summary fallback

API repetitions are explicitly bounded to three and synthetic rows to 400; ordinary tests never dispatch paid requests. Reversed second-repetition order limits a fixed-order bias without claiming cache control. Paired metrics require equal source/goal hashes; cost deltas require complete, non-stale, same-currency coverage. Unknown accounting remains unknown.

The larger live trial found valid flat summaries ending mid-bullet at the configured output cap. Newly generated candidates now refuse provider-reported counts at that cap before publication, preserving exact response/usage and original context. This is intentionally conservative and does not rewrite historical schemas or raise budgets. Finish-reason retention and repetitive grouping remain open; the trial does not justify automatic compaction. Full locked tests, strict Clippy and actual MSRV checks pass. See [trial evidence](73-context-compaction-evaluation.md#larger-synthetic-api-trial).

## Source-only summary boundary and compatibility

Prompt 5 supplies only selected terminal tool-output text to the compactor and explicitly requests flat bullet lines. The full task remains with the working agent; host progress/registration remain separately derived. The new source-only contract uses schemas 11/12 and retains the exact historical prompt/input reconstruction for schemas 1–10. Source-only goal metadata is checked against the host session independently of model input, and a version downgrade still fails provenance validation. Existing size/reduction, scope, stop/drift, publication and single-depth guards are unchanged.

The regression checks task-only identifiers/future actions cannot enter the new request: changing the goal leaves the source-only input identical. Historical task-aware root/child candidates still verify, publish and reopen. Scripted fault responders now recognize the versioned system prompt so stop/guidance/fallback cases exercise the compactor path rather than accidentally treating it as worker inference. The flat-bullet validator was not relaxed.

The same-model live API repeat completes all four cases, activates both lanes and yields supported source-only extracts without the previously observed task-derived claims/nested-list rejection. It does not show economic benefit: both enabled cases cost more and take longer in this small cached workload; root-on also needs a coding YAML repair. [Full source/traces and limitations](73-context-compaction-evaluation.md#source-only-api-trial). Defaults stay disabled and broader semantic/cache-aware policy acceptance remains open.

## Explicit API context-evaluation collector

The opt-in API runner reuses the established synthetic root/read-agent fixtures and controller/export path. API cases use explicit working/summarizer IDs and HTTPS endpoint/credential-variable names, reuse the production engine/auth/request path, preserve proxy/redirect/retry/timeout policy, add an inherited host CA bundle only in the live evaluation adapter, and disable Ollama residency observations. Local cases retain their injected loopback client. Generated API projects have the existing read-only scope, per-session dispatch budget and small output/conversation bounds; no application defaults or runtime compaction policy change.

A scripted four-cell API matrix checks distinct working/summary attribution, actual activation, source/read comparability, exact traces and absence of local serving observations. API collection preserves partial reports and stops later cells on an unrecovered provider/collection failure or timeout. Recovered retries remain counted. Collection completion, valid provenance and exact final labels are not semantic-quality acceptance.

The user selected `deepseek-ai/DeepSeek-V4-Flash-0731` for both roles. The first session exposed missing host CA trust (`UnknownIssuer`), then a 401 after using the inherited host bundle. Investigation in a fresh session confirmed successful curl HTTP/1.1 + HTTP/2, Python and Greenlight authentication without replacing the key. The process sees a managed placeholder, so the real key/binding cannot be compared across sessions. No dotenv override or credential transformation was found; the old 401 cause is unproven. The full API collector now completes 31 requests without provider failures, but source-grounding/child-format defects keep summary-quality acceptance open. Provider-wide host CA support remains GL-041.

## Feature-branch integration review and merge

Reviewed the aggregate changes through `e489b8d` against `master`, using the incremental reviews below and a final pass over provider selection/credential capture, pinned continuation routing, opt-in compaction publication, bounded project reads/search, MCP ownership/approvals/uncertainty and identity-based Inbox reply routing. No additional code blocker was found. Fixed the stale installer review-branch instructions, clarified keyless provider requirements and indexed provider routing/MCP acceptance documentation.

Final checks pass: 936 unit and four real-CLI integration tests (940 ordinary tests; eighteen opt-in cases ignored), strict all-target Clippy, formatting and actual Rust 1.89.0 all-target compilation. The previously captured HTTP/HTTPS bearer/HTTPS header browser runs remain the live integration evidence; this final pass did not repeat paid inference or broaden that evidence to arbitrary hosted services.

The feature branch is merged into `master`, including GL-037, GL-040 and the implemented GL-022 slices. GL-022 remains open for explicitly selected API summarization-quality/default-policy evaluation; indexing is conditional on measured need. GL-038 frontend/backend decoupling remains a prerequisite for GL-039 chat-first UI work. Compaction stays opt-in at depth one, local-model tuning stays deferred, and the controlled MCP acceptance does not imply OAuth/stdio/child or universal hosted-server support. Earlier dated delivery notes retain their historical branch status.

## MCP-4 HTTPS/auth acceptance

The existing HTTP builder is extracted without changing settings, so the real-browser TLS test uses the same verification, redirect/retry/proxy policy and deadlines as production. Test-only CA trust is applied privately; there is no production insecure-TLS flag, private-CA registration or system trust modification. The runner creates a one-day leaf/CA pair, deletes private key files after listener setup and checks an ephemeral bearer or API-key-header credential before forwarding to the real local MCP service. Credentials are removed before the internal upstream hop and never saved in fixture state/evidence.

Both authentication variants pass negative CA/hostname/credential checks and the complete effect/uncertainty/recovery sequence. Ordinary HTTP still passes. The controlled target completes the browser integration gate; compatibility with other hosted services, OAuth and proxies remains outside this evidence. Production credential capture/registry scope, permission matching and dispatch semantics are unchanged. [Evidence and limitations](76-mcp-integration-acceptance.md#verified-https-and-authentication-result).

## MCP-4 real browser integration

Added an opt-in real Playwright MCP/Chromium test, pinned npm dependencies and an isolated loopback form/reply-loss runner. No production transport, permissions, model routing or runtime registration paths change. The injected HTTP client remains private to tests, as in the deterministic fixtures. Ordinary Cargo tests neither install npm packages nor start browsers.

The passing run independently counts form submissions and upstream MCP calls across denial, allow-once, a lost reply after effect, acknowledgement, explicit browser-state repair and an unchanged linked user rerun. It asserts zero model dispatches and no second rerun approval. Real interoperability findings are documented rather than worked around in production: navigation yields a file link requiring an explicit inline snapshot tool, and a disconnected browser page may need explicit restoration. [Evidence and remaining HTTPS acceptance](76-mcp-integration-acceptance.md#real-local-playwright-result).

## MCP-4 execution-boundary review

Reviewed trusted registration/credential capture, bounded discovery and frozen schemas, root workflow scope, grant revalidation, durable dispatch, SDK/HTTP retry prevention, bounded results and explicit recovery against the MCP-3 fixtures. Found a stop/context-expiry window between the durable dispatch check and SDK worker HTTP submission. A one-use permit now carries its live context and stop signal; both SDK dispatch and the final transport send boundary recheck them, and cancellation wins when already ready. The new fake-server regression verifies a queued permit sends no request after Stop or context-lease expiry.

An already-sent request can still affect the service. Dispatch markers remain conservative, and local cancellation does not prove remote rollback. [MCP-4 acceptance](76-mcp-integration-acceptance.md) records the disposable-service checklist and required independent remote evidence. Live HTTPS compatibility/effects remain unverified until the user selects the service/account and the smoke runs; MCP-4 stays open.

## MCP-3c linked reruns and readable recovery — 2026-12-15

The ledger now links each workflow request to its intent atomically; it never infers an old mapping from event order or matching arguments. Exact-body reads retain branch ancestry and byte bounds. Explicit reruns use the existing user provenance/request transaction and a dedicated tool-rerun context bound to the source attempt. The MCP owner check distinguishes that lease from normal workflow execution without relaxing workflow/child checks. Current selected identity/schema/arguments are revalidated, while explicit user calls bypass a redundant approval and never persist a grant. Missing legacy links fail closed.

Backend-owned formatting and pending queries serve CLI and TUI. The pending-state query has a covering state index for polling. Recovery notes remain explicit user assertions; opening/closing the report and acknowledging never dispatch a call. Historical same-step remote effects across session branches are included as bounded evidence in fresh contexts. Unknown calls get ordinary tool-error correlation before pausing; model/provider retry does not execute them again. The new read-only Y shortcut preserves existing Edits U behavior.

MCP-4 remains the live-service interoperability/review gate; all effectful integration fixtures remain injected loopback HTTP, with no paid inference or real account access.


## GL-040 inherited global approval paths — 2026-12-15

Global approval-path selection now uses a startup `OnceLock<Option<PathBuf>>`, captured before project dotenv loading. Absolute inherited XDG settings retain precedence over absolute inherited HOME; absence is captured too, so another project or repeated initialization cannot fill it from checkout data. `ApprovalStore::open` no longer consults mutable environment settings. An embedding that skipped capture has no ambient global authority. No permission matching, grant-file format, storage lock, project/session scope or MCP auth behavior changes.

Real CLI subprocess tests cover both dotenv locations, inherited XDG/HOME, missing and relative host settings, legitimate global/project grants across projects and malformed host files without checkout fallback. An isolated unit subprocess verifies repeated capture stays absent, global persistence fails and session/project persistence still works after dotenv changes. Tests do not mutate the parent environment, contact providers or execute agent commands. Existing host grant files need no migration; changing the host location requires exporting it before launch and restarting.


## MCP-3b guarded root dispatch — 2026-12-15

The existing Tools boundary owns live context, approval/grant scope and durable intent transitions. A frozen runtime adapter owns the SDK connection, selected schema/binding, request permit and bounded result normalization. It reuses the discovery lifecycle rather than adding another client/scheduler. CLI startup captures inherited host configuration before dotenv; runtime lookups do not consult checkout-modified environment values. Engine context advertises only explicit root aliases and closes connections at step exit.

Fake integration calls exposed SDK-added progress metadata and the high-level helper's follow-up-round behavior. Dispatch now uses the single-request Peer API and consumes an exact-arguments transport permit once, allowing only bounded correlation metadata. Backend checks run before approval and again before dispatch; pending authorization cannot cross the send boundary. Returned tool errors remain evidence, while lost replies retain bounded diagnostics, record uncertainty and block another model request. Host grants remain server/tool scoped across arguments. No child/manager/verification authority expands.

This review found that checkout dotenv could fill an unset native global-approval path. GL-040, recorded above, resolves that lookup and adds actual CLI subprocess regressions. MCP registry/auth remain snapshot-based and global MCP grants remain unsupported.

Explicit-user MCP reruns and readable recovery are now implemented in MCP-3c above. Live TLS/service compatibility and actual remote-effect inspection remain MCP-4; loopback HTTP injection is private to tests.


## MCP-3a grant and dispatch-ledger foundation — 2026-12-15

The engine retains execution authority; a separate Store ledger supplies atomic durable state and normal history events without talking to transport. A typed MCP grant key excludes arguments and rejects malformed/wildcard/global scopes. The existing permission store now shares its lock/merge/write path for grants and alias revocation, preserving unrelated native entries. Calls reserve a bounded session-wide budget, require a live root/attempt context, and cannot overwrite a definitive outcome or silently replay uncertain work. Explicit recovery uses the project control lock and records a note without asserting server-side success.

The network boundary remains disconnected, with narrowly annotated future entry points. Workflow MCP tools still fail before model dispatch. This is the first MCP-3 increment, not a claim that approval/execution/cancellation are implemented. The next increment must capture credentials before checkout dotenv, refresh saved MCP grants at dispatch, validate the frozen selected schema/binding and check owner/stop immediately before sending. Audit-only record inspection is bounded independently of the project-wide unresolved-call gate.


## MCP-2 bounded metadata discovery — 2026-12-15

One backend adapter keeps registry trust separate from the SDK lifecycle and existing engine authority. A fixed-endpoint reqwest adapter reuses rustls and rejects redirects, proxies, retries, subscriptions and effectful methods. Shared wire/event/request budgets apply before decoding; SDK JSON-RPC and the SSE parser handle protocol framing. Explicit protocol negotiation, offline schema compilation, selected-definition hashes and catalog-change rejection bound what discovery can expose. Unsupported callback handlers return errors rather than granting incidental host capabilities. Known auth/session values are redacted from captured output; original bounded transport diagnostics survive generic SDK channel errors.

No engine dispatch, provider context, grants, state store or tool execution is added. `mcp-discover` bypasses project dotenv, preflights all bindings/credentials, and cancels local tasks on completion/error/deadline. Remote DELETE cleanup and GET subscriptions are intentionally unsupported. Tests inject HTTP only inside private fixtures; production registry URLs still require HTTPS. Pinned dependencies compile on Rust 1.89. Future MCP-3 grants remain server/tool scoped across arguments and must integrate owner checks, durable intents and uncertain outcomes before dispatch is enabled.


## MCP-1 offline contracts and inspection — 2026-12-15

One offline module separates user-owned registry bindings from project alias requests. Anchored bounded loads and strict typed configuration reject duplicate/unsafe registrations; credential references remain names, never resolved values. `mcp-inspect` bypasses project dotenv and constructs no Engine/store/client transport. Namespaced action parsing preserves bounded JSON argument types and rejects duplicate/deep/tagged/nonfinite values and mixed native fields. Workflow enablement and tool dispatch explicitly fail while execution is unimplemented. Existing native actions omit the absent arguments field; no provider/model behavior or tool grant state is added. Candidate SDK/schema release manifests meet the declared MSRV, with transitive compilation and transport semantics deferred to MCP-2 before adding dependencies. Tests assert zero connections against a fake endpoint; session/project tool grants across arguments remain the MCP-3 policy.


## MCP grant scope revised by user decision — 2026-12-15

The MCP proposal now grants a selected server/tool across schema-valid arguments, with once, workflow-session and persistent project choices. Reusable grants do not contain argument digests; individual pending decisions, audit records and recovery intents still preserve exact arguments. Session/project grants follow private persistence, isolation, revocation and explicit-deny precedence; endpoint/selected-tool definition changes invalidate them, unrelated catalog changes do not. This replaces the earlier exact-argument/process-only restriction without expanding workflow tool scope or permitting uncertain-call replay. Updated delivery acceptance and the OpenCode comparison consistently. Documentation only; MCP runtime remains unimplemented.


## MCP proposal comparison with OpenCode v2.5.1 — 2026-12-15

Reviewed released MCP/permission documentation and the tool adapter/dispatch source. The proposal follows the same core discovery/schema/namespace/permission architecture but deliberately differs on registry trust, default approval and initial transport/capability coverage. OpenCode also avoids blind replay of lost tool replies; reconnect recovery is a separate concern. Corrected the proposed auth scope to include trusted environment-backed API-key headers and separated configurable operator timeouts from host caps. Added release-pinned evidence, interoperability limits and the then-proposed UX costs of exact-argument grants/global registration; the argument restriction was subsequently removed by user decision. This is a documentation review, not implemented MCP runtime support or a security audit.


## GL-022 MCP design gate — 2026-12-15

Recorded a tools-only remote HTTPS first-slice proposal with user-managed server trust, exact workflow aliases, untrusted catalogs/hints, schema validation and scoped per-call decisions. Native read grants cannot authorize external authority; remote effects cannot enter native Edits/revert. Recovery treats possibly sent requests as uncertain rather than replaying them, including the intent/send crash window. The adapter stays backend-owned and reuses current approval/history surfaces. Catalog/transport/result/time/budget bounds and credential redaction are explicit acceptance gates. No Rust/dependency/config/runtime changes or live MCP/model execution were made; implementation begins with MCP-1 pure contracts.


## GL-022 bounded native content search — 2026-12-14

A distinct native-read query mode performs literal case-sensitive search without shell/regex/index dependencies. Shared query validation rejects ambiguous input/range modes; search reuses discovery exclusions, canonical project checks and descriptor-anchored files. Traversal counts excluded/unreadable entries, file attempts reserve bytes even on errors, and explicit limits/cancellation bound the work. Matching lines retain exact bytes and captured file hashes. Output pruning and unreadable/oversized/long-line omissions mark incompleteness; non-text exclusions have separate counters. Optional query receipt fields preserve historical serialization when absent. Existing root/read-agent profiles and read permissions remain authoritative; no new model call or provider behavior is introduced.


## GL-022 API-first continuation and native file excerpts — 2026-12-14

Local 9B/27B tuning is deferred without summary-quality acceptance. Native read now supports optional bounded 1-based inclusive line ranges; unchanged full-read behavior and existing anchored project/file/permission limits remain authoritative. Excerpts preserve exact bytes and include source SHA-256 and actual/requested bounds; oversized content fails rather than silently truncating. Shared action validation rejects range fields on other operations. Optional range receipt fields preserve historical encoding when absent, and avoid treating partial reads as full reads during compaction. No indexing service, permission widening, provider switch or automatic compaction policy is introduced.


## GL-022 selectable local summarizer benchmark — 2026-12-14

Test-only harness now changes just the summarizer model role via an explicit installed model tag; actual engine/accounting tests verify both root and child routing while all other dispatches stay on 9B. Preflight checks both exact model identities without download/fallback. Periodic bounded read-only residency observations run alongside live engine execution and are cancelled when the case ends; scripted tests make no observation requests. Response model attribution comes from usage records. The OpenAI transport does not expose loading duration: it is recorded as unknown, never inferred from snapshots. No production prompt/controller, serving settings or request budget changed.


## GL-022 short bullet extraction trial — 2026-12-14

The new contract uses plain task/source input and bounded bullet text, avoiding strict JSON/hash reproduction in the compactor. It preserves raw output verbatim and labels paraphrases as untrusted model-authored context; host receipts remain independently reconstructed. Prompt 4 and schemas 9/10 prevent rewriting historical schema 1–8 contracts. No semantic-verification claim, default activation, retry behavior or budget change is introduced. Root/child source selection, digest reconstruction, stop/drift guards and exact checkpoint replay remain shared with earlier formats.


## GL-022 grounded extraction and host state — 2026-12-14

A shared evidence module validates exact quoted substrings and reconstructs bounded progress independently of model output. Selected terminal tool-result wrappers determine returned/failed receipts; source prose cannot change outcomes or register artifacts. Registration snapshots are attempt/cutoff scoped or child-draft scoped. Inspection recomputes this state before accepting a projection. Narrative schemas 1–6 retain their historical contracts; new generation requires prompt 3 and schemas 7/8. Original context remains the safe fallback. Exact quotes still need live semantic review; source claims are not verification. No default trigger, repeat depth or budget change is included.


## GL-022 live-probe recovery and selected-history memory — 2026-12-14

User traces show correct facts in rejected artifact/finish batches, generic repair followed by false registration claims, and repeated child reads after rejection. Shared feedback now states that all actions/artifacts in a rejected response had no effects while earlier accepted results remain, and derives registered/pending output status from the current host attempt/draft. Root premature finish is validated before productive-turn recovery resets, shares bounded correction, and falls back to the existing missing-artifact deviation/detector path after exhaustion. The late verification/output guard remains in place. No rejected batch is split or auto-executed.

The compactor contract now identifies a historical subset, treats the goal as background, forbids inferring absent work/failures or registration from omissions, and permits empty question lists. Prompt-versioned schema 5/6 candidates include input/output scope; legacy schemas 1–4 reconstruct with their original prompt, packet, wrapper and question constraint. This avoids invalidating immutable candidate/retry evidence. Unknown versions fail closed; source, dispatch, selection, owner and checkpoint guards remain shared. Tests cover actual engine recovery, stale prior-attempt artifacts, scoped child correction, empty questions and all four historical candidate formats. Prompt instructions are not semantic proof; new live results are still needed.

## GL-022 local compaction evaluation harness — 2026-12-14

A test-only, opt-in collector drives the existing engine/controllers in fresh synthetic projects against installed local `qwen3.5:9b`. Keyless loopback validation, proxy bypass, redirect refusal, disabled pricing discovery and finite dispatch/time budgets bound the experiment. No model downloads, source writes, serving-setting changes or default compaction policy are introduced. A test-only client setter leaves production transport behavior intact.

The four-cell root/child on/off matrix records verified activation separately from label probes and workflow completion. Independent root sessions include actual tool failures and early-only facts; child runs include a frozen control request in costs. Exact traces sit outside source roots, and summary replacement is atomic after each cell. Cancellation drains local inference; timeout stops later cells. Paired deltas require matching completed read sequences and activation, and token differences require full provider-reported coverage. Model/show metadata, declared context and observed serving windows remain distinct. Scripted acceptance validates collection rather than model quality; the cloud has no live Ollama service, so user-machine evaluation remains open.

## GL-022 bounded eligible-prefix selection — 2026-12-14

A shared pure selector finds the longest whole-exchange prefix fitting the exact capped compactor envelope, including nested JSON escaping and the captured goal. It never jumps an oversized first exchange or crosses a protected gap. Borrowed source serialization retains historical key order and avoids full tool-result copies. Existing controllers, cancellation, budgets and publication guards remain shared.

Partial selections get explicit candidate schema 3/4 proof; inspection recomputes the maximal prefix and binds citations, exact inference input/output and both child phase forms. Unselected messages remain verbatim. Full-fit schema 1/2 candidates keep their original shape and packet bytes; checkpoint versions stay 15/16. Deterministic fixtures exercise root/child publication/reopen, source selection tampering, Unicode/escaping overhead, citation isolation and no-inference failure for an oversized leading exchange. Repeated active depth and live semantic quality remain separate gates.

## GL-022 opt-in read-agent controller — 2026-12-14

Independent optional root/child thresholds preserve existing root-only serialization and introduce no default. A small child controller composes typed eligibility, shared bounded memory generation and the existing per-child supervisor save. One durable attempt per child/stage/parent attempt limits retries of failed preparation; active depth stays one. No new scheduler, permission mechanism or tool executor is introduced.

Scoped summarizer requests use the established transport/accounting path and reviewer semaphore with the child's local cancellation flag. Per-child/stage locks plus exact actor/input correlation prevent concurrent identical sources from adopting another child's output; forensic inspection verifies scoped dispatch identity too. The controller drains stopped inference, then checks live scope, cancellation intent, current supervisor/input fingerprint and exact child state. Safe generation failure retains original input; drift/cancellation/publication uncertainty stops. Reviewer guidance reaches the existing literal-message admission boundary, and parent guidance prevents publication. Atomic child-save merging preserves sibling progress and rolls back the live frame on failure.

Deterministic acceptance covers on/off native reads, concurrent siblings, separate stages, malformed memory, exact retry/reopen, scoped/global Stop, source drift, guidance and transaction rollback. Private writers, frozen and host stages stay excluded. There is no live semantic-quality or token-saving claim; bounded large-prefix selection and local Qwen quality checks remain follow-ups.

## GL-022 scoped read-agent projection checkpoints — 2026-12-14

Root and child candidates share bounded memory assembly and exact compactor input/output verification. Optional actor/retained-projection fields preserve legacy root serialization; child schema 2 binds both phase-prepared and retained projections to the saved supervisor. Only read-agent plans at fresh boundaries qualify. Writers, frozen reviews and host stages remain excluded.

Version-16 supervisor saves validate per-job/stage links and archive them on stage advance. First publication atomically changes only one fresh child; it cannot edit sibling state, ignore queued guidance, adopt a changed run/owner/source, rewrite dispatched input or silently drop a committed link. Old call records without actor metadata block publication conservatively. Subsequent checkpoints preserve the projected retained prefix and consume saved responses normally. No automatic child activation path is installed; live scope/cancellation admission is explicitly left for the controller slice. Deterministic acceptance targets read-only generation, isolation, source corruption, phase/reopen behavior, transitions and transaction rollback.

## GL-022 scoped child advisory provenance — 2026-12-14

Typed actors connect saved supervisor jobs/stages/frozen members to exact prepared input and actual dispatch accounting. Plans publish under current scope/owner/attempt guards and an immediate transaction; inspection reconstructs phase preparation and validates visible immutable supervisor evidence. Shared phase assembly avoids a second prompt implementation. Tool labels survive host-only phase changes, reset at stage changes, and are not restored as authority after reopen. Human content, drafts and frozen reports stay protected. Repeated exact input is diagnostic retry evidence, never authority to consume a response.

Seven deterministic acceptance tests cover sibling isolation, native reads, stage transitions, questions/replies, queued guidance, new-run retry identity, frozen members, reopen and tampered sources. No child inference/activation controller or new checkpoint version is added. Root memory rejects child plans. Scoped child projection/checkpoint support remains a separate slice.

## GL-022 opt-in root context controller — 2026-12-13

A small root-only controller composes existing typed planning, bounded candidate generation and atomic checkpoint publication. Optional configuration requires a user-selected positive byte threshold; absence preserves legacy serialization and behavior. It runs only at a fresh coding boundary, before the byte guard, and records one durable attempt per root attempt. It never lets the model choose activation, rewrites a frozen provider request, consumes a retained response early or changes tool/verification authority. Active depth remains one.

Generation failure can use original input only after validating the exact original checkpoint. Cancellation/source drift stop instead; queued guidance returns to the root refresh path before coding. Publication errors pause across the actual persisted boundary rather than inventing rollback after a committed link. Main preview status describes preparation while raw compactor streaming/connection updates are suppressed; normal coding restores its ordinary preview. Existing provider routing, shared budgets and trace/usage paths remain authoritative, with no second scheduler or foreground decision layer.

Scripted on/off acceptance preserves goal text, four real native reads and the same unverified conclusion. Tests also cover safe fallback/once-only retry, stop/drift during an active request, actual manager-route acceptance during preparation, protected-context overflow, byte-guard relief with a later depth-one pause, and failures both before and after projection commit. Serialized-byte/dispatch measurements are fixture evidence only. Live Qwen retention/window/latency/cost checks, bounded large-prefix selection and child/stage provenance remain open; no default policy is claimed.

## GL-022 bounded memory and versioned projection linkage — 2026-12-13

Memory generation and activation are separate operations. A schema-1 candidate is an immutable evidence-linked value with bounded structured claims, original/prepared message references, source checkpoint/input fingerprint and actual compactor dispatch identity. Shared pure assembly reconstructs the exact bounded compactor packet and prepared projection; inspection checks recorded input digest and output text, source hashes and protected ranges. Citations establish identity rather than correctness. The summarizer role supplies transport/model defaults; the existing dispatch path supplies budgets, cancellation, retry, usage and exact traces. Generation has no tools and does not touch the coding frame or continuation slot.

An optional root coding-frame link requires checkpoint version 15; absent links preserve legacy shape/versions. The existing checkpoint path publishes link and continuation reference transactionally under its execution capability. First publication requires the original fresh source and input fingerprint, current plan owner, no queued guidance/uncertain effects, and no coding dispatch since the earlier of plan creation or original checkpoint creation. Looking back across same-ID cooldown updates and anchoring against the plan also prevents renewed IDs/newer diagnostics from relabelling a retry as fresh. Reopening requires a committed link; later checkpoints preserve the projected prefix and consume retained responses before inference. Originals stay reachable, and no history pruning is added.

Durable bounded generation-failure diagnostics and background-purpose attention filtering keep candidate errors separate from workflow failures. There is no activation command, automatic trigger, second scheduler, permission mechanism or provider fallback. Repeated active compaction is explicitly rejected at depth one. Opt-in root control, child provenance and live semantic quality/occupancy evaluation remain separate gates. Deterministic fixtures exercise generation, publication failure, reopen/retry/retained-response paths, corruption/drift and routing without live inference.

## GL-022 root advisory context planner — 2026-12-13

A small typed transcript records closed tool exchanges at root host action boundaries, never classifying prose or `user` roles as human versus tool data. Human/unknown context, artifact/draft and detector evidence stay protected. Repair chains close only with an accepted action; those ending in artifact registration stay protected. The last two completed tool exchanges remain verbatim, candidates cannot cross protected gaps, and context mutation clears earlier indices. Restored transcripts start protected rather than reusing historical ranges as authority.

New-request boundaries publish versioned advisory events under the existing execution capability and immediate SQLite transaction. Owner/session/branch/step and attempt are checked, and original content-addressed message references remain reachable in dumps. Exact CLI inspection checks ancestry visibility, original blob integrity/digest, version/policy, owner/attempt provenance and recomputed range coverage. Retry/retained-response paths bypass planning. The pending-guidance gate conservatively yields no candidates. Publication failure leaves no visible plan; orphan blobs are harmless. No compactor, active projection, new continuation semantics, request rewrite, permissions or frontend state is introduced. Active projection/checkpoint and child provenance work remain explicit follow-ups.

## GL-022 observation-only context measurements — 2026-12-13

A small backend measurement module observes the final prepared message vector; it neither changes messages nor makes dispatch decisions. The existing dispatch transaction persists the optional usage snapshot and correlated technical event with exact message traces. Actual transport metadata supplies capacity and output reserve. Original pre-dispatch estimates remain independent of provider-normalized counts, and old records retain unknown measurements. Role byte totals include explicit array overhead; no semantic provenance is inferred from message contents. The normal activity filter hides the new technical event.

Optional per-profile/model capacity metadata requires a positive serving limit and bounded source, validates operating cap/margin, and uses checked subtraction for input allowance. Missing capacity, missing estimates and exhausted allowance stay diagnostic. No discovery request, new scheduler, retry rewrite, budget bypass, checkpoint replay change or automatic compaction is introduced. Existing Request details, JSON usage and conversation dumps expose the measurements; the formatter lives in the backend. Tests exercise Unicode serialization, old metadata/records, actual selected-profile capacity, exact traced input, reported-count replacement and saved-retry digest identity.

## GL-022 role/workflow/child provider routing — 2026-12-13

The engine captures a small provider registry at startup, reusing the active transport and preserving the original default independently of project selection. The existing dispatch/usage/retry path remains authoritative. Resolution refreshes cancellation/preview handles and never chooses a substitute provider after an error. Actual profile/origin/pricing identity is recorded before inference; live connection metadata comes from that transport. Keys stay ephemeral and per-transport. Role, workflow, task and nested-stage selectors remain separate from literal model IDs.

One typed routing projection walks steps/tasks/resolved stages for validation, run-plan pinning and continuation identity. Current-step route caching prevents mutable workflow files from redirecting later turns; the run-plan guard also refuses future-step route edits before another destination is used. Child stages and nested frozen-review members save resolved selectors before dispatch, resetting inherited routes between stages. Existing legacy fingerprints are unchanged without routing declarations; routed continuations additionally pin the original default configuration. No new scheduler, permission mechanism, provider fallback or model-driven selector is introduced.

Tests cover role/step/task defaults, explicit models, frozen reviewers, manager and summary snapshots, nested route resets, same-model HTTP keys captured at startup, failure without fallback, exact resumed messages, default-config drift and mid-run workflow edits. The existing cooldown observation test now constructs its worker before starting its short wait window; runtime retry timing is unchanged. The child-guidance fixture waits for sibling checkpoint retention before queuing guidance, and the manager success fixture no longer races successful accounting against cancellation; separate cancellation coverage remains in place.

## GL-022 named project provider profiles — 2026-12-13

Configuration loading validates the legacy provider plus up to sixteen complete named profiles, then resolves the explicit project selector into the existing effective provider field. One shared provider validator avoids diverging rules. Named entries require explicit endpoint/auth and bearer key-variable names; no default-provider settings or credentials are merged into them. A skipped runtime-only profile label reaches existing provider details without altering legacy serialized config. New optional source fields are omitted when absent, preserving the legacy fingerprint representation. Selected profile/configuration identity participates in existing continuation fingerprints; no second registry, dispatch path, scheduler, fallback or hot switching is added. Explicit model overrides remain model names on the selected endpoint. Loopback authentication/listing and saved-child continuation regressions exercise that boundary.

## GL-022 selected-transport accounting prerequisite — 2026-12-12

Prepared dispatch already accepts a Provider; metadata discovery, safe origin attribution and service-tier cost guards must use that Provider's captured configuration. Removed default-provider fallbacks from those fields so another endpoint cannot inherit the default's pricing or tier. Token reservation already used the transport output cap and continues to do so. Session-wide budgets, cancellation, ownership, retry and trace recording remain on the existing engine path. Scripted discovery detection likewise follows the selected transport. No routing registry, config schema or credentials policy is added here. The next profile-selection slice is bounded in docs/71-provider-routing-plan.md.

## GL-022 phase-guided request projection — 2026-12-12

One child-state projection derives phase and canonical output at dispatch from the saved draft, without appending durable messages or rewriting human/tool evidence. It updates a cloned host context packet; malformed/legacy context falls back to one explicitly labelled host message. Automatic retries reuse the prepared slice, reopen deterministically reconstructs it, and pending completed responses bypass new dispatch. The existing model-request trace captures the actual sent context. Conversation limits reserve the serialized guidance overhead, including across nested retained state. The benchmark shares this projection rather than owning separate phase logic. Parser authority, capability checks, checkpoint schema and registration/completion transactions remain unchanged. New engine tests cover rejected combined output, Markdown draft preservation and exact input after reopen; nested tests assert resets. The original live experiment used a different guidance placement, explicitly documented as an inference-validation limit.

## GL-022 first live comparison review — 2026-12-12

The uploaded smoke run reproduces one combined YAML artifact/finish rejection and clean phase-guided YAML/JSON completion. Manual report review separates correct content from exact-label formatting: the JSON report bolded all four label names. Preserve the existing exact metric and add a separate narrow Markdown-label metric, with tests for missing/wrong values. This is benchmark presentation/scoring only; no production parsing, report registration or completion semantics change. Single-run timing is confounded by order/cold-load and prompt-length differences. Repeated inference and production engine acceptance remain open.

## GL-022 report/completion experiment — 2026-12-12

A cfg(test)-only comparison isolates experimental protocol parsing from production dispatch. YAML candidates call the real child parser; the JSON candidate uses a tagged, unknown/duplicate-field-rejecting deserializer and fixture-only reads. A JSON report returns experiment data, never a production completion. Exact requests/responses and validation feedback are preserved; an HTTP error is separate from model-format rejection. The local inference case is ignored by default, sequential, loopback-only, bounded and keyless, with proxies/redirects disabled. No new dependency, config key, production protocol, scheduler or permission bypass is introduced. Parser and loopback HTTP tests are not evidence of live model adherence; that gate stays open in TODO.

## GL-022 current-stage/output contract — 2026-12-12

One state-owned projection supplies the canonical local report name for initial child requests, stage transitions and parser repair messages. Explicit current-stage metadata and host export mappings keep model instructions separate from storage/provenance. Nested prompt headers retain definition identity without presenting a mapped export as another requested output. Existing accepted local/mapped/final aliases, persisted state and output mapping are unchanged; no parser relaxation or partial execution is added. Previously captured conversations remain exact evidence; this change does not rewrite saved requests. Changed resolved prompts remain subject to the existing continuation fingerprint checks.

## GL-022 child-specific diagnostics — 2026-12-12

The shared action parser now tags unknown action/tool names with a typed error whose Display preserves the existing diagnostic. Child repair rendering uses that type to select a profile-specific catalog/example rather than scraping error strings or changing parsing. Raw errors are still captured before model-facing feedback is rendered. The current stage kind determines capabilities before the writer flag, so a tool-free stage is never advertised as a writer. Forbidden/unknown actions still fail the original parser/child checks; no command is inferred or dispatched from an error.

This is one backend error-presentation function reused across child profiles, with no scheduler, frontend state or new permission mechanism. Generic malformed YAML feedback remains concise and gains the current child tool scope. Root parser diagnostics and all raw trace evidence stay intact. The nested task/output contract remains the next bounded GL-022 item; frontend separation and chat-first UX remain separate GL-038/039 work.

## Conversation details discoverability — 2026-12-12

The visible [D] action in chat and grouped activity evidence reuses the bounded child transcript. It rechecks the selected agent and recorded attempt against the scoped snapshot before loading; an expired/unavailable identity never falls back to another agent. The explicit read-only context reader preserves the active chat draft and reading position on Esc. Copy code stays in the top controls, so the complete Conversation details label fits an 80-column modal. Inspection starts no worker and appends no history.

The transcript now expands original content-addressed input messages per attributable model.request, preserving role/order and reporting missing/corrupt references rather than substituting current context. Existing branch/attempt/child attribution and output/materialization limits remain authoritative. A scripted repeated invalid report+finish response proves increasing error context is visible in each subsequent request and sibling data remains excluded. Normal chat hides system messages; the explicit forensic reader retains them. The real local-model trace review and GL-022 follow-up are [documented separately](68-local-model-protocol-review.md); no parser relaxation or model change is included here.


## GL-037 navigation and information hierarchy follow-up — 2026-12-12

A shared location projection renders banners and owns selected-tab/return destinations. The underlying content view can change inside an Inbox request without changing its request scope; Back restores the recorded originating tab. Agent conversations retain their own read position instead of overwriting workspace reading positions. This fixes the reported Inbox → diagnostic → agents detour and the misleading selected-tab state.

Current unfinished agents reuse the existing captured question reply or scoped guidance editor. No synthetic question, new retry protocol, scheduler or authorization is introduced. Reports/transcripts/continuation/workspace controls are retained in secondary actions; primary Enter consistently opens the agent conversation. Completed/historical reports remain read-only. Responses lacking an attempt field are included only inside authoritative recorded attempt bounds; system messages and sibling exchanges stay outside the normal chat preview.

Progress retains all event identities, presents named agents and supports an explicit Right/Left subtree stack. User-facing records use labelled boxes; exact inspection reads the original scoped event without toggling the entire stream to raw mode. Tool results/failures and response-format errors are counted separately from host records. A shared neutral tab style reserves red for a nonzero Inbox badge. Typed status cards replace the metadata-heavy pause page; human review readers put evidence before technical identifiers. Saved-text notices now show their real blobs directory.

Validation: full 778-test suite and focused render/navigation assertions; unchanged backend approval and replay guards. This is the follow-up to user screenshots, with manual acceptance still pending and no merge.


## GL-037 full presentation pass — 2026-12-12

Inbox and progress are flat read-only projections over existing saved checkpoints, attempt ranges, host events and this process’s addressed live prompts. Inbox selection keeps request identity across polling and clears on expiry; opening delegates to the original reply/review/recovery controls and never resolves or grants anything. Pending live requests are queued for display without changing backend request addressing. Other clients’ decisions cannot be reconstructed; that state is labelled unknown. Project scanning is explicitly capped at 128 sessions.

Semantic grouping uses recorded attempts/declared child stages and retains all supporting event IDs. Partial/filtered/raw views remain individual records. Typed inspectors preserve exact raw access, manager citations and workspace audit metrics. Rejected response/error evidence is retained without displaying system-prompt JSON by default. No model prose creates verification or execution authority.

Conversation previews reuse the bounded Markdown reader and existing grapheme editor/draft identity. Original question export, explicit marked-code selection and private text-file fallback are separate from sending or execution. Saved/delivered labels follow host records; previews exclude sibling child/attempt exchanges. One shared neutral button style has one actual focus treatment; initial Inspect evidence focus and one-press Esc are covered. Technical controls remain under Details → More, while Inbox and the direct answer action are visible. Reusable child definitions cannot start as root workflows. Read-only prompts now explicitly reject requesting unavailable write permission and accept honestly missing optional evidence.

Validation: 775 ordinary tests, strict all-target Clippy, formatting and actual Ratatui captures. No live Ollama/user acceptance or merge is claimed for this pass.


## GL-037 direct answer path and modal input — 2026-12-11

A small read-only projection of the selected session's current child snapshot identifies unanswered questions; saved replies and retained historical groups do not count as new unanswered requests. Cached data revision/scope avoids rescanning on repaint. A persistent labelled amber banner, count and [4] action advertise the pending work while siblings can still run; a new-question notice does not steal focus. Snapshot failures display unknown availability rather than a reliable zero. Opening 4 rechecks session/branch/attempt/child/question against current saved state, then reuses ReplyChild. Selecting an unanswered child also takes that direct path. No inference, answer or approval occurs on open.

The reply surface is a real Clear-backed modal over the workspace with its own visible action/Help focus loop and mouse hit regions. Background actions cannot receive held clicks; notification identities enter the existing frame stamp. Esc from the editor/actions postpones without writing an answer; Help consumes its own Esc first. Original draft/recipient guards remain authoritative and refuse retargeting when another question arrives. Permission/human layers keep input priority. New notifications remain scoped to child questions/current session; the full Inbox is separately planned. No database migration, scheduler, external notification service or new model request is added.

## GL-037 attention menu dead-end — 2026-12-11

The reported child-input screen exposed an actual navigation omission: the diagnostic/attention More action set lacked Reviewers, although the host blocker explicitly instructed users to open it. Added the read-only entry, clear covering readers/diagnostics when opening it, and honor character shortcuts from the menu's displayed action set. Decision routing still runs first, so permissions/human evidence cannot be bypassed by B or another menu shortcut. A dedicated child-input attention kind uses shared exact host-authored blocker text for presentation; it offers Reviewers instead of generic saved-work retry and explains question versus queued-reply continuation. Original host text and checkpoint formats remain unchanged, so existing waiting sessions receive the fix. Opening the panel only reads the selected session/branch snapshot; reply identity and execution ownership continue to be validated by the existing paths. Regression coverage starts at the reported menu and reaches the existing readable reply flow without mutation/inference.

## GL-037 readable captured questions and concise recovery — 2026-12-11

The existing bounded Markdown document reader now renders a child's captured question both in the selected report reader and above the reply editor. Role/status headers replace technical preamble in that surface; the original question remains in the snapshot/history. A separate You draft uses the existing grapheme editor and blinking caret. PgUp/PgDn scroll the question while normal editor arrows/letters stay literal. Copy question and idle Editor reuse the existing asynchronous export path with the original body, not the rendered viewport or metadata. Active-editor copy/export does not silently close or retarget its draft; existing stale question/attempt/session checks still control send.

A small shared format-error formatter replaces repeated full-system-prompt corrections. Parent history retains the full error, and child-turn JSON adds an optional exact validation_error alongside the existing result; raw model responses remain saved before parsing. Only model-facing feedback is bounded. No partial parse executes, no model intent is inferred and no action sequence is split. No checkpoint schema, scheduler, database migration or permission authority changes. Full ordinary checks pass; captures and regression coverage distinguish this implemented slice from the planned Inbox and semantic grouping.

## Local Ollama integration — 2026-12-11

Reuse the OpenAI-compatible provider transport instead of adding a second runtime. Typed `auth: none` is explicit, never loads environment credentials, omits Authorization for both chat and model listing and describes that state in the TUI. Keyless configuration rejects embedded URL auth and query/fragment components; it requires an explicit HTTP(S) endpoint rather than silently using DeepInfra defaults. Bearer authentication remains the default and its serialized representation is unchanged, preserving legacy saved-config fingerprints. Optional `reasoning_effort` is also omitted when absent, and passed through only on chat requests when configured. Streaming, diagnostics, usage uncertainty, backoff and cancellation remain shared. No native Ollama tools, model download, server reconfiguration or fabricated zero-cost accounting is introduced.

The test project uses the user's 9b model and local endpoint without keys. Preparation creates only a new destination, carries no credentials from the repository and launches no inference. Source/tests and two alternative proposals make live/private separation and competing imports observable. The manual audit and writer runs use separate directories so intentional imports do not silently invalidate paused read-only attempts. Automated compatibility and CLI checks use loopback fixtures; real model compliance/context capacity remains part of the manual test on the user's host.

## GL-021 final integration review — 2026-12-11

Reviewed the consolidated child boundary against packages A–G: static profile validation and namespaces, one parent lease, revocable addressed decisions, shared physical-request accounting, joined Stop/command cleanup, saved child transitions and atomic report publication, private source/progress identity, and per-file import preflight/journal recovery. The focused review found one user-facing inconsistency: the executable-child completion summary claimed no child tests had run even though declared command stages may run tests. It now directs the user to recorded command results and separate verification, with regression coverage in the command acceptance test. No execution-authority change was needed.

The runnable examples now include an inline two-writer workflow, tested from the actual checked-in YAML/Markdown through no-inference preparation/binding, independent private proposals, competing-choice refusal, explicit import and durable status. Updated obsolete read-only milestone notes and CLI/TUI requirements rather than leaving delivered features described as future work. The bounded exclusions remain intentional: no arbitrary dynamic graphs, reusable/nested writers, child verification workspace provisioning, automatic merging, unsupported file mutations or batch rollback. These are not hidden unfinished gates in the accepted profile. Approval provenance, broader sandbox resource defenses and performance/accessibility remain separately indexed backlog items.

## GL-021 TUI workspace control review — 2026-12-11

The TUI consumes a typed immutable proposal review shared with CLI conflict formatting. It carries session/branch, preparation checkpoint, workspace ID, proposal head and selected paths into confirmation rather than resolving a new target at apply time. Explicit refresh clears the selection; passive polling cannot replace reviewed evidence. Mutations extend the existing worker and parent-control backend, with result-specific completion messages and no model dispatch for preparation/binding/import/discard. The shared decision layer gives permission/human decisions and Help priority, makes Enter inert, rejects repeated confirmation keys and invalidates held mouse releases when review state changes. Session changes clear pending state independently of the visible detail page. Discard additionally captures permitted private source bytes and directory identity, refusing late changes or excluded/unsupported entries rather than pretending they were reviewed. Untrusted metadata stays visible without mutation authority; discarded copies retain read-only import history. Native intent/status semantics remain authoritative after partial failure. Seven acceptance tests exercise the real backend through TUI routing, rendering and worker completion; full project checks pass. No database migration, scheduler, rollback mechanism or tool permission bypass is added. Final integration review/merge remains separate.

## GL-021 guarded import review — 2026-12-10

Live imports are explicit host commands under the parent's existing project/session control. Checkpoint-pinned confirmed copy heads and immutable baselines are collected before the first file; every selected live preimage/executable constraint is checked again by the existing anchored native journal before intent and replacement. Unrelated live edits are preserved. Snapshot lookup selects the latest saved state of the workspace's original attempt/step rather than restricting imports to the latest pipeline group. Conflict detection compares supported proposals from bound children in that same retained attempt/fingerprint; identical proposals agree, unknown peers refuse and explicit discard withdraws a peer. An explicit workspace choice cannot bypass source drift or reviewed-head checks. `NativeEdit` adds optional child-import provenance and a non-executable constraint to the existing journal core; the original `apply_native_write` API and ordinary write semantics remain intact. Intent and provenance commit together, so a filesystem/journal-completion failure remains attributable through reconciliation. Per-file completed intents prevent duplicate applications even if the final import summary failed; a read transaction supplies consistent status including unattempted selected files. No mutable imported-files sidecar, database migration, new scheduler, permission bypass or automatic rollback is added. Captured heads must also be carried into upcoming TUI controls; final review remains open.


## GL-021 private inline writer adapter — 2026-12-10

Declared inline `[read, write]` is an explicit capability profile; reusable child chains remain unchanged. The existing per-child adapter is now named `ChildTools`, with an optional private editor, never a cloned Engine or second scheduler. A writer stops before inference until CLI binding attaches an authenticated prepared copy; idle binding preserves the original checkpoint's attempt/messages rather than using the live checkpoint builder. Schema 14 protects new state; writer prompt bytes enter fingerprints only for writer declarations, preserving prior profiles. Native reads/writes share the selected copy and existing child policy/context/Stop routing. Only bounded non-executable text additions/edits are supported. Baseline bytes remain separate from mutable source; checkpoint-pinned progress digests plus directory device/inode checks reject external drift and unknown write outcomes. Filesystem publication precedes the tool-result checkpoint; injected failure after a write proves reopen refuses inference/replay rather than falsely claiming rollback. Permission denial and Stop-before-approval preserve both copies. Current-copy diff output escapes terminal controls and labels manual/unsupported edits. No shell/check/live-write/import capability is introduced. Guarded parent imports and competing proposals remain open.


## GL-021 source-only child workspace allocation — 2026-12-10

Explicit user commands prepare, inspect and discard a private source-only copy for an idle current unfinished executable child. Preparation reuses project/session control and continuation validation around the shared scanner; it adds no scheduler, Engine copy or checkpoint schema. A host event pins the manifest digest, child/attempt/checkpoint and generated directory identity. Files alone are not authorization. Inspection does not imply live-source agreement or verification. Failed uncommitted capture drops its inactive temporary copy; uncertain publication conservatively retains an unpublished orphan. Discard requires project exclusion and confirmed sandbox cleanup, tombstones first and reports removal failure without resurrecting the copy. Existing child reads are deliberately not silently redirected; the forthcoming writer adapter must explicitly bind workspace use and validate it. Acceptance uses saved executable-child checkpoints with scripted provider pauses and checks independent copies, unchanged live/sibling bytes, durable provenance, zero extra inference, stale/cancelled preparation, tampering/cross-session IDs, partial-capture cleanup and quarantine before discard. No writer/import capability is introduced.


## GL-021 shared source-snapshot foundation — 2026-12-10

Moved bounded permitted-source capture out of `verification_workspace` into `source_snapshot`, retaining one implementation of filtering, hash/mode manifests, budgets and source-stability checks. Existing verification preparation, result inspection and guarded-import input rechecks consume it. Snapshot destination directory creation/file creation now goes through `anchored_fs::Dir`, rejecting symlink parents and existing leaves instead of relying on path-based writes into a trusted temporary directory. Input manifests derive equality directly, replacing a hand-written map comparator; serialized receipt fields remain unchanged. Two new security acceptance cases cover independent byte/mode-preserving copies, source-mode drift, and destination symlink/hardlink aliases. The prior snapshot exclusions/symlink/oversize/cancellation test moved with the scanner. No writer capability, schema, approval authority, child workspace lifecycle or import UI is introduced; GL21-F1 remains open for its runtime/provenance requirements.


## GL-021 live CLI decision review — 2026-12-10

Terminal workflow approvals now use the same parent/child approval contexts and review-origin validation as TUI requests. A scoped terminal transport serializes readers without holding a lock that prevents queued cancellation; a 50 ms poll loop checks revocation/Stop and never leaves a detached stdin thread. Input stays in normal canonical mode, typeahead is discarded at each prompt boundary, and only the mode's typed choices are accepted. EOF/disconnect, raw-mode input and revocation fail without an implicit denial. Terminal controls/bidi characters in labels, prompts and saved gate documents are escaped before display. The CLI grants no new tool capability: command/read policies and per-child process grants remain authoritative. Noninteractive interactive-gate/command-ask plans still preflight-refuse without model dispatch. The TUI retains its addressed mailbox transport. Real pseudo-terminal tests use the executable sample for two child reads/two human gates, plus an exact-command approval with a synthetic process result; reader tests cover active/queued cancellation, partial-input isolation, unavailable choices and disconnect. No new state format, scheduler, broker thread or dependency is added. GL21-D is accepted for the current Unix CLI/TUI profiles; isolated writers/imports and final review/merge remain open.


## GL-021 child-owner crash acceptance — 2026-12-09

A supported-host subprocess test now exercises an abrupt parent exit during a real child command after payload startup and confirmed sibling retention. It verifies the durable intent/result distinction, actual supervisor cleanup after control descriptor closure, and refusal to resume an interrupted owner without explicit recovery. A controlled pending-lease fixture then checks recovery/claim quarantine when completion evidence is missing; it is not misrepresented as a hung real process. After confirmation, recovery itself dispatches nothing and the old command remains uncertain and unreplayable. This connects the common supervisor/quarantine tests to the child execution boundary without adding new lifecycle machinery or production flags.

## GL-021 execution contract and acceptance example — 2026-12-09

The contract records the delivered runtime rather than inventing separate child sessions/attempt rows: child identity binds the parent attempt plus task, each live continuation has its own run and scope, and stages/conversations remain independent. The sample workflows are opt-in, not new default templates; the tests include their actual files and prove nested collection → independent critiques → pinned decisions → literal reply/guidance → parent consumption after reopening. The checklist now distinguishes implementation from merge and leaves live CLI approval parity and writing/cleanup gaps explicit. A real command Stop test waits for a marker written by the sandbox payload before requesting cancellation, then checks cleanup, sibling retention and refusal to replay its uncertain intent. Lifting only Codex's outer command sandbox allowed the existing Bubblewrap child/privacy smokes to pass; Greenlight isolation remains enabled. No production dispatch, permissions, configuration schema or source-write behavior changes in this increment.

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

## GL-038 child decisions and accounting adapter

Child-message persistence and worker startup are separate submission results. The application adapter owns native reply/guidance validation and optional continuation discovery; the TUI owns draft clearing, focus and notices. Optional observation after a successful save cannot turn that save into an error. Continuing remains a separate command using the returned checkpoint and the existing guarded worker. No scheduler or permission policy is duplicated.

Usage inspections now query the adapter and validate both envelope and report scope. Exact selected request IDs remain presentation state; missing requests are never silently substituted. Tests cover save rejection, literal answers, stale guidance, sibling checkpoint progress, continuation failure after persistence and mismatched accounting scope. Remaining inspections, explicit opening/decision handlers and whole-frontend injection keep GL-038 open.

## GL-038 artifact and native-edit inspections

Artifact browser state moved out of the storage module into presentation. Its query inputs use exact name/event identity; metadata discovery and native visibility/body-budget checks remain backend-owned. Failed refresh no longer replaces the version list before discovering that the selected event disappeared. Selected bodies and final reports use the same scoped query path. Diff formatting and bounds remain unchanged.

Native edit aggregation moved from TUI code into a transaction-backed plain projection. It retains ordered before/after chains, gaps, exact kept markers and write/revision counts; the TUI retains selection, labels and diffs. The adapter does not authorize or perform edit acceptance/restoration. Reviewer snapshots still carry executable checkpoints and need a separate neutral inspector contract; grouped-edit review and remaining write/decision handlers remain open. No new scheduler or model call.

## GL-038 grouped historical edit inspection

Grouped-edit storage now returns an owned application-port snapshot; labels and diff formatting moved into presentation. The backend still owns transaction consistency, lineage, attribution and read budgets. The snapshot carries its rendering budget rather than silently permitting larger diffs after the move. Scope validation checks both envelope and embedded session/branch. No staging, restore or permission behavior changes.

Real/fake adapter tests distinguish a frozen open review from a fresh read after later journal changes, preserve fork cutoffs and reject scope changes. Reviewer inspectors remain coupled to executable checkpoint fields and their stop/retry/question/transcript consumers; their next migration must replace that entire read contract rather than expose the existing frame through the adapter.

## GL-038 neutral reviewer inspector and controls

Removed executable reviewer snapshots from production TUI state and reads. The application projection retains only identity, inspection fields and captured capabilities; full checkpoints, conversations and tool plans stay in the backend. Stop and explicit reviewer/workspace continuation use captured adapter commands and native execution guards. A rejected retry retains the inspector and composer draft. Detailed legacy diagnostic wording remains a separate presentation-label cleanup item.

Historical transcript reads reconstruct a branch-visible archived checkpoint at the captured cutoff, validate exact group/attempt/agent identity and use the existing bounded reader. A frozen transcript remains stable across later checkpoint progress and attempts. Real/fake regressions cover native idle-stop rejection, historical transcript identity, scope/shape rejection, captured stop/retry payloads and uncertain-command replay refusal. No new scheduler, authority mechanism or model dispatch from reads.

## GL-038 artifact draft/publication command boundary

Artifact preparation now queries captured draft facts through the application adapter. Publication submits typed revision/comment commands with original branch/source/latest identity and literal text. Native control leases, visibility, size and stale-version checks remain authoritative. The result explicitly reports whether anything changed; no worker or inference is started.

Private editor/recovery files remain frontend-owned. Native save/cleanup errors still retain a recovery draft and warn that persistence may precede cleanup failure; confirmed saves remain distinct from later refresh failures. Real/fake regressions cover literal payloads, wrong scope, unchanged/empty drafts, exact old-version comments and stale branch/latest refusal. Existing editor, symlink, limit and ownership-cleanup regressions remain required. GL-038 is still open for remaining commands, metadata, whole-frontend injection and shared-label/import-boundary work.

## GL-038 project ownership and viewer metadata

Refresh now gets project status and restricted viewer settings from the application adapter. The DTO retains pending MCP state, ownership availability, display metadata and only the model/roles/budgets/manager flag plus existing masked connection summary. Raw configuration, credentials and parse-error excerpts remain backend-owned. Missing settings disable manager routing rather than invent defaults; failed reads retain the previous view and propagate errors. Configuration is refreshed independently of database generation.

Real/fake tests cover loading without a session, live ownership, read-only history, changed/invalid settings and provider URL/key redaction. Active-worker credential snapshots retain precedence over viewer metadata in the existing UI tests. Workflow discovery, creation, other command/inspection families, whole-frontend injection and shared-label/import enforcement remain open.

## GL-038 workflow discovery, creation and initial startup

Removed frontend form state from native session discovery. The application adapter exposes workflow choices and validated ready-session persistence using its bound root; the TUI retains selection, goal, draft restoration and errors. Native creation reloads definitions and keeps child/root/pending-write validation. Creation and initial dispatch are separate operations, so refresh/startup failure after persistence is reported without duplicate-save advice.

The initial-start command carries captured session/branch/step and uses the existing worker/engine lifecycle. Its native created-session claim checks target and ready state inside the shared project/session locking path before publishing ownership; ordinary resume/rerun/routed claims retain their prior behavior. Real/fake tests cover changed definitions, literal/empty goals, persistence without inference, stale locked claims, project-busy startup and no duplicate creation on retry. Remaining command families and whole-frontend/presentation-boundary work keep GL-038 open.

## GL-038 owner and MCP recovery controls

Owner recovery is a captured session/branch adapter command; native locking now checks the selected branch before mutation while retaining the CLI recovery path. Live ownership, quarantine and token checks, grant preservation and route invalidation stay native. Recovery returns a message without dispatching a worker. Project-owner navigation uses the project observation port.

MCP reports and acknowledgements are project-bound adapter methods using exact intent IDs/notes and native journal/control leases. No remote replay or success verification is implied. Refusal preserves drafts; a saved note or completed recovery followed by a report/refresh error remains reported as completed. Real/fake tests cover live/stale targets, history preservation, native no-op, durable interrupted ownership and acknowledged uncertain effects with explicit replay/verification flags false. Restart previews/restore plans and guided route fingerprints remain unchanged pending their coupled migration.

## GL-038 restart review and confirmation

Restart UI state now contains plain captured review facts instead of native restore plans and manager routes. The adapter reconstructs the plan and compares structural/candidate/history stamps; guided confirmation also binds the original route and native control fingerprint. Existing mutation-time locks, drift checks, journaling and fork validation remain native. Forensic ordinary restore does not gain a workflow-catalog prerequisite.

Confirmation returns a session/queued-delivery receipt; guided startup is separate, preserving literal target delivery and truthful confirmed-versus-not-started feedback. The original cancellation, manual-file and partial-restore behavior remains required. New real/fake tests reject changed files/history/candidates, retain previews on bad-scope reads and preserve queued delivery after startup rejection; the real guided-delivery regression now exercises the adapter. Shared diagnostic wording, remaining commands/inspections and whole-frontend/import-boundary work remain open.

## GL-038 selected resume and explicit rerun commands

Ordinary step resume now submits captured branch/step/literal instruction data. Native preflight remains backend-owned; the selected worker uses the shared execution-claim path to recheck scope under project/session locks before writing ownership/instructions. Initial-start ready-only claims and generic CLI execution retain their behavior. The generic worker factory remains test-only for existing lifecycle fixtures.

Explicit rerun submits only a branch-visible recorded request ID; native request/profile/ownership/pending-state checks and exact argument loading remain authoritative. Fake controls preserve drafts/evidence after refusal and record exact targets without a Store or real thread. Newly accepted manager-route startup reuses the continuation command and distinguishes saved delivery from startup rejection. Saved-request retry/manager decisions and whole-frontend/import-boundary work remain open.
