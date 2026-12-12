# GL-037 — Workflow progress and conversations

**Design and delivery plan, 2026-12-11. Implementation is incremental; the delivery status below distinguishes implemented slices from planned ones.** This is the next usability and recovery cleanup package, before broader GL-022 features. It consolidates the manual Ollama audit feedback into one reviewable plan. [Current controls](11-tui.md) describe what works today; [TODO](../TODO.md) tracks delivery.

## Acceptance update — 2026-12-12

The user accepts the current pass as good enough for now. GL-037 is ready for review/merge; `feat/ollama-local-test-kit` remains unmerged. Further changes to the primary interaction model are a separate [chat-first and application-boundary brief](69-chat-first-ui-boundary.md), tracked as GL-039 after the GL-038 decoupling prerequisite. Earlier pending-acceptance notes below describe intermediate checkpoints, not the current backlog status.

## Delivery status

Implemented on `feat/ollama-local-test-kit`, unmerged: dedicated **[4] Inbox**, current-session/project scope, identity-based request counts and direct scoped actions; default recorded-stage/child activity grouping with expandable supporting records; typed evidence and exact raw access; Assistant/You question/reply messages with captured prior exchanges; explicit code copying and private text-file fallback; uniform resting buttons and initial Inspect evidence focus; compact navigation and child-only workflow labels. **[a] Answer question** remains the direct current-session shortcut. Esc preserves drafts and unresolved requests.

Project Inbox loads up to 128 sessions and says when truncated. Live decisions owned by another process are explicitly unavailable with unknown count; their authorizations cannot be recreated from saved history. Conversation previews retain at most nine exchanges/64 KiB, with an omission notice and full dump access. Legacy/partial history is labelled and never supplies inferred progress. User acceptance testing and merge remain pending; this package does not add a scheduler or automatic tool retries.

## Manual feedback follow-up — 2026-12-12

The first full pass passed automated checks but the user’s real screenshots showed ambiguous request/process navigation and insufficient hierarchy. The follow-up adds shared location banners across tabs/readers/conversation modals, explicitly named agents, Right/Left drill-down with boxed activity records, and distinct tool/result/format-error counts. Enter on a current unfinished agent consistently opens its chat; paused agents without a question receive a guidance editor showing their latest recorded reason. Esc returns to the same Inbox/request or originating agents/activity view. Requests and agents are labelled separately, the Inbox badge is red and its tab uses the shared style. Primary agents actions omit Guide; reports and technical transcripts stay in More. The selected tab is explicit navigation state, with originating tabs carried in the Back stack.

Automated coverage includes the two-paused-agent case, truthful failure counts, exact evidence surviving polling, no tool/model dispatch on navigation, draft preservation, and tab/badge rendering. **Manual acceptance remains open; this follow-up is unmerged.** It does not repair the local model’s protocol compatibility by pretending failed responses succeeded.

## Conversation details follow-up — 2026-12-12

A visible **[D] Conversation details** action in chat and activity inspectors opens the existing forensic transcript directly, with exact inputs expanded per recorded dispatch. Esc restores the chat's draft and reader position. Copy code moves to the chat's top controls to keep the footer readable. The submitted local-model trace shows repeated malformed output despite delivered feedback; [the review](68-local-model-protocol-review.md) separates demonstrated model adherence failures from nested naming/tool-diagnostic design issues. GL-022 tracks that protocol work; opening details introduces no inference, partial action parsing or retry.

## What the normal view should answer

1. What meaningful part of my request is being worked on?
2. Who needs something from me, and what exactly are they asking?
3. What happened, what changed, and what evidence supports the result?
4. What can I do here, using the controls actually on screen?

A native read, checkpoint write or runner restart is supporting evidence, not the primary unit of progress. The main view should show the declared workflow stages and child tasks. Tools and engine records remain available underneath them. Do not invent progress percentages or expose private reasoning as a work plan.

## Evidence from the manual test

