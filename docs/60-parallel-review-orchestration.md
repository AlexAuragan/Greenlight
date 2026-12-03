# Parallel review orchestration — GL-021 first slice

Status: bounded read-only review groups implemented on the existing review branch, 2026-12-03; broader subworkflows and parallel editing remain open. This implements the recommended investigation/review-first scope. It does not lift GL-028's one-executor-per-project rule.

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

Each task gets the group prompt, current goal, extra user instructions, exact approved input artifacts and the same frozen source packet. Children inherit the configured verification-role model, falling back to the step's resolved model; a task may explicitly override it. The next normal step can consume the reports through the existing input/artifact selectors and approval rules. Source paths and reports are private local evidence; they do not authorize any extra model/tool disclosure beyond the configured review requests.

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

Version-3 continuation frames retain all task messages/models/destinations and accepted report results. Older binaries refuse these frames. On explicit `[t] Continue saved work`, the existing owner/attempt/configuration/workspace validation runs first. Successful task reports are reused; only unfinished tasks are dispatched again. Provider Retry-After deadlines are retained conservatively across group progress and restart. A source/config/input drift refusal retains evidence and starts no request.

A result is accepted as retained only once its progress checkpoint is durable. A process/storage failure before that boundary can leave an outstanding request even if the provider processed it; explicit retry may incur more billing. This is not an exactly-once remote-execution guarantee. No credential values or unanswered tool decisions are saved.

When every task has a retained report, the parent revalidates the saved context. Report bodies are written durably, then their artifact records and the next verification continuation are published in one short database transaction. A failure during batch publication rolls back all artifact references. Orphan private blobs may remain after a failed/crashed publication; no report is inferred from such a blob. If the process stops after publication but before step completion, continuation finishes the recorded parent phase without republishing artifacts or repeating model requests.

A report is not evidence that tests passed or that a suggested fix is correct. The ordinary next coding/verification step remains responsible for any changes and validation. There is no automatic synthesis/approval of the reviewers' conclusions.

## Interaction boundaries

The existing Conversation manager stays read-only while the parent runs. Its accepted-guidance inbox still targets ordinary agent steps; it cannot steer a child reviewer or rewrite an in-flight/frozen report request. To change reviewer scope, stop the group, inspect its reports and start a fresh attempt with the revised workflow/input configuration. Unanswered approvals do not become child decisions.

Activity cards and the session usage/dump readers retain group progress and physical request evidence. Partial results stay in the saved group frame until every report can be published; they are not successful output artifacts yet. More → `[B] Reviewers` now opens per-reviewer status and retained report/diagnostic readers. There is still no individual live cancel button or reviewer streaming pane.

## Validation and remaining GL-021 work

Deterministic tests cover:

- A loopback HTTP server receives two requests before either response is sent, and a competing project observer sees the parent's lock held.
- Cancelling those active local requests retains a blocked group; explicit continuation can finish without losing project coordination.
- A model's purported write action is stored as report text; no tool/permission/write event or source mutation occurs.
- Shared budget refusal, saved successful-sibling reuse, engine reopening, drift refusal without dispatch, and source edits during inference remaining invalid after later progress checkpoints.
- Second-artifact publication failure rolls back the batch; completion failure retains a verification continuation; reopening neither repeats model work nor duplicates artifacts.
- Invalid tools, private sources, duplicate outputs, non-review settings, unrelated required outputs and non-none verification are rejected.

GL-021 remains open for nested/general subworkflows, child-specific UI/decisions and isolated parallel code editing. Those need explicit workspace ownership, provenance, conflict/import policy and request-identity approval transport before any tool-capable children are introduced. Do not implement them by cloning an Engine with the parent's mutable project capability or sharing the current unaddressed approval channel. No Git worktree provisioning, automatic merging, command-level authority expansion or concurrent project writers is introduced here.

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
