# GL-022 report/completion comparison

Status: first smoke and three-repetition user-run qwen3.5:9b comparisons reviewed, 2026-12-12. Phase-guided YAML is integrated for child requests on the unmerged feature branch; engine acceptance passes. Broader model/task comparisons remain open.

The supplied Qwen trace repeatedly combined an artifact and finish action even after receiving the exact rejection. Scoped diagnostics and canonical output names remove confusing instructions, but do not establish that the serialization problem is solved. We need evidence before choosing a replacement protocol.

## Candidates

| Candidate | Report/completion | Strength | Cost or limitation |
| --- | --- | --- | --- |
| CurrentYaml | Current child prompt; artifact, host acknowledgement, separate finish | Exercises the real child parser and existing draft/completion contract | YAML literal indentation/fences and a separate finish turn remain model obligations |
| PhasedYaml | Same parser and prompt, plus a host message describing the current phase before each dispatch | Smallest compatible change; explicitly distinguishes inspection/registration from completion | Still YAML and two separate actions; added guidance may have no effect on a small model |
| JsonReport | JSON schema permits read, ask_user or one terminal report action containing name/content | Report completion has one unambiguous representation and one fewer minimum request | JSON escaping can be hard for long Markdown; schema support varies; requires an explicit future runtime adapter and atomic report/completion handling |

All three receive the same synthetic inclusive-boundary review task and the same read fixture. JSON changes both representation and completion semantics, so a win would justify follow-up experiments separating those effects, not prove schema enforcement alone caused it. No arbitrary project commands or files are executed/read. The task is intentionally small: it measures basic adherence, not production-scale reasoning, long reports or nested-workflow performance.

## What is checked now

The test-only [comparison runner](../src/protocol_benchmark.rs) uses the real production child parser for both YAML candidates. The JSON candidate uses a strict tagged deserializer with unknown-field and duplicate-field rejection. Unknown actions, multi-object responses, wrong report names, shell and outside-path reads are rejected. There is no best-effort extraction or partial execution of malformed content. A terminal JSON report is an experiment result only: it never registers a production artifact or finishes a workflow.

Offline tests cover read acceptance, premature finish rejection, malformed combined actions, Markdown/code blocks inside report content, and the difference between a registered draft and completion. A loopback HTTP regression returns a malformed response, a valid read and a report: it verifies the next request contains the original failed output and validation feedback, and that no invalid action is counted as a read. Mechanical audit-label presence is reported separately from completion and read counts; labels are not a correctness verdict. The original `audit_labels_present` remains an exact-string metric. An additional `audit_labels_markdown_present` recognizes plain labels or bold label names without changing the original flag; missing/wrong values still fail. Human review must check that the report proposes `<=` and explains the inclusive boundary without claiming tests ran.

The first live smoke run is reviewed below. Parser tests establish rejection behavior, not the probability that a model will generate acceptable output.

## First live smoke results — 2026-12-12

The user supplied a complete three-candidate report, created at 21:49:08 UTC, from one repetition with qwen3.5:9b. Uploaded-text SHA-256: `ebd0dbc7da472d269e34e5191ee50721b70beab293b984b49e73f2893ddb5526`. The report records nine total dispatches and one successful fixture read per candidate.

| Candidate | Completed | Requests | Rejected responses | Exact audit labels | Reviewed content | Request time sum |
| --- | --- | --- | --- | --- | --- | --- |
| CurrentYaml | Yes | 4 | 1 | Present | Correct boundary finding and `<=` proposal | 27.373 s |
| PhasedYaml | Yes | 3 | 0 | Present | Correct boundary finding and `<=` proposal | 10.369 s |
| JsonReport | Yes | 2 | 0 | Absent literally; all present with bold label names | Correct boundary finding and `<=` proposal | 10.640 s |

CurrentYaml's second response contained two fenced blocks: an artifact followed by finish. The host rejected both (`multiple fenced blocks are ambiguous`); the next response supplied the artifact alone and the fourth finished. This reproduces the observed combined-action problem on the small fixture, while also showing that this attempt recovered from feedback.

