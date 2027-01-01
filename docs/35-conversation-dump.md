# Conversation dumps

Use **More → Conversation dump** on a selected run, or enter `/dump` in the Commands composer. The reader shows a fixed snapshot of the selected branch and its ancestry. **[R] Refresh** takes a new snapshot; **[w] Save full dump** writes Markdown under `.greenlight/exports/`. **Copy** exports the complete snapshot, beyond the reader's per-body previews. Help and approval overlays retain priority; viewing/exporting does not resume work, execute tools or grant permissions.

For a complete file from the command line:

```sh
greenlight dump SESSION_ID --output conversation.md
greenlight dump SESSION_ID --json --output conversation.json
greenlight dump SESSION_ID --branch BRANCH_ID --output branch.md
greenlight dump SESSION_ID --all-branches --json --output all-branches.json
```

Without `--output`, output goes to stdout. Existing destination files are never overwritten. Plain terminal output escapes control bytes; saved files and JSON preserve original bodies. Dumps contain project instructions, user messages and tool output, so review the file before sharing it.

## What is included

- Every recorded event, in chronological order, with step, branch, timestamp and original body. This includes step definitions/boundaries, raw model output, protocol corrections, tool arguments/results/errors, permission decisions, verification, manager activity, retries, usage and workflow conclusions.
- Diagnostics distinguish parser rejection, tool-operation failure and provider failure. Validated shell result links flag nonzero exits. A request without a validated outcome is explicitly unresolved; it is not proof that the tool never ran. Legacy unlinked outputs remain visible.
- New model dispatches record the exact prepared **message values and their order**, for coding, verification, deviation detection and manager requests. `model.request` lists message hashes; `messages` in JSON / the Markdown message dictionary contains each distinct value once. Follow those hashes to reconstruct any request, including harness-generated feedback to the model. `model.response` records visible returned content and elapsed request time; usage records contain returned model identity and aggregate reasoning-token counts when reported.
- Long bodies have 800-character previews. Markdown includes the complete body under an expandable section; JSON contains complete originals. No additional inference generates summaries. Reader-wide display limits still apply; Save/Copy preserve the full snapshot.
- If this TUI owns the selected run, refreshing captures its current live output buffer and state, when available. This is ephemeral, unvalidated text, not execution evidence or a guaranteed association with one durable call. The stream buffer can discard earlier text after 64 KiB. CLI exports cannot recover another process's live buffer.

Private reasoning is not available. The dump includes visible model text and supplied activity titles, not a fabricated internal thought process. It records Greenlight's messages, not provider-added chat templates, headers or authentication credentials.

## Existing runs and incomplete records

Older runs still export all their saved raw outputs, context and tool evidence. Their exact prepared message arrays were not recorded; the dump labels this gap instead of rebuilding a conversation using today's prompts. A mixed old/new run can contain both kinds of records. Missing or corrupt message blobs retain their references and produce diagnostics without discarding the remaining transcript.

A request without a response trace may still be running, have been interrupted or have lost its final trace publication. Inspect its usage/provider events before retrying; a missing response does not establish that no request was billed. A completed workflow alone does not establish that its goal was achieved.

## Storage and behavior

New traces use immutable SHA-256-addressed message blobs in `.greenlight/state/blobs/trace-*.json`; repeated context is stored once. Trace events link messages to the existing request/usage IDs. Messages are saved before dispatch. If that persistence fails, the request is marked not sent and stops before contacting the provider. If response persistence fails after dispatch, execution stops with usage retained; it does not automatically repeat an uncertain request. Routine trace metadata stays hidden in the default Activity projection and remains available in raw history and the dump.

The database snapshot respects branch fork cutoffs. The JSON `session` field describes current session metadata; `scope` identifies the exported branch(es), which can differ from the current active branch. Dumping/exporting never changes the session state, branch, approvals, event history, source files or Git state. Trace capture makes local storage writes during ordinary model dispatches; exports are explicit local user actions.

Full reads and exports obey the configurable [resource budgets](40-resource-budgets.md). An oversized dump fails before publication; it is not silently truncated. Oversized history remains browsable through explicitly labelled recent previews, with exact selected bodies opened separately. Raise the applicable limit and restart for larger complete exports.

