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

Remaining retrieval work is bounded literal project-content search, with explicit excluded paths, traversal/file/result limits, unreadable/truncated evidence and source freshness. Assess an index only after establishing a measured need; avoid embedding services or stale caches as a prerequisite. MCP integrations remain a separate capability/permission design gate. This excerpt slice does not mark GL-022 complete or establish API-summary quality.
