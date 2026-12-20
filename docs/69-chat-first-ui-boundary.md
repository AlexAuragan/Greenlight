# Chat-first interaction and frontend/backend separation

Recorded 2026-12-12 from user feedback. This is the delivery contract for GL-038 and the product brief for GL-039, not a committed replacement layout. GL-037 was accepted and merged. The first GL-038 query slice is implemented on the current feature branch; the complete injectable boundary remains open.

## Product direction — GL-039

The default interaction should be one conversation with the main agent plus actionable notifications. Greenlight remains an AI harness with enforced restrictions. Those restrictions should produce understandable requests, documents, results and optional graphs, rather than requiring users to operate the internal workflow machinery.

- Give the main agent a persistent, prominent conversation. Reuse the existing manager/coordinator and delivery machinery; this is not a request for a second planner or execution engine. The manager already answers, routes and clarifies messages; the missing work is a coherent primary conversation surface.
- Bring child questions, approvals, provider pauses and recovery needs to the user through notifications and contextual conversation cards. A notification retains the real asking agent and captured reply/decision target without requiring the user to navigate several process screens.
- Make reports, documents, diffs, graphs and source evidence available on demand from the conversation/result. Technical activity, provenance, IDs and pipeline controls remain optional inspection paths.
- Keep restrictions and execution decisions enforced in Rust. Clear language and simple navigation must not silently broaden permission scopes, replay a tool, approve a request or weaken verification. The user must still understand the specific decision when one is needed.
- Preserve drafts, agent/session identities, historical evidence and truthful queued/delivered status across views.

Acceptance scenario: describe a task, follow the main conversation, answer notifications, inspect the result and optionally open evidence. Ordinary work should not require knowledge of internal step IDs, agent profiles or pipeline navigation. Exact layout, main-agent authority and the mapping of inline notification replies remain design work; the current UI is a usable interim implementation.

## Current separation audit — GL-038

There is useful separation already, but it is not complete:

| Area | Observed state | Follow-up |
| --- | --- | --- |
| Engine, continuation, parallel-review and Store modules | The checked authority modules do not import the TUI/Ratatui; CLI and TUI share execution rules | Preserve this direction and enforce the import boundary |
| `src/tui_actions.rs` | Existing typed worker/approval transport delegates to Engine and guarded operations | Evolve/reuse it as the application adapter; avoid a competing scheduler |
| `src/tui/compose.rs`, `src/tui/progress.rs` | Production SQL removed; scoped attempt windows come from Store, grouping consumes plain attempt snapshots | Feed the same data through the injectable application port |
| `src/tui.rs` and action handlers | Frontend coordinates Store reads, workers and presentation state together | Make a small application boundary injectable instead of binding every UI test to a real Store/Engine |
| `src/workspace_view.rs` | Ratatui width dependency removed; existing neutral Unicode width utility preserves layout calculations | Remaining shortcut/presentation labels should not define backend commands |
| Existing TUI tests | Real-adapter coverage retained; activity grouping/navigation also has a plain-snapshot fixture that creates no Store or database | Add full fake-adapter scenarios and a command sink |

This is a focused inspection, not proof that every module is already decoupled. Renaming files alone will not satisfy GL-038.

## First delivery: backend query ownership

All three audited production SQL sites are out of the frontend. The remaining `.db` uses under `src/tui/` are test-only fault injection, not application reads/mutations.

| Backend query | Plain result | Scope and errors |
| --- | --- | --- |
| `Store::attempt_window(session, attempt)` | Optional start and exclusive next-start event IDs | Current session/branch/step only. Legacy untyped child records may follow an ended attempt until the next same-step attempt; `end_event` is not a substitute. Missing/foreign targets return None; database failures propagate. |
| Existing `Store::attempts(session)` | Owned attempt records | Bounded branch lineage with fork cutoffs and inherited-partial state. Activity grouping receives these records, not a Store or SQL cursor. |
| `Store::event_location(session, event)` | Branch and raw timestamp | Visible session lineage and ancestor cutoffs; hidden/foreign/unknown records fail. The event body is not loaded, including when it exceeds the body limit. Workspace presentation formats the returned timestamp. |

