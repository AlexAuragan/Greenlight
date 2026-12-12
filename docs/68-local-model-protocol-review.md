# Local model protocol review — 2026-12-12

Review of the user-supplied GL-021 audit trace using `qwen3.5:9b` through local Ollama. This document retains findings and event references, not the uploaded conversation or private project contents. The underlying run is evidence of this model/protocol combination, not a general model benchmark.

## Child-diagnostic follow-up implemented — 2026-12-12

The first GL-022 slice now scopes model-facing repair guidance to the active child profile: read-only gets read, an agent writer gets read/private-workspace write, and tool-free stages get no tools. Only enabled tools receive syntax examples. Typed parser name errors preserve the original diagnostic text while allowing child-specific presentation without matching strings. The original failed response and exact parser error remain in `parallel.child-response` / `parallel.child-turn.validation_error`; root parser messages, rejection rules and permission checks are unchanged. The global catalog therefore remains visible as original forensic evidence, not as the child's repaired capability list.

The subsequent stage-contract slice makes `current_stage.output` and top-level `output` agree on the local definition name, with host exports kept in `host_mapping` and provenance in `child_workflow`. Nested instruction headers no longer advertise a second mapped output as the requested report. Error guidance uses the canonical name; existing accepted aliases and persisted export mappings are unchanged. This does not resolve report/finish serialization or establish improved live qwen3.5 behavior. Those remain the next GL-022 work described below. The historical findings refer to the supplied pre-fix run.

## What the trace establishes

| Agent | Responses | Successful reads | Failed reads | Rejected response formats/actions |
| --- | ---: | ---: | ---: | ---: |
| correctness | 12 | 5 | 1 | 6 |
| safety | 6 | 3 | 0 | 3 |

The native read tool worked. One guessed source path failed; the agent subsequently listed project paths and found the real file. It also corrected an `action: read` response after receiving the canonical `action: tool` / `tool: read` example. This was not a permissions refusal or general tool outage.

The final correctness responses at events **184, 194 and 204** were byte-identical (1,968 bytes; SHA-256 prefix `8fdf52586b7f`). Each combined a report action and a finish action in one YAML mapping, producing duplicate `action` keys. Recorded request **191** contained the rejection from event **187** as its final user-role message; request **201** contained the rejection from **197**. Inputs grew from 20 to 22 to 24 messages. Feedback was retained and included in subsequent prepared requests; this was not the harness resending an unchanged conversation. The model failed to adapt to that feedback in these final attempts.

The safety agent also combined artifact and finish, with malformed Markdown fences. After the first rejection it sent finish alone. The host correctly refused because the draft had never been accepted. It then produced another malformed combined response. No part of a rejected response was executed or silently registered.

The produced report identified real implementation/validation gaps, but also misstated the documented failing-test count. It must remain model-authored advice, not a verified test result.

## Structural weaknesses in the harness contract

1. **One free-form response must encode one strict YAML action.** Multi-line report content, fencing and a separate finish turn form a brittle interface for this model. The system already says “one action” and “finish in a separate response”; merely repeating those words is not proven to fix this run.
2. **Nested prompts expose several output names.** The current packet declares `collection.md`, nested instructions name `evidence.md`, and the parent's eventual report is `correctness.md`. These aliases are deliberately accepted by the child parser; the observed filename is not itself a rejection bug. They still impose avoidable cognitive load. The model-facing stage contract should expose one canonical output; mapping/provenance belongs in separate context.
3. **A child error advertises the global tool catalog.** Event **141** lists read/write/shell/web/check/prepare_check even though this child only has read. Capability enforcement still rejects forbidden tools, but model-facing repair guidance should describe the active profile. The original parser error must remain in forensic evidence.
4. **Nested parent obligations obscure the immediate task.** Gathering evidence, later synthesis and eventual human questions are presented together. The current phase should be the leading instruction; later-stage requirements should be clearly separated.

These are protocol/prompt design weaknesses, alongside demonstrated model adherence failures. The trace does not show missing feedback delivery, a broken read adapter or a reason to bypass validation.

## Next GL-022 work

- Completed: scope repair feedback/tool descriptions to the active child profile, retaining raw errors and outputs.
- Completed: normalize the visible stage/output contract across nested definitions without changing persisted provenance or export mappings.
- Prepared: [fixed-task report/completion comparison](70-report-protocol-comparison.md), including current YAML, phase-guided YAML and schema-constrained terminal JSON reports. Local inference/review remains pending; production parsing is unchanged. Keep unknown/multi-action responses rejected; do not extract intent or execute partial parses.
- Compare model/protocol combinations on the same small scripted task before selecting defaults. A larger local model may help, but no live 27B test was run for this review.

## Discoverability and evidence changes delivered now

**Conversation details** is visible in the agent chat and grouped activity inspector. It opens a captured, scoped, read-only transcript with exact prepared inputs expanded per dispatch, returned output, tool results and error feedback. Missing trace payloads remain explicitly unavailable. Esc returns to the preserved chat draft/position. Opening the reader makes no provider/tool request. Full session dumps remain available for older attempts that cannot be matched to the currently retained child snapshot.