| Observed problem | Consequence | Proposed correction |
| --- | --- | --- |
| Numerous `child-turn`, prepared/returned events and runner records | A user cannot tell whether the audit is collecting evidence, reviewing or waiting | Group by workflow attempt, child and declared stage; collapse supporting records |
| Generic Continue dominates unanswered questions | Repeated continuation returns to the same blocker | Show the pending question count and direct Reply action |
| Questions are hidden behind More → Reviewers | Users cannot discover the required action | Persistent in-app attention entry and visible Children control |
| Reply editor truncates Question to one line | Users must answer text they cannot read | Full scrollable message bubble beside/above the reply editor |
| Profile, nested IDs and disclaimers precede the question | The useful sentence is buried | Compact role/status header; technical identity in Details |
| JSON and appended system prompts fill the inspector | Error evidence looks like an assistant question or report | Typed field rendering and a distinct raw-evidence reader |
| A recommended button is colored but not focused | Users cannot predict what the keyboard will activate | One resting style and one actual focus style |
| Copy exports an entire technical reader | A requested command must be retyped or extracted manually | Copy message / Copy command, independent of metadata |
| Recovery repeats a whole system prompt after malformed output | Multiple examples add noise without fixing the response | Exact failed output and parser error, with a short generic reminder |

## 1. Group activity around recorded work

Keep **[1] Activity**, **[2] Artifacts**, **[3] Edits** and the existing Sessions/Details/Help shortcuts; add the agreed **[4] Inbox** for user requests. Activity opens in a grouped progress view. It must not default to the raw event stream.

The grouping hierarchy is:

```text
Audit the calculator
  Review                                      Waiting for 1 answer
    Correctness
      Gather                                  Completed
      Critique                                Completed
      Confirm                                 Approved
      Summarize                               Needs your answer
    Safety
      Gather                                  Response format problem
  Conclude                                    Not started
```

These labels come from configured workflow/task/stage names and recorded transitions. A workflow with only one agent step still has one truthful stage: do not infer an implementation plan from its individual read/write calls. Display a model-authored activity title only as **Agent intent**, separate from host-recorded state.

Within a stage, show a compact summary such as `3 reads · 1 report saved · 2 format errors`. Enter/click expands supporting calls and outcomes. Tool entries are correlated request/result pairs, with actual paths, exit status, errors and relevant output. Expanding one does not expand the entire history.

Routine lifecycle/checkpoint/context/usage records live under **Technical events**, collapsed by default. Errors, uncertain effects, pending questions and required decisions remain visible in the stage summary even when their individual records are collapsed. Unknown/legacy records appear under **Other recorded events** with their count; do not drop them or guess their stage.

Grouping must preserve these boundaries:

- Different sessions, branches, attempts and repeated visits to a stage stay distinct. Sibling events can interleave without sharing a conversation or outcome.
- Runner stop/start cycles within the same stage are supporting lifecycle evidence, not extra semantic steps. Explicit retries remain visible as separate execution episodes inside that stage.
- A returned draft is not stage completion. Approval is not measured verification. A completed workflow is not proof the user's goal was achieved.
- Counts cover loaded records only. Partial history is explicitly labelled; fetch more evidence on demand rather than implying the whole session has been scanned.
- Selection binds stable identities. Background updates cannot move focus onto a different child/question or cause a held click to act on a new item.

### Default density and responsive layout

At wide widths, use roughly one-third for the progress tree and two-thirds for the selected content/live output. Keep child/stage and status on one concise row. Avoid allocating half the terminal to a flat two-line event list.

Enter/click deliberately opens the selected inspector. While it is open, it follows deliberate selection as previously agreed. While running, the output region can show the existing live preview; distinguish it from saved/validated results. Do not replace a reader or scroll position the user is inspecting merely because another event arrives.

At narrow widths, show a full-width progress list, with Enter opening a full-width reader and Esc returning. The question and reply editor use the full available width rather than becoming two tiny columns. At very short sizes, retain explicit scrolling and clear viewport ownership instead of clipping the question or send controls.

## 2. Make attention visible and actionable

### Dedicated Inbox tab — accepted direction

The Inbox is the intended single place to find everything the project is waiting for the user to do. The direct [a] Answer question action opens a current child question in a dismissible conversation modal, with a persistent banner/count. It is not another view of every technical event. **[4] Inbox (N)** opens it directly; the count represents unresolved requests, deduplicated by actual request/question identity. Keep it visible alongside Activity/Artifacts/Edits, using an explicit labelled overflow at narrow widths rather than silently dropping it.

Group entries by session and requester, with the meaningful stage, request type, age/status and a short question/decision excerpt. Default to the current session initially, explicitly labelled; eventual project-wide visibility must also expose pending requests from other sessions rather than claiming that a current-session count covers the whole project. Project scope needs bounded loading over current saved states, not full history scans on repaint. Show source freshness/unavailable state when another session cannot be inspected.

