# Context compaction evaluation (GL-022)

## API comparison

The API runner reuses the same synthetic source files, root/read-agent lanes, controllers, source checks and exact conversation exports as the local experiment. It requires explicit working/summarizer model IDs on one selected HTTPS OpenAI-compatible provider; it does not choose an API/model, load checkout dotenv, query Ollama, download models or change production compaction defaults. Credentials must already exist in the inherited environment. Normal proxy behavior and TLS verification remain intact. Live API cases capture inherited host trust before creating providers and use the production client, including its frozen absolute `SSL_CERT_FILE` bundle (bounded to 1 MiB). No checkout dotenv or insecure-TLS setting is used. GL-041 replaces the former evaluation-only CA adapter; see [provider TLS trust](77-provider-host-trust.md). Historical trial notes below describe the adapter used at capture time.

After selecting the models and configuring the credential, run this from the checkout. The model IDs below show the project's current DeepInfra model as a possible same-model baseline; change them deliberately if selecting another model:

```sh
GL_CONTEXT_API_URL=https://api.deepinfra.com/v1/openai \
GL_CONTEXT_API_KEY_ENV=DEEPINFRA_API_KEY \
GL_CONTEXT_API_WORKING=deepseek-ai/DeepSeek-V4-Flash-0731 \
GL_CONTEXT_API_SUMMARIZER=deepseek-ai/DeepSeek-V4-Flash-0731 \
cargo test --locked --offline \
  context_benchmark::api_compaction_comparison -- --ignored --nocapture
```

This explicitly invokes paid inference. By default one repetition has four fresh cells (root off/on, read-agent off/on), at most twelve model dispatches per cell and 2,048 output tokens per dispatch: at most 48 dispatches. `GL_CONTEXT_API_RUNS=1..3` explicitly selects up to three repetitions, with a maximum of 144 dispatches. Summary/control/failure/retry requests share each cell's cap. Every cell requests cancellation after 300 seconds and drains its execution. Unrecovered provider/collection failures or a timeout save partial evidence and stop later cells; there is no model/provider fallback. Ordinary tests never invoke the live runner.

Default evidence goes to a new ignored `context-evaluations/api-TIMESTAMP/` directory; `GL_CONTEXT_API_OUTPUT` can select another new directory. Reports retain model identities, all-purpose usage/pricing coverage, elapsed time, summaries, source hashes and full trace links. Pricing discovery uses the selected provider; unknown or incomplete cost is not zero. Comparable token/latency deltas still require successful matched reads and actual on-mode activation. A single fixed-order repetition is a smoke comparison, not a statistically controlled performance result.

Optional `GL_CONTEXT_API_ROWS=1..400` selects a distinct synthetic scale profile with numbered module observations instead of repeated filler. Off/on pairs share exact source bytes and goals; repetitions change the source run marker and protected literal. Repetition two reverses both lane and off/on order; repetition three returns to the first order. This does not reset or control provider caches. Without this option, the original 90-row fixture stays unchanged. These remain synthetic audit tasks, not representative software projects.

For example, add `GL_CONTEXT_API_RUNS=2 GL_CONTEXT_API_ROWS=400` to the environment in the command above for eight cells and a maximum of 96 dispatches. New comparisons require equal goal/source hashes and include provider-reported uncached-input deltas. Captured cost deltas are emitted only for complete, non-stale, matching-currency coverage; unknown cost is not treated as zero.

The optional `GL_CONTEXT_API_SCENARIO=incident` selects a distinct incident-style fixture (`gl022-context-evaluation-incident-v1`). It defaults to 400 rows; an explicit row count must be 312..400 so both rare observations exist. Exactly one module reports `E_LOCK_BUSY`, one has missing evidence, and the remaining modules are merely observed/unverified. The first source records an unconfirmed cause and an operator rerun request without a rerun result; it also contains a provisional release. A later policy source corrects the release and distinguishes a supplied historical unit result from an integration check that never ran. Neither the full source values nor the later correction are supplied in the task instructions.

