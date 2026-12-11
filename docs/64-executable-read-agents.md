# Executable child workflows — GL-021 bounded runtime

Implemented on `feat/reviewer-guidance`, pending merge. The concise [execution contract](65-child-execution-contract.md) and [runnable audit example](../examples/gl021/README.md) cover the complete delivered profile. Declared read/tool-free agents, static commands, human gates, child review groups and sequential nested references are supported; private inline writers also support explicitly bound source copies; guarded CLI imports/conflict selection are implemented; workspace TUI controls are delivered; final review/merge is tracked in the completion plan. Existing review-only imports remain review-only.

Private inline writers use `agent: {tools: [read, write]}` and explicit workspace preparation/binding before inference. Their tools address only the selected private copy; live source is unchanged. Read-only and reusable child profiles below retain their original capabilities. See the [writer declaration, commands, limits and recovery contract](65-child-execution-contract.md#private-child-workspaces-and-inline-writers); writer checkpoints use schema **14**. Explicit per-file live imports require a captured proposal head and preserve native journal/child provenance; see [guarded imports](65-child-execution-contract.md#guarded-live-imports-and-competing-proposals).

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

The supervisor's `tools: []` remains required. It does not interpret actions itself. The child declaration grants only its fixed native-read profile, constrained by the parent's configured read policy. Other tool profiles, empty/duplicate lists and executable agents inside `review.children`/`review_workflow` imports are rejected before inference. Reusable single-step definitions and bounded sequential read-agent chains are supported as described below.

## Reusable child workflow definitions

A task may reference a separately maintained executable definition instead of declaring inline tools:

```yaml
# Inside review.tasks in the parent
- id: investigate
  prompt: Investigate the current goal and cite inspected evidence.
  output: investigation.md
  agent:
    workflow: inspect-project
```

```yaml
# workflows/inspect-project/workflow.yaml
id: inspect-project
title: Project inspection
start: gather
steps: [gather]
defaults:
  tools: [read]
  verification:
    type: none
```

```yaml
# workflows/inspect-project/gather.md front matter
---
id: gather
kind: agent
outputs:
  required: [report.md]
---
Read relevant project files. Return report.md with findings and uncertainty.
```

Reusable definitions support **one to sixteen agent/human/command/review steps in an acyclic success chain**, with `tools: [read]` or `tools: []`, `verification: type: none` and one unique safe artifact output per agent step. Human gates are tool-free and output-free, and the final step must be an agent. First-step inputs come from the parent task; later steps may explicitly select reports from earlier child steps. Independent/session/forward inputs, deviations, unreachable steps and other tools/verification kinds are rejected before inference. A workflow reference cannot also override `agent.tools`. Command stages use the separate static sandbox profile below; agent stages never gain shell tools. Nested sequential references use the explicit child_workflow contract below. Branching remains unsupported; reference resolution obeys the loader's cycle/depth bounds.

The child receives the supervisor's selected artifacts and project instructions. Its definition's prompt includes resolve relative to the child folder, and the parent's task prompt is appended. Model precedence is task override, child step/workflow defaults, then the existing parent verification-role fallback. Resolution does not expand the child into parent steps or copy the parent's Engine: execution still uses the independent child state and constrained read adapter.

For a single-step definition, the local export `report.md` maps only to this task's parent export `investigation.md`. The child can use either its local declared name or the supplied mapped name; arbitrary names remain rejected. Two instances may reuse the same local filename without overwriting each other. Definition workflow/step/local output are frozen in each child's saved state and visible in the report inspector/history. The conversation packet includes both source provenance and mapped output. A schema **6** checkpoint preserves that provenance and refuses older execution semantics; inline read-agent frames remain schema 5, and schemas 1–5 remain readable for their original cases. Guidance cannot downgrade the schema.

The original fingerprint still includes resolved child instructions/model and workspace evidence. Changing a child definition or included policy refuses saved continuation rather than silently combining the old conversation with a new definition. Reopening retains completed reads and sibling reports; no fresh inference is needed to reconstruct the definition's original provenance.

### Independent review groups inside a child

A reusable child may run a supplied-evidence-only review group between evidence collection and its final agent. This child-only `kind: review` exports **one bundled local report**; ordinary parent `parallel_review` steps keep their existing separate-report contract.

```yaml
# In the reusable child's workflow.yaml:
# start: gather
# steps: [gather, critique, synthesize]
# defaults:
#   tools: []
#   verification: {type: none}

# critique.md, after gather exported evidence.md:
---
id: critique
kind: review
tools: []
inputs:
  required: [evidence.md]
  from:
    - source: previous
outputs:
  required: [reviews.md]
review:
  tasks:
    - id: correctness
      prompt: Check the supplied evidence and identify uncertainty.
      output: correctness.md
      model: correctness-model
    - id: risks
      prompt: Identify risks without claiming access to unseen source.
      output: risks.md
      model: risks-model
transitions:
  success: synthesize
---
Return independent advice from the supplied evidence only.
```

The following `synthesize` agent uses `inputs.from: [{source: critique}]`, requires `reviews.md`, and produces its own declared final report. Human gates may review the bundle, and a later agent may ask the user for missing evidence. The chain must still end with an agent. The `review` stage requires no tools, `verification: type: none`, exactly one safe local output and 2–4 uniquely named review tasks with safe report labels. Files, imports and executable agents inside this group are rejected before inference; collect evidence through earlier declared stages or approved parent inputs. The child-only kind is refused in an ordinary workflow or review-only import.

Each reviewer gets its own immutable Markdown request, selected artifacts, goal, project instructions, group policy and task prompt. It does not see another reviewer's response. Reviewers have no action interpreter, tools, approval endpoints or delegation authority: even tool-shaped text remains report text. Enclosing task/wrapper model overrides win, then the review task's model, the containing step's model and the existing parent-role fallback. Every physical inference attempt uses the parent's normal pricing/usage ledger, shared budgets and provider retry/backoff path.

All root reviewer jobs and their child groups share **two locally active review-purpose inference slots**. A group processes at most two pending members at a time; it cannot multiply concurrency by nesting. Capacity is released after each provider response, before audit/backoff, and is not held during native tool approvals or human gates. A queued request checks Stop again before registering a dispatch. Stop cancels queued work and joins active requests through the same child run context; cancellation may still leave remote execution/billing uncertain. No separate child Engine or ownership lease is created.

Each returned member report is admitted independently with its saved conversation, model, stage identity and error. The group advances only after every required member is retained. The host bundles reports in declared order with report labels/models and an explicit advice-not-verification caption. Only this bundle is available to later child stages; member report labels do not publish standalone parent artifacts. Nested references qualify the group stage and bundle normally while preserving each member's exact request provenance.

Explicit continuation reuses confirmed members and completed siblings, resending only unfinished frozen requests. A transition/save failure after a complete bundle does not rerun its reviewers. If a response was dispatched but could not be saved, a later retry can incur another model charge; the central request/usage trace remains available. A bundle exceeding `session.max_artifact_bytes` is refused without partial publication; individual confirmed reports remain inspectable. Adjusting that capacity changes the saved configuration contract and requires a fresh attempt. Shared request/cost budgets may still be raised for explicit continuation under the existing budget rules.

Guidance included before preparation accompanies the frozen requests. Once prepared, they remain unchanged: later whole-child guidance is saved and passed to the next agent, without mutating in-flight requests or regenerating retained reviews. It does not provide an individual-reviewer message channel. A guidance pause records a host-built bundle as host evidence rather than fabricating an assistant reply. Inspect member progress/models/errors in Reviewers, or use `[v] Child conversation` for every saved request/report. The opened reader remains a frozen capture until explicit Refresh.

A plan containing this stage requires checkpoint **schema 13**, including when the group is nested or a later agent is waiting for a user reply. Plans without review groups keep their prior schema and serialization. This profile adds no project-writing or host-command capability; the command start/selected-Stop and privacy-isolation smokes now pass outside Codex's outer command sandbox, with Greenlight isolation enabled.

### Nested reusable executable definitions

Inside an executable child definition, `kind: child_workflow` invokes another declared sequential definition. It is distinct from the existing review-only `review_workflow`/`review.children` imports. The ordinary parent still starts the executable task through `agent: {workflow: inspect}`.

```yaml
# workflows/inspect/workflow.yaml
id: inspect
title: Reuse an evidence collector
start: delegate
steps: [delegate]
defaults:
  tools: []
  verification: {type: none}
```

```yaml
# workflows/inspect/delegate.md
---
id: delegate
kind: child_workflow
workflow: gather-evidence
tools: []
outputs:
  required: [investigation.md]
---
Collect cited evidence and state uncertainty.
```

```yaml
# workflows/gather-evidence/workflow.yaml
id: gather-evidence
title: Gather evidence
start: gather
steps: [gather]
defaults:
  tools: [read]
  verification: {type: none}
```

```yaml
# workflows/gather-evidence/gather.md
---
id: gather
kind: agent
outputs:
  required: [report.md]
---
Read README.md and register report.md with cited evidence.
```

The runtime child step is `delegate--gather`. Its local `report.md` maps to the wrapper's `investigation.md`, then to the enclosing task's parent export. Models may use their actual leaf definition's local output name or the supplied mapped output; they cannot register another invocation's report. When a reused definition has intermediate reports, those become private names such as `delegate/evidence.md`. Two invocations of the same definition retain independent conversations, qualified step IDs and reports. Only the enclosing task's final mapped report publishes to the parent, together with all required siblings.

A wrapper requires a 1–16 byte ASCII alphanumeric/hyphen/underscore ID, no tools, command, review settings or deviations, `verification: type: none`, and exactly one safe local output. Its success transition leads to the next outer step. Nested definitions retain the same allowed agent, human, command, review and child_workflow profiles, and must ultimately end with an agent report. No model can choose a referenced workflow or invent delegation.

Wrapper `inputs.from` selects only earlier outer steps; `previous` refers to the previous logical outer step. The selected reports are common input to every stage in that invocation. Nested steps may additionally select their own earlier local reports, with host mapping to qualified names. A following outer step selects the wrapper by its logical ID and receives only its declared final export, not the nested intermediate reports. Unselected outer/local reports are excluded. Selected report metadata retains original definition workflow, step and local output; command and human-decision provenance is preserved through mapping.

Prompt includes resolve against each definition's own folder. Wrapper instructions accompany its descendant stages; they do not carry into a different invocation. Model precedence is enclosing task override, outer-to-inner wrapper model (including resolved defaults), leaf step/workflow model, then the existing parent-role fallback. Root-child guidance remains addressed to the whole task and follows the existing safe-boundary rules; it is not an invocation-local message channel.

Compilation produces a bounded plan inside the **same executable child runtime**, without expanding steps into the ordinary parent Engine. The fixed parent fan-out (2–4 tasks, at most two concurrent) does not increase. There are no additional nested workers, independent leases or subtree Stop controls. Each actual qualified stage still gets a fresh scoped adapter/approval context; Stop/Continue addresses the enclosing child and preserves its completed invocations. Inspection shows qualified steps and original definition provenance.

The total expanded chain is limited to sixteen actual stages, including command/human stages. Qualified IDs must fit 64 bytes, and expanded prompts fit 8192 UTF-8 bytes. The existing loader permits the parent plus at most three referenced definitions along a path. Cycles, excess depth/expanded length, ID/output collisions, unsafe names, wrapper tool overrides and forward/external inputs are refused before inference. `child_workflow` is accepted only while loading an executable child definition, so validate the enclosing parent workflow; standalone ordinary workflows and review-only imports cannot use it to gain executable authority.

Nested plans require checkpoint **schema 12**. The resolved qualified plan, original leaf provenance, local aliases and included instructions participate in the continuation fingerprint. Reopening retains earlier invocation results and sibling reports; changed referenced definitions or includes refuse continuation. Existing plans without nested references keep their prior schema/fingerprint encoding. Command uncertainty still refuses replay; command smoke and selected-Stop validation are recorded below.

### Declared sandbox command stages

A reusable child may collect project evidence through a fixed host-configured command before a later agent interprets the output. This is a `command` stage, not a shell capability exposed to the child model:

```yaml
# In the reusable child's workflow.yaml:
# start: collect
# steps: [collect, summarize]
# defaults:
#   verification: {type: none}

# collect.md
---
id: collect
kind: command
tools: [shell]
command: cat README.md
outputs:
  required: [command-output.txt]
transitions:
  success: summarize
---
Collect project evidence without modifying the project.
```

```yaml
# summarize.md
---
id: summarize
kind: agent
tools: []
verification:
  type: none
inputs:
  required: [command-output.txt]
  from:
    - source: previous
outputs:
  required: [summary.md]
---
Explain the captured output and uncertainties. Do not equate command success with goal completion.
```

The command must be nonempty and at most 8192 UTF-8 bytes, with exactly `tools: [shell]`, `verification: type: none` and one safe, unique local output. It is literal configuration: model responses, artifacts, guidance and user replies are never substituted into it. A child chain must still end in an agent report. The host command produces no model dispatch, synthetic assistant message or model-token charge. Downstream selected artifacts retain its exact command, request identity, exit code and captured stdout/stderr. Human gates can review this saved evidence like other local reports.

The exact command passes the parent's shell policy and existing exact-command/persistent-grant confirmation flow through a fresh child-stage approval scope. Process grants do not leak to siblings or later stages. Unlike model-issued ordinary project inspection, this profile always uses the explicit shell-policy path; it does not add argument-varying auto-approval. With shell policy `ask`, live decisions require an interactive Unix terminal or attached TUI; a noninteractive CLI refuses the whole plan before dispatch. Noninteractive CLI may use explicit shell allow/deny policy. Every new command execution rechecks authorization; reusing a confirmed successful result performs no new execution or approval.

Execution reuses the ordinary Bubblewrap sandbox: read-only project, hidden private paths, no network/inherited credentials, bounded owned processes and the existing writable build cache. This is not a dependency-installed verification workspace or an isolated writing child. Commands needing project writes, host services or network may fail; there is no host fallback. The host still owns the project lease and waits for owned process cleanup on Stop. Existing quarantine/recovery rules apply if cleanup cannot be confirmed. Captured command text is capped at the smaller of 24,000 bytes and the configured artifact capacity, with UTF-8-safe truncation and a visible marker. Exit status remains separate structured data.

Before execution the supervisor durably saves a unique command intent; after confirmed completion it saves the result. A successful result is reused if transition persistence fails or the app is reopened. A nonzero exit blocks only that child and retains stdout/stderr; explicit selected-child or whole-group continuation retries that command after fresh authorization, preserving completed sibling work. Source/configuration drift still refuses saved continuation, so changed source requires a fresh attempt. No automatic retry loop is introduced.

An intent with no confirmed result—after a crash, execution/cleanup error, cancellation during execution, or failure to save the result—is **uncertain**. Continuation refuses to replay it. The inspector and conversation reader show that state and its request identity. The TUI withholds Continue and explains refusal on its keyboard route; inspect the saved error and sandbox recovery state, resolve uncertainty, then deliberately start a fresh attempt. Uncertainty is not proof the command ran, and a fresh attempt may repeat effects in writable sandbox cache. Stop during permission review records no command intent and can be continued with a fresh permission request.

Any plan containing a command stage requires checkpoint **schema 11** from the outset. The exact command/profile is retained in the resolved plan and continuation fingerprint. Read/tool-free/human plans without commands keep their previous schema and fingerprint. The real sandbox child smoke remains an opt-in supported-host check:

```sh
cargo test --locked --offline integration_child_command_real_sandbox -- --ignored --nocapture
```

An initial run on 2026-12-09 inside Codex's outer command sandbox failed to set up Bubblewrap's UID map (`Read-only file system`). Re-running the smoke outside that outer sandbox on the same Cloud computer passed with **Greenlight's own Bubblewrap isolation still enabled**. The selected-Stop smoke also passed: a marker written inside the sandbox proved payload startup, Stop joined owned process cleanup, the sibling report survived and the unconfirmed command intent refused replay. The existing privacy-isolation smoke passed in that context too. No host fallback was used. Abrupt parent-exit acceptance also passes: the real sandbox process is reaped, an injected missing-completion lease blocks recovery/claims, and explicit recovery does not replay the uncertain command or a retained sibling. Writer/workspace recovery and guarded imports are now covered by the dedicated writer/import suites and TUI acceptance.

### Tool-free planning and synthesis stages

A reusable child `kind: agent` step can explicitly set `tools: []`, or inherit that empty list from its workflow defaults. This is a separate capability profile from native read; it still uses YAML `artifact`, `finish` and `ask_user` actions, not the legacy single-call Markdown-reviewer protocol. Each agent stage still requires one output and `verification: type: none`.

For example, after the `gather` stage below, make `analyze.md` a synthesis stage:

```yaml
---
id: analyze
kind: agent
tools: []
inputs:
  required: [report.md]
  from:
    - source: previous
outputs:
  required: [evaluation.md]
---
Evaluate the supplied report. Ask for missing evidence rather than claiming source access.
```

The host supplies the selected parent evidence and declared earlier child reports. The stage has **no tool adapter**, including no native file reads; even a read action is rejected before approval or execution. Its prompt advertises only report and question actions, and repair feedback retains that profile. A later declared `tools: [read]` stage gets a fresh read adapter and approval scope. User replies, earlier grants and guidance cannot broaden either profile. The reviewer inspector names the current profile.

Tool-free stages may be first, intermediate or final, including a single-stage reusable definition, and compose with the existing pinned human gates. They retain independent conversations, model selection, questions, guidance and local output mapping. Inline `agent: {tools: [read]}` declarations keep their existing contract; use a reusable child definition for tool-free stages. An ordinary task with no `agent` remains a tool-free single-call reviewer.

A plan containing any tool-free agent stage requires checkpoint **schema 10**, including while another stage is current or a question is waiting. The resolved stage profile and tool-free prompt are part of the continuation fingerprint. Older binaries must refuse that frame. Existing read-only/human/question plans keep their previous schema and fingerprint semantics. Changing a saved profile requires a fresh attempt, rather than silently granting reads on continuation.

### Sequential steps within a child

The child definition can retain a chain without creating extra parent steps:

```yaml
# workflows/inspect-project/workflow.yaml
id: inspect-project
title: Gather then evaluate
start: gather
steps: [gather, evaluate]
defaults:
  tools: [read]
  verification:
    type: none
```

```yaml
# workflows/inspect-project/gather.md front matter
---
id: gather
kind: agent
outputs:
  required: [findings.md]
transitions:
  success: evaluate
---
Read relevant source. Return findings.md with cited evidence.
```

```yaml
# workflows/inspect-project/evaluate.md front matter
---
id: evaluate
kind: agent
inputs:
  required: [findings.md]
  from:
    - source: previous
outputs:
  required: [evaluation.md]
---
Assess the selected findings and return evaluation.md. Do not claim tests ran.
```

`source: previous` or an explicit earlier child step ID selects that step's report. Each step has one required output, so `select: all` and `select: required` coincide. Required input names must be selected. Prior local reports do not accumulate implicitly: a third step selecting only the second sees that report, alongside the original inherited parent artifacts, rather than every earlier local report. Each new step gets a separate action conversation and only its current instructions; the frozen future execution plan is not inserted into model context.

Intermediate reports and confirmed conversations stay inside the child's saved state. Only the final report maps to the parent's declared task output; an intermediate step cannot return early under the final parent filename. No report is published to the parent until every required child finishes. Each step uses task model override, then its own step/workflow defaults, then the existing verification-role fallback.

Completing a non-final step saves its report/conversation and the next step's prepared conversation in the same transaction. Guidance admission and this transition decision share that transaction: guidance already queued at finish pauses/revises the current step instead of silently advancing. Applied child guidance follows subsequent child steps without broadening tools. If persistence fails, the saved finish remains pending; reopening can commit the transition without another first-step inference or read. The original fingerprint includes **all** resolved step instructions/models/input mappings, including future steps, so edits cannot silently alter a partially completed child.

A chain uses checkpoint schema **7**. Earlier schemas retain their original semantics. Current workflow/step and completed-step count appear in the child inspector, and transition cards identify the completed and next steps. Child run identity stays stable across steps, while each step gets a new approval scope and private process grants. A first-step Allow for this process answer does not authorize later-step reads. Stop/reopen on a later permission wait retains earlier steps and asks afresh for the unfinished read.

The configured conversation-byte budget bounds the whole retained child chain: frozen plan, completed conversations/reports, active conversation and guidance. The existing per-response/report limits and shared physical-request/session budgets still apply. No productive-turn count cap is added. Static command/review stages, sequential nested references and inline private writers are delivered in the profiles described above. Arbitrary branching remains unsupported.

### Human gates inside a child

Insert an explicit human step between reading and analysis. The child retains one execution identity and the parent retains project ownership throughout the wait:

```yaml
# workflows/inspect-project/workflow.yaml
id: inspect-project
title: Gather, review, evaluate
start: gather
steps: [gather, review, evaluate]
defaults:
  tools: [read]
  verification:
    type: none
```

```yaml
# workflows/inspect-project/gather.md front matter
---
id: gather
kind: agent
outputs:
  required: [findings.md]
transitions:
  success: review
---
Read relevant source. Return findings.md with cited evidence.
```

```yaml
# workflows/inspect-project/review.md front matter
---
id: review
kind: human
tools: []
inputs:
  required: [findings.md]
  from:
    - source: gather
transitions:
  success: evaluate
---
Review the gathered evidence before continuing.
```

```yaml
# workflows/inspect-project/evaluate.md front matter
---
id: evaluate
kind: agent
inputs:
  required: [findings.md]
  from:
    - source: gather
outputs:
  required: [evaluation.md]
---
Assess the approved gathered evidence. Do not claim tests ran.
```

Human steps require explicit empty tools when overriding read defaults, `verification: type: none` and no outputs/commands. Gates may appear first (including a question-only confirmation with no documents), or between agents. A gate cannot be the final step because the child must return an agent report. A later input selector names the producing agent, not the output-free human gate; `source: previous` immediately after a gate is rejected. Gates count toward the sixteen-step bound.

The TUI shows a **Child human checkpoint** with the full question and exact selected input bodies. This selection includes inherited approved parent artifacts and declared earlier child reports. Documents point to a real child-review snapshot event, not fabricated artifact versions. The existing document reader, Copy/editor, Help, approve/decline and read-only-while-inspecting behavior applies. The child panel shows Waiting for human decision and supports Stop. Human steps dispatch no model request and grant no tool permissions.

Each request pins the child job, gate step, parent attempt/owner/run, original fingerprint, exact question/report bodies and a hash of this child's prepared state. A sibling's progress does not invalidate it. Displayed-body changes, a replaced/settled request, changed child state, branch/attempt/owner changes or subsequent source/configuration drift cannot authorize progression. The backend rechecks after the answer. A positive decision records `parallel.child-gate-approved` and the following prepared step together in the supervisor transaction; persistence failure rolls both back. Downstream selected reports retain references to the exact human approval event. Approval is acceptance of those snapshots, not measured verification.

Decline pauses this child with previous work retained; explicit continuation asks again. Stop expires the wait and joins its worker before releasing ownership. Unanswered permissions/decisions are never restored; reopening creates fresh scope/request IDs. Successfully committed gates are retained and not asked again. Guidance queued during a wait invalidates progression under the old review: it is attached at the safe boundary, the child pauses, and a fresh review includes the new guidance before proceeding. Guidance and tools cannot invent an approval.

Gated definitions use schema **8**; read-agent-only chains stay at schema 7 and earlier profiles retain their versions. The stage kind is an explicit Agent/Human enum, defaulting to Agent for old snapshots. Gate transport uses the same scoped endpoint/reply router as tools. A dedicated child pin validator serves both the TUI and the backend without treating local child reports as already-published parent artifacts.

Human gates require an attached TUI or interactive Unix terminal. CLI decisions are serialized and labelled by qualified child/stage, show saved review documents with control characters escaped, and observe cancellation/context expiry while queued or reading. A noninteractive CLI refuses a gated group before inference. Freeform child questions/replies use the separate saved-question protocol below; command/review child stages are implemented profiles.

### Model-triggered questions and literal replies

Every read-agent child can ask for clarification or user-run evidence, without an extra tool grant:

```yaml
action: ask_user
input: |
  Please run the service check yourself and paste its output.
```

This is a child interaction action, not shell execution or an approval request. The host generates a unique question ID, saves the actual assistant action and question, and pauses this child before another provider request. Siblings can finish. No live process or terminal stdin reader is held waiting for a reply. An unanswered question remains inspectable after Stop, exit or reopening; continuing it without an answer makes no model request.

In **More → Reviewers**, select the waiting child and use **[r] Reply to selected child**, or open its full question and use the same visible Reply action. The composer shows the child recipient and question. Replies have a separate exact question identity from general **[g] guidance**; stale drafts cannot silently answer a new question, child, branch or attempt. Leading/trailing whitespace, newlines and slash-prefixed text are delivered verbatim as one user message, not interpreted as Greenlight commands.

Sending saves the reply first. If this TUI has no active workflow worker and project execution is available, it starts the selected child's saved continuation. While another worker is active, the reply remains queued: after it stops, select the child and use **[t] Continue selected reviewer**. The child panel distinguishes Waiting for your reply from Reply saved · continue child. Other unfinished children are not dispatched by a selected continuation. No reply grants file, shell, network or verification permissions.

The CLI can inspect and answer the same saved question:

```sh
greenlight reviewers SESSION --job CHILD
greenlight reply-child SESSION CHILD QUESTION_ID --message-file service-output.txt
greenlight continue-reviewer SESSION CHILD
```

`reply-child` only saves the reply; it does not dispatch. Use the exact ID shown in the full question. The file is explicit user input, read as bounded UTF-8 data (up to 32 KiB). The API/TUI applies the same nonempty, 32768-byte limit; questions support 1..8192 bytes. The message is preserved, rather than trimmed. Only one reply is accepted per question. A follow-up question gets a new host-generated ID even if its wording repeats.

Replies are durable inbox events bound to session/branch/parent attempt/child/question. Saving while siblings run does not mutate the owner's in-memory frame or its dispatched messages. Under the parent execution lease, continuation appends the literal reply, clears the question, saves its real reply-event reference and records acknowledgement in one transaction. Failure restores the question and leaves the reply queued; repeated continuation neither loses nor appends the reply twice. Existing source/configuration drift and budget checks still gate inference. The question and required-child barrier cannot be bypassed by general guidance, model output or a wrong/stale reply ID.

Question-bearing and answered-question frames use schema **9**; reply provenance remains across later child steps. Raw questions/replies and acknowledgement links are retained in history/dumps. These are user-provided evidence, not measured verification. The system prompt now advertises this child-only action; changing that contract participates in continuation fingerprints, so an older prepared conversation may require a fresh attempt rather than being silently rebaselined. Older snapshots remain inspectable under their original versions.

The dedicated `child_question` inbox/acknowledgement logic is separate from permission prompts. Human yes/no gates support TUI and interactive Unix CLI; freeform child questions support TUI and explicit saved-question CLI replies. Questions do not consume the eight-message general-guidance quota, and productive turns have no arbitrary count cap. Resource and shared inference budgets remain in force.

### Inspect one child's full recorded conversation

In **More → Reviewers**, select a child and use **[v] Child conversation**. The report/question reader also offers the same action. It opens a captured, read-only view with the child's current step/model, complete saved messages and tool results, earlier completed step conversations/reports, human decision references, pending raw responses, current drafts, retained reports and recorded diagnostics. The list puts the current child step before long model/output names so it stays visible in narrow terminals.

The reader also shows attributable model request/response and provider failure/retry records. Requests belong to this child only when both the exact prepared context's `review_job` and the model-call ledger's attempt agree. Scope is bound to the selected session, branch and attempt; reused child names in later attempts cannot mix their transcripts. Returned model text is labelled as such: it does not prove a tool ran. Host tool result messages and scoped events provide the execution evidence. Human steps are labelled as host gates, without invented model requests or assistant answers.

Queued replies/guidance have a separate **NOT YET DELIVERED** section, derived from actual acknowledgement events. They are not inserted into the saved conversation merely because someone queued them. Inbox records after a pause's end marker are included in that attempt; a later attempt remains excluded. Provider diagnostics are the retained, capture-sanitized values. Missing payloads are labelled unavailable; a separately retained report is not silently substituted for a missing provider response. Private reasoning and in-flight tokens are not reconstructed.

The view freezes at its captured event boundary. Ordinary repaint/refresh does not reload traces or move the text while you read. **[R] Refresh child conversation** captures newer evidence for the same child/attempt. If the group changed, the old reader stays intact and becomes historical; go Back, then Refresh reviewers to select the new group. Copy/editor use the exact opened body. Opening, refreshing and copying make no provider request or workflow change.

Equivalent CLI inspection:

```sh
greenlight reviewers SESSION --job CHILD --conversation
```

`--conversation` requires an explicit `--job`; it never silently chooses another child. This is a full bounded rendering using `limits.export_bytes`: excess output is refused, rather than returning an unmarked partial transcript. The existing session-wide dump remains useful for legacy or uncorrelated records. No checkpoint schema or execution permission changes are introduced by this reader.

## Child protocol and authority

The model emits one child action per response: native read, `ask_user` as described above, artifact, or finish:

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

The child runtime receives a narrow `ChildTools` adapter, not an Engine or the parent's mutable Tools. Its process grants belong to that child instance. TUI permission prompts carry parent session/branch/step/attempt, child name and a fresh scope/request identity. Two children can wait concurrently; replying or stopping one cannot settle the other. Interactive Unix CLI supports `ask` through a single foreground reader with revocable child contexts; queued/active waits remain cancellable and partial/typeahead input is flushed between decisions. A noninteractive CLI still requires explicit read `allow`/`deny` policy. TUI `ask` retains addressed per-request mailboxes.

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
    SavedResponse --> ChildStepSaved: finish non-final step
    ChildStepSaved --> Inference: independent next-step conversation
    SavedResponse --> ReportRetained: finish final step with draft
    Inference --> Paused: failure, budget or stop
    ReadWait --> Paused: stop or scope expiry
    Paused --> Prepared: explicit continuation
    ReportRetained --> Published: all children returned
    ReportRetained --> Prepared: guidance queued before return
    Published --> ParentNextStep
```

Each named child owns its messages, pending completed response and draft inside the supervisor checkpoint. Only that child's state is replaced when a turn commits, preserving concurrent sibling progress. Its live run nonce and parent attempt appear in history. Inline agents use schema **5**, reusable single-step definitions schema **6**, sequential read-agent children schema **7**, gated children schema **8**, and questions/answers schema **9**. Older schemas remain readable for their original cases. A guidance update never downgrades the saved execution version.

Completed reads are retained with the next messages and are not repeated on ordinary continuation. If interrupted after saving the model's read action but before saving its result, explicit continuation can repeat that read; permission is requested afresh and no old authorization is restored. Reads have no project mutation to replay. Original workspace/configuration fingerprints remain fixed; drift refuses continuation rather than silently accepting a new baseline. A returned finish response with queued guidance clears its pending action, so continuation actually asks the model to revise instead of accepting the same finish again.

Parent Stop and selected-child Stop cancel local requests and permission waits. The supervisor joins the blocking read/approval worker before dropping child guards or releasing parent ownership. A resumed child gets fresh scope/request IDs. Provider cancellation still cannot establish remote billing/completion. Reports remain model-authored advice, not measured verification.

Activity cards identify child reads/progress. The existing Reviewers panel handles report inspection, selected Stop/Retry and targeted guidance. The conversation dump retains raw child responses, requested read arguments, permission decisions and results through `parallel.child-*`/ordinary permission events. Rich live child output, ordinary historical tool-rerun integration and generalized child step controls remain in GL21-D.

## Acceptance evidence and remaining scope

Synthetic provider tests exercise real native reads and parent artifact consumption; simultaneous addressed permissions with reverse answers; independent and parent cancellation; fresh authorization for a saved pending read; retained read/sibling reuse after reopening; shared-budget refusal/continuation; finish-time guidance; private/outside-path refusal and rejected write/shell/wrong-output actions. Existing native-read symlink tests and reviewer ownership/publication tests continue to apply. No paid inference or sandbox execution is needed by this profile.

This section records the initial read-agent milestone. The [canonical checklist](63-gl021-completion-plan.md) now records all delivered bounded profiles, interaction/recovery acceptance and isolated editing/imports. Arbitrary graphs, reusable writers and child verification commands beyond the declared static command profile remain unsupported.

## Mixed recovery and publication failures

A child waiting for a reply can coexist with a sibling paused by a provider failure. Replies and guidance remain addressed inbox records until their selected child continues; continuing its sibling does not deliver them. The existing project/definition fingerprint still applies after input is queued. A changed source refuses continuation without inference, and neither a queued reply nor guidance approves that change.

Finished child reports stay private until every required child finishes. Final report publication and the verification checkpoint share a database transaction. If an artifact insert, checkpoint save or commit fails, no partial parent report batch is retained. The supervisor also restores its prior in-memory frame on checkpoint/commit failure, keeping the runtime consistent with the durable child state. Explicit continuation can publish the saved reports without repeating child model calls or confirmed reads. This is a local publication guarantee; it does not promise exactly-once remote inference or eliminate uncertain provider billing.

The scripted mixed-state acceptance exercises both child continuation orders, reopening with queued inputs, source drift, confirmed-result reuse, single acknowledgement per input and a failing final report batch. Separate fault injection exercises checkpoint failure and a deferred database constraint failing commit. These cases add no tool authority, child profile or automatic retry policy.