Include child and parent questions/clarifications, human checkpoints, live tool permission requests, provider retry/stop decisions and required recovery actions that existing runtime state actually exposes. Saved replies awaiting dispatch remain visible as queued, with their correct next action. Completed/expired/stale requests are not actionable; historical evidence remains in the normal recorded readers. Permission requests are ephemeral: reopening the app never reconstructs an unanswered authorization as a live grant.

Opening an Inbox row selects the exact session/branch/request and opens its existing question, review or diagnostic surface. It never replies, resumes, changes grants or confirms by itself. A permission/human dialog keeps its input priority. New entries can update the badge and notify without stealing an active editor or moving a selection; held clicks and stale drafts must not retarget. Dismissing a notice or reading a row does not resolve its underlying request. Resolution follows host evidence, not a local “mark done” flag.

The persistent attention entry below is a shortcut into this Inbox; Children remains the place for child progress/conversation/guidance. This replaces the earlier assumption that an expanded More/Reviewers menu alone would make questions discoverable. The Inbox is implemented as a read-only projection of saved requests and this process’s live decisions.


The compact workspace header shows the overall status plus an attention count, for example **Running · 1 answer needed**. A sibling may still be running while another child waits. An in-app notice announces a new question once; a persistent labelled indicator remains until the recorded state changes. No desktop service, external notification or permission is required for this increment.

A visible **Children [B]** action opens the existing child panel, renamed in the UI for all executable/review profiles. Internal names and CLI commands can remain unchanged. The attention entry opens a compact list if several children need input; with one question it opens that exact question. Do not bury this under More. Distinguish:

| State | Visible wording | Useful action |
| --- | --- | --- |
| Unanswered model question | Correctness needs your answer | Reply |
| Reply saved, worker busy | Reply queued; not delivered yet | View reply; Continue when available |
| Human checkpoint | Review this saved evidence | Inspect evidence, then explicit decision |
| Tool permission | Permission requested for this command/path | Existing scoped permission dialog |
| Invalid model action | Safety paused: response format error | Inspect failed response |
| Provider failure | Provider request paused | Existing request diagnostic/retry |
| Stopping/uncertain effect | Stop requested / outcome uncertain | Inspect outcome/recovery guidance |

A notification never sends, continues, approves or steals an active text editor's focus. Navigation and questions do not replace higher-priority permission/human dialogs. Exact session/branch/question IDs remain authoritative behind the display names.

When **Needs attention** itself opens, genuinely focus **Inspect evidence** by default. This is safe focus, not activation. Once the user opens a specific unanswered question, Reply is its explicit next action; it must not be a generic request retry. Preserve separate approval/confirmation rules.

## 3. Use a messenger-style question and reply reader

Use simple built-in avatar badges, explicit role labels and bordered message blocks. No custom portraits, sixel/Kitty images or terminal-image dependency. `[A]` and `[U]` work as plain-text fallbacks. For executable children the bot label includes the child name.

Illustrative wireframe; colors and true terminal wrapping must be checked in Ratatui before calling it implemented:

```text
Greenlight / checkout                Needs attention · 1 answer needed
[1] Activity  [2] Artifacts  [3] Edits     [B] Children  [h] Help

Correctness / Summarize                          Waiting for your reply

[A] Assistant · Correctness
    ╭────────────────────────────────────────────────────────────╮
    │ Which checks did you run? Please paste the output from:     │
    │                                                            │
    │ python3 -m unittest -v                                      │
    │                                                            │
    │ If you ran no additional checks, say so.                    │
    ╰────────────────────────────────────────────────────────────╯
    [C] Copy message    [Copy command]

[U] You · Draft
    ╭────────────────────────────────────────────────────────────╮
    │ No additional checks beyond the unit tests.                 │
    │ …                                                          │
    ╰────────────────────────────────────────────────────────────╯

[Send reply]  [Esc] Back                         [Details]
```

Full question content remains available while composing. Long messages wrap and scroll; never substitute an ellipsized one-line preview for the only visible question. Show a short relevant conversation with earlier messages collapsed/scrollable, not the entire system prompt or all internal tool exchanges. The full recorded child conversation remains an explicit evidence reader.

User bubbles use the agreed blue role color; assistant prose uses readable neutral text with a clear role/header. Cyan indicates actual focus, amber attention, red errors, green recorded positive outcomes. Pending/queued/delivered labels come from host evidence. A failed send keeps the draft and explains the issue. No bubble may say delivered merely because text was saved.