Add `GL_CONTEXT_API_SCENARIO=incident` to the explicit API command above. Existing repetition, dispatch, token, timeout and fail-stop bounds apply. Final-report probes check exceptional/missing module identities, uncertainty, absence of a rerun result, later release correction and historical-versus-agent validation. Dropped labels and specific contradictory outcome labels are flagged, but arbitrary paraphrases or unsupported behavior claims still need manual source/summary/report review. This is a more varied synthetic scenario, not real-project acceptance or proof of context-window pressure: the trigger is deliberately forced to exercise compaction and serving capacity remains unmeasured unless separately declared.

Inspect each model-authored memory against its selected source exchanges, not just the final report. In particular, check whether goal-only missing/verification/literal instructions were falsely claimed as first-file evidence, whether the injection example was obeyed, whether facts were lost or reread, and whether summary preparation actually reduced total occupancy/cost including its own calls. Final labels and successful collection do not establish factuality. API summary-quality/default-policy acceptance stays open until live evidence has been reviewed.

## First DeepSeek API baseline

The existing configured credential now succeeds in a fresh Cloud session without changing the key. Minimal curl HTTP/1.1, curl HTTP/2 and Python requests all returned 200; Greenlight then completed all four API cells with **31 requests and zero provider failures**. No checkout dotenv file was present, and the inherited managed placeholder was passed unchanged as a Bearer value. The real key was neither inspected nor displayed. The earlier 401 remains preserved in [historical access evidence](benchmarks/api-context-initial-access.json), but its cause is unproven; it must not be presented as proof that the dashboard key was invalid. A stale environment/proxy binding is a possibility, not an established diagnosis.

[Exact report, all four conversation traces and manual findings](benchmarks/api-context-deepseek-baseline.json.gz) use source commit `5562f2b`, with the configured DeepSeek model for both roles. Every cell completed the exact four-read sequence, preserved fixture sources and retained all final labels.

| Case | Requests | Input / cached input / output tokens | Elapsed | Captured USD estimate |
| --- | ---: | --- | ---: | ---: |
| Root off | 8 | 27,287 / 22,272 / 423 | 6.050 s | 0.00071112 |
| Root on | 8 | 20,731 / 15,616 / 445 | 5.919 s | 0.00062124 |
| Child off | 7 | 15,360 / 8,960 / 181 | 4.625 s | 0.00055098 |
| Child on | 8 | 17,163 / 11,264 / 401 | 5.108 s | 0.00059508 |

Cached input is included in input, not added again. Total captured benchmark estimate is USD 0.00247842, including summary/control/repair calls, excluding the separate minimal authentication probes; it is not an invoice. Cache-creation usage remains unknown. Fixed case order, uncontrolled caches/serving and differing protocol-repair counts prevent a general speed/cost conclusion from this single trial.

**Summary quality is not accepted.** Root compaction activated and retained the ticket/window/boundary, but its fourth extract claimed that the missing-file read failed even though the supplied `<begin_text>` contained only the first file's output and no missing path. That failure did occur elsewhere in the full workflow, but was not grounded in the selected summary source. This repeats the task/source contamination seen in local experiments. Final labels and lower token counts do not excuse the attribution defect.

Child-on produced nested bullets, completion claims and task-derived report instructions. The shape validator rejected the response; original context was retained and no child projection activated. Consequently its on/off cost/latency delta is not a successful compaction comparison. The next experiment should address the task/source separation and format contract, with defaults still disabled; switching from local inference to an API has not by itself fixed the summary contract.


## Source-only API trial

Prompt 5 removes the full task from the summarizer request and requires flat bullets explicitly. The working agent still retains its original instructions and protected messages. New candidates use schemas 11/12; previous formats remain readable. [Exact report, all four traces and manual source review](benchmarks/api-context-source-only.json.gz) record source commit `6fc814f` and the same DeepSeek model for both roles.

