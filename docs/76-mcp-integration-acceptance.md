# MCP-4 review and live acceptance

Status: implementation review, deterministic regressions and **real local browser integration passed**; verified-HTTPS/auth/service-connectivity acceptance pending. Review baseline: `0ea8560` on `feat/ollama-local-test-kit`. This does not close MCP-4 or merge the branch.

## Real local Playwright result

The [reproducible opt-in kit](../examples/mcp4/README.md) runs pinned `@playwright/mcp` 0.0.88 (server reports `1.67.0-alpha-2026-12-17`) with installed Chromium, no account and no model requests. Negotiation uses 2025-11-25 and selected tool schemas pass the existing validator. [Captured evidence](benchmarks/mcp-playwright-loopback-smoke.json.gz) includes version/source metadata, catalog, final intents, independent state snapshots and the original/rerun outcomes.

| Checkpoint | Form submissions | Upstream tool calls |
| --- | ---: | ---: |
| Navigation + inline snapshot; mutation denied | 0 | 2 |
| Mutation allowed once | 1 | 3 |
| Next mutation completes; reply deliberately lost | 2 | 4 |
| Explicit acknowledgement | 2 | 4 |
| Separately approved page repair after reconnect | 2 | 5 |
| Explicit unchanged user rerun | 3 | 6 |

The test asserts the lost result records uncertainty, blocks another execution owner and cannot be rerun before acknowledgement. Acknowledgement makes no call; the user rerun has a new linked request/intent without a second approval or model dispatch. Denial never reaches the MCP server. All six upstream calls are accounted for; no automatic effectful retry occurs.

Two real compatibility details matter: navigation returns a snapshot file link, so the test requests `browser_snapshot` for inline content without dereferencing a remote path; and reconnecting may close the old page, so the test explicitly restores it in a separate approved action before retrying the unchanged click. Greenlight does not silently reconstruct browser state. The Cloud guest requires the runner's explicit browser-sandbox override; ordinary user runs retain the browser sandbox. Services remain loopback-only and use an isolated profile.

This is a real MCP/browser implementation behind a controlled reply-loss fixture, using the existing **private test-only HTTP injection**. It does not exercise production TLS or auth, a hosted service, actual hosted timeout behavior or TUI rendering. Those remain outside this evidence, and MCP-4 stays open for the verified-HTTPS gate.

## Review result

The review follows registration and inherited credentials through discovery, frozen capabilities, root execution, approvals, durable dispatch, transport, result normalization and explicit user recovery. The existing fixtures exercise argument-independent server/tool grants, schema/identity drift, denial, bounded JSON/SSE replies, unsupported callbacks, one-use dispatch permits, lost replies and linked reruns. CLI/TUI recovery shares the backend ledger; remote changes remain outside native Edits and verification.

One concrete gap was found: Stop or context expiry could occur after the backend's final check and durable dispatch marker but before the SDK worker sent HTTP. A call now checks the live root context and stop flag before SDK dispatch and immediately before HTTP send. Cancellation takes priority when both select branches are ready. A regression queues an exact permit, then stops execution or drops its context lease, and verifies that the fake server receives no request and the permit cannot be reused.

This closes that queued-send gap; it cannot guarantee that stopping an already-sent request prevents remote effects. The durable marker precedes network submission, so failures in that window remain conservatively uncertain. No retry or rollback is implied.

## Select the disposable target

