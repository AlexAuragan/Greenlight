# Local Qwen compaction evaluation (GL-022)

The harness is implemented on `feat/ollama-local-test-kit`. A first user-machine probe was collected; live quality is not yet accepted. Ordinary tests validate collection with scripted responses. The opt-in experiment runs the production engine against the already installed **qwen3.5:9b** through keyless loopback Ollama. It never downloads a model or selects the 27b model.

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