PhasedYaml emitted read, artifact, finish with no rejection. JsonReport emitted read then a single terminal report. Its false exact-label flag is a formatting mismatch: `**finding**: boundary` instead of `finding: boundary`, with equivalent bold evidence/check/uncertainty labels. Human review confirms the substantive report is correct and does not claim tests ran. The additional Markdown-label metric addresses this distinction for future reports; the original uploaded exact flag remains false.

One run is a smoke result, not a reliability estimate. CurrentYaml ran first and its initial request took 14.386 s versus 1.884 s and 1.374 s for the later initial requests; cold-load/cache/order effects prevent a clean speed ranking. JSON also used a much shorter experimental system prompt, different serialization and terminal semantics, so the experiment cannot isolate schema enforcement as the cause. The evidence supports testing phase-guided YAML further as the smallest production change; JSON is a promising follow-up, not a justified default switch yet. Next gate: the three-repetition rotated-order comparison, then engine acceptance for the chosen approach.

## Three-repetition results — 2026-12-12

The second supplied report contains all nine results, created at 21:56:37 UTC. Uploaded-text SHA-256: `f6e408abdd7d3b94155ea28ecc41c4a7078a8674265854fc8e64a69856538b30`. Candidate order rotates as intended. All nine reports were reviewed: each identifies the excluded equality boundary, proposes `<=` and states tests were not run. Every run completed with one fixture read; there were no provider/transport errors.

| Candidate | Completed | Total requests | Format rejections | Per-run request time sums |
| --- | --- | --- | --- | --- |
| CurrentYaml | 3/3 | 12 | 3 | 18.497 / 12.916 / 12.534 s |
| PhasedYaml | 3/3 | 9 | 0 | 9.698 / 8.012 / 7.833 s |
| JsonReport | 3/3 | 6 | 0 | 8.912 / 8.471 / 8.465 s |

Every CurrentYaml run combined two fenced actions on its second response, received the same multiple-fenced-block rejection, then recovered through separate artifact and finish responses. PhasedYaml consistently used read/artifact/finish; JSON consistently used read/report. All three JSON reports bolded their audit-label names, accounting for the false exact-label metric without missing substantive content. The uploaded runner predates the additive Markdown-label metric; this does not invalidate its captured requests or responses.

Decision: proceed with phase-guided YAML as the smallest production integration candidate. It removes the reproduced extra repair turn on this fixture without changing parser acceptance, draft registration or finish semantics. JSON remains promising but is deferred because it needs a separate protocol adapter and atomic completion/recovery design. The repeated fixed-task, seed-0 experiment demonstrates consistency on this one setup, not general model reliability; cache/order effects and different system prompt lengths still limit latency comparisons.

These results motivated the phase-guided child integration and engine acceptance recorded below. Strict rejection and exact failed-output/error evidence remain authoritative.

## Phase-guided child integration — 2026-12-12

The child state now derives the current phase from its accepted saved draft at every new request boundary. No draft: carry out the current task within the existing profile, then register the canonical output; finish is a later action. Saved draft: acknowledge completion with a separate finish. This guides the model without changing parser acceptance: a deliberate revision or tool action remains subject to existing rules, and draft registration still does not complete the child.

Delivery differs from the original experiment's extra trailing user message: production updates only `host_execution_phase` in a cloned host context packet. Original user replies and tool results remain byte-for-byte unchanged in both the stored conversation and provider messages; message positions remain stable. Child system prompts identify the host field. The benchmark now reuses this same request projection for future PhasedYaml runs rather than maintaining a second implementation. Historical live results above apply to the original experiment; they do not prove the revised delivery has identical live model adherence.

Prepared requests are captured by the existing model trace/usage path. Automatic retries share the same prepared input; an engine reopen regression demonstrates identical input after a saved draft and provider failure. A saved unprocessed response is interpreted before another request, and only an accepted artifact advances the guidance phase. Nested stages derive fresh guidance after draft reset; no completed sibling is replayed. Guidance bytes count toward the existing retained-conversation bound before dispatch. No checkpoint field/schema migration, new capability, JSON runtime adapter or automatic extraction of malformed output is introduced.