The user prefers **browser tools** and has no service/account configured yet. A practical account-free candidate is [Microsoft Playwright MCP](https://github.com/microsoft/playwright-mcp#standalone-mcp-server), operating on a disposable test page with a form and independently inspectable submission count. Its documented standalone endpoint is local HTTP (`/mcp`); Greenlight currently requires HTTPS, so it needs an explicitly configured verified HTTPS front end before this test can run. Starting its usual stdio/local-HTTP configuration does not work with the current client. Select and pin the server release during setup and verify negotiation rather than assuming compatibility from the README.

[Browserbase](https://github.com/browserbase/mcp-server-browserbase#shttp-hosted-mcp) also documents a hosted HTTPS MCP endpoint, but requires separate service/account setup and verification of authentication compatibility. No hosted account, hosted browser session, public tunnel or third-party account mutation has been created. Browser navigation/extraction can cover basic interoperability; submitting the disposable form provides the visible mutation. The lost-reply case still needs independently observed submission state and controlled response timing.

Record these before live execution:

| Item | Required evidence |
| --- | --- |
| Service | User-selected HTTPS MCP endpoint, service/version and external tool names |
| Account | Disposable account/project and the exact objects this test may change |
| Authentication | Inherited environment-variable **name**, never its value |
| Query | Exact schema-valid arguments for one nonmutating query |
| Mutation | Exact arguments for one small, visible, test-owned mutation |
| Lost reply | A controlled delayed response, or an observed lost reply whose effect can independently be checked |
| Cleanup | How to remove only objects created by this run |

Use a unique marker such as `greenlight-mcp4-<UTC timestamp>` in test-owned objects. Record remote object IDs and before/after state through the service's own UI or independent read API. A production account containing valuable data is not a disposable target.

The current subset requires Streamable HTTP and protocol **2025-11-25**. It supports explicit bearer/environment-header authentication, not OAuth, stdio or legacy SSE endpoints. TLS remains verified. Redirects, automatic effectful retries and proxy use are disabled. Check connectivity on the machine that will run Greenlight; a proxy-only Cloud environment may require running the smoke on the user's machine. An unsupported service is a compatibility finding, not a reason to bypass these settings.

## Prepare without sending tools

Create a separate scratch project and a private host configuration directory outside that checkout. Do not copy real host grants into it. Add only the reviewed tool bindings to its `greenlight/mcp.yaml` under an absolute `XDG_CONFIG_HOME`:

```yaml
servers:
  scratch:
    transport: streamable_http
    url: https://REPLACE-WITH-SELECTED-SERVICE/mcp
    auth:
      bearer_env: GL_MCP4_TOKEN
    tools:
      query: REPLACE_WITH_EXTERNAL_QUERY_TOOL
      mutate: REPLACE_WITH_EXTERNAL_MUTATION_TOOL
    timeouts:
      startup_ms: 30000
      catalog_ms: 10000
      call_ms: 120000
```

These are placeholders, not a runnable service registration. For a service requiring an API-key header, use its reviewed `auth.env_headers` mapping instead. Supply the credential through the inherited process environment, not project dotenv. Restrict the token to the disposable target where supported. Restart Greenlight to apply credential/deadline changes.

Initialize the scratch project normally, retain the chosen API provider settings and add only:

```yaml
mcp:
  tools: [mcp.scratch.query, mcp.scratch.mutate]
```

Enable these exact aliases in a root `kind: agent` step's `tools` list. Keep the task narrow: inspect the disposable object, propose the stated mutation and await approval. Do not enable MCP for children or supply unrelated native tools. Review the resolved schemas before choosing final arguments.

With `XDG_CONFIG_HOME` pointing at that isolated host directory and `--root` pointing at the scratch project:

```sh
greenlight --root /absolute/scratch-project mcp-inspect
greenlight --root /absolute/scratch-project mcp-discover
```

Inspection must not connect; discovery may initialize/list tools but must not execute them. Save sanitized protocol/catalog compatibility evidence. Missing credentials, unsupported versions/auth, TLS errors or schema failures stop the test before mutations.

## Acceptance sequence

1. **Query:** execute the selected query with Allow once. Compare its recorded arguments/result with the independent remote view. No native edits or verification success should be inferred.
2. **Denial:** have the workflow request the exact mutation, then deny it. Confirm the ledger records denial and remote state is unchanged. Check service-side request/audit evidence where available; unchanged state alone cannot prove no call was sent.
3. **Visible mutation:** request the agreed mutation again and Allow once. Record the resulting object ID and remote change. Compare the intent, tool request, wire request ID and result in Greenlight history. Do not grant the whole server or enable unrelated tools.
4. **Lost reply after effect:** use a test-owned mutation with controlled response delay if available. Verify independently that the change occurred although Greenlight timed out/lost the response. Confirm an uncertain outcome blocks further execution and no automatic second mutation occurs. A short timeout without an observed remote effect does **not** satisfy this case; mark it unverified if the service cannot support the observation.
5. **Explicit recovery:** stop/recover any remaining owner, inspect the remote state, then acknowledge that exact intent with a factual note. Confirm acknowledgement itself performs no call. Explicitly rerun the original immutable request and inspect the new intent and `initiator: user` link. No second approval or model request should be needed. Observe whether the service creates another object, rejects a duplicate or applies its own idempotency; JSON-RPC IDs do not establish exactly-once effects.
6. **Cleanup:** remove only the recorded test-owned objects. Revoke any grants created during testing and remove the disposable token/configuration. Preserve sanitized evidence, never credentials or unrelated account data.

Useful commands, replacing the uppercase identifiers with recorded values:

```sh
greenlight --root /absolute/scratch-project mcp-outcomes --text
greenlight --root /absolute/scratch-project mcp-outcomes
greenlight --root /absolute/scratch-project mcp-acknowledge INTENT --note 'Observed remote object TEST_ID; effect occurred despite lost reply'
greenlight --root /absolute/scratch-project rerun-tool SESSION --request ORIGINAL_REQUEST_EVENT
```

TUI equivalents are **Y MCP outcomes**, `/mcp-ack INTENT note`, and **R Run tool again** on the original tool record. Esc only closes the report; it neither acknowledges nor retries. Keep original and rerun outcomes separate, including errors.

## Completion record

Attach the service/version/auth-mode metadata, tested build commit, unique marker, sanitized catalog, exact arguments, original/new request and intent IDs, independent before/after evidence and cleanup result. Mark each acceptance case passed, failed or unverified. Keep diagnostics bounded/redacted and distinguish HTTP errors, JSON-RPC errors, tool `isError` and transport uncertainty.

MCP-4 closes only after reviewing this live evidence. Until then, fake-server and local browser evidence do not establish authenticated third-party HTTPS compatibility. Broader transports/auth, child MCP and server/global grants remain separate work.
