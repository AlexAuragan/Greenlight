# Parallel review orchestration — GL-021 first slice

Status: bounded read-only review groups merged into `master`, 2026-12-03; bounded executable subworkflows and private editing/imports merged on 2026-12-11; see the [child contract](65-child-execution-contract.md). This implements the recommended investigation/review-first scope. It does not lift GL-028's one-executor-per-project rule.

Merged follow-up (2026-12-11): tasks may explicitly declare a separate [executable read-agent profile](64-executable-read-agents.md). The tool-free behavior described below remains the default; review-only imports still reject executable agents.

## Configure a review group

A workflow can use a `parallel_review` step alongside ordinary agent/human/command steps:

```yaml
# review.md front matter
---
id: review
kind: parallel_review
tools: []
verification:
  type: none
review:
  files: [src/example.rs, README.md]
  tasks:
    - id: correctness
      prompt: Review correctness, citing supplied evidence and uncertainty.
      output: correctness-review.md
    - id: maintainability
      prompt: Review readability and maintenance risks. Do not invent test results.
      output: maintainability-review.md
      # model: optional-specific-model
transitions:
  success: implement
---
Review these files against the user's goal. Return findings and suggestions.
```

The step has 2–4 tasks and runs at most two at a time, in bounded batches. Task IDs and output names are unique. Each prompt is literal task text, at most 8 KiB. Sources are at most sixteen explicit included project-relative paths; no globs, traversal, private paths or symlinks. Existing source/conversation/artifact/blob limits also apply. Required outputs are the declared report names; additional unrelated required outputs are refused. Configure `verification: type: none` (possibly through workflow defaults); this means policy acceptance, not independent measured verification.

For a standalone review-only workflow, create `workflow.yaml` with `id`, `title`, `start: review` and `steps: [review]`, use the front matter above in `review.md`, and omit its `transitions` block. `greenlight validate WORKFLOW_ID` checks the definition without inference. Starting it uses your configured provider and counts against the normal session budget.

Each task gets the group prompt, current goal, extra user instructions, exact approved input artifacts and frozen declared source inputs. Common group files reach all tasks; optional task files and imported child files stay scoped to their corresponding leaves. Children inherit the configured verification-role model, falling back to the step's resolved model; a task may explicitly override it. The next normal step can consume the reports through the existing input/artifact selectors and approval rules. Source paths and reports are private local evidence; they do not authorize any extra model/tool disclosure beyond the configured review requests.

## Ownership and authority contract

| Area | First implementation |
| --- | --- |
| Project/session ownership | One parent retains the existing OS locks and execution token through preparation, requests, waits, report publication and step completion. Other sessions still get the normal busy result. |
| Child identity | Parent session/branch/step/attempt plus validated task ID. Frozen request messages identify the review job; physical dispatches retain their own usage/trace IDs. |
| Child authority | Exactly one plain-text report request, with existing bounded provider retries. No Tools object, shell, native read/write, web, check, delegation or approval channel. YAML/tool-like text returned by the model stays report text. |
| Approval routing | Existing input/human gates run on the parent. There are no child tool decisions to approve or accidentally answer for a sibling. A later normal agent step uses the existing permission UI. |
| Source consistency | Workers only see frozen strings. Project ownership serializes cooperating Greenlight changes; the original pre-capture workspace fingerprint is retained across progress, and existing continuation/input drift checks protect retry and final publication. External edits are not locked out, and preparation is not an atomic filesystem snapshot. |
| Budget/accounting | All child dispatches reserve the original session's shared budget in the existing immediate transaction before HTTP. Retries consume budget. No per-child reset or hidden provider spend. |
| Progress | Activity identifies reviewer running/returned/paused. Reports are labelled model-authored advice. Concurrent byte streams are not mixed into the single-agent preview; per-reviewer live preview is not implemented. |
| Failure policy | All reports are required. A failed batch does not start later batches; its already-active sibling is allowed to settle. Persisted successful reports remain available; partial groups publish no report artifacts. |
| Stop | The shared cancellation token stops active local HTTP/backoff work; no later batch starts. Remote processing/billing can remain uncertain. Parent ownership is released only through ordinary worker cleanup. |

The concurrency is within one parent step, not independently executing sessions sharing a workspace. The implementation uses joined futures rather than detached workers. It holds no SQLite transaction or native-write lock across HTTP/user waits. Child requests cannot change their own task, model, input scope or report destination.

