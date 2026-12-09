# Executable read agents — GL-021 bounded runtime

Implemented on `feat/reviewer-guidance`, pending merge. This is the first tool-capable child slice, not completion of general child workflows or parallel editing. Existing review-only imports remain review-only.

## Declare a child

A `parallel_review` group still contains two to four named tasks and runs at most two concurrently. A task without `agent` remains a single-call, tool-free Markdown reviewer. An explicit `agent: {tools: [read]}` instead starts an independent YAML-action conversation:

```yaml
# inspect.md front matter
---
id: inspect
kind: parallel_review
tools: []
verification:
  type: none
review:
  tasks:
    - id: investigate
      prompt: Read README.md and relevant project files. Return findings and uncertainties.
      output: investigation.md
      agent:
        tools: [read]
    - id: risks
      prompt: Identify risks from the supplied goal and artifacts. Do not claim source access.
      output: risks.md
transitions:
  success: plan
---
Investigate before planning changes.
```

The next ordinary parent `agent` step can require `investigation.md` and `risks.md` using `inputs.required` and `inputs.from: [{source: previous}]`. Outputs are published together only after every required child returns. A stopped/failed child keeps the parent blocked; an incomplete draft is never published as a completed report.

The supervisor's `tools: []` remains required. It does not interpret actions itself. The child declaration grants only its fixed native-read profile, constrained by the parent's configured read policy. Other tool profiles, empty/duplicate lists and executable agents inside `review.children`/`review_workflow` imports are rejected before inference. General multi-step child workflow declarations remain future work.

## Child protocol and authority

The model may emit exactly one of these actions per response:

```yaml
action: tool
tool: read
path: README.md
```

```yaml
action: artifact
name: investigation.md
content: |
  # Findings
  Cite inspected evidence and distinguish uncertainty.
```

```yaml
action: finish
summary: Investigation returned to parent.
```

`path: .` and the existing directory `input` filter support discovery. Reads use the same anchored filesystem, project-root/private-path checks, UTF-8/size bounds and permissions as foreground native reads. The child cannot write project files, execute shell/checks, access the network, register another output or delegate. Policy denials and file errors return as tool results. Invalid actions receive repair feedback and the existing bounded format-repair policy; productive tool turns have no arbitrary turn-count cutoff. All physical inference requests use the parent's existing usage ledger and shared session budgets.

The child runtime receives a narrow `ChildReader` adapter, not an Engine or the parent's mutable Tools. Its process grants belong to that child instance. TUI permission prompts carry parent session/branch/step/attempt, child name and a fresh scope/request identity. Two children can wait concurrently; replying or stopping one cannot settle the other. CLI execution currently requires explicit read `allow`/`deny` policy: concurrent terminal stdin approval waits are refused rather than started without cancellable input handling. TUI `ask` is supported.

## Lifecycle and continuation

```mermaid
stateDiagram-v2
    [*] --> Prepared
    Prepared --> Inference
    Inference --> SavedResponse
    SavedResponse --> ReadWait: native read
    ReadWait --> SavedResult: result or denial
    SavedResponse --> SavedDraft: declared artifact
    SavedResult --> Inference
    SavedDraft --> Inference
    SavedResponse --> ReportRetained: finish with draft
    Inference --> Paused: failure, budget or stop
    ReadWait --> Paused: stop or scope expiry
    Paused --> Prepared: explicit continuation
    ReportRetained --> Published: all children returned
    ReportRetained --> Prepared: guidance queued before return
    Published --> ParentNextStep
```

Each named child owns its messages, pending completed response and draft inside the supervisor checkpoint. Only that child's state is replaced when a turn commits, preserving concurrent sibling progress. Its live run nonce and parent attempt appear in history. Schema **5** prevents older binaries from executing these conversations with report-only semantics; schemas 1–4 remain readable for their original use cases. A guidance update never downgrades schema 5.

Completed reads are retained with the next messages and are not repeated on ordinary continuation. If interrupted after saving the model's read action but before saving its result, explicit continuation can repeat that read; permission is requested afresh and no old authorization is restored. Reads have no project mutation to replay. Original workspace/configuration fingerprints remain fixed; drift refuses continuation rather than silently accepting a new baseline. A returned finish response with queued guidance clears its pending action, so continuation actually asks the model to revise instead of accepting the same finish again.

Parent Stop and selected-child Stop cancel local requests and permission waits. The supervisor joins the blocking read/approval worker before dropping child guards or releasing parent ownership. A resumed child gets fresh scope/request IDs. Provider cancellation still cannot establish remote billing/completion. Reports remain model-authored advice, not measured verification.

Activity cards identify child reads/progress. The existing Reviewers panel handles report inspection, selected Stop/Retry and targeted guidance. The conversation dump retains raw child responses, requested read arguments, permission decisions and results through `parallel.child-*`/ordinary permission events. Rich live child output, ordinary historical tool-rerun integration and generalized child step controls remain in GL21-D.

## Acceptance evidence and remaining scope

Synthetic provider tests exercise real native reads and parent artifact consumption; simultaneous addressed permissions with reverse answers; independent and parent cancellation; fresh authorization for a saved pending read; retained read/sibling reuse after reopening; shared-budget refusal/continuation; finish-time guidance; private/outside-path refusal and rejected write/shell/wrong-output actions. Existing native-read symlink tests and reviewer ownership/publication tests continue to apply. No paid inference or sandbox execution is needed by this profile.

This completes the next visible milestone in the [canonical checklist](63-gl021-completion-plan.md), not packages A–G as a whole. Multi-step/nested executable child graphs, command/human/check profiles, richer child interaction/recovery coverage and isolated editing/imports remain open. No scope cut has been assumed.
