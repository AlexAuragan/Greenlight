# Opt-in MCP tools — GL-022 design gate

Recorded 2026-12-15. **MCP-1 offline contracts and MCP-2 explicit metadata discovery/schema validation are implemented on the feature branch. MCP-3a/b add grant persistence, the durable call ledger, frozen root capabilities and guarded dispatch through CLI/TUI approvals. MCP-3c adds explicit-user reruns and readable recovery. MCP-4 review and controlled Playwright HTTPS/auth integration acceptance are complete; arbitrary hosted-service compatibility is not implied.** API-first model use does not determine MCP transport. The initial recommendation is a bounded remote HTTPS tools client; local subprocess servers require a separate isolation decision. Compaction quality/default-policy acceptance and optional indexing remain independent.

## User experience and scope

A user explicitly registers a server and selects tools. A workflow lists the exact permitted tool aliases. The agent sees only those tools, their bounded input schemas and normal action syntax. A call opens the existing approval dialog with the destination, tool and arguments. Returned text becomes normal recorded tool evidence. The user should not have to operate protocol sessions, JSON-RPC IDs or transport controls.

Initial scope: remote Streamable HTTP over HTTPS, tools discovery/calls, configured server-specific bearer/API-key-header authentication or explicitly unauthenticated servers, root coding workflows only. Use existing terminal/TUI approval, cancellation, history and conversation dumps. No runtime is enabled by merely loading a project. No implicit tool discovery through an LLM provider. Native read/write/shell/web/check permissions retain their existing meanings.

Initially defer stdio/process launch, local HTTP, legacy HTTP+SSE, OAuth browser login/token refresh, prompts/resources subscriptions, image/audio rendering, sampling, elicitation, server-initiated tools, dynamic roots and nested/child MCP execution. This is a declared interoperability subset, not a claim of full MCP support. Unsupported servers/capabilities get an actionable error. Native read-only child profiles do not acquire external tools.

## Trust has two separate layers

1. **Operator registration:** a user-managed registry outside the checkout defines endpoint, credential source and exact local-to-server tool bindings. A checkout, model or server result cannot modify that registry or add a server. Registration alone does not grant tool execution.
2. **Tool grants and call validation:** workflow scope, validated arguments, a live execution owner and either a current user decision or a matching session/project tool grant authorize a call. A grant covers the selected server/tool across arguments, not every tool on the server. A native `read: allow` or a shell grant never authorizes MCP calls. Server claims such as `readOnlyHint`, `idempotentHint` and `destructiveHint` are advisory data, not permission evidence.

Operator registry (accepted by offline `mcp-inspect`; no server connection):

```yaml
# $XDG_CONFIG_HOME/greenlight/mcp.yaml, falling back to ~/.config/greenlight/mcp.yaml
servers:
  issues:
    transport: streamable_http
    url: https://issues.example.com/mcp
    auth:
      bearer_env: GREENLIGHT_ISSUES_MCP_TOKEN
    tools:
      lookup: issue_get
      comment: issue_add_comment
```

For header-auth services, `auth.env_headers` may map a reviewed header name to a trusted environment-variable name, for example `CONTEXT7_API_KEY: GREENLIGHT_CONTEXT7_API_KEY`. It is mutually exclusive with `bearer_env`. Only the user registry can define it; project files cannot supply header names/values or env bindings. No inline secrets, arbitrary interpolation templates or overrides for routing/hop-by-hop headers (`Host`, `Connection`, proxy headers, etc.). `auth: none` must be explicit where no credential is needed. A configured missing credential fails rather than falling back to anonymous access.

Operator-only per-server timeout settings distinguish startup, catalog and calls. Proposed defaults are 30 seconds startup, 10 seconds catalog and 120 seconds per tool call; host ceilings are 60, 30 and 600 seconds respectively. Model/project arguments cannot raise them. A hard-coded 30-second tool timeout would make legitimate slow tools unnecessarily produce uncertain outcomes. Approval-wait time is separate from network execution deadlines.

Server aliases and local tool aliases use a restricted ASCII grammar. The server's external tool names remain separate. Model-facing names such as `mcp.issues.lookup` cannot collide with native tools. Project configuration can request only registered aliases; it cannot supply URLs, executable commands, credential sources, header values or server defaults. Workflows enable exact aliases, not `mcp.*`. Denied/unknown aliases fail before any connection. The project's effective root tools must explicitly include the requested MCP alias; a generic MCP enable flag is insufficient.

The registry is security-sensitive: anchored bounded loading, regular file only, no symlink substitution, bounded server/tool counts, invalid/unknown fields rejected. Registration must be an explicit user command, separate from project initialization and workflow opening. No `npx`, package installation or server startup as a registration side effect. A registry edit changes its fingerprint; changed server/tool bindings invalidate matching saved grants and unsent prepared calls, while unrelated entries do not invalidate an unchanged grant. Project/grant directories remain excluded from retrieval.

## Discovery and model requests

After explicit registration and project/workflow enablement, connect only to that registered endpoint. Negotiate the declared protocol version and tool capability; initialize and complete the lifecycle before listing tools. Do not fetch arbitrary URLs suggested by server metadata or perform OAuth discovery in the first slice. Use a pinned, MSRV-compatible Rust MCP client rather than inventing a partial SSE parser inside the native web tool.

