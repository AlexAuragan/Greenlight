# Validation

## GL-021 static sandbox command stages — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge and supported-host sandbox smoke. Nine scripted acceptance cases cover output/provenance and model accounting; reuse after failed stage transition; execution uncertainty and failed result-save refusal on reopening; explicit retry of confirmed nonzero exits; independent reversed permission decisions; unsafe configuration rejection; CLI permission-wait refusal before sibling dispatch; selected Stop expiring only its permission without recording execution intent; and scope expiry waking the lifecycle monitor without stopping its sibling. The command result seam is test-only; production always uses Sandbox with scoped approvals. **710 ordinary tests pass**, thirteen opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. The built CLI accepts the documented command/agent chain and rejects a command/write profile before execution. The opt-in real sandbox child smoke was attempted and **failed on this cloud host**: `bwrap: setting up uid map: Read-only file system`. It reported confirmed cleanup and no host fallback. A supported-host run remains open; synthetic acceptance is not a substitute for it.

## GL-021 tool-free executable child stages — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge. Five acceptance cases cover a single-stage tool-free reusable child rejecting native read before dispatch; read → tool-free → read transitions with selected local reports; question/reply/guidance continuation with profile-drift refusal and saved-read reuse; inherited profiles, prompt examples and rejection of all tool names; and pinned human gates between tool-free stages with decision provenance. New plans require schema 10 without changing old read-agent fingerprints or default stage encoding. No paid inference or host command execution is used. **701 ordinary tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. The built CLI accepts the documented read/tool-free chain and rejects a shell-capable profile before inference. The existing parent-Stop test now checks the actual saved sibling boundary, accepting either completion-before-Stop or interrupted-sibling continuation while requiring no replay of the completed agent stage. This expands the agent profile; command/review/nested executable stages and isolated editing remain open.

## GL-021 mixed child recovery and publication rollback — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge. Two scripted acceptance tests cover four scenarios: both selected-child continuation orders when a saved read/question coexists with a sibling provider failure, and both checkpoint-save and transaction-commit failure during final publication. They check durable addressed replies/guidance, unchanged-evidence requirements, single acknowledgements, retained tool/report reuse, no partial parent artifact batch, runtime-frame rollback and reopened publication without inference. Only synthetic completions and real native reads of local fixtures are used; no paid provider traffic. **696 ordinary tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. Broader child profiles, isolated editing and full GL-021 acceptance remain open.

## GL-021 selected-child conversation reader — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge. Seven acceptance tests cover actual native tool results and sibling isolation; captured versus freshly queued input/acknowledgements; retained provider diagnostics and missing response payloads; completed agent/human-step history; cross-scope and output-budget refusal without partial full output; later attempts reusing the same child name, including a missing old end marker; and explicit TUI refresh/Copy with refusal to switch attempts. **694 ordinary tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. The built CLI exposes the conversation reader and rejects `--conversation` without an explicit `--job`. Only scripted completions and synthetic local files are used. See [reader semantics and CLI](64-executable-read-agents.md#inspect-one-childs-full-recorded-conversation).


## GL-021 child questions and literal replies — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge. Seven new acceptance cases cover saved questions and literal multiline replies after reopening; no dispatch for unanswered questions; independent child replies and stale/wrong scope refusal; follow-up question identity; atomic reply application rollback; source-drift refusal; replies queued while the parent runs other children; and TUI question-reader/composer routing with stale draft retention and no slash-command interpretation. The shared prompt-example test validates the child-only question grammar without broadening root-agent actions. **687 ordinary tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. The built CLI validates the documented read-agent profile and exposes the bounded reply-file command without provider traffic. Scripted providers make no paid requests. See [interaction and CLI contract](64-executable-read-agents.md#model-triggered-questions-and-literal-replies).


## GL-021 human gates inside executable children — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge. Nine new cases cover exact input snapshot review, decline/fresh approval with retained agent work, parent Stop/reopening, counterfeit display/source-drift refusal, approval/transition rollback, guidance during review, two simultaneous child gates, first-step question-only gates, invalid configuration/CLI refusal before inference, and fail-closed typed TUI presentation. Human steps make no model request. The schema-8 pin protocol and child-local state hash isolate decisions from sibling progress. **680 ordinary tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. The documented gather/review/evaluate child validates through the built CLI as one parent step, without inference. Scripted providers exercise actual native reads without paid inference. See [gate configuration and behavior](64-executable-read-agents.md#human-gates-inside-a-child).


## GL-021 sequential executable read-agent children — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge. Eight new acceptance tests cover independent two/three-step conversations and model selection, declared local report flow/final-only publication, later-step failure/reopening without first-step replay, future-plan drift, atomic transition persistence failure, per-step approval expiry/grant isolation and stopped-read continuation, finish-time guidance carried to later steps, shared budgets and graph/input/length validation. Chains retain schema-7 state and all resolved future definitions in the continuation fingerprint. A transition and concurrent queued-guidance decision share the supervisor's immediate transaction. **671 ordinary tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. The documented two-step child validates through the built CLI as one parent step, without inference. Scripted providers exercise real native file reads without paid traffic. See the [chain contract](64-executable-read-agents.md#sequential-steps-within-a-child).


## GL-021 reusable executable child definitions — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge. Three new acceptance tests cover two runtime instances of one child definition, real native reads, local-to-parent report mapping, model precedence, child-relative prompt includes, saved definition provenance, schema-6 guidance/continuation, retained sibling/read results, changed-include refusal, unsupported profiles/inputs/graphs, tool-override refusal and cycles. **663 ordinary tests pass**, twelve opt-in tests ignored, with locked offline default-concurrency testing. Strict all-target Clippy, formatting and locked offline build pass. The documented reusable definition validates through the built CLI as one parent step, without inference. No paid provider traffic is used. Inline read agents and report-only imports retain their existing contracts. See [configuration and limits](64-executable-read-agents.md#reusable-child-workflow-definitions).


## GL-021 executable read agents — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge. Ten new acceptance tests cover actual native project reads, child artifact return consumed by a parent agent, two independently addressed permission waits, selective and parent cancellation, fresh prompt identities for resumed pending reads, saved read/sibling reuse, source-drift refusal, shared request budgets, finish-time guidance, path restrictions and rejected write/shell/wrong-output actions. Existing reviewer, mailbox, anchored-read, ownership and atomic-publication tests also pass. **660 ordinary Rust tests pass**, twelve opt-in tests ignored, with both default test concurrency and `cargo test --locked --offline -- --test-threads=4`. Broader testing exposed a pre-existing pipeline test whose 30ms execution deadline could expire while starting its two supervised stages. Its test-only deadline now allows one second for startup/execution, preserves the two-stage kill/reap assertions and prints the actual diagnostic on failure. Strict all-target Clippy, formatting and locked offline build pass. The documented two-step read-agent/parent sample validates through the built CLI. No paid inference is used; real tool IO operates only on synthetic project fixtures. See the [runtime contract and limitations](64-executable-read-agents.md).


