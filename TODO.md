# Remaining work

Updated 2026-12-12. This is the canonical open backlog; completed work is recorded in Git, the [decision log](docs/16-decision-log.md) and [runtime documentation](docs/README.md). IDs remain stable when priorities change. New findings use new IDs, rather than renumbering existing references.

P0/P1 feature work, installer, TUI redesign and recovery improvements merged into master on 2026-11-19. This does not mean no defects remain. Implement one feature at a time, preserve audit evidence and distinguish model claims from recorded verification.

## Next: local-model protocol reliability

- [ ] **GL-022** — Provider flexibility, context compaction, bounded code retrieval/indexing and opt-in MCP tool integrations. First bounded slice: local Ollama OpenAI transport with explicit keyless authentication, optional reasoning effort and a prepared manual test project implemented on `feat/ollama-local-test-kit`, pending merge. Broader provider selection/compaction/retrieval/MCP remain open.
  - **Local-model protocol compatibility:** [review of the supplied qwen3.5:9b trace](docs/68-local-model-protocol-review.md).
    - [x] Child-scoped repair diagnostics implemented on `feat/ollama-local-test-kit`, unmerged (2026-12-12). Model-facing tool/action names and syntax examples follow the active read-only, private-writer or tool-free profile. Original parser errors and rejected output remain recorded; parsing/permissions are unchanged.
    - [ ] Make the current nested stage and one canonical model-facing output name explicit, keeping export mappings/provenance separate.
    - [ ] Evaluate a simpler structured report/completion contract and compare model/protocol combinations on a fixed task. Preserve strict rejection and exact failed-output/error evidence; repeated malformed output is not a tool outage and must not be executed partially.

**Next bounded coding slice:** make the current nested stage/output contract explicit; scoped child diagnostics are complete. Keep the broader provider/compaction/retrieval/MCP work separate; do not replace strict validation with partial action execution.

## Before further UI experiments