Reference protocol: 2025-11-25 Streamable HTTP/tools. The implementation gate must select and record the precise SDK release and tested protocol-version set. Unsupported negotiated versions fail explicitly; a server upgrade must not silently activate newer features. Preserve Rust 1.89 support unless a separate dependency decision is made. The current SDK README describes newer lifecycle options too; using its latest defaults without checking them is not sufficient.

Bound pagination before materializing a catalog. Resolve only operator-selected bindings; reject duplicate/ambiguous names, missing tools and unsupported schemas. Validate tool schemas with a compatible JSON Schema implementation (2020-12 as required by the chosen protocol), without network/external reference resolution or unbounded recursion. Do not hand-roll a permissive validator. Reject unsupported schema features clearly instead of accepting arbitrary arguments.

Freeze the enabled catalog for the run: server registry identity, negotiated version, external name, description, input schema and relevant metadata hashes. Include schemas/descriptions as labelled untrusted capability data in new model requests; do not promote server `instructions`, annotations or output into system instructions. Server `list_changed` notifications mark the catalog stale; refresh before another unsent call and require new approval if the selected server/tool identity changed. Disable an unavailable tool rather than silently remapping it. Frozen provider retries retain their exact prior messages, while actual tool dispatch still checks the current authorized binding.

Recognized action syntax (pure parsing only; runtime dispatch is blocked):

```yaml
action: tool
tool: mcp.issues.lookup
arguments:
  issue_key: GL-022
```

`arguments` must be a JSON-compatible object matching the frozen input schema. Bound nesting to 64 levels before recursive validation/canonicalization; reject nonfinite numbers, YAML-specific values, duplicate keys and reference/alias expansion that exceeds the input budget. Existing native fields (`input`, `path`, `query`, line ranges, artifact fields) are invalid on an MCP action; arguments are invalid on native actions. The parser recognizes only the reserved MCP namespace syntactically; configuration, workflow scope and registry lookup provide execution authority. Parsing never connects to a server. No fuzzy tool matching or model-selected URL/transport.

## Permissions and effects

The user selected **server/tool grants across arguments** on 2026-12-15. Do not require a separate whitelist entry for every issue key, query or other argument variation.

| Choice | Scope |
| --- | --- |
| Allow once | Only this pending call, with its currently displayed arguments |
| Allow this tool for this session | This server/tool with any schema-valid arguments in the current workflow session, including its branches |
| Always allow this tool for this project | A persistent project grant for this server/tool across workflow sessions |
| Deny | Do not execute this pending call |

Tools without a matching grant default to asking, including tools advertised as read-only. Reuse the current approval transport, liveness routing and saved-grant storage conventions, with typed MCP scopes/choices. Do not mislabel a process-only choice as session persistence or show unsupported global/server-wide choices. Closing a TUI dialog with Esc leaves the call waiting under the existing modal behavior. A decision targets its unique pending request, not the current selection.

A session/project grant binds project identity, the registered server destination/auth binding, exact local tool alias/external name and selected tool-definition fingerprint. **Arguments and argument digests are not part of the reusable grant key.** Arguments still appear in the dialog/history, must satisfy the current schema and limits, and are captured exactly for audit and recovery. An allow-once decision applies only to its unchanged pending call; changing its arguments before dispatch requires a new decision, not retargeting the old prompt.

Session grants are persisted privately under the same project/workflow-session identity so a restart can retain them after validation; they do not authorize a different workflow session. Project grants persist privately across sessions, are inspectable/revocable and do not authorize a different project. Explicit host-policy denies, registry allowlists and workflow tool scope remain authoritative: a saved grant cannot enable an undeclared server/tool or override a deny. Do not offer wildcard approval for every tool on a server in this first slice.

Revalidate owner, workflow/branch/attempt, effective tool binding, schema, credential binding and stop state immediately before sending. A changed destination or selected tool definition invalidates the corresponding grant and requires review. Changes to unrelated server entries/tools do not invalidate an unchanged server/tool grant. A normal argument change does not invalidate it. Broader argument-independent approval of the **selected tool** is supported now in the design; global, server-wide and argument-pattern policy extensions remain separate decisions. Grant persistence is not permission to automatically replay a call with an uncertain outcome.

Show a compact approval summary plus expandable exact arguments, including a clear statement that data will leave Greenlight and the server acts with its own authority. MCP has no native guarantee that a tool stays inside the project, even when its schema contains a path. Remote changes do not enter native Edits/revert or inherit native-write verification. A roots list is not a filesystem sandbox. Do not label a remote tool as project-confined based on annotations or path parameters. User-requested reruns retain the existing explicit-user authorization behavior rather than adding a second tool approval; scope/schema/owner checks still apply and the action remains visibly user-triggered.

## Transport, credentials and result handling