## Durable progress and publication

Version-3 continuation frames retain all task messages/models/destinations and accepted report results; the guidance follow-up below writes version 4 and still reads version 3. Older binaries refuse these frames. On explicit `[t] Continue saved work`, the existing owner/attempt/configuration/workspace validation runs first. Successful task reports are reused; only unfinished tasks are dispatched again. Provider Retry-After deadlines are retained conservatively across group progress and restart. A source/config/input drift refusal retains evidence and starts no request.

A result is accepted as retained only once its progress checkpoint is durable. A process/storage failure before that boundary can leave an outstanding request even if the provider processed it; explicit retry may incur more billing. This is not an exactly-once remote-execution guarantee. No credential values or unanswered tool decisions are saved.

When every task has a retained report, the parent revalidates the saved context. Report bodies are written durably, then their artifact records and the next verification continuation are published in one short database transaction. A failure during batch publication rolls back all artifact references. Orphan private blobs may remain after a failed/crashed publication; no report is inferred from such a blob. If the process stops after publication but before step completion, continuation finishes the recorded parent phase without republishing artifacts or repeating model requests.

A report is not evidence that tests passed or that a suggested fix is correct. The ordinary next coding/verification step remains responsible for any changes and validation. There is no automatic synthesis/approval of the reviewers' conclusions.

## Interaction boundaries

The existing Conversation manager stays read-only while the parent runs. Its accepted-guidance inbox still targets ordinary agent steps; it cannot steer a child reviewer or rewrite an in-flight/frozen report request. To change reviewer scope, stop the group, inspect its reports and start a fresh attempt with the revised workflow/input configuration. Unanswered approvals do not become child decisions.

Activity cards and the session usage/dump readers retain group progress and physical request evidence. Partial results stay in the saved group frame until every report can be published; they are not successful output artifacts yet. More → `[B] Reviewers` now opens per-reviewer status and retained report/diagnostic readers. The panel also supports addressed live reviewer cancellation (below); per-reviewer streaming remains unimplemented.

## Validation and remaining GL-021 work

The [consolidated GL-021 completion checklist](63-gl021-completion-plan.md) is the canonical implementation plan and closure checklist. The remaining boundaries below describe this runtime contract.

Deterministic tests cover:

- A loopback HTTP server receives two requests before either response is sent, and a competing project observer sees the parent's lock held.
- Cancelling those active local requests retains a blocked group; explicit continuation can finish without losing project coordination.
- A model's purported write action is stored as report text; no tool/permission/write event or source mutation occurs.
- Shared budget refusal, saved successful-sibling reuse, engine reopening, drift refusal without dispatch, and source edits during inference remaining invalid after later progress checkpoints.
- Second-artifact publication failure rolls back the batch; completion failure retains a verification continuation; reopening neither repeats model work nor duplicates artifacts.
- Invalid tools, private sources, duplicate outputs, non-review settings, unrelated required outputs and non-none verification are rejected.