The legacy-chat fallback now explicitly requires the selected step as well as session/branch identity. Typed historical records keep their existing exact-attempt selection. A time window for legacy untyped records is a fallback, not proof of child run/stage identity; the future conversation port must retain typed identities and uncertainty. Query failures no longer silently become empty grouping/chat state. These are read boundaries; execution, permission, retry and worker transport rules are unchanged.

`App::rebuild_progress` accepts Session, AttemptInfo records and history values. A deterministic fixture constructs those values directly, groups interleaved questioning/working agents, distinguishes response-format errors from tool failures, drills into a group, preserves reading scope across refresh and clears it on a branch change. It opens no database, starts no worker and uses no provider. This is a pure fixture for one view, not a completed injectable application adapter.

### Remaining GL-038 delivery

- [x] Move audited production SQL into guarded backend queries; consume plain attempt records in activity grouping.
- [x] Remove Ratatui from the shared workspace projection's width calculations using the existing neutral Unicode utility.
- [ ] Introduce the reusable injectable application query/command port, evolving the existing `tui_actions` transport. Own session/branch/revision and captured command targets at the boundary; reuse Store/Engine guards instead of another scheduler or one wrapper per button.
- [ ] Feed session/workspace, conversation/Inbox and request/review views through owned snapshots; finish separating backend facts from presentation labels/formatting. The TUI still calls Store directly in many places today.
- [ ] Add a deterministic fake adapter plus typed command sink for the interaction scenarios below, retain real-adapter parity/recovery coverage, and enforce the backend-to-presentation import direction.

The next implementation slice is the injectable port and its first real/fake consumers. GL-038 is not complete and GL-039's chat redesign has not started.

## Boundary to establish

Use a small ports-and-adapters boundary in the existing process:

1. **Backend/application:** own execution, storage, provider calls, tool/permission policy, ownership, branching, continuation, verification and audit evidence. Accept domain commands and return structured results/snapshots/events.
2. **Presentation:** own navigation, focus, drafts, scrolling, layout, colors, terminal input and optional clipboard/editor adapters. Map UI actions to backend commands; do not make execution rules depend on view state, a shortcut or widget text.
3. **Application adapter:** expose the existing operations and typed request/reply transport to both the real UI and deterministic test fakes. A generic query/command boundary is preferable to a separate one-use wrapper for every button.

Snapshots should describe sessions, the main conversation, agents, pending requests, reports/edits and recorded outcomes without Ratatui widgets, terminal geometry, SQLite cursors or borrowed engine internals. Commands retain exact session/branch/attempt/request identities. Stale or invalid commands are rejected by the backend, irrespective of how a frontend renders them. Navigation and reading snapshots do not dispatch provider/tool work.

No network service, HTTP protocol, new dependency-injection framework or multi-crate rewrite is required merely to create this boundary. Split crates only if it improves enforceability and stays proportionate.

## Delivery order and acceptance

GL-038 precedes GL-039 implementation and further large UI experiments. Start by moving the direct TUI SQL queries into existing backend queries and documenting the query/command contract. Then make the adapter injectable, separate presentation formatting, and port a representative set of UI fixtures before expanding the refactor.

Keep three test layers:

- Backend policy/state tests run without a terminal or frontend state.
- Pure UI interaction/render tests run on fixture snapshots plus a fake command sink, without SQLite, provider credentials, inference or real tools. Cover running work, multiple notifications, permission expiry, provider failures, stale replies, drafts and narrow/wide layouts; assert emitted commands as well as images.
- Real-adapter integration tests verify CLI/TUI parity, persistence, scoped decisions and ownership/recovery protections.

Done means we can change a layout or test a chat-first prototype by substituting the frontend/fake adapter, without changing execution policy or duplicating runtime state. No engine behavior change should be bundled merely to make a UI experiment pass.

## Relationship to GL-022

Provider routing, bounded retrieval and guarded root MCP work are implemented. The bounded API compaction evidence supports the current [experimental opt-in policy](72-context-measurement-and-compaction.md#current-delivery-policy), not general quality/default-trigger acceptance. Provider host trust (GL-041) is implemented separately. Further repetitions of synthetic compaction trials do not block GL-038; indexing remains conditional on measured retrieval need. The frontend/backend boundary must be established before the GL-039 redesign.
