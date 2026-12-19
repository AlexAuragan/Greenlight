# Actual Ratatui render captures

These PNG/SVG/text files come from the application's `view::draw` through Ratatui's `TestBackend`, with fictional run, failure and accounting fixtures. They are **actual implementation renders**. Superseded proportional mockups have been removed; their history remains in Git.

Each source cell's text, foreground, background and bold flag is copied to the image at its original grid position. The image renderer does not reposition widgets or add UI elements. PNG/SVG font rasterization can differ from your terminal; the `.txt` files show the exact character grid. These captures do not demonstrate interaction or substitute for PTY tests.

| View | 80×24 | 120×36 | 40×14 fallback |
| --- | --- | --- | --- |
| Result overview | [PNG](result-80x24.png) · [text](result-80x24.txt) | [PNG](result-120x36.png) | [PNG](result-40x14.png) |
| Artifacts | [PNG](artifacts-80x24.png) · [text](artifacts-80x24.txt) | [PNG](artifacts-120x36.png) | [PNG](artifacts-40x14.png) |
| Artifact reader | [PNG](artifact-reader-80x24.png) · [text](artifact-reader-80x24.txt) | — | — |
| Exact final-report reader | [PNG](report-reader-80x24.png) · [text](report-reader-80x24.txt) | — | — |
| Result after restore | [PNG](result-restored-80x24.png) · [text](result-restored-80x24.txt) | — | — |
| Tab focus: report action | [PNG](focus-report-80x24.png) · [text](focus-report-80x24.txt) | — | — |
| Tab focus: header Sessions | [PNG](focus-sessions-80x24.png) · [text](focus-sessions-80x24.txt) | — | — |
| Workflow selection | [PNG](create-workflow-80x24.png) | [PNG](create-workflow-120x36.png) | [PNG](create-workflow-40x14.png) |
| Goal editor | [PNG](create-goal-80x24.png) | [PNG](create-goal-120x36.png) | [PNG](create-goal-40x14.png) |
| Manager question | [PNG](compose-manager-80x24.png) | [PNG](compose-manager-120x36.png) | [PNG](compose-manager-40x14.png) |
| Step instructions | [PNG](compose-step-80x24.png) | [PNG](compose-step-120x36.png) | [PNG](compose-step-40x14.png) |


Attention/recovery captures use recorded fixture failures and real rendering; no provider request is made.

| State | 80×24 | 120×36 | 40×14 |
| --- | --- | --- | --- |
| Blocked | [PNG](attention-blocked-80x24.png) | [PNG](attention-blocked-120x36.png) | [PNG](attention-blocked-40x14.png) |
| Provider | [PNG](attention-provider-80x24.png) | [PNG](attention-provider-120x36.png) | [PNG](attention-provider-40x14.png) |
| Owner | [PNG](attention-owner-80x24.png) | [PNG](attention-owner-120x36.png) | [PNG](attention-owner-40x14.png) |
| Write | [PNG](attention-write-80x24.png) | [PNG](attention-write-120x36.png) | [PNG](attention-write-40x14.png) |
| Observing | [PNG](attention-observing-80x24.png) | — | — |
| Recovered | [PNG](attention-recovered-80x24.png) | — | — |
| Evidence | [PNG](attention-evidence-80x24.png) | — | — |


Run/usage captures use the existing ledger with fixture data; these screens do not dispatch requests or reprice historical calls.

| View | 80×24 | 120×36 | 40×14 |
| --- | --- | --- | --- |
| Run overview | [PNG](run-details-80x24.png) | [PNG](run-details-120x36.png) | [PNG](run-details-40x14.png) |
| Usage summary | [PNG](usage-summary-80x24.png) | [PNG](usage-summary-120x36.png) | [PNG](usage-summary-40x14.png) |
| Technical details | [PNG](run-technical-80x24.png) | — | — |
| Recorded requests | [PNG](usage-requests-80x24.png) | — | — |
| Exact request | [PNG](usage-request-80x24.png) | — | — |
| No recorded usage | [PNG](usage-empty-80x24.png) | — | — |


Human review captures use typed fixture metadata and a locally owned review. The 40×20 layout is supported; 40×14 shows the existing safe size fallback with acceptance disabled.