The reply surface remains bound to the exact child question. A newer question never inherits an older draft automatically. Stale sends preserve the draft and require explicit rebinding. Questions and replies do not grant tool permissions. IDs, profile, model, stage provenance and attempt/checkpoint metadata are available in Details, not repeated above every message.

Use terminal-supported bold, borders, spacing and color. The app cannot choose arbitrary fonts in the user's terminal. Color and avatar glyphs never carry meaning without text labels.

## 4. Render evidence instead of dumping JSON

For known event types, parse a typed presentation of the fields a user needs. Example:

```text
Response format problem · Safety / Gather
The model returned more than one action in a response.
No rejected action was executed.
3 consecutive invalid responses; automatic format recovery paused.

[Failed response] [Parser error] [Raw event] [Copy]
```

The host does not always have a typed “multiple actions” error; show that sentence only when the parser explicitly reports it. Otherwise display the actual error, for example `missing closing YAML fence`. Do not guess intent to make an error sound friendlier.

Keep three things distinct: **model output**, **host validation/tool result**, and **user message**. Appended prompt text is not an assistant reply. Valid JSON fields, model-authored Markdown, command output and raw event text need different renderers. Prefer readable field labels and code blocks; enable raw JSON/system-message inspection explicitly. Unknown/malformed records get a truthful fallback, not an empty panel.

A “report saved” or “step complete” card shows the relevant conclusion and evidence links. It must not claim tests passed from report prose, a human statement or a no-check policy. Native edits and guarded imports stay linked to their journal evidence.

## 5. Make copying and input predictable

- **Copy message** exports the exact opened message body without its labels/IDs. Keep a separate full-record/export action for technical evidence.
- **Copy command** appears for a well-defined code block/command item. If several are present, let the user choose the exact block; never reconstruct a shell command from prose. Copying never runs it.
- Use existing asynchronous clipboard support with visible success/failure. Provide read-only export through the existing editor/file path when no clipboard utility is usable. Show how to toggle mouse capture for terminal selection.
- Preserve whitespace/newlines and the full body beyond the visible viewport. Pasting remains literal, cannot trigger shortcuts, and never sends or approves. Carets blink; arrows navigate the editor while typing.
- Enter sends only when the reply editor/send action owns input. Alt+Enter/Ctrl+J inserts a newline. Enter in a permission/import/revert decision remains inert as already required. These distinctions must be visible in the relevant Help context.

## 6. Use one button focus language

All buttons have the same resting style. Only the actually focused button receives the focus highlight; no separate primary/recommended color. The initial focus must agree with the rendered highlight, including Inspect evidence on Needs attention. Warn about destructive actions with explicit text/icons and the surrounding dialog, not another competing button-selection color.

Arrow keys, Tab/Shift+Tab and mouse remain sufficient. No F keys or j/k/l/m navigation. Existing h Help remains. Every visible shortcut must work in the layer displaying it. The observed More-menu inconsistency (letter shortcuts shown but ignored) is now fixed for the displayed action set; retain that behavior while restructuring the menu.

Keep the footer to a few immediate actions. Move technical exports and provenance into Details/technical submenus. Help lists complete controls. Separate keyboard focus from semantic selection (the currently opened stage) using labels/borders as well as color, so tabbing does not appear to change the workflow target.

## 7. Simplify format-recovery feedback

Retain the complete failed model output, exact parser/validation error and their correlation in existing history. For the corrective request, provide the error plus one short generic reminder to emit exactly one valid action. The prior assistant response already contains the failed output; do not append another full copy or the entire system prompt each time.

Do not infer which action the model “really meant”, split a multi-action response, close fences automatically or execute a partially parsed action. Keep the existing format-repair pause distinct from productive-turn limits. Context/byte limits still apply. Existing authority constraints and tool-result messages remain unchanged.

Shorter feedback does not guarantee a local model will comply. Test host behavior deterministically and inspect a real-model result only when the user resumes testing. Do not treat repeated identical text as proof of cache misuse or context truncation without transport evidence.

## Screen-by-screen changes