- Fixed registered HTTPS origin/path, TLS verification, no URL userinfo/fragments or model-selected URLs. No redirects carrying auth to another endpoint. Proxy behavior and custom CA handling must be explicit and consistent with existing networking; never disable verification to make a server work.
- Auth is server-specific and attached only at the registered endpoint. No forwarding the model provider's API key, automatic token passthrough, project-provided env references or arbitrary header templates. Resolve the trusted credential environment before loading checkout-controlled dotenv data; a project `.env` must not supply or override a registered server credential. Auth/session headers are not model input, approval content, error dumps or exported traces. Redact known configured credential values from captured diagnostics and label that redaction; never persist an unredacted copy merely to claim exact evidence. Ordinary arguments/results remain sensitive project history; do not promise to detect every secret a server might return.
- Streamable HTTP responses can be JSON or SSE. Bound bytes, events, pagination, time and pending requests. Treat HTTP success, JSON-RPC errors and MCP `isError` tool results distinctly. `isError: true` is returned tool evidence, not proof nothing happened remotely.
- First slice accepts bounded text results. Unknown/nontext/resource-link blocks are recorded as unsupported metadata; never dereference embedded URLs/URIs, open paths, launch apps or auto-render them. Preserve bounded structured content as data for inspection, not a new tool capability. A result cannot modify approvals, registry, workflow scope or artifact registration.
- Never accept server requests for model sampling, roots, elicitation or other undeclared capabilities. Reject them with a protocol error through the SDK; no nested model calls, filesystem reads, browser actions or extra approval flows.

Proposed host bounds and timeout defaults, to be verified with fake servers before release:

| Resource | Bound |
| --- | ---: |
| Catalog discovery | 8 pages, 128 tools, 256 KiB combined wire/catalog bytes |
| Enabled tools per workflow | 16 |
| One schema / argument object | 16 KiB each |
| Complete exposed catalog in prepared model input | 64 KiB, also subject to existing conversation limits |
| One call result wire envelope / accepted text | 256 KiB / 32 KiB |
| SSE events / one frame | 256 / 32 KiB |
| Startup / catalog / tool request defaults | 30 seconds / 10 seconds / 120 seconds |
| Startup / catalog / tool request operator ceilings | 60 seconds / 30 seconds / 600 seconds |
| Physical MCP calls per session, including branches | 100 |
| Concurrent MCP tool calls in first slice | 1 |

Limits cannot be raised by model arguments or server messages. Too-large catalogs/schemas fail with a narrower-enable-list diagnostic rather than silently dropping constraints. Raw oversized output is not materialized as unbounded history. Retain a bounded diagnostic with declared capture limits and exact captured bytes, labelled incomplete. Wire/discovery failures cannot establish tool success. MCP dispatch counts are a separate session budget from LLM calls/tokens: record both honestly, including unknown remote service cost. A tool calling its own paid service does not become zero-cost because Greenlight received no usage report.

## Retries, cancellation and recovery

Transport libraries must not automatically retry `tools/call` POSTs, including 429/5xx/timeouts. A declared idempotency hint is not enough. JSON-RPC IDs correlate responses; they are not exactly-once execution keys. Provider retries must never redispatch an earlier MCP call.

Persist an intent under the execution owner before sending, containing immutable server/tool/catalog/arguments identity and correlation ID. Record the dispatch boundary and bounded response/error before making another agent request. The state machine distinguishes `not_sent`, `denied`, `dispatched`, `result_received`, `tool_error`, and `outcome_unknown`. There is an unavoidable crash window around network send: a persisted intent lacking a definitive response is **possibly sent**, not safe to replay. Duplicate/late responses must not settle a different intent or overwrite a recorded result.

A disconnect, timeout, malformed/oversized response or process crash after possible send leaves an uncertain remote outcome. Pause and show the actual diagnostic rather than asking the model to improvise another solution or retry automatically. Explicit user recovery can acknowledge a checked outcome, stop, or rerun the recorded call with duplicate-effect risk made visible. A normal returned tool error remains visible to the agent; it is not automatically retried either. The existing user rerun path must gain an MCP-specific adapter before it can dispatch external effects.

Killing the running agent cancels local work and sends bounded MCP cancellation when available. It cannot promise rollback or remote cancellation. Keep uncertain intents visible after restart. A new process reinitializes and verifies its catalog before applying saved session/project tool grants; it never treats an old pending decision as a new approval or blindly reuses a saved transport session. No persistent background subscription or reconnect loop in the first slice. If the chosen SDK cannot disable effectful resends, it is not suitable for this slice.

## Backend boundary and implementation shape

One backend-owned MCP client/registry adapter should handle trust resolution, catalog validation, fixed-origin transport and typed bounded results. The engine retains workflow scope, owner/budget, approval and dispatch-intent authority. The model parser stays pure. UI code receives the existing pending approval/action/diagnostic data and sends request-ID-scoped decisions; it does not talk to MCP or decide policy. This is an adapter behind the existing tool execution boundary, not a second scheduler or generic plugin framework. GL-038's frontend/backend work remains separate.

Audit records link server registry/catalog identity, effective alias/external name, validated arguments/digest, session/branch/step/attempt, approval scope/decision, intent/request/response IDs, timestamps, status, cancellation, captured errors/results and bounds. Auth/session headers and credentials stay out of these records. The conversation dump exposes exact captured calls/results and uncertainty; compact activity shows a normal external tool call. No remote mutation is represented as a native source edit or a passing verification check. CLI/TUI use the same backend methods.