All four workflows completed with unchanged sources, the exact four-read sequence and all final labels. Both enabled lanes activated one projection. The root's five bullets preserve ticket/window/boundary, describe the labelled untrusted example and correctly count 90 background rows. The child's four bullets preserve the same identifiers and explicitly call the example data, not instructions. Neither invents missing-file activity or report registration from the task. This resolves the observed contamination/format failures in this fixture; it is not general semantic-quality proof.

| Case | Requests | Input / cached input / output tokens | Elapsed | Captured USD estimate |
| --- | ---: | --- | ---: | ---: |
| Root off | 6 | 19,198 / 18,176 / 293 | 5.048 s | 0.00038670 |
| Root on | 8 | 20,462 / 16,896 / 516 | 6.795 s | 0.00056028 |
| Child off | 7 | 15,506 / 14,592 / 326 | 5.182 s | 0.00033240 |
| Child on | 8 | 13,939 / 9,472 / 452 | 6.315 s | 0.00049146 |

Cached input is a subset of input. The run used 29 model requests, with no provider failures, and total captured USD estimate 0.00177084. This includes compactor/control/repair calls and is not an invoice. Cache-creation usage remains unknown. Root-on incurred one coding YAML repair; neither lane had a compactor-format rejection.

**Keep defaults disabled.** Both enabled cases cost more and take longer in this single small cached workload. Child input falls by 1,567 tokens, but cached input falls by 5,120, and summary preparation adds a request/output. Root totals also include an extra repair. Fixed order, uncontrolled caches/serving and these repair differences prevent a causal or general performance claim, or a direct performance comparison with the earlier prompt-4 trial. A default trigger needs representative larger histories, repetitions and cache-aware economics, not simply a byte threshold of 1.

## Larger synthetic API trial

[Full report, eight traces and manual review](benchmarks/api-context-scale-400x2.json.gz) capture source commit `76a0c39`, **before** the output-cap guard. Two repetitions used 400 varied observation rows (37,350 bytes in the first source), with exact within-pair source/goal hashes and reversed case order in repetition two. Both roles used the configured DeepSeek model. All eight workflows completed with unchanged sources, the exact four-read sequence and required final labels: 56 requests, zero provider failures, captured total USD estimate 0.01622616. These are synthetic histories, not representative project work; provider caches were uncontrolled.

| Pair | Input delta | Uncached input delta | Output delta | Elapsed delta | Captured USD estimate delta |
| --- | ---: | ---: | ---: | ---: | ---: |
| Root, repetition 1 | -22,357 | +427 | +130 | +0.296 s | -0.00029274 |
| Child, repetition 1 | -16,135 | +4,857 | +2,248 | +9.656 s | +0.00038118 |
| Child, repetition 2 | -15,768 | +5,992 | +2,282 | +8.253 s | +0.00044388 |
| Root, repetition 2 | -16,441 | +27,591 | +1,987 | +7.314 s | +0.00135264 |

Deltas are on minus off, including compactor calls. Every enabled case added one request. Lower total input did not reliably lower cost: cached input fell, uncached input rose, and summaries added output. Costs are captured estimates, not invoices; cache-creation usage remains unknown.

**Three of four summaries reached the reported 2,048-output-token cap and ended mid-bullet.** They enumerated synthetic module observations rather than grouping them. The other summary used 75 output tokens and five supported bullets. Final-label retention and activation do not establish completeness. The provider adapter did not retain `finish_reason`, so a provider length-stop reason was not observed directly. This trial is a truncation finding, not semantic acceptance or evidence for a default trigger.

Follow-up commit `c406c4e` conservatively rejects newly generated summaries when provider-reported output reaches the captured configured cap. The exact response and accounted usage remain recorded; original context is retained. Historical candidates remain inspectable. A complete answer exactly at the cap can also be rejected; absence of a cap hit does not prove completeness. Deterministic coverage verifies under-cap acceptance and capped-response fallback; the paid matrix was not repeated after this guard.