## Blob publication and interrupted writers

New message/checkpoint blobs use the existing descriptor-relative atomic no-replace publisher. It writes a private staging file, syncs its complete bytes, renames it to `trace-HASH.json` without replacing any existing path, and syncs the parent directory before publication succeeds. The final content-addressed name therefore never exposes this writer's partial bytes. Referring events remain downstream of successful durable publication; this does not make filesystem publication and a later SQLite event one atomic transaction.

Existing final blobs are safely read and compared with the exact serialized bytes. Matching content is reused without a temporary duplicate or inode replacement, with parent synchronization retained. If another writer wins publication, the loser verifies that complete existing content and synchronizes its parent before succeeding. Corrupt, oversized, symlink or special-file targets are still refused; they are never overwritten or silently repaired. Message filenames, JSON value serialization and hashes remain unchanged; [versioned checkpoint storage](79-checkpoint-message-storage.md) also supports existing inline records.

An ordinary write failure cleans up its staging file. Process death can leave an unreferenced `.greenlight-export-*.tmp` staging file; it cannot reserve the final hash name with partial bytes, and later publication can succeed. No automatic orphan/corrupt-blob cleanup is introduced. Existing referenced corruption remains an explicit error. Complete unreferenced blobs can also remain when later event registration fails; future retention must preserve references across historical branches, plans, traces and checkpoints.

Native tests impose an OS file-size limit in isolated subprocesses, checking both handled write failure and `SIGKILL` after a real 128-byte partial staging write. Parent publication then succeeds and the exact message loads. Concurrent writers return the same hash, retain private mode and leave no staging files on ordinary completion. Repeated reuse preserves the final inode and modification time. These are write-failure/process-death checks, not a power-loss/filesystem-fault simulation or a new format migration. Prepared-input serialization reuse, batched directory synchronization and checkpoint reference-format work remain separate R05 tasks.

## Grouped durability confirmations

Message groups now share one parent-directory synchronization after their files have been verified/published. Root plan messages and request traces each form their own group. A child plan groups its phase-prepared and retained references together without changing either array's order. Each new file still has complete data synchronization before atomic no-replace rename; existing bytes are still compared exactly. The ordinary single-file publication API remains immediately durable. Deferred directory synchronization is private to the filesystem batch, which must finish before the caller receives successful references.

For a nonempty group in an existing blob directory, the success path has one directory barrier, including concurrent publication losers and their temporary-file cleanup. Creating the blob directory can require its own anchored parent synchronization. Empty message groups require no blob-directory work. Request and response publication remain distinct: the request group completes before native registration/HTTP dispatch, while returned response content is confirmed later before its response event. No background or eventual-durability mode is introduced.

A group is not an all-or-nothing filesystem transaction. A late item failure can leave a complete prefix, and a final synchronization error can leave complete unreferenced files. The directory barrier is attempted for a touched prefix even when an item fails. Any failed group returns an error, publishes no referring event through the trace/plan caller, and cannot authorize HTTP dispatch. Retrying verifies existing bytes again. Response-persistence failure after HTTP retains the existing uncertain-billing/no-automatic-replay behavior. Existing corrupt files are never repaired by overwrite.

Native tests count directory barriers for mixed new/existing files, grouped retained/prepared arrays and concurrent publishers, preserving exact references and empty groups. An `O_PATH` directory descriptor produces a real final fsync failure after complete file publication. A separate test-only injected barrier failure exercises native request registration: no request event or HTTP call is made; a fresh retry succeeds, with separate request/response confirmations and distinct usage records. The injection/counters compile only in tests. Earlier partial-write/process-death/corruption cases remain. These checks do not simulate power loss or claim a whole-app speedup; [checkpoint message-reference storage](79-checkpoint-message-storage.md) is now implemented.

## Referenced checkpoint exports

When following a child-plan supervisor, dumps include its original versioned checkpoint envelope and all reachable message-link/payload records. Hash keys identify actual stored JSON, not a synthetic expanded checkpoint. Model-request payload values remain exact. Missing graph records are diagnosed; reference export overflow refuses the full dump. The [checkpoint contract](79-checkpoint-message-storage.md) records compatibility, verification and future retention roots.