## GL-021 orchestration cleanup — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge. Human prompt types/waits now have a dedicated protocol module and internal mailbox router, with shared answer normalization. Reviewer state transitions belong to the supervisor and use explicit retained/paused outcomes rather than a guidance error marker. Existing saved frame/event formats, approvals, ownership and budgets are preserved. The guidance fixture now covers a four-task group so a paused reviewer cannot suppress eligible later batches or lose their reports. A new registry-failure regression proves all pending mailboxes close rather than hang. **650 ordinary Rust tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. Scripted and loopback providers make no paid requests. See [review findings](code-review.md#gl-021-structural-cleanup--2026-12-09) and [module responsibilities](04-architecture.md#orchestration-boundaries--2026-12-09).


## GL-021 revocable approval requester contexts — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge. Actual foreground workflow approvals bind session/branch/step/attempt to the owning lease; derived child scopes supply readable requester labels and independent lifetime guards. Four new regressions cover observer/unowned rejection, child-name uniqueness/depth and descendant/sibling expiry, owner revocation without retaining/reusing the lease, mismatched human metadata and matching replies after child expiry, plus tool/human UI labels and expired-key refusal. Existing imported human-gate acceptance now checks actual workflow origin metadata. **649 ordinary Rust tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. No paid provider request is made. Scopes expire before completion/blocking notifications and do not enable executable child tools. Existing answered-decision history remains intact; unanswered scopes are not restored. See [authority, lifecycle and integration boundaries](08-persistent-approvals.md#revocable-workflow-and-child-context--2026-12-09).


## GL-021 isolated approval reply mailboxes — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge. A shared reply broker routes addressed decisions into bounded private request mailboxes; endpoints can wait simultaneously without consuming a sibling's reply. Four new regressions cover reverse-order replies and invalid choices, the sixteen-request limit/released capacity and frontend/endpoint teardown, independent cancellation through cloned TUI endpoints, and actual frontend FIFO/dismissal/expiry behavior. The UI test cancels both the stored and an intervening queued prompt, proves a stale decision key neither starts a new session nor decides the successor, then explicitly answers the remaining request. **645 ordinary Rust tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. No provider or sandbox execution is used by these transport regressions. Tool-capable child context/ownership wiring and executable workflows remain open. See [bounds, cleanup and integration limits](08-persistent-approvals.md#concurrent-reply-mailboxes--2026-12-09).


## GL-021 request-bound approval transport — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge. Every live TUI permission, human-review and provider-retry prompt receives a fresh in-memory request UUID; typed replies must match that request and its allowed options. Separate grant confirmations have separate identities. New regressions prove an old/duplicate answer cannot settle a later command or confirm a persistent grant; an unavailable option leaves the current prompt pending. The stop regression queues a matching approval after cancellation and records no decision. The TUI acceptance test checks that the reply contains the displayed prompt's identity. Existing input-version, ownership, provider retry and imported human-gate tests use actual received prompt identities. **641 ordinary Rust tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. No paid provider request is made. Concurrent child approval routing, executable children and persisted UI-decision provenance remain separate work. See [contract and boundaries](08-persistent-approvals.md#request-bound-tui-replies--2026-12-09).


## GL-021 targeted reviewer guidance — 2026-12-09