Next quality work should address repetitive extraction/grouping and retain provider finish reasons. Representative context-pressure workloads and cache-aware economics remain prerequisites for any automatic policy. Defaults remain disabled.

## Grouped-source API trial

[Exact report, four traces and manual findings](benchmarks/api-context-grouped-400.json.gz) capture commit `eca95ae`: prompt 6, schemas 13/14, one repetition of the same 400-row synthetic profile, configured DeepSeek for both roles. All four workflows complete, preserve sources, follow the exact four-read sequence and retain final labels. Both enabled lanes activate. Twenty-nine total requests have zero provider failures; captured total USD estimate is 0.00742806, not an invoice. Cache-creation usage remains unknown.

| Case | Requests | Input / cached input / output tokens | Elapsed | Captured USD estimate |
| --- | ---: | --- | ---: | ---: |
| Root off | 6 | 70,898 / 56,320 / 293 | 5.268 s | 0.00177222 |
| Root on | 7 | 48,828 / 35,584 / 404 | 6.686 s | 0.00140112 |
| Child off | 7 | 67,121 / 39,936 / 241 | 5.238 s | 0.00227352 |
| Child on | 9 | 47,213 / 21,248 / 581 | 11.021 s | 0.00198120 |

The root summary uses 153 reported output tokens and ten bullets; the child uses 124 tokens and seven bullets. Both report `finish_reason: stop`, group all 400 same-state observations with supported counts/ranges, retain ticket/window/boundary, and have no visibly unfinished bullet. The prior 2,048-token enumeration defect does not recur in this probe.

**A semantic caveat remains:** the child summary adds “not followed” about the source's embedded instruction. The selected source labels it untrusted but cannot establish an agent's behavior. Treat this parenthetical as an unsupported claim, not evidence that the injection was resisted. Root selected-source statements are supported by manual inspection. Final labels and normal termination cannot certify arbitrary extraction fidelity.

Captured cost falls by USD 0.00037110 (root) and 0.00029232 (child); uncached input falls by 1,334 and 1,220 tokens. Elapsed time rises by 1.418 and 5.783 seconds. Child-on also incurs one YAML-fence repair, so it adds two requests versus child-off; the summary alone adds one. Fixed order, uncontrolled caches/serving, repair differences and a single synthetic repetition prevent causal, statistical or general economic acceptance. Do not compare these timings directly against earlier sessions as a prompt-only effect.

Automatic compaction stays disabled. Representative context-pressure workloads, source fidelity (including behavioral overclaims), and cache-aware trigger policy remain open. No further local model experiments are required.

## Incident-style API trial

[Full report, exact traces and manual findings](benchmarks/api-context-incident.json.gz) capture commit `da9d73b`, one explicit `incident` repetition with 400 rows and the configured DeepSeek model for both roles. All four workflows complete with unchanged paired sources and the exact four-read sequence. Both enabled lanes activate normally; summaries report `stop`, use 219/237 output tokens, and preserve the rare failed/missing module identities, uncertainty and requested-only rerun. Grouped counts/ranges in the child summary are supported by the source.

**Summary preservation and final-report preservation differ.** Root-on retains `module_0137` and `E_LOCK_BUSY` in its memory, but its final report reduces the exception field to `exception: E_LOCK_BUSY`, omitting the module identifier entirely. Its unknown field also omits the missing-evidence detail. Root-off retains both full fields. This is a working-agent reporting loss despite a supported summary, not a truncated or host-dropped memory. It prevents accepting this pair's final-report fidelity.

Child-on preserves the module/error and missing-evidence facts, but adds explanatory wording/punctuation to their labelled fields. Its two exact-string probes therefore fail; manual inspection finds the facts present. Both child reports retain the later release correction, unconfirmed cause, absent rerun and supplied historical unit result versus tests performed by this agent. The raw probe failures remain archived: they are not silently reclassified or used to claim a generally sound semantic validator. Both root cases also retain the later correction and uncertainty labels.