| View | 80×24 | 120×36 | 40×20 |
| --- | --- | --- | --- |
| Human checkpoint | [PNG](checkpoint-human-80x24.png) | [PNG](checkpoint-human-120x36.png) | [PNG](checkpoint-human-40x20.png) |
| Step-result verification | [PNG](checkpoint-step-result-80x24.png) | [PNG](checkpoint-step-result-120x36.png) | [PNG](checkpoint-step-result-40x20.png) |
| Exact evidence reader | [PNG](checkpoint-evidence-80x24.png) | — | — |
| Changed input | [PNG](checkpoint-changed-80x24.png) | — | — |
| Unsupported size | [PNG](checkpoint-small-40x14.png) | — | — |


Edits captures cover native journal revisions only. Keep is saved review intent; no source mutation occurs until an explicitly confirmed revert.

| View | 80×24 | 120×36 | 40×14 |
| --- | --- | --- | --- |
| All recorded paths | [PNG](edits-all-80x24.png) | [PNG](edits-all-120x36.png) | [PNG](edits-all-40x14.png) |
| Selected recorded diff | [PNG](edits-file-80x24.png) | [PNG](edits-file-120x36.png) | [PNG](edits-file-40x14.png) |
| Kept revision | [PNG](edits-kept-80x24.png) | — | — |
| Manual drift | [PNG](edits-drift-80x24.png) | — | — |
| Reverse-diff preview | [PNG](edits-revert-80x24.png) | [40×20](edits-revert-40x20.png) | [Safe fallback](edits-revert-small-40x14.png) |


Session navigation captures keep an opened Alpha workspace while browsing Beta as a candidate. Empty/setup/missing/error states are separate fixtures; browsing and retry do not dispatch requests.

| View | 80×24 | 120×36 | 40×14 |
| --- | --- | --- | --- |
| Candidate browser | [PNG](sessions-browse-80x24.png) | [PNG](sessions-browse-120x36.png) | [PNG](sessions-browse-40x14.png) |
| No search matches | [PNG](sessions-no-matches-80x24.png) | — | [PNG](sessions-no-matches-40x14.png) |
| Empty project | [PNG](home-empty-80x24.png) | — | [PNG](home-empty-40x14.png) |
| Focused search | [PNG](sessions-search-80x24.png) | — | — |
| Opened session unavailable | [PNG](session-missing-80x24.png) | — | — |
| Discovery failure | [PNG](sessions-error-80x24.png) | — | — |
| Setup needs attention | [PNG](home-setup-80x24.png) | — | — |

Completed Activity exposes the return to the result explicitly.

| View | 80×24 | 120×36 | 40×14 |
| --- | --- | --- | --- |
| Activity with Overview action | [PNG](activity-overview-link-80x24.png) | [PNG](activity-overview-link-120x36.png) | [PNG](activity-overview-link-40x14.png) |


Footer shortcut badges and the active Overview state are actual control renders; the double border indicates the current view, while solid cyan fill indicates keyboard focus.

| View | 80×24 | 120×36 | 40×14 |
| --- | --- | --- | --- |
| Active Overview | [PNG](overview-active-80x24.png) | [PNG](overview-active-120x36.png) | [PNG](overview-active-40x14.png) |
| Activity shortcut badges | [PNG](activity-shortcuts-80x24.png) | — | — |
| Report shortcut badges | [PNG](report-shortcuts-80x24.png) | — | — |

Regenerate from the repository root:

```bash
GREENLIGHT_UPDATE_CAPTURE_BASELINES=1 GREENLIGHT_CAPTURE_DIR=/tmp/greenlight-captures cargo test tui::presentation_tests -- --test-threads=1
python tests/render_tui_captures.py /tmp/greenlight-captures docs/screenshots
```

The optional PNG renderer uses Python Pillow and the DejaVu Sans Mono system font; neither is a Greenlight runtime dependency. Cargo tests require neither. Intermediate JSON stays outside the repository. The text fixtures for the 80×24 result/artifact list also serve as rendering regression baselines.

The explicit update flag skips only the two text-baseline comparisons while producing replacement captures. Review the generated files, then rerun tests without that flag to verify the checked-in baselines. Other render/focus assertions still run during capture updates.

Conversation-dump snapshots: [80×24 PNG](conversation-dump-80x24.png) · [text](conversation-dump-80x24.txt) · [120×35 PNG](conversation-dump-120x35.png). These show the real bounded reader and its Refresh, Save full dump and Copy controls; complete exports retain bodies beyond the on-screen preview.

Tool-permission popup: [80×24](permission-popup-80x24.png) · [120×36](permission-popup-120x36.png). [Dismissed, still waiting](permission-pending-80x24.png) shows the amber pending state and Review permission action. These are actual application renders; Esc does not submit a decision.