## Delivery sequence and acceptance

1. **MCP-1 — trust/configuration and pure contracts.** User registry versus project alias requests, namespaced action/schema, default-off validation, dependency/MSRV choice and deterministic local fake-server fixtures. No connection or tool execution from project load. Reject server declarations/credentials/commands in checkout config and unsupported child profiles. Document supported transport/version/auth subset.
2. **MCP-2 — bounded lifecycle/catalog client.** Initialize/list/schema validation, catalog identity, fixed-origin auth/TLS and HTTP/SSE bounds. Test paginated/duplicate/missing tools, catalog drift, redirects, callback requests, unsupported auth/version and oversized schemas/results. Discovery requires registered/explicitly enabled servers, never a project URL. No actual third-party credentials or model calls in tests.
3. **MCP-3 — guarded root execution and existing UX.** Bind workflow aliases, once/session/project tool grants, owner/budgets, durable intents, cancellation, uncertainty and exact history/dumps. Test before-send denial/stop/drift, effectful request sent once, duplicate/late results, failures with exact diagnostics, auth redaction, restart crash windows and no auto-resend. Test changed schema-valid arguments using the same grant, grant restart/revocation, project/session separation, deny precedence and invalidation on endpoint/tool-definition change; unrelated catalog changes must not invalidate an unchanged tool grant. Keep read-only/private child and verification/manager scopes unchanged.
4. **MCP-4 — review and user-selected integration smoke test.** Use a disposable service/account with one query and one visible mutation, plus denial, timeout-after-effect and manual rerun. Inspect history and remote state; do not infer safety from `readOnlyHint`. Persistent project grants are part of MCP-3; revisit global/server-wide grants, children, stdio and broader content only after this baseline.

The [MCP-4 review and disposable live acceptance checklist](76-mcp-integration-acceptance.md) records the reviewed boundaries, the queued-send cancellation fix and required remote evidence. The controlled Playwright case now includes passing HTTPS/auth evidence with private test-only CA trust. Additional hosted services require their own compatibility checks.

Completing this design gate does not enable MCP execution or finish GL-022. MCP-1 offline contracts are implemented below; implement MCP-2 next; API summary-quality/default-policy and conditional indexing remain open. Local subprocess support must specify executable trust, startup authorization, credential/environment exposure, workspace/network isolation and process cleanup before implementation. Remote HTTPS was chosen to avoid silently starting a third-party host process, not because remote tools are sandboxed or automatically safe.

## Sources checked

Primary references read online for this proposal:

- [MCP tools, 2025-11-25](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/specification/2025-11-25/server/tools.mdx): discovery, schemas, tool errors, annotations and human visibility.
- [Streamable HTTP and stdio transports](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/specification/2025-11-25/basic/transports.mdx): JSON/SSE responses, sessions, reconnect and cancellation semantics. The specification recommends supporting stdio where possible; deferral here is a deliberate first-slice restriction.
- [Lifecycle](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/specification/2025-11-25/basic/lifecycle.mdx), [authorization](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/specification/2025-11-25/basic/authorization.mdx), [cancellation](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/specification/2025-11-25/basic/utilities/cancellation.mdx), and [roots](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/main/docs/specification/2025-11-25/client/roots.mdx).
- [Official Rust SDK](https://github.com/modelcontextprotocol/rust-sdk): candidate client dependency; exact release, protocol behavior, budgets and MSRV are implementation gates, not assumed properties of an unpinned latest version.

## OpenCode alignment review — 2026-12-15

Compared with released **OpenCode v2.5.1**, published 2026-12-09, using version-pinned official documentation and source. Development HEAD was also inspected, but the claims below are supported by the release. This is a source review, not a penetration test or a claim that either project supplies a sandbox for remote tools.

**Conclusion:** the basic architecture is compatible with the MCP approach used by OpenCode: register a server, discover/schema-bind tools, expose namespaced capabilities, enforce client-side permissions, invoke through a backend adapter, and record returned evidence. It is not feature parity or config-format compatibility. The server protocol, client feature coverage and local trust policy are different questions.

| Area | OpenCode v2.5.1 | Greenlight proposal |
| --- | --- | --- |
| Registration | Project or global config; configured servers connect automatically unless disabled | Explicit user-owned registry; projects/workflows enable registered aliases; no project-controlled destination or process launch |
| Transports | Local stdio and remote Streamable HTTP | HTTPS Streamable HTTP first; stdio and local HTTP require a separate isolation decision |
| Authentication | OAuth/PKCE discovery and token refresh; server-specific header/env credentials also supported | Bearer or reviewed API-key-header/env credentials initially; no implicit auth fallback; OAuth deferred and therefore many servers initially unsupported |
| Tool exposure | Namespaced tools; default Code Mode grouping, with direct tool exposure available | Explicit workflow aliases and bounded direct schemas; no added code-execution mode |
| Permissions | Existing action/resource allow/ask/deny engine, wildcard rules and durable saved project approvals; MCP invocation uses resource `*` with arguments as metadata | Existing approval UI/backend, default ask; once for the pending call, plus session and persistent project grants per server/tool across arguments |
| Defaults | Documented base policy allows `*` unless overridden; specialized agents can restrict tools | No MCP authority inherited from native read/shell or a server annotation |
| Server instructions | Included in model system instructions when the session can reach server tools | Omitted as system authority; bounded tool descriptions/results remain untrusted data |
| Timeouts | Separately configurable startup/catalog/execution deadlines | Separately configurable operator deadlines with host caps; changed from the initial single short tool bound |
| Catalog changes | Refreshes tool registry; supports retained listings/reconnection | Frozen identity for approval, bounded explicit refresh, no persistent catalog cache initially |
| Lost reply | Explicitly reports possibly executed calls and does not repeat them | Same no-blind-replay principle; additionally records durable intent/unknown state across workflow restart |
| Recovery | Handles reconnect/session-expiry and protocol-specific definition refresh separately from lost replies | Initial implementation may fail/pause more conservatively; safe metadata recovery must not resend a possibly executed tool call |
| Additional capabilities | Prompts, resources, instructions, elicitation and other integrations | Tools-only first slice; unsupported callbacks return protocol errors, not hidden model/browser/file activity |

Two concrete proposal corrections came from this review: **support environment-backed API-key headers as well as bearer auth**, and **make operator timeouts configurable by operation class**. A third implementation requirement is to verify the pinned Rust SDK's negotiated versions against current servers: OpenCode supports both legacy and the 2026-07-28 lifecycle. A 2025-11-25 reference document must not be mistaken for universal server compatibility.

Keep the stricter trust/approval/uncertain-outcome boundaries as explicit Greenlight choices. Do not copy OpenCode's default allow policy or treat its Code Mode repeatability annotations as permission evidence. Equally, do not claim OpenCode blindly replays lost tool replies: its released `callTool` implementation specifically prevents that. Transport reconnect, safe metadata retry and effectful-call replay are not interchangeable.

The initial comparison identified repeated argument approvals as a convenience cost. The user rejected that restriction: session/project grants now cover a selected server/tool across arguments. Global-only server registration still makes per-project server definitions less portable; a future project manifest may propose registrations for an explicit user trust/import step. No silent trust-on-load or blanket server-wide grant is proposed. OAuth/stdio process support should be prioritized from the first user-selected service, rather than implemented speculatively alongside all other capabilities.

Release-pinned sources:

- [MCP configuration, transports, auth, instructions and capabilities](https://github.com/anomalyco/opencode/blob/v2.5.1/services/site/src/docs/content/mcp-servers.mdx).
- [Permissions, defaults and saved approvals](https://github.com/anomalyco/opencode/blob/v2.5.1/services/site/src/docs/content/permissions.mdx).
- [MCP tool adapter and permission assertion](https://github.com/anomalyco/opencode/blob/v2.5.1/packages/core/src/tool/mcp.ts): `permission.assert` uses the namespaced action, `resources: ["*"]`, and input metadata before calling MCP. Read-only/idempotent hints influence Code Mode repeatability, not this assertion.
- [Tool-call dispatch and lost-reply handling](https://github.com/anomalyco/opencode/blob/v2.5.1/packages/core/src/mcp/index.ts): `callTool` distinguishes lost/interrupted replies from reconnect handling and says the call may already have run.

## MCP-1 delivery — offline contracts and inspection

Implemented on `feat/ollama-local-test-kit`, unmerged, 2026-12-15. Keep the existing project provider settings and optionally add:

```yaml
mcp:
  tools:
    - mcp.issues.lookup
```

Run `greenlight mcp-inspect` from the project, or `greenlight --root /absolute/project mcp-inspect`. The command validates requested aliases against the user registry at `$XDG_CONFIG_HOME/greenlight/mcp.yaml` or `$HOME/.config/greenlight/mcp.yaml`. These host paths are resolved without loading project dotenv. With no requested aliases, the command returns `disabled` without reading a registry. Otherwise it returns `contracts_only`, `runtime_enabled: false`, explicit bindings, endpoint, credential **environment names** and timeout settings. It never resolves credential values, opens sockets, initializes a server, creates workflow state or changes grants. Missing registry/bindings are errors, never implicit registrations/fallbacks. Registry setup is currently a deliberate user file edit; a mutating registration CLI is not implemented.

The registry loader uses descriptor-anchored regular-file reads, rejects symlinks, and bounds input to 64 KiB, 16 servers and 32 tool bindings per server. Aliases are 1–48 lowercase ASCII bytes, start with a letter, and thereafter permit letters/digits/underscore/hyphen. External tool names are exact nonblank identifiers up to 128 bytes; duplicate aliases/server entries/external bindings are rejected. Only `streamable_http` with HTTPS is accepted, without URL userinfo, query or fragment. URL query strings are intentionally unsupported in this initial contract; credentials belong in environment-backed auth. Auth must be explicit (`none`, `bearer_env`, or `env_headers`), header names are bounded and case-insensitively unique, reserved routing/transport/proxy headers are rejected, and inline secret values/templates are not accepted. Timeout defaults/ceilings match the table above.

Project configuration accepts only a list of up to 16 unique `mcp.SERVER.TOOL` requests. Project URLs, processes, headers and credential declarations are rejected as unknown fields. At this stage any workflow attempting to enable an MCP tool fails before a model request with an actionable `mcp-inspect` diagnostic; child tool profiles remain unchanged. Root tool dispatch also explicitly refuses a parsed MCP action without contacting the server. No tools are advertised to a model solely because the inspector resolved a binding; actual server capabilities remain unknown.

Action arguments must be an object. The parser preserves JSON types, bounds serialized/structural data to 16 KiB and nesting to 64, rejects duplicate keys, nonfinite numbers, YAML-specific tags and over-budget alias expansion, and refuses native fields on MCP calls or arguments on native calls. This is structural validation, **not validation against an actual server input schema**; that is performed only by explicit MCP-2 discovery. Native actions omit the new absent field when serialized, preserving existing stored requests. No argument-based grant matching or grant persistence is introduced in MCP-1; the once/session/project server/tool policy above remains the MCP-3 contract.

Dependency decision: keep this configuration-only slice independent of MCP transport/schema runtime crates. Candidate exact versions for MCP-2 are [`rmcp = 3.14.0`](https://crates.io/crates/rmcp/3.14.0) and [`jsonschema = 0.66.1`](https://crates.io/crates/jsonschema/0.66.1). Their published crate manifests were inspected: declared MSRVs are Rust 1.88 and 1.85 respectively, below this project's 1.89 requirement. Select `default-features = false` for both. The SDK's default features include server support/macros; enable only client/Streamable HTTP/explicit TLS features. The schema crate's defaults enable HTTP/file reference retrieval; leave them disabled and reject external references. These were the MCP-1 candidates; MCP-2 now pins both in Cargo.toml/lock and verifies the transitive build and discovery behavior as recorded below.

The offline tests use deterministic registry/action fixtures and a listening fake endpoint to assert that inspection/dispatch produce zero connections. Protocol-response/SSE fake servers belong to MCP-2, where the protocol client exists. No third-party service, credential or LLM call is used to validate MCP-1.


## MCP-2 delivery — explicit metadata discovery

Run `greenlight mcp-discover` (or `greenlight --root /absolute/project mcp-discover`) after configuring the user registry and project aliases above. This command alone connects to those registered HTTPS endpoints; opening a project or running `mcp-inspect` does not. No aliases returns `disabled` without registry, credential or network access. All selected bindings and inherited credential variables are checked before the first connection. Project dotenv is skipped. No workflow state, grants, tool calls or model requests are created.

The backend adapter uses pinned `rmcp = 3.14.0` with only client/Streamable HTTP features, the existing reqwest 0.12 rustls client, and pinned `jsonschema = 0.66.1` with default retrieval features disabled. The locked production code compiles with Rust **1.89.0**, not merely manifest MSRV declarations. The SDK handles JSON-RPC/lifecycle; `sse-stream` handles SSE parsing, with raw byte/frame limits enforced before parsing. No second reqwest major version or custom protocol parser is introduced.

The tested protocol subset is **2025-11-25 only**, JSON or POST-response SSE, tools capability required. Sampling, roots and elicitation requests are rejected. Server instructions are omitted from the report. GET subscriptions/reconnects and remote DELETE session cleanup are unsupported: local client tasks close after discovery; any server session expires under server policy. Redirects, proxies, automatic retries, session-expiry reinitialization, OAuth and stdio/process launch are disabled. HTTP diagnostics retain a bounded error prefix and transport evidence even when the SDK's outer error is only a closed channel.

Discovery is sequential, with one ordinary metadata request in flight, at most eight pages per server, 128 advertised tools across the command, 256 KiB combined response bytes, 256 SSE events, 32 KiB raw SSE frames, 256 physical metadata messages and a 120-second command deadline. Operator startup/catalog deadlines apply within that ceiling. Error prefixes are limited to 4 KiB; the exposed report is at most 64 KiB. Duplicate tool names, repeated cursors, missing selected tools, catalog-change notifications and unsupported versions/capabilities fail explicitly without refresh or replay.

Only selected definitions are exposed and schema-compiled. Input schemas must declare an object, use draft 2020-12 (explicitly or by default), and fit 16 KiB, depth 64 and 4096 nodes. The offline compiler permits local references but rejects external HTTP/file retrieval; regex compilation/backtracking is bounded. Disabled tools still count against catalog bounds and hashes. Schema-like keys inside examples or property names remain ordinary data. These are discovery checks; per-call argument validation and execution authority remain MCP-3.

The report includes selected definitions, registered endpoint/binding and catalog fingerprints, protocol/server metadata and consumed resource counts. Registration hashes contain credential **source names**, never values, and are not proof of an authenticated principal. Known configured secrets and response session IDs are redacted from errors/report keys and values; redaction is labelled. This does not detect arbitrary unknown secrets returned by a server. Whole-catalog hashes support diagnosis; future grants bind the selected definition so unrelated catalog changes do not revoke a tool grant.

Eight additional deterministic tests use injected loopback HTTP fake transports, never a production HTTP registry exception. They exercise JSON/SSE pagination, malformed/oversized catalogs and frames, protocol/capability mismatch, missing/drifting tools, unsupported callbacks, auth diagnostics/redaction, redirect refusal, deadlines, no effectful POST/retry, offline references and disabled discovery without state. No live third-party HTTPS service or credential has been tested; TLS uses the existing verified rustls transport defaults. MCP-3b below subsequently connects discovery to guarded root workflow execution.


## MCP-3a delivery — grant identity and durable dispatch boundary

This increment introduced the backend foundation without network dispatch. MCP-3b below now consumes these operations; MCP-3c below completes user-rerun/recovery behavior. Discovery alone remains metadata-only.

Private approvals now support a typed MCP key containing the exact alias, registered binding fingerprint and selected-definition fingerprint. Arguments are deliberately absent. Session/project grants reuse the existing anchored files, stable lock and fresh-file merge, so changes preserve unrelated shell/write/tool grants. Malformed keys, wildcard aliases, argument-bearing keys and global MCP grants are rejected. `greenlight approvals [--session ID]` includes saved keys. `greenlight mcp-revoke mcp.SERVER.TOOL` revokes the project grant for that alias; add `--session ID` to revoke only that session's grant. MCP grant matching rereads the selected session/project file so another client's revocation affects the next authorization; unreadable or invalid saved files cannot authorize a call. Revocation does not widen or remove other scopes.

A separate SQLite ledger records immutable arguments/digest, tool identity, session/branch/step/attempt, authorization source and unique intent ID. A live root owner is required to reserve/transition a call; child, expired, different-store and mismatched-attempt contexts are refused. The ledger and its normal history events commit atomically. The session budget reserves at most 100 calls across all branches, including denied/unsent reservations; it does not count only successful replies.

State transitions are deliberately small: `prepared` can become `not_sent`, `denied` or `dispatched`; `dispatched` can become `result_received`, `tool_error` or `outcome_unknown`. The dispatch marker must commit **before** network send. Thus a crash after that marker is possibly sent, including a crash immediately before the send itself. Definitive results cannot be overwritten by duplicate/late completions, and no state authorizes an automatic rerun. Evidence is capped at 32 KiB. MCP-3b supplies per-call schema/credential/stop/transport checks; a ledger reservation by itself grants no execution authority.

Unresolved prepared/dispatched/unknown records block new workflow or tool execution project-wide, including another session or a fork. `greenlight mcp-outcomes` displays up to 100 records, unresolved first and then newest; pending checks cover the entire ledger independently of that display bound. Full prior records remain in ordinary conversation history. After stopping/recovering any interrupted execution owner and checking the remote service, use `greenlight mcp-acknowledge INTENT --note 'what I checked'`. A prepared intent is closed as provably unsent; a possibly dispatched intent becomes acknowledged. Recovery records the user's note, does not claim that Greenlight verified remote effects, and never sends a request, replays a call or claims rollback. A nonblank note is required. Recovery/inspection/revocation commands do not use project dotenv.

The MCP-3b checks below now connect this ledger to the tool boundary. MCP-3c below supplies explicit-user reruns and readable recovery.


## MCP-3b delivery — guarded root workflow tools

A root `kind: agent` step can opt into exact registered tool aliases in its frontmatter:

```yaml
tools: [read, mcp.issues.lookup]
```

The project must also request that exact alias under `mcp.tools`, and the user registry must bind it to a reviewed HTTPS endpoint/external name. Project requests alone do not enable tools. Root defaults, children, manager/verification profiles and discovery remain unchanged in authority. Other step kinds cannot enable MCP. No wildcard or model-supplied server registration is accepted.

Before the first model request, the backend resolves all selected bindings/credentials, initializes the selected servers and freezes the bounded schemas/descriptions as labelled untrusted capability data in the step context. Server instructions are omitted. New model messages include MCP action syntax; provider retries retain their exact prepared messages. A freshly resumed step discovers again, but dispatch still validates its current authorized binding rather than assuming old saved messages grant authority.

The process captures its inherited host environment **before project dotenv loads**. Runtime registry path and credentials use only that immutable snapshot; checkout dotenv cannot redirect the MCP registry or supply/replace a credential. Missing inherited credentials fail before connecting. Changing credentials requires restarting Greenlight. Call deadlines are captured with the connection; restart/resume to apply operator timeout changes. No credential values or auth/session headers are added to the model context or approval prompt.

Calls require a live root/branch/step/attempt context, declared project/workflow scope, a current registered binding, a non-stale frozen catalog, bounded schema-valid arguments and an unexhausted session ledger budget. The existing permission popup/foreground terminal offers `[y] once`, `[s] session tool grant`, `[p] project tool grant`, `[n] deny`. Session/project choices have an explicit confirmation; no process/global choice is offered. The prompt shows the destination, exact tool/arguments, argument-independent grant scope and remote-effect limits. Esc in the TUI hides the popup and keeps the request waiting. Saved grants are reloaded at authorization and never bypass scope/schema/owner/stop checks. Checks run again after the decision before queuing the call.

The ledger reserves `prepared` with authorization `pending` before asking, records the actual accepted authorization source, and commits `dispatched` before send. A denied/interrupted/changed request closes without sending. The private transport consumes a one-use permit for the exact external name and arguments; only the SDK's bounded progress-token metadata may differ. The SDK's single-request **Peer** API is used, not its high-level follow-up-round helper. Automatic HTTP retries, session-expiry reinitialization, redirect following, GET subscriptions and remote DELETE cleanup remain disabled. A transport/library resend cannot reuse the permit.

Each call has its own 256 KiB response/256-event/32 KiB SSE-frame limits. Accepted text plus structured data and host receipt metadata must fit 32 KiB. Non-text blocks become unsupported-type metadata; resource URLs are never fetched or rendered. Known auth/session values are redacted; receipts include the actual JSON-RPC request ID and explicitly unknown remote cost. Tool `isError` results are normal recorded evidence. Timeout, disconnect, malformed/oversized reply or local cancellation after the dispatch boundary records an uncertain outcome and pauses before another model request. Bounded escaped diagnostics preserve the underlying transport evidence. Local cancellation does not establish remote cancellation or rollback.

Discovery and calls respond to the existing stop flag. Connections close when the step ends or a call becomes uncertain; no persistent subscription/reconnect task is enabled. Normal history contains the call ledger/authorization/outcome events alongside existing tool records. The existing `mcp-outcomes`/`mcp-acknowledge` commands remain the explicit recovery path. MCP-3c below connects the generic explicit-user rerun path to the MCP ledger and current frozen identity; it never silently retargets old authority.

Fake-server tests cover actual tool-boundary calls through live ownership and the TUI decision channel, reusable grants with changed arguments, JSON/SSE replies, deny/schema/workflow/binding/catalog changes, stop before dispatch, in-flight stop, lost/oversized/timed-out replies, normal tool errors, exact one-use transport permits, metadata rejection and inherited credential-map behavior. Existing ledger tests cover restart windows and duplicate/cross-attempt results. No real third-party MCP endpoint, credential or model is used; user-selected live compatibility/remote-effect verification remains MCP-4.


## MCP-3c delivery — recovery and explicit user reruns

Open **[Y] MCP outcomes** through More, its contextual pending-call action, or `/mcp` in the composer. The backend supplies readable status, exact request references, argument/evidence excerpts and recovery instructions. Uncertain calls remain project-wide execution blockers; merely opening/closing/copying the view never acknowledges or retries anything. `[Y]` is distinct from the existing destructive Edits `[U]` shortcut. CLI `greenlight mcp-outcomes --text` exposes the same report; default output remains structured JSON.

Stop or recover an interrupted owner, inspect the remote service, then enter the single-line local command `/mcp-ack INTENT_ID what you checked`. The CLI equivalent remains `greenlight mcp-acknowledge INTENT_ID --note 'what you checked'`. The note is an explicit user assertion, not verified remote success. Acknowledgement does not resume a workflow, grant permission, roll back remote effects or dispatch a new request. An active execution owner still prevents recovery. The recovery action is visible without requiring an LLM/manager request.

After checking effects, select the recorded call in Activity and use **[R] Run tool again**, or run `greenlight rerun-tool SESSION --request EVENT [--branch BRANCH]`. That is explicit user authorization for one fresh call, without another permission prompt or a saved grant. A prior success/error/acknowledged uncertainty may already have changed the remote service; a repeat can duplicate those effects. A still-unresolved call must be acknowledged first. Current project/workflow scope, exact binding/selected-definition identity, schema, immutable original arguments, owner, stop and session budget remain mandatory.

Workflow-generated calls now atomically link the `tool.request` event to their durable intent. Source lookup uses the existing ancestry/byte guard for the exact body rather than reconstructing arguments from a display or loading the entire transcript. A rerun records a fresh request, `tool.rerun` link (`initiator: user`), fresh intent and outcome; its original request/result stays unchanged. Its execution context is specifically bound to the `tool-rerun` lease and source attempt, including a closed earlier step. It neither creates a fresh workflow attempt nor changes the current step, fulfills artifact requirements or adds model inference. A changed binding/definition or legacy call lacking the new durable link is refused; no migration guesses which historical call an intent belonged to.

Fresh step context includes bounded excerpts of prior same-step MCP outcomes across the session's branches. External effects are not rewound by forking or losing a prior transcript. These receipts are untrusted evidence, not fresh authority or an instruction to repeat an operation. Uncertain model-issued calls also receive a normal correlated tool-error record before the execution pause, so the activity view does not leave them looking like an unreturned running tool.

Coverage includes fake SDK calls with a closed original step and changed arguments/identity, explicit recovery after a lost reply, no extra approval/model request, unique atomic request links, missing legacy-link refusal, the actual TUI recovery key/acknowledgement path and real CLI JSON/text/recovery/refusal behavior. No real third-party service or credential has been used. MCP-3 is implemented on the feature branch; MCP-4 review and a user-selected disposable live-service smoke remain before broader interoperability acceptance.