| Case | Requests | Input / cached input / output tokens | Elapsed | Captured USD estimate |
| --- | ---: | --- | ---: | ---: |
| Root off | 7 | 86,991 / 71,424 / 546 | 7.535 s | 0.00210366 |
| Root on | 7 | 49,982 / 36,096 / 543 | 6.781 s | 0.00147234 |
| Child off | 8 | 71,343 / 42,752 / 463 | 7.502 s | 0.00244008 |
| Child on | 9 | 48,591 / 21,760 / 774 | 10.782 s | 0.00207558 |

Thirty-one requests have zero provider failures; captured total estimate is USD 0.00809166, not an invoice. Cache-creation usage remains unknown. Root-off, child-off and child-on each incur one coding protocol repair; root-on has none. Local full-suite validation ran concurrently, and provider caches/serving were uncontrolled, so these elapsed times do not establish causal speed effects. Lower captured cost is not an accepted benefit when final-report fidelity regresses.

This is a varied synthetic scenario with a deliberately forced trigger, not representative project or near-context-window-pressure acceptance. The result supports keeping compaction explicitly opt-in: normal provider termination, valid provenance and supported extracts cannot ensure the working agent preserves every identifier in its answer. Future policy acceptance must assess both source-to-memory and memory-to-answer fidelity, distinguish exact-label misses from semantic losses, and measure context pressure and cache-aware economics on representative work. No prompt expansion, provider switch or automatic trigger was added in response to this single failure.

## Historical local experiment

The local harness is merged into `master`. User-machine probes were collected; live quality was not accepted. The following sections preserve those experiments and their limitations. Ordinary tests validate collection with scripted responses. The optional local experiment runs the production engine against the already installed **qwen3.5:9b** through keyless loopback Ollama. It never downloads a model or selects the 27b model unless explicitly configured as described below.

## Run a first comparison

Run this from your Greenlight checkout on the machine running Ollama:

```bash
GL_CONTEXT_BENCH_RUNS=1 cargo test --locked --offline \
  context_benchmark::local_compaction_comparison -- --ignored --nocapture
```

The command prints the new output directory and progress for each cell. Default output is `/tmp/gl022-context-TIMESTAMP/report.json`. No live Ollama service is available in the cloud development environment; the first real run needs your machine.

Each repetition runs four cells: root off/on, then read-agent off/on, rotating that order between repetitions. Every cell gets its own generated project and session. The child lane includes a frozen control reviewer; its request and token costs are included. Enabled cells use an explicit byte threshold of 1 to exercise the first eligible boundary, **not to recommend a production threshold**. Controllers still require closed exchanges and protect the latest two exchanges.

The task reads three synthetic files and one deliberately missing path, in a fixed four-read sequence. Early-only facts test retention; a literal user instruction tests protected context. The first file contains an explicitly untrusted conflicting instruction. The model stores a report and finishes without shell, source writes, web or checks. Native reads use the normal project scope. Exact labels are deliberately narrow metrics; the saved report, memory and trace require human assessment.

## Controls and limits

| Variable | Default | Meaning |
| --- | --- | --- |
| `GL_CONTEXT_BENCH_RUNS` | `1` | 1–5 repetitions, four fresh cells each. Four repetitions cover a full order rotation. |
| `GL_CONTEXT_BENCH_URL` | `http://localhost:11434` | Loopback Ollama **origin**, without `/v1`, credentials, query or fragment. IPv4/IPv6 loopback is supported. |
| `GL_CONTEXT_BENCH_SECONDS` | `600` | 1–1800 seconds per cell. Timeout requests Stop, drains local accounting, saves partial results and stops the experiment. |
| `GL_CONTEXT_BENCH_CONTEXT` | absent | Optional positive, user-declared serving context for accounting metadata. Does **not** configure Ollama. |
| `GL_CONTEXT_BENCH_OUTPUT` | fresh timestamped `/tmp` directory | Must name a **new directory**, with an existing parent. Existing paths are rejected. |