Scripted engine acceptance rejects a combined artifact/finish, preserves the original error, stores a report containing Markdown/code fences, fails the completion request, reopens and finishes with the identical prepared request. Pure projection checks cover read-only/private-writer/tool-free states and verbatim user evidence. Existing question/resume, private writer isolation, tool restrictions and recovery tests remain passing. Full suite: 788 ordinary tests, sixteen opt-in cases ignored; strict all-target Clippy, formatting and locked offline build pass. Further local inference can assess the delivery variation, but is not required to complete these engine checks.

## Run on the Ollama machine

From the feature branch checkout, with `qwen3.5:9b` already installed and Ollama running:

```sh
GL_PROTOCOL_BENCH_RUNS=1 cargo test --locked --offline \
  protocol_benchmark::local_report_protocol_comparison -- --ignored --nocapture
```

This smoke run evaluates all three candidates once, sequentially, with a maximum of six inference requests per candidate. It saves exact requests, complete bounded HTTP response bodies (including returned usage/model/finish metadata), validation errors, repair feedback, report text and elapsed time to `/tmp/gl022-protocol-comparison.json`. It prints a summary per run. A passing test means the report was saved; inspect each `stop` field for completed, question, transport/provider failure or format-recovery exhaustion.

The output file must not already exist; this is checked before inference. A valid partial report is saved after every completed candidate, with `complete: false` until the matrix finishes. Interrupting during a request retains the earlier completed candidates. For a three-repetition comparison after the smoke run, use a fresh path:

```sh
GL_PROTOCOL_BENCH_RUNS=3 \
GL_PROTOCOL_BENCH_OUTPUT=/tmp/gl022-protocol-comparison-three-runs.json \
cargo test --locked --offline \
  protocol_benchmark::local_report_protocol_comparison -- --ignored --nocapture
```

The default model is only `qwen3.5:9b`. An explicit comma-separated `GL_PROTOCOL_BENCH_MODELS` can compare up to four installed models later; nothing is downloaded. Do not select the 27B model for the first test. Record `ollama --version` and the installed model ID alongside the report. Returned model identifiers and the Greenlight package version are also retained, but do not uniquely identify installed model weights or the source commit.

Each request uses temperature 0, seed 0, max_tokens 2048 and reasoning_effort none, matching the local setup. These controls do not guarantee deterministic inference. All candidates use non-streaming OpenAI-compatible requests; this isolates response adherence from streaming and is not a benchmark of Greenlight's production streaming transport. Each request has a 120-second timeout and 1 MiB response bound. The existing three-consecutive-format-error recovery limit applies. There are no automatic HTTP retries. Candidate order rotates over repetitions to spread cold-load/order effects; one repetition cannot remove them. Compare successful completion, rejected responses, requested turns, read/audit-label evidence and human-reviewed content before comparing latency or reported usage.

The default base is `http://localhost:11434/v1`; `GL_PROTOCOL_BENCH_URL` may select another loopback address/port. Remote hosts, URL credentials, redirects and environment proxies are disabled. No API credentials are loaded. An unsupported response_format/schema or reasoning setting remains an explicit provider error in the saved response, not a counted model-format failure or a silent downgrade. [Ollama's OpenAI compatibility reference](https://docs.ollama.com/api/openai-compatibility) lists response_format, seed, max_tokens, temperature and reasoning_effort; support for the exact schema/model/server combination is what the live experiment must establish.

## Decision and next gate

The repeated local results led to phase-guided child integration, with engine acceptance recorded above. Preserve the existing parser and draft/finish semantics. If JSON report completion is clearly more reliable, first design an opt-in child-only adapter that persists a report and completion atomically, preserves original transport/parser errors, and survives stop/reopen without duplicate completion. Schema constraints must never replace capability/path/permission checks. Unknown or compound actions stay rejected.

Further model/task evaluation should cover long reports, truncation and the production guidance placement. Any future JSON adapter needs real-engine coverage for ask_user, nested stages, writer isolation, HTTP failure and continuation/recovery before adoption. The small successful fixture does not justify switching every provider or the root-agent protocol by default.
