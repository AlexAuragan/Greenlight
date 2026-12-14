# Chat-first interaction and frontend/backend separation

Recorded 2026-12-12 from user feedback. This is a backlog/design brief, not an implemented refactor or a committed replacement layout. GL-037 is accepted as good enough for now; its feature branch is still unmerged.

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
| `src/tui/compose.rs`, `src/tui/progress.rs` | Direct SQL queries for attempt boundaries and grouping | Move authoritative queries behind backend query methods; expose plain snapshots |
| `src/tui.rs` and action handlers | Frontend coordinates Store reads, workers and presentation state together | Make a small application boundary injectable instead of binding every UI test to a real Store/Engine |
| `src/workspace_view.rs` | Shared workspace projection also does Ratatui-dependent width formatting | Keep backend state independent of widgets; move formatting to presentation or use neutral text utilities |
| Existing TUI tests | Strong scripted/integration coverage, often with real SQLite/engine-generated fixtures | Retain these; add pure UI scenarios backed by a deterministic fake adapter |

This is a focused inspection, not proof that every module is already decoupled. Renaming files alone will not satisfy GL-038.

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

## Next existing coding item

GL-022 protocol reliability, named provider routing, context measurements, advisory provenance, bounded candidates and versioned root projection support are implemented on the unmerged branch. The [root controller](72-context-measurement-and-compaction.md#opt-in-root-controller--2026-12-13) now requires an explicit threshold and stays off by default. Typed child/stage advisory provenance is implemented; scoped read-agent candidate/checkpoint support and an explicit opt-in child controller are implemented; bounded eligible-prefix selection is implemented; the [local Qwen evaluation harness](73-context-compaction-evaluation.md) is implemented; live evaluation is the next gate; live root/read-agent quality evaluation is still required before a default policy. Retrieval and MCP remain later slices. This work is independent of the deferred chat redesign; GL-038's backend boundary must be established before that redesign is implemented.