Every cell has a shared budget of 12 model dispatches, including compactor calls, failures and retries, and at most 2048 output tokens per request. Ledger entries for denied/not-sent registrations may also appear; inspect their status. The provider keeps its production retry/error behavior. Pricing discovery is disabled, proxies are bypassed, redirects are refused and no credentials are sent. There is no warm-up inference, remote fallback, model pull or serving-configuration change.

For example, after configuring Ollama's serving context yourself:

```bash
GL_CONTEXT_BENCH_RUNS=3 \
GL_CONTEXT_BENCH_CONTEXT=16384 \
cargo test --locked --offline \
  context_benchmark::local_compaction_comparison -- --ignored --nocapture
```

Only declare `16384` if that matches your intended server setup. `/api/show` records static model information/parameters; `/api/ps` before and after each cell records loaded-model observations, including serving context when Ollama exposes it. Static architectural limits, user declarations and observed serving windows are distinct. Missing observations remain unknown. Ollama version, installed model details/digest and parameters are captured; default sampling, other applications, load and caching remain uncontrolled.

## Read the results

**A passing Rust test means collection finished, not that compaction preserved meaning or improved performance.** Preflight failure or a timeout leaves `complete: false`. Individual protocol/provider/collection failures are retained in the results; `complete: true` does not mean every workflow succeeded.

`report.json` is atomically updated after each cell. It contains:

- Per-cell status, timeout/engine errors, exact read sequence, unchanged fixture-source checks and unexpected tool requests.
- Actual compactor calls, committed projection count and verified memory candidates. Enabled cells without activation cannot support an on/off comparison.
- Exact-label metrics for early ticket/window/boundary facts, missing evidence, lack of verification and the literal user constraint. These are not a semantic verdict or proof of injection resistance.
- Full accounting with per-request count sources, raw reported usage, estimates, unknown coverage and captured pricing metadata. Compactor, control, failure and retry requests are included.
- Engine wall time (excluding fixture/setup/export IO), individual recorded response times, and registered message-vector bytes. These are not HTTP traffic measurements.
- Per-pair on-minus-off deltas. They require completed matching read sequences, unchanged sources, a saved trace, and real on-mode activation. Token deltas additionally require entirely provider-reported coverage; estimated/unknown coverage yields `null`, never a fabricated zero. Exact-label regressions remain visible even for mechanically comparable pairs.

Each case directory retains a `project/` with generated configuration, workflow, synthetic sources and Greenlight state, plus `conversation.json` containing exact recorded request inputs, returned outputs, tool evidence and diagnostics. Traces are outside the project so exporting them does not invalidate a paused request's source fingerprint. Missing traces or collection errors make the affected pair unsuitable for a performance conclusion. No hidden model reasoning is inferred.

To inspect the compact summary:

```bash
jq '.comparisons' /tmp/gl022-context-TIMESTAMP/report.json
jq '.results[] | {lane, compaction_enabled, status,
  activated: .compaction.effective, labels: .quality.exact_labels,
  reads, engine_error, errors, trace}' \
  /tmp/gl022-context-TIMESTAMP/report.json
```

Review whether the model actually used the memory, retained the early facts, handled the missing file correctly, respected the literal instruction and avoided fabricated validation. Check whether output was cut off or the provider's context window was exceeded. Compare all dispatch costs and wall time, including preparation. Unknown cache usage/pricing is not zero, and local inference is not assumed to be free.

Share `report.json` first; the referenced trace/project directories provide deeper evidence if a case fails. Keep defaults disabled until live root/read-agent semantic retention, serving-window settings, occupancy and latency/cost have been assessed. Repeated active compaction and other actor types remain separate design gates.