Provider retry: [80×24 popup](provider-retry-popup-80x24.png) · [120×36 popup](provider-retry-popup-120x36.png) · [hidden, still paused](provider-retry-pending-80x24.png). Retry/Stop controls are typed separately from tool grants; Esc sends no decision. The blocked-provider screen's Continue step control starts a fresh step attempt.

Running Activity now prioritizes output in a 1/3–2/3 split (scripted, unvalidated model text; no live provider request):

- [Model output](running-output-columns-120x36.png) · [exact text](running-output-columns-120x36.txt)
- [Selected tool output in the same right pane](running-output-tool-120x36.png) · [exact text](running-output-tool-120x36.txt)

These captures are exported by the `running_output` presentation tests. Narrow-screen stacking, full-width output, one-line row hit testing and cross-session stream isolation are covered by the same fixtures.

## GL-037 child question/reply reader — 2026-12-11

Actual Ratatui TestBackend captures with synthetic question/draft data, right-padding and trailing empty rows trimmed:
[80×24](gl037-child-reply-80x24.txt) and [120×40](gl037-child-reply-120x40.txt).
The question has more content below the visible viewport; PgUp/PgDn scrolls it
without changing the draft. Text captures show layout, not terminal color fidelity.
Regenerate through `GREENLIGHT_TUI_SNAPSHOTS=DIR cargo test child_reply_composer`.
The Inbox tab and grouped progress are still planned, not present in these captures.

The child-reply captures now show the dismissible conversation modal and answer
count. Its Help button is inside the modal; Esc preserves the draft and pending
question. A direct [4] action and persistent banner open it from the workspace.
The current notification scope is unanswered child questions in the selected
session, not all project requests.

## GL-037 full UX pass — 2026-12-12

Current actual Ratatui captures (synthetic host records, no model inference):

- [Inbox](inbox-question-80x24.png), [wide](inbox-question-120x40.png), [narrow](inbox-question-40x14.png).
- [Question/reply](child-conversation-80x24.png), [history](child-message-history-120x40.png), [code selection](child-code-copy-80x24.png).
- [Grouped progress and live output](running-output-columns-120x36.png), [expanded supporting records](running-progress-expanded-120x36.png).
- [Typed rejection](typed-response-error-80x24.png), [initial attention focus](attention-initial-focus-80x24.png).

Matching text/SVG grids are beside each image. The conversation, code, error and attention states also have 40×14 and 120×40 captures. Historical captures above describe earlier increments; the current Inbox is [4], with [a] as the direct answer shortcut. Regenerate using `GREENLIGHT_CAPTURE_DIR=DIR cargo test tui::`; use the explicit baseline-update flag only when updating the two checked-in result/artifact text expectations. Keyboard/expiry/file-export assertions are automated separately; these images do not claim a live Ollama acceptance test.

## GL-037 screenshot feedback polish — 2026-12-12

Current follow-up captures, generated from actual Ratatui cells with saved synthetic agent state:

- [Named agents](polish-agents-list-80x24.png) and [agent status cards](polish-agent-status-80x24.png).
- [Requests in Inbox](polish-inbox-paused-agents-80x24.png) and [direct paused-agent conversation](polish-paused-agent-chat-80x24.png).
- [Workflow/agent hierarchy](polish-agents-tree-120x40.png) and [boxed agent activity](polish-agent-activity-cards-120x40.png).

Matching text and SVG files preserve each terminal grid. Named agents, status, Inbox, chat and activity cards also have 40×14 and 120×40 captures. The model/tool data is synthetic; it includes actual host-shaped format errors separately from tool results. The chat opens at the latest recorded pause, and Enter/Right/Left/Esc behavior is tested separately. Earlier captures above document earlier iterations; these follow-up captures show the current banners, selected-tab style and direct conversation route.

## Conversation details button — 2026-12-12

The updated [paused chat](polish-paused-agent-chat-80x24.png) has a visible **[D] Conversation details** button and top-row Copy code. The [details reader](conversation-details-reader-80x24.png) shows explicitly requested forensic evidence, including original system messages. [Wide](conversation-details-reader-120x40.png) and [narrow](conversation-details-reader-40x14.png) captures use synthetic saved state; interaction tests verify Esc restores the same draft and scroll position. Exact per-request expansion is covered by a separate scripted provider regression, not live inference.
