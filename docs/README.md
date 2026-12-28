# Greenlight documentation

Use these documents for current behavior. The [indexed backlog](../TODO.md) tracks remaining work. Completed UI research/plans and proportional mockups were removed after implementation; Git retains their history. Settled decisions and unfinished requirements remain below.

## Start and use Greenlight

| Topic | Reference |
| --- | --- |
| Install, update, initialize and select a project | [Installation and projects](22-installation-and-projects.md) |
| Current TUI controls, popups, drafts, artifacts and Edits | [Interactive TUI](11-tui.md) |
| Once/process/session/project/global permissions | [Saved approvals](08-persistent-approvals.md) |
| Sandbox reliability and practical checks — accepted design | [Sandbox and verification proposal](53-sandbox-and-verification-design.md) |
| Pinned artifact fetching, offline installation and cache cleanup | [Check dependencies](55-pinned-check-dependencies.md) |
| Named offline checks, synthetic Git, generated diffs and guarded import | [Isolated verification](54-isolated-verification.md) |
| Bounded parallel review groups (GL-021 first slice) | [Parallel review orchestration](60-parallel-review-orchestration.md) |
| Reusable nested review-only workflow imports | [Nested review workflows](61-nested-review-workflows.md) |
| Sequential review chains and parent return | [Sequential review subworkflows](62-sequential-review-workflows.md) |
| Model role defaults and session dispatch budgets | [Roles and budgets](52-model-roles-and-session-budgets.md) |
| Provider profiles, role routing and pinned retry identity | [Provider routing](71-provider-routing-plan.md) |
| Optional combined native diffs by step/attempt | [Grouped review](51-grouped-native-edit-review.md) |
| Diff hunks and verification evidence exports | [Diff review and evidence](50-diff-hunks-and-verification-evidence.md) |
| Artifact comments and human version editing | [Artifact review](49-artifact-review.md) |
| Read-only inspection pipelines | [Runtime guide](48-safe-inspection-pipelines.md) · [Design](47-safe-inspection-pipeline-design.md) |
| Automatic project inspection and exact-command fallback | [Inspection permissions](46-project-inspection-permissions.md) |
| Project-only reads, excerpts, content search and directory filtering | [Native file discovery](36-native-file-discovery.md) · [Bounded retrieval](74-bounded-code-retrieval.md) |
| MCP configuration, discovery, approvals and recovery | [Supported capability and permission contract](75-mcp-capability-and-permission-design.md) |
| MCP browser/HTTPS acceptance and reproducible test kit | [Integration evidence](76-mcp-integration-acceptance.md) · [Browser smoke kit](../examples/mcp4/README.md) |
| Explicit user reruns of historical tool calls | [Tool reruns](37-tool-reruns.md) |
| Saved exact requests across app restarts | [Provider continuations](38-provider-continuations.md) |
| Rate limits, provider errors and explicit retry | [Provider recovery](19-provider-failures.md) |
| Full model/tool evidence and local exports | [Conversation dumps](35-conversation-dump.md) |
| Input/cached-input/output counts and model pricing | [Usage and pricing](18-token-usage-and-pricing.md) |
| Conversation routing, live guidance and clarification replies | [Manager guidance delivery](42-idle-manager-delivery.md) |
| Per-file restore failures and rollback assessment | [Restore failure assessment](58-restore-failure-assessment.md) |
| File-body retention decision and recovery limits | [Snapshot evaluation](45-file-body-snapshot-evaluation.md) |
| Git-aware identity checkpoints and native patch export | [Git observations and patches](59-git-checkpoints-and-native-patches.md) |
| Historical restart checkpoints and recorded branch comparisons | [Historical restarts](44-historical-restart-and-branches.md) |
| Optional background summaries and saved evidence | [Optional summaries](43-optional-summaries.md) |
| Read-only project/pipeline questions | [Manager Q&A](21-manager-qa.md) |
| Actual application renders | [Ratatui captures](screenshots/README.md) |

## Runtime contracts