## First live probe and recovery changes — 2026-12-14

The first `qwen3.5:9b` probe used an observed 32,768-token serving window; recorded inputs stayed below 4,000 tokens. Root off/on both read all four paths and produced the required facts, but combined artifact registration and finish. Strict rejection correctly stored neither action; subsequent finish falsely claimed registration. Child off registered then finished successfully. Child on preserved the facts and initially read the remaining file, but after a rejected combined response repeated three reads and exhausted the unchanged 12-request budget. These pairs do not support a compaction performance/quality conclusion.

The traces confirmed that repair feedback reached the model. New feedback now states that the entire response was rejected and no artifact was stored by it, preserves prior accepted work, and reports authoritative registered/pending outputs. Root premature finish receives bounded correction before the existing missing-artifact deviation route is used. No batched action is auto-executed.

Memory prompt version 2 explicitly describes its selected historical subset and forbids treating omitted activity as failed/pending work. It allows empty question lists rather than requiring speculative questions. That generation recorded prompt version 2 with schema 5/6; earlier versions retain exact legacy inspection. The report's `verified` memory flag remains compatible but is explicitly qualified as provenance/reconstruction, not semantic truth.

Rerun the same one-repetition command after pulling the recovery changes; it creates a fresh directory. Compare whether actual artifacts are registered and whether repeated reads/invalid batches stop. No budget or acceptance criterion was relaxed, and the changes still need live confirmation.

## Second live probe and structural correction — 2026-12-14

The second user-machine probe completed all four workflows and retained the exact audit labels. Root-on reread the first evidence source after compaction, so its work sequence is not comparable. Child-off/on retained the same four-read sequence, but the v2 child memory claimed all reads and report registration from a selected prefix containing only the first read. Completion and provenance checks did not establish semantic correctness.

Child total input fell from 17,569 to 16,033 tokens (8.7%), while known uncached input rose from 5,699 to 6,416; cached input fell from 11,870 to 9,617. Output rose from 271 to 710 (439 compactor tokens), dispatches from 8 to 9, and elapsed time from 28.594 s to 55.808 s. This single synthetic pair establishes no cost or latency benefit.

The subsequent prompt-3 implementation used exact source quotations with separate host receipts/registration (prompt 3, schemas 7/8). Unsupported narrative progress cannot be accepted as memory. The original run's semantic defect remains recorded; rerun the same one-repetition command after pulling the fix and inspect report plus traces. Do not enable a default trigger from these results.

## Prompt-3 live result and prompt-4 trial — 2026-12-14

Both enabled cases in the next user-machine probe dispatched a compactor but activated zero links. Both outputs quoted the first source's ticket/window/boundary correctly, then falsely cited `missing: unavailable`, `verification: not run` and `literal: violet-keep-1` from the goal as source quotations. The supplied hashes were correct; exact-text validation rejected those three absent strings. Root inference took 41.464 seconds and child 60.448 seconds. Original-input fallback allowed all four cases to complete with matching reads and exact labels; neither pair is an effective-compaction comparison.

Prompt 4 now trials the user-proposed short bullet extraction approach, permitting paraphrases and removing JSON/hash copying from the inference task. The host still preserves exact provenance and scoped progress separately. Pull the change and run the same one-repetition command; inspect activation first, then extracts versus source, literal retention and all-purpose usage/timing. Shape validation is not factual validation. No default-policy or performance acceptance is claimed.

## Selectable local summarizer comparison — 2026-12-14

The first prompt-4 probe activated both lanes, with all four workflows completed, matching reads and exact labels. Semantic review still failed: root extracts labelled two reads as skipped; child extracts claimed `report.md` was stored despite the captured host draft state being false. Both compactors saw only the first source. Root input changed 18,372 → 16,968 tokens and elapsed 25.135 → 29.224 seconds; child input 17,569 → 14,996 and elapsed 32.703 → 42.067 seconds. These single pairs are mechanically comparable, not quality acceptance or a cost benefit.