- [ ] **GL-038** — Establish and verify a clean frontend/backend application boundary. [Audit, contract and acceptance](docs/69-chat-first-ui-boundary.md). The engine is already shared with CLI, but TUI code still queries SQLite directly and shared projections contain presentation formatting. Move authoritative queries/policy behind a small reusable backend query/command adapter, keep focus/drafts/layout in presentation, and inject deterministic fixture/fake adapters into UI tests. Preserve backend ownership/permission/attempt/request validation. No second scheduler, duplicated policy engine or mandatory HTTP/framework rewrite. **Prerequisite for GL-039 and large UI experiments.**
- [ ] **GL-039** — Main-agent chat as the primary interface, with actionable notifications as the other routine interaction path. [Product direction](docs/69-chat-first-ui-boundary.md#product-direction--gl-039). Reuse the existing manager/coordinator; present restrictions as clear requests, documents, outcomes and optional graphs. Reports/diffs/technical activity remain accessible on demand, without requiring normal users to operate pipeline internals. Preserve explicit scoped decisions and literal replies. **Direction recorded; exact interaction design remains open. Implement after GL-038.**

## Accepted for now: ready for review/merge

- [x] **GL-037** — Child interaction and workflow UI pass accepted as good enough for now by the user on 2026-12-12. Implemented on `feat/ollama-local-test-kit`, **not merged**. Includes Inbox, named agents and grouped activity/cards, readable questions/replies, direct chats, consistent banners/tab/focus state, copying/export and exact conversation details. [Design/delivery record](docs/67-child-workspace-ux-plan.md). Future chat-first work and the architectural boundary are tracked separately as GL-039/GL-038 rather than keeping this UI pass indefinitely open. Merge remains a separate action.

## Supervised workflows and review

No open items in this section; completed supervised-workflow features are merged into `master`.

## Sandbox verification follow-up

Functional sandbox validation is merged into `master` (2026-11-28). Remaining resource-accounting work belongs to GL-023; interactive/end-to-end performance profiling belongs to GL-025. See the explicit scope review below and [acceptance review](docs/57-sandbox-validation-review.md).

## Later: scale and integrations

- [ ] **GL-023** — More complete sandbox resource limits and secret-handling defenses, plus security regression tests. **GL-035 follow-up (2026-11-28):** design supported-host exclusive job accounting/delegation before measuring concurrent whole-tree peak memory and byte-level writes. Record descendant ownership, cleanup and unsupported-host behavior; never substitute largest-child RSS, block-operation counters, final cache footprint or whole-environment cgroup totals. Evaluate memory/PID/CPU/tmp/cache quotas separately from observation; no automatic host configuration changes.
- [ ] **GL-024** — Add optional desktop notifications, authenticated remote decisions and customizable keybindings/themes. Outbound Discord notifications are already supported.
- [ ] **GL-025** — Branch graph/time-travel visualization, saved views, accessibility/contrast testing and performance profiling. **GL-035 follow-up (2026-11-28):** measure actual user input → visible running/stop acknowledgement and full app shutdown; include TUI event-loop scheduling/repaint, non-verification inspection/snapshot phases, cold/warm p50/p95 and failures. Compare with the provisional 100 ms initial feedback / 250 ms stop acknowledgement goals; executor first-output and stop-to-cleanup clocks do not establish these UI latencies. No provider traffic is needed for synthetic profiling.
- [ ] **GL-026** — Improve approval-decision provenance (request identity and UI action/key source) without persisting or replaying unanswered approvals.

## Dependencies and design gates

GL-007 defines the coordination contract; GL-028 implements project exclusion and recovery. GL-021’s [read-only review contract](docs/60-parallel-review-orchestration.md) retains that parent lease; declared read agents now use addressed decisions and constrained project reads; private inline writers use explicitly bound isolated copies and guarded parent imports. Future capability expansion still requires explicit workspace/isolation design. GL-012/GL-032 already implement bounded read-only inspection and safe pipe-only classification. Broader argument-varying executable grants and verification execution profiles still require scoped design; unsupported commands retain exact approval and the existing sandbox boundary. Keep docs, embedded prompts and the decision log synchronized with implementation.

## Completed recovery and code improvements

- [x] **GL-021** — **Merged into `master` (2026-12-11):** bounded executable subworkflows, addressed approvals/questions/guidance, scoped continuation/recovery, private inline writers and CLI/TUI guarded imports. Packages A–G accepted with 763 ordinary tests and four real sandbox smokes; see the [completion record and supported exclusions](docs/63-gl021-completion-plan.md).

- [x] **GL-020** — **Merged into `master` (2026-12-03):** explicit Git-identity/workspace-hash observations and bounded Git-compatible native-journal patch export, exposed in CLI and More (`K` checkpoint / `J` export). No Git execution, commits/index mutation, external-body capture, automatic patch application or broader restore guarantee. Checkpoint-relative exports validate first preimages; all ranges refuse native history gaps. Real Git application tests cover creation/deletion/empty files/quoted names/EOF changes. Project-root `.git` directories are supported; gitfile/worktree/submodule metadata outside the root remains explicitly unsupported. [Scope, commands and limits](docs/59-git-checkpoints-and-native-patches.md).

- [x] **GL-019** — **Merged into `master` (2026-12-03):** active HTTP/tool/approval/retry cancellation and existing FIFO guidance queues now combine with confirmed coding-boundary checkpoints. Stop after a tool retains its outcome without replay; Stop after a completed response retains its unexecuted action for explicit continuation, then advances with updated context. `[t] Continue saved work` reuses the same attempt across reopening. Unanswered approvals, uncertain writes/cleanup and in-progress tool effects are never restored or blindly retried; existing drift/ownership/input/permission guards remain. Queueing uses GL-008's accepted guidance inbox, not a competing worker or mutation of an in-flight/saved request. [Contract and limits](docs/38-provider-continuations.md#stop-at-coding-boundaries-gl-019).

- [x] **GL-018** — **Assessment completed 2026-11-28; merged into `master` (2026-12-03):** retain guarded per-file native restoration; current evidence does not justify full-workspace capture or atomic multi-file rollback. Documented partial application, journal/completion/fork publication failures and crash-window limits; clarified preview/diagnostic guidance and strengthened three-file partial-failure/final-completion regressions. No automatic compensation or broader body capture. [Evidence, recovery guidance and reopen criteria](docs/58-restore-failure-assessment.md).

- [x] **GL-035** — **Merged into `master` (2026-11-28), functional scope:** historical provisioned isolation/runtime/edit-safety matrix **14/14 cases, 504 samples**; focused npm/Python-hook matrix **3/3 cases, 108 samples**; v4 pure-Python portability regression on exact Python 3.14.10; user-host fresh direct-fetch v4 smoke **3/3 cases, nine samples**, all cleanup confirmed. The native matrix's two unavailable tools and cloud direct-DNS failure remain recorded, not relabelled as passes. Startup checkpoint reporting and Ctrl+C ownership are tested; the earlier user stall remains unexplained. **Scope revision:** UI/non-verification profiling is GL-025; exclusive whole-tree memory/write accounting is GL-023. Existing child/cache observations are narrower metrics, not substitutes. See [acceptance, remaining limits and rationale](docs/57-sandbox-validation-review.md) and [sanitized user evidence](docs/benchmarks/sandbox-user-v4-smoke-summary-2026-11-28.json).

- [x] **GL-036** — **Merged into `master` (2026-11-28)**: fixed `cc`/`c++` aliases to already-exposed canonical `/usr/bin` executables restore Rust linking without exposing `/etc/alternatives`. Missing-runtime preflight reports every declared tool plus diagnostic-only absolute host PATH candidates; no candidate execution, automatic mounts, arbitrary PATH inheritance or host fallback. Dependencies such as Rust's linker are explicitly declared, not inferred from arbitrary commands. [Live evidence and limits](docs/56-sandbox-validation.md#gl-036-follow-up--2026-11-26); Node/pre-commit provisioning and functional validation are covered by completed GL-034/GL-035.

- [x] **GL-034** — **Merged into `master` (2026-11-28)**: separately approved HTTPS/SHA-256-pinned artifact fetches, supervised cancellable DNS, verified private `/deps` staging, fresh offline bootstrap/venv/cache per check, independent recipe-bound grants, provenance/error records and explicit owned cache clearing. No host package execution, registry discovery, credentials/proxy/redirect support or check network access. See [dependency preparation](docs/55-pinned-check-dependencies.md). Successful-host execution and representative recipes are recorded under completed GL-035; resource quotas remain GL-023.

- [x] **GL-027** — **Merged into `master` (2026-11-28)**: host/model capability feedback, runtime/namespace preflight before check approval, explicit named offline recipes, writable disposable source copies, optional synthetic all-files Git, job-local Python/pre-commit/cache paths, exact diagnostics and input manifests, separate check/modification outcomes, generated diffs and user-selected guarded native imports. Live source remains read-only to shell; no automatic downloads or host fallback. See [isolated verification](docs/54-isolated-verification.md). Provisioning and supported-host functional validation are recorded under completed GL-034/035.

- [x] **GL-033** — **Merged into `master` (2026-11-28)**: a dedicated per-invocation supervisor/subreaper owns Bubblewrap startup descendants, including session-escaped helpers. Single commands and pipelines share bounded capture, cancellation and a five-second cleanup wait. Persistent job records quarantine unconfirmed cleanup and block owner release/recovery; no host fallback or new permissions. See [sandbox lifecycle](docs/10-shell-sandbox.md#process-lifecycle-and-cleanup).

- [x] **GL-017** — **Merged into `master` (2026-11-23)**: optional coding/verification/manager/summary role defaults on one provider, atomic session-wide request/input/output/estimated USD reservations across branches and retries, fail-closed unknown cost accounting, budget blockers/status and budget-only saved-request continuation. Estimates are not invoice caps; workers retain startup policy. See [roles and budgets](docs/52-model-roles-and-session-budgets.md).

- [x] **GL-016** — **Merged into `master` (2026-11-23)**: opt-in grouped native journal readers by step/attempt, separate rerun/restore/unattributed groups, combined continuous diffs with per-write fallback on gaps, frozen branch-visible snapshots and full selected-group C/E exports. No staging or group approval/undo. See [grouped review](docs/51-grouped-native-edit-review.md).

- [x] **GL-015** — **Merged into `master` (2026-11-23)**: native diff hunk readers with Previous/Next/full-file controls, plus TUI/CLI exports of bounded branch-visible verification records and exact referenced artifacts/tool evidence. No new verification, hunk staging or permissions. See [diff hunks and evidence](docs/50-diff-hunks-and-verification-evidence.md).

- [x] **GL-014** — **Merged into `master` (2026-11-23)**: external-editor human artifact revisions, exact-version branch-visible review comments, user/source provenance, immutable originals, guarded publication and retained conflict drafts. Comments do not approve work or automatically message the agent. See [artifact review](docs/49-artifact-review.md).

- [x] **GL-013** — **Merged into `master` (2026-11-23)**: confirmed session-only saved exact-shell/native-write grants, retained across restarts and branches, isolated by project/session identity, with CLI inspection and TUI decision rows. Unanswered/dismissed prompts save nothing. See [saved approvals](docs/08-persistent-approvals.md).

- [x] **GL-032** — **Merged into `master` (2026-11-23)**: fully validated 2–4-stage read-only pipelines, stdin-only filters, shared filtered view, isolated fixed executables, bounded output, per-stage outcomes and whole-pipeline cancellation. Live Bubblewrap validation remains host-blocked. See [runtime guide](docs/48-safe-inspection-pipelines.md).

- [x] **GL-031** — **Merged into `master` (2026-11-23)**: narrow pipe-only language, source/filter roles, complete preflight, shared snapshot/budgets, per-stage isolation, failure/SIGPIPE semantics and cancellation/launch-failure acceptance checks. Runtime support is implemented by GL-032. See [safe pipeline design](docs/47-safe-inspection-pipeline-design.md).

- [x] **GL-012** — **Merged into `master` (2026-11-23)**: supported read-only argv forms auto-approve under project inspection policy, using trusted executables and bounded filtered private views inside Bubblewrap. Private/outside paths, symlinks and shell syntax cannot broaden automatic authority. Exact grants, denies, user reruns and opt-out remain intact. Supported pipe-only pipelines are now implemented by GL-032; see [project inspection](docs/46-project-inspection-permissions.md). Live namespace validation remains host-blocked as documented.

- [x] **GL-011** — **Merged into `master` (2026-11-23)**: confirmed the external-preimage gap, measured the current hash baseline, and defined privacy/size/cache/retention and external-edit protection requirements. Decision: no automatic external-body capture or restore expansion; a future implementation needs explicit opt-in and a concrete recovery case. See [snapshot evaluation](docs/45-file-body-snapshot-evaluation.md).

- [x] **GL-010** — **Merged into `master` (2026-11-23)**: every visible historical run/checkpoint in the restart picker, native restore diffs plus live/manual-change coverage, and read-only recorded branch comparisons in TUI/CLI. Existing guarded restore/fork, branch ancestry and manager binding policies remain authoritative. See [historical restarts](docs/44-historical-restart-and-branches.md).

- [x] **GL-009** — **Merged into `master` (2026-11-23)**: opt-in TUI background summaries and CLI generation, bounded captured evidence/citations, selectable same-provider model, separate usage accounting and saved branch-visible readers. Activity titles remain the immediate feedback; summaries never gate workflow execution or replace verification. See [optional summaries](docs/43-optional-summaries.md).

- [x] **GL-008** — **Merged into `master` (2026-11-22)**: explicit validated proposal acceptance, exact original bytes scoped to one attempt, next-visit reservations, FIFO/withdrawal, atomic prepared-request inclusion, guarded restart binding, owner-scoped live delivery with completion-review holds, linked clarification replies and default Conversation routing. See [idle manager delivery](docs/42-idle-manager-delivery.md). Preserve ownership, input/permission/verification gates and separate side-question accounting.

- [x] **GL-030** — Merged into `master` (2026-11-22): a short descriptor-anchored observation guard serializes project-status probes with execution-lock acquisition. Starting workers wait for probes rather than reporting false busy; real workers still exclude competitors through the original execution lease. Cross-process regression freezes the failing interleaving; transaction-order, recovery and original TUI startup checks remain intact.

- [x] **GL-028** — Merged into `master` (2026-11-22): one workflow/control lease per project, atomic project/session execution ownership, stable recovery lock order, one lease through restore/fork publication, legacy/interrupted maintenance recovery, truthful busy feedback and retained rejected drafts/goals. Read-only observers/manager questions remain available. See [project execution coordination](docs/41-project-execution-coordination.md).

- [x] **GL-029** — Merged into `master` (2026-11-22): activity rows could be tagged with a newer database revision read after their history snapshot, indefinitely hiding a new blocker. Capture the refresh generation before reads and include the visible history cutoff; deterministic regression and repeated original engine-backed diagnostic checks retain the assertion.

- [x] **GL-007** — Defined the [project execution coordination proposal](docs/41-project-execution-coordination.md): operation scope, waiting/stop semantics, lock order, interrupted/legacy owners, read-only exceptions, UI feedback and acceptance scenarios. Implemented by GL-028; the design document now describes runtime behavior.

- [x] **GL-005** — Merged into `master`: configurable source/include, blob, history/usage and dump budgets; labelled recent-history fallback with exact selected bodies; immutable history/selected-artifact caches and revision-based UI reuse. No schema changes or evidence pruning. See [resource budgets and refresh profile](docs/40-resource-budgets.md).

- [x] **GL-003** — Merged into `master`: descriptor-relative reads, includes, discovery, snapshots/writes/restore, private blobs/exports/locks, anchored SQLite/WAL paths and sandbox bind sources. Path-swap regressions and limits are documented in [anchored file access](docs/39-anchored-file-access.md).

- [x] **GL-002** — Completed: durable exact-message provider continuations for coding, verification, detectors and manager side questions; original attempt/check progress, credential reload, cooldown and ownership recovery, immutable checkpoints, and workspace/config/input validation. See [saved provider requests](docs/38-provider-continuations.md).

- [x] **GL-001** — Completed: user-requested historical tool reruns: exact arguments, explicit one-call authorization, linked new history/results, existing project/tool boundaries and write journal, execution ownership/recovery, and bounded evidence in the next attempt. No automatic replay. See [tool reruns](docs/37-tool-reruns.md).

- [x] **GL-004** — Serialize approval reload–merge–save with a stable per-scope OS lock; sync atomic replacements. Concurrent project/global process tests cover preservation of all grants.
- [x] **GL-006** — Share typed action definitions, shortcut labels and the Help reference; dispatch buttons directly without synthetic keys. Keep contextual navigation/text editing explicit and guard decision-layer ownership. Keyboard/button parity, literal input and stale-mouse regressions pass.

Session/branch publication now commits its records and audit event together, updating the caller’s session only after commit. Fault-injection tests cover statement and commit failures. IDs remain reserved; do not reuse them.