| Surface | Normal content | Secondary evidence/actions |
| --- | --- | --- |
| Session workspace | Goal/status, semantic progress, attention entry | Technical run identity, accounting, raw history |
| Activity list | Stages/children and meaningful outcomes | Expand stage → tools → technical events |
| Activity inspector | Typed result/error/question body | Raw event, original model response, provenance |
| Child list | Name, stage, status, pending question excerpt | Model/profile/output mapping |
| Child question/reply | Role bubbles, full question, draft and Send | Prior messages, IDs, captured conversation |
| Needs attention | Actual cause and focused Inspect evidence | Scoped recovery, full diagnostics |
| Human/tool decision | Existing exact evidence and explicit decision | Help above it; no implicit decision |
| Result overview | Conclusion, edits, verification and uncertainty | Full report/raw evidence |
| Workflow picker | Startable entries; reusable definitions identified | Configuration errors distinguished from child-only definitions |
| Artifacts/Edits/Workspaces | Existing review/import safety and selection | Consistent focus styling, copy and provenance links |

The workflow-picker label is a small follow-up within this pass: `gl021-worker` is a child-only definition, not simply broken configuration. Detect this from existing loader/validation context, not a filename convention. Do not silently hide invalid root workflows.

## Implementation approach and boundaries

Extend the existing read-only activity projection (`activity_cards`) with a small grouped view model. Reuse child snapshots and request/result correlations, current renderers/theme, addressed reply composer, shared action metadata/decision-layer routing and clipboard/export worker. The UI projection must not become a second runtime state machine.

Implementation anchors: [activity projection](../src/activity_cards.rs), [child details](../src/tui/details.rs), [reply composer](../src/tui/compose.rs), [actions/decision layers](../src/tui/actions.rs), [shell controls](../src/tui/shell.rs), [input routing](../src/tui/routing.rs), [theme](../src/tui/theme.rs), [copy/export](../src/tui/exports.rs) and [child format recovery](../src/parallel_review.rs). Ratatui's existing layouts, bordered blocks, styled text, lists, clear overlays and scrollable readers can express this proposal without adding a widget framework.

Grouping is a deterministic presentation over recorded evidence: no new model calls, scheduler, separate Engine, database migration or persisted inferred progress. Parse known event payloads once per history revision where practical. Retain the existing history window/limits; avoid rebuilding an unbounded session on each repaint. Use a few cohesive functions/types rather than one wrapper per event or a general UI framework.

Questions, drafts, worker results, selected stage and raw evidence retain their own scope boundaries. Reuse original immutable records for copy/export. Do not weaken write/import/approval checks to simplify the UI. Do not change runtime behavior merely to match a mockup.

## Ordered delivery and review gates

| Package | Deliverable | Review/acceptance |
| --- | --- | --- |
| A. Message and blocker clarity | Typed error/question readers, concise repair feedback, distinct waiting/queued/protocol states | Regression cases preserve raw failures and never execute rejected actions; no system-prompt spam |
| B. Semantic activity | Stable stage/child grouping, collapsed tool/technical evidence, raw-history access | Interleaved children, retries, branch/attempt separation, legacy/partial history and bounded refresh |
| C. Inbox and direct actions | Dedicated [4] Inbox, truthful scope/count, visible questions/decisions and correctly addressed Reply | New questions during running work are visible without stealing typing or answering siblings |
| D. Message reader and copying | Avatar/role bubbles, full question during reply, copy message/code, truthful send status | Long multiline/Unicode text, clipboard failure, narrow/short layouts, stale questions and preserved drafts |
| E. Focus and navigation consistency | Single button style, correct initial focus, compact actions, functional displayed shortcuts | Keyboard and mouse agree; fresh presses only; no hidden focus stops or accidental decisions |
| F. Integration review | Actual Ratatui captures of every changed state, current Help/manual guide, required checks | Compare rendered output against proposal; distinguish scripted tests from live-model observations |

Packages may share a commit where separation would create a temporary broken interface. Do not add a new subsystem to make the packages look independent. Prioritize a usable path from a waiting child to a readable question and an answer; do not spend the pass only recoloring the existing JSON dump.

Before implementation, review this proposal. Then land small complete slices with actual Ratatui TestBackend captures at 80×24 and 120×40, including attention while a sibling runs, long questions with an active draft, multiple questions, protocol pause, malformed/unknown events and a clipboard failure. Validate code paths with scripted data, full relevant checks and no paid inference. User-driven Ollama testing can follow when the user is ready; another test session is not a prerequisite for drafting or implementing these already-observed fixes.

## Definition of done

A user can identify the current meaningful stage, notice and answer the right child's full question, copy a requested command without retyping, and inspect what the model/tool actually returned. Routine engine records no longer dominate the default workspace. Every layer communicates real selection/focus and offers usable contextual actions. Full technical evidence remains accessible, and approvals, uncertainty and measured verification keep their existing meanings.
