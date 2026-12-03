# Nested review workflows — GL-021

Implemented 2026-12-03 on the review branch, pending merge. Review-only workflows can import other review-only workflows. Loading expands their tasks into one bounded parent group; imports do not create independently executing child sessions.

## Configuration

Create a parent workflow with `workflow.yaml`:

```yaml
id: project-review
title: Project review
start: review
steps: [review]
```

Its `review.md` imports another workflow by its normal project workflow ID:

```yaml
---
id: review
kind: parallel_review
tools: []
verification:
  type: none
review:
  files: [README.md]
  children:
    - workflow: standard-review
      namespace: audit
---
Review the supplied evidence against the user's goal.
```

The child `standard-review/workflow.yaml` defines `id: standard-review`, a title, `start: review` and `steps: [review]`. Its `review.md` can contain:

```yaml
---
id: review
kind: parallel_review
tools: []
verification:
  type: none
review:
  files: [src/example.rs]
  tasks:
    - id: correctness
      prompt: Identify correctness risks and uncertainty.
      output: correctness.md
    - id: maintenance
      prompt: Identify maintenance risks, citing supplied evidence.
      output: maintenance.md
      files: [Cargo.toml]
---
Return findings and suggestions; do not claim tests were run.
```

The resulting reviewer IDs are `audit--correctness` and `audit--maintenance`; reports are `audit/correctness.md` and `audit/maintenance.md`. Imported reports become parent required outputs automatically. Parent tasks and imported tasks can coexist within the total limit.

## Inputs and bounds

- Root `review.files` and approved parent artifacts are common inputs. A child's files are supplied only to its descendant tasks. Individual `tasks[].files` add sources only to that task. All source paths are project-root relative, including child paths; existing private-path, symlink and read-budget checks apply.
- Child group prompt includes resolve against the child's workflow directory. Task prompts remain literal. Each imported group prompt is retained in the descendant task instructions.
- Each imported workflow must contain exactly one `parallel_review` step, with no executable command, tools, independent artifact inputs, deviations or success transition. Verification must be `none`. The parent may transition to its next ordinary step.
- Cycles are refused. A chain permits the root plus three nested imports. Each group permits at most four imports and, after expansion, 2–4 total leaf tasks. Runtime concurrency remains two.
- Namespaces must be unique within their group, 1–16 ASCII alphanumeric, hyphen or underscore bytes. Nested prefixes accumulate. Expanded IDs must fit 64 bytes; expanded task prompts must fit 8 KiB. Each leaf has at most sixteen distinct common/additional source paths. Existing conversation, source, artifact and dispatch budgets still apply.
- A task model override wins; otherwise the closest imported step's resolved model is retained when present, then the parent's existing verification-role/resolved-model fallback applies.

All descendants share the parent's ownership lease, attempt, dispatch accounting, completion barrier and continuation frame. Accepted reports are retained; all required reports publish together. Changed compiled child definitions, included policy or source context refuse continuation rather than silently changing the saved request. Configuration/context is checked before each pending batch and final publication. Preparation is not an atomic filesystem snapshot.

The existing [reviewer panel and controls](60-parallel-review-orchestration.md#reviewer-panel-and-selective-continuation--2026-12-03) address the displayed namespaced leaf IDs: inspect reports, stop one live reviewer, or retry one unfinished reviewer. Whole-group stop remains separate. There is no subtree control or child tool approval channel. Reports remain model-authored advice; `verification: none` accepts policy without establishing measured correctness.

## Remaining GL-021 work

Sequential multi-step review-only chains are now supported through [review_workflow steps](62-sequential-review-workflows.md), with one publication barrier per group and optional ordinary human decision gates between groups. General agent or command subworkflows, child steering and addressed tool approvals, isolated editing and guarded imports/conflict handling remain open. This configuration composition grants no executable child authority and adds no concurrent project writer.

## Validation

Scripted regressions cover scoped child files and include origins, nested namespacing, retained-sibling retry, changed child policy refusal, stale compiled definitions before first dispatch, and rejection of cycles, excess depth/fan-out, executable children, independent inputs and private sources. The full suite passes 626 ordinary tests; twelve opt-in tests remain ignored. Strict all-target Clippy, formatting and locked offline build pass. No paid provider request is needed for these checks.