Implemented on `feat/reviewer-guidance`, pending merge. Guidance is durably bound to an unfinished reviewer and parent attempt. Scripted live callbacks verify in-flight request/sibling isolation, pre-dispatch delivery to a queued reviewer, retained-response follow-up, and checkpoint/acknowledgement failure recovery without duplicate insertion. Idle regressions cover version-3 upgrade, FIFO/eight-message bounds, stale/missing/completed targets and no inference when queuing. The real TUI action test opens the named-recipient composer and clicks Queue guidance through normal focus/activation routing. **639 ordinary Rust tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. No paid provider request is made. Version-4 checkpoints prevent saved continuations from being run by binaries that cannot honor queued guidance. General tool-capable children remain open. See [delivery, recovery and limits](60-parallel-review-orchestration.md#targeted-reviewer-guidance--2026-12-09).


## Recovery and read-only orchestration merge — 2026-12-03

Reviewed and merged GL-018's per-file restore assessment, GL-019's interrupted coding boundaries, GL-020's observational Git checkpoints/native patch export, and the completed read-only GL-021 orchestration slices. Ownership, saved-request binding, sibling retention, per-group publication and imported human input gates retain their explicit boundaries. **637 ordinary Rust tests and six installer tests pass**, twelve opt-in Rust tests ignored; strict all-target Clippy, formatting and locked offline build pass. No paid provider request or live sandbox namespace test is needed for this merge. The ignored live/host-dependent cases are not claimed as passes. GL-021 remains open for executable/general subworkflows, child steering/tool approvals and isolated parallel editing/import policy.

The entries below record evidence at each historical implementation slice, including their then-pending merge status; the current merge status above and canonical TODO take precedence.

## GL-021 imported human decision gates — 2026-12-03

Sequential review subworkflows now allow ordinary, namespaced human gates before their final review group. Four focused regressions exercise the actual TUI approval transport: decline then fresh approval without replaying completed review groups; stale displayed-report refusal before follow-up inference; parent ownership exclusion throughout the wait; and Stop followed by a fresh prompt that cannot consume an old answer. Follow-up input manifests retain the gate's exact approval event. Human tools/commands/output declarations and chains ending without a report group are rejected. **637 ordinary tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. Documentation YAML is validated through the built CLI without provider traffic. No new approval transport or executable child authority is introduced. See [configuration and behavior](62-sequential-review-workflows.md#human-gates-inside-the-child).

## GL-021 sequential review subworkflows — 2026-12-03

`review_workflow` wrappers compile reusable review-only chains into namespaced parent steps, retaining one session/lease and the existing per-group completion barrier. Seven scripted regressions cover source/include scope, internal report flow, parent return and consecutive wrapper exports, nested sequential/parallel composition, shared accounting, unfinished-leaf continuation without replaying prior groups, child-policy drift and upstream human input-version gates. Invalid authority, hidden/forward inputs, cycles, unreachable steps, namespaces, collisions, depth and expansion overflow are rejected before inference. **633 ordinary tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. The documentation's parent/child YAML validates through the built CLI as three compiled steps, without inference or provider traffic. General executable children remain open. See [configuration, recovery and limits](62-sequential-review-workflows.md).

## GL-021 nested review-only workflow imports — 2026-12-03

Configuration-time imports expand into scoped, namespaced leaf tasks under the same parent ownership, shared budget and atomic completion barrier. Regressions cover correct child include origins, source isolation, nested retained-sibling continuation and changed-policy refusal. A stale compiled child is refused before any model dispatch. Cycles, depth/fan-out overflow, executable children, independent child inputs and private source paths are rejected. **626 ordinary tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. Tests use scripted completions without paid provider calls. General executable/multi-step subworkflows remain open. See [configuration and limits](61-nested-review-workflows.md).

## GL-021 addressed live reviewer stop — 2026-12-03

Implemented on the existing review branch, pending merge. Reviewers `[x]`/CLI stop-reviewer submits a request bound to a live parent owner, branch/step/attempt, saved checkpoint and advertised reviewer run. The parent applies a per-call cancellation token; group `[k]` remains independent. Usage/trace recording settles rather than being dropped. Completion can win; remote billing remains uncertain. Siblings and eligible later batches remain runnable, with partial groups held for explicit continuation. Queued/retained/stale/unsupported targets are refused; old intentions cannot affect a later owner/run.

The loopback regression withholds the selected HTTP response until local execution stops, delivers the sibling report, verifies accounting uncertainty and scope/duplicate guards, then retries only the stopped reviewer. A four-task fixture proves later batches remain eligible and a partial group is neither published nor marked complete. Existing whole-group cancellation, shared budgets, continuation and permission regressions remain covered. **621 ordinary tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. CLI help is checked without starting inference. No paid provider request is made. See [semantics and limits](60-parallel-review-orchestration.md#stop-one-live-reviewer--2026-12-03).

## GL-021 reviewer inspection and selected continuation — 2026-12-03

Implemented on the existing review branch, pending merge. More/B opens compact per-reviewer status with report/diagnostic readers, click/arrow selection and idle selected-reviewer retry. CLI reviewers/continue-reviewer use the same snapshot and ownership-bound identity checks. Accepted progress remains private/durable; hidden archived snapshot references publish with their continuation reference. Selected retry leaves siblings untouched, keeps partial groups Blocked without partial artifacts, and does not constrain future groups. Stale/completed selections refuse dispatch; completed groups are read-only. Existing approval layers retain keyboard priority and parent Stop stays available; no live child-specific cancellation or new approval channel is introduced.

Regressions cover selective dispatch, stale/completed refusal, archived reading after group completion, selection isolation across successive review steps, and actual Ratatui navigation/diagnostic reading without silent retargeting on a new attempt. **619 ordinary tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. CLI help is checked without starting inference. See [contract, commands and remaining boundaries](60-parallel-review-orchestration.md#reviewer-panel-and-selective-continuation--2026-12-03).

## GL-021 bounded parallel review slice — 2026-12-03

Implemented on the existing review branch, pending merge. `parallel_review` steps run 2–4 tool-free report tasks at concurrency two under the parent's existing project/session ownership. Every task receives frozen declared inputs and shares the normal per-session usage/budget ledger. Version-3 continuation frames retain accepted sibling reports and the original pre-capture workspace fingerprint; progress never rebaselines later source edits. Reports and the next recorded completion phase publish together, avoiding partial artifact batches or duplicated reports on recovery. Review reports remain model-authored advice; no child tools, approvals, source writes or verified-result claims are introduced. General/nested subworkflows, child-specific interaction and isolated editing remain open GL-021 work.

Regression coverage uses a loopback server that withholds both responses until two HTTP requests arrive and observes the held project lock. It covers cancelling active requests, shared-budget refusal/continuation, reopening with one retained report, before-retry and during-inference drift, tool-shaped output remaining text, configuration restrictions and publication/completion fault injection. **616 ordinary tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. A disposable standalone parallel-review workflow also validates through the built CLI. No paid provider request or host configuration change is used. See [configuration, ownership contract and remaining scope](60-parallel-review-orchestration.md).

## GL-020 Git observations and native patch export — 2026-11-28

Implemented on the existing GL-018/019 review branch, pending merge. Explicit idle checkpoints record bounded Git HEAD/ref/index identity and the existing hash-only workspace manifest; no Git executable/configuration is used. CLI checkpoint/list/show and checkpoint-relative native patch export are available; More exposes `[K] Record checkpoint` and `[J] Export native patch` (all native history). Exports use continuous branch-visible native text records, refuse unsafe/binary content, gaps, omitted baselines and configured budget overflow, and publish exclusively to a new private export file. They never stage/apply, overwrite source, or expand native restore coverage. Project-root Git directories are supported; gitfiles/external worktree metadata remain explicitly unsupported.

Regressions apply patches with real Git in disposable directories (creation/deletion/empty/quoted/EOF cases), preserve staged index bytes and manual worktree contents even with invalid Git config, verify HEAD/packed-ref/symlink handling, refuse invalid baselines/foreign identities/budgets/unsafe content, and exercise both TUI actions. **609 ordinary tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. CLI help and TUI exposure are checked. See [commands, guarantees and limits](59-git-checkpoints-and-native-patches.md).

## GL-019 interrupted coding continuation — 2026-11-28

Implemented on the existing GL-018 review branch, pending merge. Confirmed coding boundaries now retain completed tool outcomes and completed-but-unexecuted responses when Stop arrives. Retained responses are consumed before executing their actions; the next request uses updated context. Version-2 response checkpoints prevent older binaries from applying obsolete replay semantics; ordinary version-1 saved requests remain compatible. The existing request validation, input/permission gates, uncertain-write/cleanup quarantine and owner-bound FIFO guidance inbox remain authoritative. The workflow control now reads `[t] Continue saved work`.

Mocked regressions reopen an engine after cancelling an unanswered write approval (no tool replay or invented decision), reopen after response completion before artifact action (one action, updated next-request context), and refuse a resumable boundary with unconfirmed cleanup. **601 ordinary tests pass**, twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. No paid requests are used. See [semantics and queue/restart limits](38-provider-continuations.md#stop-at-coding-boundaries-gl-019).

## GL-018 restore assessment — 2026-11-28

Assessment complete on `fix/restore-failure-review`, pending merge. Current evidence supports guarded native per-file restore rather than full-workspace capture or atomic multi-file compensation. Previews now state the partial-application boundary; failure text clarifies that a filesystem operation can publish before returning an error, so changed-file counts cover confirmed mutations. The existing TUI injection now checks a three-file restore stops after the second journal failure, leaving the third file untouched. A new final-completion-publication failure test verifies applied/journaled files remain restored without publishing a fork. See the [assessment and reopen criteria](58-restore-failure-assessment.md).

**598 ordinary tests pass**, twelve opt-in tests ignored; the restore-filtered suite passes 22 tests. Strict all-target Clippy and formatting pass. No new storage, migration, automatic rollback, provider request or broader restore authority was introduced.

## Sandbox stack closure review — 2026-11-28

Merged the reviewed GL-027/033/034/035/036 sandbox stack into `master` on 2026-11-28 by fast-forward, preserving the exact tested code. The final review records the supplied user-host direct-fetch v4 smoke: **3/3 cases, nine samples**, all cleanup confirmed; reviewed public pins match and the sanitized summary omits personal paths/diagnostics. This completes GL-035's functional scope. UI/non-verification profiling remains GL-025; supported exclusive process-tree memory/write accounting remains GL-023, with explicit rationale and acceptance details in the [closure review](57-sandbox-validation-review.md#closure-review-and-scope-revision--2026-11-28) and TODO. Historical cloud DNS/native-runtime failures and older matrix revisions remain unchanged.

Final checks: **597 ordinary tests pass, twelve opt-in tests ignored**; strict all-target Clippy, formatting and locked offline build pass. Both selected live Bubblewrap integrations pass: synthetic Git/formatter cannot change live source; staged dependency files stay read-only and every check gets a fresh disposable venv. No provider calls or host-security changes were used. The first parallel suite exposed a test fixture's implicit lock-release assumption; the fixture now explicitly unlocks, and the complete parallel suite passes. Production quarantine rules are unchanged. The final review also removes one duplicate edit-overflow assignment and makes non-passing benchmark diagnostics reference the actual report rather than a hard-coded backlog status.

## Python 3.14 fixture portability — 2026-11-28

Fixed the CPython 3.13-specific PyYAML pin exposed by the user's Python 3.14.10 run. v4 builds a pure-Python wheel from pinned source/build tools offline, checks no C extension is used, and keeps all artifact limits unchanged. The focused Python 3.13 smoke passes all three cases (nine observations); a separately staged exact Python **3.14.10** regression passes the complete hook case with unchanged source and confirmed cleanup. Ordinary tests pass **595** (twelve opt-in tests ignored); strict Clippy, formatting and offline build pass. User-reported v3 downloads are transport successes, but that hook run was blocked by ABI incompatibility. See [evidence and scope](56-sandbox-validation.md#python-minor-portability-fix--fixture-v4-2026-11-28). No raw user host report is published; user-host v4 rerun remains pending.

## GL-035 shell-observation and acceptance review — 2026-11-28

Implemented on the existing review branch, pending merge. Shell startup/privacy/stop observations are retained instead of discarded; incomplete cleanup preserves the test link. The native 504-sample run has **12 passed / 2 unavailable system-runtime cases**, all cleanup confirmed, overall incomplete. Prior provisioned runtime successes remain separate evidence. The suite passes **594 tests** (eleven live/network/profiling tests ignored), strict all-target Clippy, formatting and offline build. The new explicitly selected 7 KiB broker probe **fails at direct DNS**, while the ordinary proxy-aware client verifies the same bytes. Actual cgroup mounts are read-write outside the wrapper but not task-user-writable/delegated. See [review, exact reports and closure conditions](57-sandbox-validation-review.md). GL-035 stays open.

## Focused npm/Python-hook dependency projects (GL-035) — 2026-11-28

Implemented on the existing review branch, pending merge. A locked npm transitive graph and a real pre-commit Python hook environment now have focused provision/install/run fixtures, including a specific offline dependency miss and an actual rewrite rejection followed by source restoration. The focused matrix passes **3/3 cases, 108 samples**, all cleanup confirmed and footprint observations complete. The suite passes **594 tests** (ten live/profiling tests ignored), strict all-target Clippy, formatting and offline build. Artifact digests, mirror provenance, exact hook versions and scope are in the [full report/guide](56-sandbox-validation.md#recorded-dependency-project-results--2026-11-28). The historical 14-case baseline was not repeated. Direct broker networking, live GitHub cloning and original Git state are not claimed by these externally provisioned local-mirror results. GL-035 remains open.

## End-of-command private-cache footprint (GL-035) — 2026-11-26

Implemented on the existing review branch, pending merge. Optional bounded, anchored metadata observations report unique regular-file logical/allocation totals while skipping links and special files. Incomplete scans claim no total and never change check outcomes; observation precedes the final live-source recheck. The full provisioned matrix passes **14/14 cases, 504 samples**, with all cleanup confirmed and every attempted footprint available. The suite passes **593 tests** (ten live/profiling tests ignored), strict all-target Clippy, formatting and offline build. Explicit live persistence and over-budget/nonfatal-check regressions pass. See [scope and full report](56-sandbox-validation.md#recorded-cache-footprint-results--2026-11-26). This measures end-of-command cache files before disposal, not bytes written or permanent project storage. GL-035 remains open.

## Observed output and child-resource measurements (GL-035) — 2026-11-26

Implemented on the existing review branch, pending merge. Receipts/`check-show` and benchmark observations now retain observed stdout/stderr latency and per-stage Linux reaped-child CPU, largest-child RSS and block-operation counters after confirmed cleanup. Missing/silent observations remain null; error outcomes and cleanup quarantine are preserved. The full provisioned matrix passes **14/14 cases, 504 samples**, all cleanup confirmed. The suite passes **589 tests** (nine live/profiling tests ignored), strict all-target Clippy, formatting and offline build; the live failed-setup/failed-check resource persistence test also passes explicitly. See [exact scope, report and limitations](56-sandbox-validation.md#recorded-outputresource-results--2026-11-26). Whole-tree peak memory, cache footprint, byte-I/O, broader fixtures and direct fetching remain open; no quotas or model requests were introduced.

## Verification phase timings (GL-035) — 2026-11-26

Implemented on the existing review branch, pending merge. Receipts and `check-show` retain reached monotonic phase durations; benchmark samples/summaries include per-phase coverage and p50/p95. Legacy receipts remain unmeasured. The full provisioned matrix passes **14/14 cases, 504 samples**, all cleanup confirmed. Direct DNS-failure probes record attempted preparation without inventing check execution. The suite passes **587 tests** (nine live/profiling tests ignored); the new live failed-setup/failed-check persistence regression also passes explicitly. Strict all-target Clippy, formatting and offline build pass. See [reports and timing scope](56-sandbox-validation.md#phase-measurement-results--2026-11-26). Remaining GL-035 gaps stay open.

## Provisioned Node/pre-commit fixtures (GL-035) — 2026-11-26

Implemented on the existing review branch, pending merge. Opt-in fixed public pins and explicitly supplied external artifacts exercise real verification staging and fresh offline Node/pre-commit setup without host installation. The full provisioned matrix passes **14/14 cases, 504 samples**, with all cleanup confirmed. Direct broker fetching remains separately **incomplete**: this cloud network's supervised DNS resolver fails for the public endpoints; proxy-based task downloads are not counted as broker success. The suite passes **587 tests**, with eight live/profiling tests ignored; strict all-target Clippy, formatting and offline build pass. GL-035 remains open for direct public fetching, broader dependency coverage and missing measurements. See [complete reports, pins and scope](56-sandbox-validation.md#recorded-provisioned-runtime-results--2026-11-26).

## Runtime aliases and preflight diagnostics (GL-036) — 2026-11-26

Implemented on the existing review branch, pending merge. The suite passes **585 tests**, with eight live/profiling tests ignored. Strict all-target Clippy and formatting pass. An explicitly run live preflight test confirms both missing requirements are reported before approval or check execution. The post-fix full 504-sample matrix passes 12/14 cases, including Rust linking, with all cleanup confirmed; Node/pre-commit remain blocked and GL-035 stays open. Fixed compiler aliases preserve GCC layout and add no new host runtime/configuration exposure. See [complete results and scope](56-sandbox-validation.md#gl-036-follow-up--2026-11-26).

## Synthetic sandbox validation (GL-035) — 2026-11-26

Implemented on the review branch, pending merge. The full suite passes **583 tests**, with seven live/profiling tests ignored; strict all-target Clippy passes. The new runner also completed a real 504-sample synthetic matrix outside the tool filesystem wrapper: 11 of 14 cases passed, Rust failed on the hidden `cc` target, and Node/pre-commit were unavailable. All sample cleanup was confirmed. The wrapped probe still correctly reports UID-map denial. No provider calls, public downloads or host settings changes were used. See [commands, complete reports, timings and limits](56-sandbox-validation.md). GL-035 remains open; runtime discovery/diagnostics are tracked as GL-036.

## Pinned dependency preparation (GL-034) — 2026-11-26

Implemented on `docs/sandbox-verification-plan`, pending merge. The full parallel suite passes **578 Rust tests** in 8.91 seconds, with six live-environment/profiling tests ignored. Strict all-target Clippy, formatting, offline build and six installer tests pass. No public artifact downloads, paid provider calls or host namespace changes were used.

Ten added passing regressions cover closed URL/manifest rules, private/reserved/transition IP rejection, shared HTTP transport redirect refusal, streamed/advertised size caps, digest failure, exact bounded HTTP error bodies, cancelled preparation, explicit authorization, pinned cache reuse/provenance, corruption and recipe drift, private staging after cache mutation, owned/prevalidated cache clearing, independent fetch/install/check process grants, replay fingerprint preservation, unchanged legacy recipe hashes/receipts and production supervisor rejection of arbitrary host programs/resolver databases. The added live readonly-dependency/fresh-Python-venv test is ignored on this host and remains part of GL-035.

A production CLI smoke check with explicitly seeded fixture bytes completed `check-prepare` through verified cache reuse in 0.015 seconds, published its exact manifest, returned unavailable for `check` on this UID-map-blocked host, refused cache clearing without `--yes`, and cleared the cache with confirmation. Source stayed unchanged and no dependency download attempts were recorded. This is not a real public TLS/DNS fetch or successful live sandbox-installation benchmark.

A full run exposed an older approval test race: it set the shared stop flag before the approval answer, so the prompt driver could correctly stop without approving. The test now waits for recorded implementation context before cancelling. Product stop/approval behavior was not relaxed. See [runtime boundary and operator guide](55-pinned-check-dependencies.md).

## Isolated offline verification (GL-027) — 2026-11-23

Implemented on `docs/sandbox-verification-plan`, pending merge. Full parallel validation passes **568 Rust tests** in 8.22 seconds, with five live-environment/profiling tests ignored. Strict all-target Clippy, formatting, offline build and six installer tests pass. No paid provider calls or host namespace configuration changes were used.

Fifteen added passing regressions cover private/generated input filtering, symlink/size/cancellation refusal, executable flags, generated edits versus check status, selected journal imports and repeated selections, full-input/manual drift, branch scope, unsupported binary/deletion/mode changes, edit-retention overflow, copy/cache retention during quarantine, independent recipe-scoped approval, historical fingerprint binding and changed-recipe refusal, CLI failure/no-provider dispatch, cleanup propagation through any-of verification/cache, and host-generated diffs staying out of final-report selection. The added successful synthetic-Git/formatter live integration is ignored on this host.

A production CLI smoke check against a temporary project/seeded session also returned exit 1 for unavailable preflight in 0.054 seconds; `check-show` read its exact evidence, `check-import --yes` refused it, and live source stayed unchanged.

The real profile test on this cloud host reports exact Bubblewrap startup denial before authorization or source capture; it does not run the configured check or modify live source. Successful namespace isolation, synthetic Git/pre-commit/venv execution and cold/warm timing still require a suitable host (GL-035). Separate dependency provisioning is GL-034; CPU/PID/disk quotas remain GL-023. See [runtime behavior and controls](54-isolated-verification.md).

## Sandbox lifecycle foundation (GL-033) — 2026-11-23

Implemented on `docs/sandbox-verification-plan`, pending merge. The full parallel Rust suite passes **553 tests** in 8.70 seconds, with four existing live-integration/profiling tests ignored and no manual helper termination during this final run. Strict all-target Clippy, formatting, offline build and all six installer tests pass. No paid provider requests or host namespace configuration changes were used.

Seven added regressions cover session-escaped pipe holders after startup failure, future-drop cleanup without killing unrelated children, parent-process exit without Rust destructors, bounded cleanup with a paused supervisor, unused-command records, locked/unconfirmed job evidence and project-owner release/recovery quarantine. Existing output-cap, cancellation, partial-launch, per-stage exit and successful-head tests now run through the dedicated supervisor as well.

The production binary's `sandbox-check` on a fresh temporary project fails closed in 0.027 seconds with the actual `bwrap: setting up uid map: Read-only file system` diagnostic. Its job record confirms cleanup completed. This validates the host's startup-denial/cleanup path, **not successful namespace isolation**. Live successful isolation tests remain ignored here and must run on a suitable Linux host. Writable verification workspaces/capability feedback (GL-027) and resource quotas (GL-023) remain open. See [sandbox lifecycle](10-shell-sandbox.md#process-lifecycle-and-cleanup).

## Reviewed feature stack merged — 2026-11-23

The pending summary/inspection/supervised-review stack and its review fix are merged into `master`. Review covered role/budget dispatch and retry boundaries, session grant scope, immutable artifact publication and provenance, branch-visible journal/evidence readers, restart/restore guards, and structured inspection classification/execution. One edge case was fixed: an artifact version or comment can commit before project-ownership cleanup fails, so the UI now avoids falsely claiming that nothing was saved and retains the recovery draft. A deterministic injected-cleanup regression covers both versions and comments.

Final validation: 546 Rust tests pass in a full serial run (20.66 seconds), with four existing integration/profiling tests ignored. Strict all-target Clippy, formatting, offline build and six installer tests pass. No paid provider calls were used. Merge was conflict-free and preserves the reviewed source tree. Earlier per-feature entries below retain their original branch/status descriptions as historical records.

Known deferred limitations remain explicit: GL-027 sandbox practicality and GL-033 startup-helper/process-tree cleanup. This cloud host cannot establish successful live Bubblewrap namespace isolation; passing scripted/lifecycle tests is not that proof. Existing restoration partial-failure and estimate-based token/cost limits remain as documented.

## Model roles and session budgets (GL-017) — 2026-11-23

Implemented on `feat/optional-summaries`, pending merge. A full serial run passes 545 Rust tests in 21.21 seconds (four existing integration/profiling tests ignored), alongside strict all-target Clippy, formatting, offline build and six installer tests. Twelve new tests cover workflow/verification/manager/summary role precedence, first-request token/unpriced-cost denial without phantom dispatches, retry and side-purpose budget sharing, independent-connection reservation contention, cross-branch accounting, cached-input subset semantics, maximum context-rate reservations, unknown/foreign-currency/tier cost handling, old ledger JSON, empty/invalid/default configuration, exact saved-message continuation after budget-only changes and TUI budget blockers/status. Scripted providers make no paid calls. See [model roles and session budgets](52-model-roles-and-session-budgets.md).

The parallel run reached the known GL-033 Bubblewrap helper stall in the unrelated project-inspection test. Terminating only its orphaned test helper allowed all 545 tests to finish in 188.62 seconds; that intervention is not evidence of automatic sandbox cleanup. The subsequent full serial run needed no intervention. GL-033 remains deferred; no sandbox bypass was added.

## Optional grouped native edit review (GL-016) — 2026-11-23

Implemented on `feat/optional-summaries`, pending merge. The full suite passes 533 Rust tests (four existing integration/profiling tests ignored), strict all-target Clippy, formatting, offline build and six installer tests. Seven new tests cover multi-file attempt/step grouping and retry separation, discontinuous-chain per-write fallback, rerun/restore/unattributed provenance, fork/source-branch and session isolation, frozen read-only snapshots, missing/empty/over-budget evidence, real TUI keys and narrow/normal rendering, full selected-group export, cached idle refresh, explicit reopening, scope-change closure and permission precedence. A lookup index is added on existing attempt columns; no new journal/staging schema or body snapshots are introduced. No paid provider calls were used. See [grouped native edit review](51-grouped-native-edit-review.md).

The earlier full default-parallel run passed 533 tests in 8.40 seconds. A final run stalled in the existing project-inspection test: a pre-namespace Bubblewrap helper survived failed UID-map setup with stdio still open. After explicitly terminating only that owned test helper, the run completed with 533 passes in 118.83 seconds. This was manual test cleanup, not proof of automatic containment. GL-033 tracks the deferred process-tree/capture-drain defect; no runtime sandbox bypass or cleanup workaround was added to this feature.

## Diff hunks and verification evidence (GL-015) — 2026-11-23

Implemented on `feat/optional-summaries`, pending merge. The full suite passes 526 Rust tests (four existing integration/profiling tests ignored), strict all-target Clippy, formatting, offline build and six installer tests. Seven new tests cover exact UTF-8 hunk ranges, real Previous/Next/full-file actions and narrow/normal rendering, selected/full export scope and file-cycle reset, private TUI export without history changes, historical artifact bodies and correlated tool requests, branch/session isolation, stale selection, missing blobs, event/reference/JSON-escaping limits, empty/legacy histories and symlink export-directory refusal. The CLI help exposes `verification-evidence SESSION`. No provider calls or fresh verification commands were used. See [diff hunks and evidence](50-diff-hunks-and-verification-evidence.md).

## Artifact comments and user revisions (GL-014) — 2026-11-23

Implemented on `feat/optional-summaries`, pending merge. The full suite passes 519 Rust tests (four existing integration/profiling tests ignored), strict all-target Clippy, formatting, offline build and six installer tests. Seven new tests cover original preservation and user/source attribution, version/branch-scoped comments, stale/latest and active-owner rejection, no-op/size bounds, rollback of failed attribution publication, real TUI shortcut/actions with an external-editor fixture, symlink/failed-editor rejection and recoverable conflict drafts. No paid provider calls were used. See [artifact review](49-artifact-review.md).

Initial suite attempts stalled in the existing project-inspection policy test; the isolated test and a subsequent full default-parallel suite passed. No sandbox fallback or production change was made to bypass that test. The previously recorded host restriction on live Bubblewrap integration remains.

## Session-scoped saved permissions (GL-013) — 2026-11-23

Implemented on `feat/optional-summaries`, pending merge. The full suite passes 512 Rust tests (four existing integration/profiling tests ignored). Strict all-target Clippy, formatting, offline build and six installer tests pass. New and extended checks cover same-session reload, session/project separation, exact shell matching, configured deny precedence, confirmed/cancelled session grants, disconnected confirmation saving nothing, and session rows in 80×24/120×36 permission popups. Session grants reuse anchored reads, scope locks and atomic saves; they do not change sandbox authority. No paid provider calls were used. See [saved approvals](08-persistent-approvals.md).

## Safe read-only pipelines (GL-032) — 2026-11-23

Implemented on `feat/optional-summaries`, pending merge. The full suite passes 510 Rust tests, with four integration/profiling tests ignored. Strict all-target Clippy, formatting, offline build and six installer tests pass. New coverage checks complete-plan classification, stdin-only roles, malformed/unsafe whole-command fallback, stable shared snapshots, per-stage statuses, finite head draining without guessing from exit 141, bounded stdout/combined stderr, cancellation/deadline cleanup, partial launch and early namespace failures. Direct trusted commands are test fixtures only; production always uses Bubblewrap.

The explicitly attempted live pipeline integration fails at `bwrap: setting up uid map: Read-only file system`. This host cannot establish live namespace isolation; no host fallback was added or used. Live acceptance remains required on a suitable Linux host. No paid provider calls were made. See the [runtime guide](48-safe-inspection-pipelines.md).

## Project inspection permissions (GL-012) — 2026-11-22

Implemented on the existing `feat/optional-summaries` branch, pending merge. The normal suite passes 500 Rust tests, with three integration/profiling tests ignored. Strict all-target Clippy, formatting, offline build and six installer tests pass. New checks cover argv/option classification and injection rejection, path/private/symlink scope, filtered snapshot stability and limits, literal coreutils argv semantics, fixed-executable sandbox construction, output bounds, policy opt-out/deny, exact grants, explicit reruns and early cancellation. Test-only direct coreutils execution checks argv semantics; production never has an unsandboxed fallback.

The explicitly attempted new Bubblewrap integration fails before executing the inspection command: `bwrap: setting up uid map: Read-only file system`. This cloud host cannot validate live namespace isolation, consistent with the previously deferred sandbox limitation. The failure remains closed; it was not bypassed or converted into a passing result. No paid provider calls were used. See [policy and host reproduction](46-project-inspection-permissions.md).

## File-body snapshot evaluation (GL-011) — 2026-11-22

This increment changes documentation/backlog decisions only. Eight existing workspace-audit tests and six restore tests pass, including external-change classification, journal-chain gaps, branch/retry cutoffs and refusal to overwrite manual drift. A three-run read-only workspace benchmark recorded 443 included files, 26,608,001 bytes hashed and a 57,075-byte manifest, with median scan time 0.511585 seconds. The raw aggregate measurements and their limits are retained in the [snapshot evaluation](45-file-body-snapshot-evaluation.md). No new file bodies, schema/configuration changes or provider requests were introduced. Broader recovery remains unimplemented; the completed item is the evaluation and policy decision.

## Historical restart controls (GL-010) — 2026-11-22

GL-010 is implemented alongside GL-009 on `feat/optional-summaries`, not merged. Validation passes 490 Rust tests (two existing integration/profiling tests ignored), strict all-target Clippy, formatting, offline build and six installer tests. Checks cover every visible retry checkpoint, unchanged canonical manager targets, inherited fork cutoffs, selecting and restoring a second run, preservation of a manually created file, branch hash comparisons, missing scans and cross-session rejection.

A CLI smoke test verifies `restart-points` emits the existing fork command's exact `--event` flag, lists inherited and current runs, then compares recorded branch scans after a manual file addition. Comparison leaves the selected branch/status and manual file unchanged. Its local fixture provider is shut down before restart/comparison inspection; those operations make no inference requests.

## Optional summaries (GL-009) — 2026-11-22

`feat/optional-summaries` adds explicitly requested background TUI/CLI summaries; it is not merged. Validation passes 488 Rust tests (two existing integration/profiling tests ignored), strict all-target Clippy, formatting, offline build and six installer tests. New checks cover live-owner coexistence, pending-approval preservation, model selection and central accounting, strict output/citation validation, stale startup and branch visibility, and preservation of an existing coding checkpoint even when using the same Engine. Background dispatch/failure attention cannot replace the actual workflow's provider diagnostic.

A CLI/local HTTP smoke test generates one summary on the selected summarizer model, checks its captured source references and ledger purpose, then shuts down the fake provider and reopens the saved summary offline. The workflow's status, branch and step remain unchanged. Tests use scripted/local providers and no paid inference. Activity-title versus summary comparisons document request/latency/evidence differences; they do not claim measured real-model quality or cost improvements.

## Coordination merge validation — 2026-11-22

Final review of the GL-008/GL-028/GL-029/GL-030 stack against remote `master` found no additional blockers in the reviewed ownership, routing, persistence and recovery paths. The feature branch had no divergence from `master`. Merge validation passes 483 Rust tests (two existing integration/profiling tests ignored), six installer tests, strict all-target Clippy, formatting and offline build. Both native terminal scenarios pass: exact original guidance delivery and cross-client project exclusion through a provider retry. Tests use local/scripted providers, with no paid requests.

The stack is merged into `master`; TODO and current runtime status headers reflect this. Earlier sections retain the historical pre-merge evidence and its limits. Filesystem/SQLite publication remains explicitly non-atomic across their boundary, saved manager retries require explicit route acceptance, and sandbox integration remains deferred as documented.

## Pre-merge branch review — 2026-11-22

Reviewed `feat/project-execution-coordination` through `cd9e421` against the current remote `master` (`dfc666d`): six commits ahead, no divergence. The review focused on project/session lock order, observation/startup contention, claim/cleanup transactions, manager snapshot and branch revalidation, linked original-message preservation, live inbox withdrawal/inclusion boundaries, saved-request retries, guarded restore/fork publication and TUI draft/approval isolation. No additional blocking code issue was found in those paths; this is not an exhaustive security audit.

Fresh validation passes 483 Rust tests, with the existing Bubblewrap integration and manual profiling tests ignored, strict all-target Clippy, formatting, offline build and six installer tests. Native terminal checks use local fake HTTP providers, covering explicit guidance delivery and cross-client exclusion through provider retry; no paid provider requests or new sandbox validation are involved.

GL-008, GL-028, GL-029 and GL-030 are implemented on this branch, pending merge. At the time of this pre-merge review, the earlier entries below described the evidence and limitations at each historical slice; they do not override the current runtime documentation. Filesystem restore and SQLite fork publication remain separate operations: a publication failure after restoration is reported explicitly and starts no worker. Exact saved manager retries remain read-only, and older binaries/external editors do not participate in the new coordination protocol.

## GL-008 initial idle-delivery slice (historical) — 2026-11-22

The existing `feat/project-execution-coordination` branch now also contains explicit idle manager delivery, retaining one pending branch. The suite passes 467 Rust tests (two existing integration/profiling tests ignored), strict all-target Clippy, formatting, offline build and six installer tests. Tests use scripted/local providers and no paid API calls.

New coverage checks exact whitespace/Unicode originals in only the target step; separate FIFO IDs for identical text; stale branch/workflow/artifact rejection; withdrawal; no permission/input-gate bypass; non-executing restart proposals; unresolved/unreachable guidance; atomic attempt binding and prepared-envelope inclusion; saved retries without duplication; withdrawal preventing a saved request from replaying the instruction; and Help-safe TUI controls.

A native PTY/local HTTP scenario asks from the CLI, verifies that asking queued nothing, selects the manager proposal in the TUI and uses **g** to start the blocked current target. Its persisted coding envelope contains the exact original once; the initial attempt did not contain it. Reaccepting via CLI starts nothing. Three central dispatch records account for initial coding, manager inference and routed coding. At this initial slice, confirmed restart binding and live delivery were not yet implemented; the current branch validation above supersedes that limitation.

## GL-028 / GL-029 — 2026-11-22

`feat/project-execution-coordination` implements the project lease and fixes the refresh-generation race; this validation does not merge the branch. The suite passes 454 Rust tests with the existing Bubblewrap integration and manual profiler ignored. Strict all-target Clippy, formatting, offline build and six installer tests pass. The original engine-backed diagnostic acceptance test also passed 20 consecutive runs with its assertion unchanged; a deterministic cache-generation regression covers the previously missing blocker.

New tests cover competing stores/threads/processes, independent projects, no loser instruction/status/usage changes, crash and maintenance-unwind recovery, legacy live/multiple owners, atomic claim/cleanup failure, retained drafts/goals and Help-safe owner navigation. Existing continuation, manager, native-intent and restore checks remain enabled.

A native PTY/local HTTP scenario holds a TUI at an HTTP 429 decision, rejects a competing CLI start with zero extra provider calls, retains its goal as a Ready session, and lets a second TUI browse that session and open the owner. The same token remains held through the paused request and explicit retry; earlier tools are not repeated, the original attempt is retained, and cleanup removes the project row. These fixtures use a fake local key and make no paid provider requests. Sandbox isolation was not reconfigured or revalidated on a different host.

## Merge validation — 2026-11-22

The GL-003/GL-005 implementation and GL-007 design stack is merged into `master`. Formatting, strict all-target Clippy, offline build and six installer tests pass. The first Rust suite run passed 436 tests and failed one diagnostic-presence assertion in the engine-backed workflow UI test; that test passed in isolation and the subsequent complete suite passed 437 tests (two ignored). GL-029 records the intermittent failure for investigation; no runtime change or assertion weakening was made to obtain the rerun.

## Current follow-up — 2026-11-21

`perf/bounded-reads-and-refresh` implements GL-005 on top of the unmerged GL-003 descriptor-access branch. Local validation passes 437 Rust tests, six installer tests, formatting, an offline build and all-target Clippy with warnings denied. Two default-suite tests are ignored: the environment-dependent Bubblewrap integration and the manual refresh/diff profiler. The profiler was run explicitly and passed; its fixture and timings are in [resource budgets](40-resource-budgets.md).

New regressions exercise source/include byte caps, unchanged row/body reuse, external commits and rollback isolation, sparse oversized artifact metadata, aggregate/count export limits, over-limit trace refusal and labelled history previews with one exact selected body. A native PTY/local HTTP fixture still passes HTTP 429, Escape-without-decision and exact-request retry, with one tool execution, one attempt/branch and three accounted dispatches. These checks make no paid provider requests. No merge is part of this validation.

## Earlier review — 2026-11-19

The P0/P1 feature and UI work is on `feat/install-and-project-layout`; this review does not merge or publish it. The reviewed implementation passed 379 Rust tests with one existing environment-dependent Bubblewrap test ignored, six installer tests, an offline build, and all-target Clippy with warnings treated as errors. The suite also checks running-output column proportions, one-line step/event rows, mouse-to-output selection, narrow/expanded layouts and stream isolation across sessions. It checks credential-source precedence, masking and frozen worker credentials (including actual HTTP Authorization after an environment change), plus OpenAI-compatible HTTP request shape, safe detail-wrapped provider rejection reasons and legacy failure compatibility, plus concurrent project/global grant writers, statement/commit rollback during session/branch publication, keyboard/button parity and decision-layer ownership. It includes project-boundary and private-include regressions, corrupt-ancestry rejection, closed-input authorization handling and bounded native-write/restore snapshots. This is local evidence, not a GitHub CI or live-model quality claim.

Local HTTP/CLI fixtures exercised malformed-action repair, native source discovery with shell denied, nested artifact fences, refusal to execute ambiguous replies and exact prepared-message trace exports. A provider wire audit exercised nine sequential model POSTs with one request in flight, plus exact physical request/usage counts for unknown, explicit retryable and capacity 429 responses. Native PTY fixtures exercised permission popup dismissal/reopen and HTTP 429 retry without repeating an earlier tool, changing attempt/branch or losing usage records. Earlier incremental test counts and the completed pre-merge handoff are consolidated here; their original records remain in Git.

## Repeatable automated checks

```bash
cargo fmt --all -- --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked
python tests/test_install.py
cargo run --locked -- validate fix-bug
cargo run --locked -- validate add-feature
cargo run --locked -- validate optimize-performance
```

Use `--offline` as well when dependencies are already available. Rust tests use scripted/local providers; installer tests use local Git repositories and controlled builds. No real provider key is required for these automated checks. Rust sources use standard rustfmt; run `cargo fmt --all -- --check` alongside tests and Clippy.

## Scope and failure coverage

- Native read paths: valid project files/directories, absolute/parent traversal rejection, symlink escapes, private paths, scan bounds and oversized reads.
- Action envelopes: one explicit mapping, bounded corrections, missing required fields, nested literal fences and multiple-action rejection before dispatch.
- Permissions: explicit decisions, scope confirmation, inert Enter/repeats, Esc dismissal without an answer, stale clicks and worker-loss expiry.
- Recovery: session ownership, interrupted native writes, manual drift, partial restores and branch cutoffs.
- Evidence: pinned artifact approvals/versions, model claims versus verification, accounting provenance, unknown billing and exact request dumps.
- TUI: TestBackend layouts, literal Unicode input, drafts/focus, bounded readers, contextual actions and supported/tiny terminal states.

## Environment-dependent and manual checks

Install Bubblewrap with enabled unprivileged user namespaces, then run `greenlight --root PROJECT sandbox-check`. Identify the ignored integration test with `cargo test -- --list --ignored` and run it explicitly on a suitable host; default-suite success does not establish shell isolation on every machine. Shell execution must fail when isolation is unavailable, retain a read-only project/no network/private HOME, and expose no inherited API keys.

Use [the smoke-test guide](17-smoke-test.md) with a disposable project to assess actual terminal behavior and model/provider compatibility. Paid/live-provider runs require the user's chosen credentials and are separate from fixture verification. A successful model-authored report, workflow completion or restore never proves that the full project was validated or rewound.