| Topic | Reference |
| --- | --- |
| Execution, attempts, ownership and verification | [Execution contract](01-execution-contract.md) |
| Workflow definitions and configuration precedence | [Workflow format](02-workflow-format.md) |
| Events, branches and immutable artifacts | [Persistence](03-persistence.md) |
| Modules and trust boundaries | [Architecture](04-architecture.md) |
| Read budgets, oversized legacy evidence and refresh caching | [Resource budgets](40-resource-budgets.md) |
| Descriptor-relative project/state IO and race tests | [Anchored file access](39-anchored-file-access.md) |
| Native write journal and interrupted-write recovery | [Edit history](07-edit-history.md) |
| One-time/process/project/global grants | [Approvals](08-persistent-approvals.md) |
| Guarded restoration, forks and scope limits | [Workspace restore](09-workspace-restore.md) |
| Mandatory shell isolation and its limits | [Linux sandbox](10-shell-sandbox.md) |
| Coding-action fields, envelope handling and corrections | [Agent protocol](13-agent-action-protocol.md) |
| Hash manifests, drift and journal correlation | [Workspace recording](14-workspace-recording.md) |
| Legacy Stepwright compatibility | [Name migration](15-name-migration.md) |

## Decisions, future work and validation

- [Context measurement and compaction](72-context-measurement-and-compaction.md): typed eligibility, bounded memory/prefix selection, root/read-agent opt-in controllers, exact checkpoint provenance and the current opt-in delivery policy.
- [Provider host TLS trust](77-provider-host-trust.md): startup-only CA capture, routed/pricing transports, validation and restart requirements.
- [Compaction evaluation](73-context-compaction-evaluation.md): explicit bounded API on/off collection, historical local Qwen probes, exact traces, qualified metrics and the manual semantic-quality gate.

- [Executable read agents](64-executable-read-agents.md): explicit child profile, native read authority, addressed permissions, saved action conversations and parent artifact return.
- [GL-021 completion checklist](63-gl021-completion-plan.md): completed slices, remaining work packages, acceptance criteria and an explicit proposed scope cut.
- [Settled decisions](16-decision-log.md): rationale and current boundaries, including explicit deferred work.
- [Project execution coordination](41-project-execution-coordination.md): GL-007 design implemented by GL-028; exclusive workflow/control leases, read-only exceptions, interrupted owners and contextual busy feedback.
- [Conversational coordinator contract](20-conversational-coordinator.md): retains unimplemented targeted delivery, guarded routing and live-owner inbox requirements. Read-only Q&A and explicit idle delivery are implemented; confirmed restart binding and live delivery remain open.
- [Code review](code-review.md): readability changes, corrected oversights and deferred findings.
- [Architecture and mission review after GL-038](78-architecture-and-mission-review.md): ranked recovery/Inbox findings, measured avoidable work, proportional design patterns and the recommended cleanup order before GL-039.
- [Synthetic sandbox validation](56-sandbox-validation.md): reproducible CLI, cold/warm, verification-phase and output/child-resource/retained-cache measurements, opt-in pinned runtime/dependency-project provisioning and exact execution/download provenance.
- [GL-035 acceptance review](57-sandbox-validation-review.md): current coverage, review fixes, exact host constraints and closure conditions.
- [Validation](06-validation.md): current evidence and reproducible checks.
- [Manual smoke tests](17-smoke-test.md): acceptance scenarios for real terminals and disposable projects.

Files under [prompts](prompts/) are compiled runtime resources, not disposable planning documents. Changes there can alter model behavior and require the protocol/manager checks. Numbering gaps are intentional; surviving files retain stable paths.

- [Local Ollama setup and compatibility](66-ollama.md) — keyless local models and the prepared GL-021 test kit.

- [GL-037 UX/UI proposal](67-child-workspace-ux-plan.md) — semantic activity, Inbox, message bubbles, copying and focus cleanup; see the explicit partial-delivery status.

- [Chat-first interaction and frontend/backend boundary](69-chat-first-ui-boundary.md) — GL-038 scoped queries, session/history and Inbox/chat read models, real/fake application port and remaining migration and deferred GL-039 product direction; GL-037 is merged, GL-038 is in progress.