Bounded nested review-only imports are now supported; see [configuration and scope](61-nested-review-workflows.md). [Sequential review-only chains](62-sequential-review-workflows.md) are also supported. GL-021 remains open for executable/general subworkflows, live steering/addressed decisions for future tool-capable children and isolated parallel code editing. Those need explicit execution/workspace authority, provenance, conflict/import policy and an executable-child adapter before tool-capable children are introduced. The [request-bound TUI reply foundation](08-persistent-approvals.md#request-bound-tui-replies--2026-12-09) is implemented as a follow-up pending merge; the [private reply-mailbox follow-up](08-persistent-approvals.md#concurrent-reply-mailboxes--2026-12-09) now routes simultaneous prompt endpoints, and [revocable requester contexts](08-persistent-approvals.md#revocable-workflow-and-child-context--2026-12-09) now bind real foreground approvals and derived child scopes to the parent owner/attempt. The [executable-child runtime](65-child-execution-contract.md) now enforces those scopes for its declared profiles. Do not implement tool-capable children by cloning an Engine with the parent's mutable project capability. No Git worktree provisioning, automatic merging, command-level authority expansion or concurrent project writers is introduced here.

Validation: 616 ordinary tests pass; twelve opt-in tests are ignored. Strict all-target Clippy, formatting, locked offline build and a standalone CLI workflow validation pass. Loopback and scripted completions are test fixtures, not paid provider runs.

## Reviewer panel and selective continuation — 2026-12-03

More → `[B] Reviewers` shows the latest saved group on the selected branch. Arrows select a reviewer; Enter or click opens its full retained report or diagnostic. Readable results are advisory, not verified outcomes. The list distinguishes queued, running, paused, retained and unfinished/uncertain states. Running requires positive current owner evidence; an old start event alone cannot establish liveness. A completed group's archived snapshot is read-only. Report readers preserve their opened body while the underlying group progresses; Copy/editor remain read-only exports.

While a group is stopped, `[t] Retry selected reviewer` sends only that unfinished reviewer's saved request. The usual root `[t] Continue saved work` still handles all unfinished tasks. Selected retry validates the original checkpoint ID and job under the project/session lease before reopening the attempt. A stale selection or retained job refuses dispatch. Successful selected work is saved; if siblings remain unfinished, the parent stays Blocked with an explicit continuation message, without publishing partial artifacts or claiming step completion. If it finishes the group, the ordinary workflow may progress; the selection does not constrain later review groups.

While execution is active, attached-TUI group Stop remains available and selective retry is hidden/guarded. Other processes cannot send a retry through the ownership lock. Within one attempt, status updates retain reviewer identity/selection; a changed group becomes read-only until explicit Refresh/reopen, avoiding a queued key targeting a different attempt.

```sh
greenlight reviewers SESSION
greenlight reviewers SESSION --job correctness
greenlight continue-reviewer SESSION correctness
```

CLI inspection is read-only; `continue-reviewer` takes the current checkpoint identity then revalidates it under ownership. Selection is an explicit action for that invocation, not an automatic restart policy. A later normal Continue saved work can resume the remaining group. Existing drift, budget, cooldown and uncertain-billing behavior is unchanged.

Group checkpoints now publish a hidden branch-visible `parallel.review-snapshot` reference atomically with their continuation reference. The panel can therefore inspect the most recently retained group after workflow continuation closes its active slot. No new model work or original artifact revision is manufactured. Pending groups from the earlier implementation are readable; already-completed legacy groups without such a reference remain in conversation/history evidence rather than being guessed or backfilled. New child-specific controls still do not provide a tool approval channel or isolated editing authority.

Reviewer-control validation: 619 ordinary tests pass; twelve opt-in tests ignored. Strict all-target Clippy, formatting, locked offline build and CLI help pass. These checks use scripted/loopback completions; no paid provider request is made.

## Stop one live reviewer — 2026-12-03

In the Reviewers panel, `[x] Stop selected reviewer` requests cancellation of a running reviewer. `[k]` retains its existing group/workflow Stop meaning. The controls are distinct; `x` does not set the group's cancellation flag. The child remains unfinished, and must be explicitly continued before the all-required group can finish/publish its report artifacts. Siblings and eligible later batches can continue; an unrelated real failure still follows the group's normal failure policy. An intentional local stop leaves the group Blocked for continuation rather than manufacturing a source failure.

```sh
greenlight stop-reviewer SESSION correctness
```

This works from an observer/other Greenlight process as well. A short transaction validates the live parent, current branch/step/attempt, saved checkpoint, unfinished task and its advertised owner/run identity. The producer only appends a control request; it never acquires execution authority, steals the lease, kills a PID or reports cancellation as already complete. Unknown/queued/completed tasks, stale checkpoints and clearly interrupted owners are refused. Duplicate requests for an unchanged active run do not append duplicate intentions. Old workers without run-addressed cancellation metadata do not advertise the control; use the existing group Stop instead.

The parent polls new addressed requests while each joined call is active. The target gets a local provider cancellation token; the shared group token still stops all calls. Requests bind the owner token, attempt, task and a fresh per-run nonce, so a stopped/recovered/retried worker cannot consume an older intention. Once a local cancellation is observed, provider registration/usage/trace completion settles normally. The dispatcher is not silently dropped to evade accounting. The UI distinguishes Stop requested/Stopping from a locally stopped unfinished request. A completed response can win the race and remain retained.

Local cancellation stops waiting; it cannot prove the remote model stopped, a TCP connection closed, or billing ceased. Unknown usage stays unknown. No tools, permissions, source mutations or automatic retry are introduced by this control. Later explicit continuation makes a new physical request and can incur billing, while accepted sibling reports remain saved.

Validation uses a loopback server that holds both requests, queues a scope-checked stop, returns only the sibling report and withholds the selected response until the parent locally stops. It verifies one cancellation intention, unknown billing on the stopped call, retained sibling progress and explicit selected retry without replaying the old owner/run intention. A four-task fixture confirms local cancellation does not suppress later batches or falsely complete/publish a partial group. Group Stop and existing provider/accounting regressions remain covered.

Addressed-stop validation: 621 ordinary tests pass, twelve opt-in tests ignored; strict all-target Clippy, formatting, locked offline build and stop-reviewer CLI help pass. These use scripted/loopback completions, not paid provider requests.


## Targeted reviewer guidance — 2026-12-09

Merged into `master`, 2026-12-11. In More → **[B] Reviewers**, select an unfinished reviewer and choose **[g] Guide selected reviewer**. The on-demand composer names that reviewer as the recipient. **Queue guidance** records the instruction without starting a provider call. Drafts are scoped to session/branch and bound to the selected checkpoint, reviewer and attempt; a stale target refuses sending and retains the draft. Refresh reviewers and choose Guide again to explicitly refresh a same-attempt binding. Switching to another reviewer/attempt requires clearing an existing guidance draft first.

CLI equivalent:

```sh
greenlight guide-reviewer SESSION_ID REVIEWER_ID 'Focus on cancellation races and explain uncertainty.'
greenlight reviewers SESSION_ID
greenlight continue-reviewer SESSION_ID REVIEWER_ID
```

Guidance applies only to its named leaf, including namespaced imported reviewers:

- If the reviewer has not dispatched yet, pending guidance is attached before its first request.
- If its request is in flight, that request is unchanged. At the response boundary, its returned report and FIFO guidance become saved conversation context; the reviewer pauses unfinished. Explicitly continue it afterward. The intermediate report is not published as the final artifact.
- Failed/cancelled calls can attach pending guidance to the saved next request without inventing a successful assistant response. Their trace/accounting remains recorded. A host crash can leave an uncertain response; continuation does not treat an unconfirmed response as a retained report.
- Siblings retain their own messages and accepted reports. Guidance pauses do not by themselves prevent eligible later batches from running, but the parent still waits for every required final report. Whole-group Stop and genuine failures retain their existing behavior.

Acceptance rechecks session, branch, checkpoint, step and attempt. Live delivery requires the matching guidance-aware parent owner; idle delivery holds normal project control. A reviewer with an already-retained report cannot be silently replaced. Guidance events remain tied to their original attempt and do not retarget a fresh run or a later sequential group.

The queue and its version-4 checkpoint are recorded together. Applying guidance records its exact source-event acknowledgements and updated checkpoint in one transaction. A failure restores the in-memory frame as well, so a sibling checkpoint cannot accidentally persist an unacknowledged insertion. Pending guidance survives reopening; consumed instructions appear exactly once in the saved request. User guidance is private history/conversation evidence, not an approval or a grant of additional tools/source access.

Each message has 1–8192 bytes and each group attempt accepts at most eight messages across reviewers. Admission reserves conversation space conservatively for a possible returned report; the actual prepared conversation is checked again before dispatch. Oversized guidance is refused or holds the reviewer without sending another request. Guidance preserves the original workspace/policy fingerprint and frozen source packet; existing drift and input-approval checks still run. Subsequent requests use the same session dispatch/token/cost ledger. Queuing itself makes no model request; explicit continuation can incur another billed request.

Version 4 prevents older binaries from silently ignoring pending guidance. New code can read version-3 groups and upgrades them before accepting live guidance/dispatching. Archived version-3 reports remain readable. The later [executable-child runtime](65-child-execution-contract.md) delivers scoped steering, executable subworkflows, addressed approvals and private inline writers with guarded imports. The preceding section records the earlier guidance milestone.

Validation uses scripted provider callbacks while execution is live, idle queues, injected acknowledgement failures and real TUI action routing. It covers target/sibling isolation, pre-dispatch delivery, retained-response continuation, schema-3 upgrade, FIFO/count limits, stale/missing/completed targets and no inference when clicking Queue guidance. No paid provider request is needed.

## Executable read-agent follow-up — 2026-12-09

The [bounded runtime](64-executable-read-agents.md) now connects derived child scopes and native project reads to independent, durable child conversations. This implements the first real-tool/report-return milestone; the broader remaining work is tracked only in the [canonical checklist](63-gl021-completion-plan.md). Earlier entries describe their historical report-only scope.
