# Sequential review subworkflows — GL-021

Implemented 2026-12-03 on the review branch, pending merge. A `review_workflow` step imports a reusable chain of read-only review groups and optional human decision gates. One group can assess the previous group's reports before execution returns to the parent's next step.

This differs from [nested review imports](61-nested-review-workflows.md): `review.children` adds reviewers to one parallel group and one publication barrier. `kind: review_workflow` preserves sequential steps, their input selectors and their individual completion barriers.

## Parent configuration

The parent `workflow.yaml` declares `id: project-review`, a title, `start: audit` and `steps: [audit, approve]`. Its `audit.md` contains:

```yaml
---
id: audit
kind: review_workflow
workflow: two-stage-review
tools: []
verification:
  type: none
transitions:
  success: approve
---
Review the supplied evidence against the user's goal. Distinguish findings from uncertainty.
```

The parent's `approve.md` is an ordinary human gate:

```yaml
---
id: approve
kind: human
inputs:
  from:
    - source: audit
      select: required
verification:
  type: none
---
Review the final assessment. These reports do not establish that tests passed.
```

`source: audit` selects the last imported step's reports. A transition or goto targeting `audit` enters the first imported step. The parent wrapper can select approved input artifacts through normal `inputs` settings; those are supplied to the first imported group only. Later groups receive exactly their declared inputs. No independent child input selection is added behind the parent's input gates.

## Child configuration

`two-stage-review/workflow.yaml`:

```yaml
id: two-stage-review
title: Review followed by assessment
start: scan
steps: [scan, assess]
```

`scan.md`:

```yaml
---
id: scan
kind: parallel_review
tools: []
verification:
  type: none
review:
  files: [src/example.rs]
  tasks:
    - id: correctness
      prompt: Identify correctness risks from the supplied source.
      output: correctness.md
    - id: maintenance
      prompt: Identify maintenance risks from the supplied source.
      output: maintenance.md
transitions:
  success: assess
---
Return findings with evidence and uncertainty; do not claim tests were run.
```

`assess.md`:

```yaml
---
id: assess
kind: parallel_review
tools: []
inputs:
  from:
    - source: scan
      select: required
  required: [correctness.md, maintenance.md]
verification:
  type: none
review:
  tasks:
    - id: priorities
      prompt: Assess the findings and propose priorities.
      output: priorities.md
    - id: gaps
      prompt: Identify unsupported claims and missing evidence.
      output: evidence-gaps.md
---
Assess the supplied reports. Their claims are not independently verified facts.
```

The compiled parent runs `audit--scan`, `audit--assess`, then `approve`. Its imported reports are `audit/correctness.md`, `audit/maintenance.md`, `audit/priorities.md` and `audit/evidence-gaps.md`. Internal required names and producing-step selectors are rewritten consistently. The parent gate selects the final two reports. An explicit parent selector for `audit--scan` can inspect the earlier reports instead.

Run `greenlight validate project-review` to check configuration without inference. Starting the workflow uses the configured provider and session budget as usual.

## Human gates inside the child

To approve the first review before assessment, change the child to `steps: [scan, approve, assess]`, change `scan.transitions.success` to `approve`, and add `approve.md`:

```yaml
---
id: approve
kind: human
tools: []
inputs:
  from:
    - source: scan
      select: required
  required: [correctness.md, maintenance.md]
verification:
  type: none
transitions:
  success: assess
---
Review these exact reports before proceeding to assessment. Approving allows the next review group; it does not establish that the reports are correct.
```

This becomes `audit--approve` in the parent session. The ordinary human-review popup shows the question, selected documents and exact recorded versions. Approval is bound to the namespaced gate/attempt and input manifest. Decline blocks at that gate; resuming presents a fresh question without rerunning the earlier scan. A report edited while the popup is waiting invalidates the displayed snapshot and requires fresh review before any follow-up dispatch.