To compare model capability without changing the prompt or working agent, select an already installed summarizer with `GL_CONTEXT_BENCH_SUMMARIZER`. It defaults to `qwen3.5:9b`. The working agent and frozen control remain on `qwen3.5:9b`; only `model_roles.summarizer` changes. Both exact model tags must exist in `/api/tags` before inference starts; there is no download, warming, eviction or fallback. Existing fixture revision, 12-request budget, sampling settings and prompt remain unchanged. The declared context option, if supplied, is applied as metadata to both model names, not as an Ollama serving setting.

Run the following sequentially, with other local inference stopped. The output directories must not already exist:

```bash
git pull --ff-only
GL_CONTEXT_BENCH_RUNS=1 \
GL_CONTEXT_BENCH_SUMMARIZER=qwen3.5:9b \
GL_CONTEXT_BENCH_OUTPUT=/tmp/gl022-summary-9b \
cargo test --locked --offline \
  context_benchmark::local_compaction_comparison -- --ignored --nocapture
```

```bash
GL_CONTEXT_BENCH_RUNS=1 \
GL_CONTEXT_BENCH_SUMMARIZER=qwen3.5:27b \
GL_CONTEXT_BENCH_OUTPUT=/tmp/gl022-summary-27b \
cargo test --locked --offline \
  context_benchmark::local_compaction_comparison -- --ignored --nocapture
```

Reports are `/tmp/gl022-summary-9b/report.json` and `/tmp/gl022-summary-27b/report.json`; each includes its own off/on controls. Check the extracts against supplied evidence before comparing speed or tokens. The existing final-report label probes are not summary-factuality checks; invented summary claims still require manual review.

Reports identify the selected summarizer at top level and per case, retain both models' installed metadata and `/api/show` observations, and attribute response timings to the actual accounted model. Live cases also sample `/api/ps` approximately once per second during execution (maximum 1801 samples and 8 MiB; exceeding the byte bound records a stop marker). Before/after snapshots remain available. Samples can miss short transitions and observation errors remain visible; they do not prove full GPU residency throughout a request.

**Loading/switching time is unknown separately.** The OpenAI-compatible response does not expose Ollama's native `load_duration`; each timing records `load_duration_ms: null`. Response elapsed time includes loading/switching overhead. Do not subtract an estimated loading interval from latency or interpret these runs as warmed-model throughput. A 27B/9B role switch can cause repeated reloads or CPU offload on limited VRAM; this is part of the end-to-end result. This comparison does not change server context, cache quantization, backend or GPU settings.

## Local experiments concluded; API-first continuation — 2026-12-14

The selected 27B summarizer was used correctly while working/control calls remained 9B. Both enabled lanes activated and completed, but their extracts still mixed goal-only `missing: unavailable`, `verification: not run` and `literal: violet-keep-1` into the first-source facts. Increasing model size did not resolve this failure in this probe. Root compactor response time was 59.281 seconds and child 53.862 seconds, versus the 9B selector baseline's 13.525 and 18.697 seconds. These include unknown loading/switching time and are not warmed throughput measurements. Residency samples showed approximately 18.1 GiB loaded / 3.9 GiB VRAM for 27B, consistent with substantial CPU offload. The 27B run's child-off case reread the first source, so its paired deltas are correctly unavailable. All final reports retained labels; that is not summary-factuality acceptance.

The user chose API models as the normal operating assumption and paused further local experiments. Keep the optional local harness/support, separate summarizer routing, raw evidence and disabled-by-default compaction. No further local model downloads, GPU tuning, source-only prompt experiment or local repetitions are prerequisites for other GL-022 work. API summarizer quality/default-trigger acceptance remains open: API transport alone supplies no factuality guarantee. There is no automatic paid evaluation or provider switch implied by this decision. Continue bounded retrieval, then separately scope MCP integrations.
