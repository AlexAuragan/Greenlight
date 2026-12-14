# Bounded code retrieval — GL-022

API-first continuation, 2026-12-14. Reduce unnecessary source text before considering automatic compaction. The first slice extends the existing native `read` tool with file line ranges; it does not add another permission or indexing service.

```yaml
action: tool
tool: read
path: src/example.rs
start_line: 20
end_line: 60
```

Lines are LF-delimited, 1-based and inclusive. Either field enables excerpt mode. Missing start defaults to 1; missing end selects at most 200 lines from start. Zero, reversed/overflowing ranges, noninteger values and ranges exceeding 500 lines fail explicitly. These fields are rejected on other actions/tools and on directories. File `input` remains reserved for directory path filtering and cannot be combined with a file excerpt.

An excerpt returns JSON with `content`, requested and actual start/end lines, total line count, `complete_file`, a normalized project-relative path, SHA-256 of the entire file as read, and limits. Content retains exact UTF-8 bytes and line endings, including CRLF. Beyond-EOF requests return empty content and null actual start/end; a trailing newline does not create an extra empty line. Empty files have zero lines. An end beyond EOF is clamped in actual bounds. The source hash identifies the captured file, not its later state or verification status.

The existing read policy, canonical project boundary and descriptor-anchored file open apply. The 100,000-byte regular UTF-8 file limit remains, including for excerpts; requests cannot use ranges to open a large or nonregular file. Excerpt content exceeding 24,000 bytes fails with an instruction to narrow the range. No silent truncation, shell dispatch, model call, source write or persistent cache occurs. Full file reads without range fields keep their plain-text output, and directory discovery keeps its existing bounds/filtering.

Existing root/read-agent paths share the native tool. Exact action fields are recorded in history/checkpoints/reruns. Host compaction receipts retain requested ranges so a partial read is not presented as a full-file read. Optional receipt fields serialize only when present, preserving historical memory reconstruction.

## Literal project-content search

Native read now supports a distinct content-search mode:

```yaml
action: tool
tool: read
path: .
query: handle_request
```

`path` may be a project directory or file. `query` is a nonblank case-sensitive literal substring, at most 256 UTF-8 bytes, without control characters. It is not a regex, glob, shell command or model instruction. Do not combine it with `input` (the existing filename filter) or line ranges. The parser rejects query fields on other actions/tools. Native read policy still authorizes the requested path; search needs neither shell nor web permission. Root/child agents share this implementation and receive conditional read guidance in new requests. Saved request vectors remain exact.

Search recursively scans eligible project files with the same private/generated exclusions as directory discovery, including `.greenlight`, `.git`, secrets, dependency/cache and build directories. Traversal skips symlinks/nonregular entries and uses descriptor-anchored opens. Explicit input paths still pass the existing canonical project boundary checks first; canonical aliases inside the project resolve under the existing native-read rules. No outside-project path is permitted.

Results are JSON: `matches` contains path, 1-based LF-delimited line number, exact matching line text (including CRLF/newline bytes) and SHA-256 of the entire file as read. Multiple occurrences on one line produce one result. Results sort by path/line; a limited scan selects a filesystem-order-dependent subset before sorting. Hashes identify captured bytes, not later state. Reread relevant lines before editing; no persistent index or cache can supply stale results.

Limits are 10,000 visited/discovered entries (excluded entries count too), depth 16, 256 file-read attempts, 100,000 bytes per file, 4 MiB reserved read bytes, 100 matching lines, 2,000 bytes per matching line, and 24,000 bytes for the serialized JSON result. Read attempts reserve declared file bytes even on failure; file growth beyond that reservation is rejected. Successful bytes are reported separately from reserved bytes. Cancellation is checked during traversal and line scanning. These limits are host-set; the model cannot increase them.

`scan` reports visited entries, read attempts (`files_scanned`), successful `bytes_read`, `read_budget_reserved`, unreadable entries, skipped oversized/non-text files and omitted long matching lines. Non-UTF-8/NUL-containing files are explicitly counted and excluded from text search. Oversized files and long matching lines are omitted with `truncated: true`; result/scan/depth/output bounds and unreadable entries also mark incompleteness. Narrow the path/query when incomplete. For a known long matching line, a full read within the existing file limit remains available. Empty results establish absence only within the stated text scope and completed scan; they are not proof that no matching project data exists.

Full file reads, excerpt reads and directory filename filtering retain their prior behavior. Exact query actions remain in history/checkpoints/reruns, and optional query fields in compaction receipts distinguish searches from full reads while preserving historical receipt serialization when absent.

## Remaining work

Bounded literal search and file excerpts establish the first retrieval baseline. Assess an index only after a measured need, with invalidation/freshness tests; embedding services or a stale cache are not prerequisites. MCP integrations remain a separate capability/permission design gate. This does not mark GL-022 complete or establish API-summary quality.