The parent retains its project lease throughout the wait. Dismissing the popup keeps the decision pending, using the existing approval UI. Stopping execution discards the unanswered prompt; the next resume asks again. No unanswered approval or late answer is persisted or replayed. A human gate makes no model request, produces no reports and cannot declare tools, commands or required outputs. The chain must still end with a `parallel_review` group so its final reports have an unambiguous producer.

Keep the assessment's input selector pointed at `scan`. After inserting a human gate, `previous` refers to that gate, which produces no artifacts; explicit producing-step selectors avoid accidentally selecting an empty set. Human gates can occur in nested sequential imports, but `review.children` remains a tool-free parallel reviewer import and cannot contain human gates.

## Ownership, recovery and UI

The compiler expands the chain into ordinary steps in the same parent session and branch. No child executor, separate lock, session, approval channel or recursive runtime stack is created. The TUI roadmap, Details, activity, restart choices and manager step targets use the expanded IDs, such as `audit--assess`. The wrapper ID is a configuration alias, not a separately recorded runtime step or manual restart target.

Each active group retains the existing reviewer controls: inspect reports, stop one reviewer, stop execution, and explicitly continue unfinished work. Completed earlier groups remain completed and published. If assessment pauses, continuation retries unfinished assessment reviewers without rerunning the scan. Publication is atomic within each review group, not across the whole imported chain; stopping later work does not undo earlier reports. There is no separate wrapper-completed event or copied return artifact.

Upstream human input-version gates still traverse the expanded graph. Unapproved or changed protected inputs block before dispatch. Child definitions and policy includes participate in the compiled continuation fingerprint; changed policy refuses saved-request continuation. Included child policy resolves at its own workflow directory, parent policy at the parent's directory. Sources remain project-relative and obey existing scope/read limits. Child step models take precedence over wrapper step models as fallbacks; task overrides and role/CLI resolution retain existing review semantics.

## Bounds and exclusions

- A wrapper uses a unique step ID of 1–16 ASCII alphanumeric, hyphen or underscore bytes, excluding reserved selectors `previous` and `session`. Generated IDs must fit 64 bytes; collisions are refused.
- Imported workflows must expand into a single acyclic success chain of tool-free `parallel_review` and optional `human` steps, without deviations, executable commands or unreachable steps. Human gates cannot declare required outputs; the last step must be a review group. Nested sequential wrappers and existing parallel review imports can compose within these constraints.
- Child input selectors may refer only to earlier steps in that chain or `previous`. Required input names must be reports produced earlier in the chain. Child-wide `session` selectors and independent external inputs are refused; parent entry inputs are explicit on the wrapper.
- Workflows containing sequential wrappers support at most sixteen expanded steps. The existing root-plus-three import-depth limit and cycle detection span both kinds of imports. Each group still has 2–4 reviewers and concurrency two, sharing the parent's dispatch budget.
- Wrappers require an effectively empty tools list (use `tools: []` to override inherited tools) and `verification: {type: none}`. No command, review settings, output overrides or deviations are permitted on the wrapper. Parent transitions and inputs remain available. Existing prompt, source, conversation and artifact limits apply after expansion.

General agent/command child workflows, live child steering, addressed child tool approvals, parallel code editing and guarded imports/conflict handling remain GL-021 work. Parent workflows can already place ordinary agent, command and human steps around these read-only imports. A review report remains advice, and verification `none` is policy acceptance rather than measured validation.

## Validation

Scripted regressions exercise sequential report flow and parent return, separate include origins and source scope, nested namespaces, shared session/accounting, retained prior groups and unfinished-leaf retry, changed child policy refusal, and upstream human version gates. Negative cases cover executable children, hidden/forward inputs, cycles, unreachable steps, invalid wrappers, reserved namespaces, generated ID collisions, depth and expansion limits. Imported-gate tests also cover decline/resume without scan replay, exact report-version refusal, shared ownership while waiting, cancellation and fresh decisions without late-answer reuse. The full suite passes 637 ordinary tests, with twelve opt-in tests ignored; strict all-target Clippy, formatting and locked offline build pass. The documentation examples validate through the built CLI as three compiled steps without the inner gate, and four with it. No paid provider request is needed.
