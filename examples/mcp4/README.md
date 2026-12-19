# Real browser MCP smoke

This opt-in test runs pinned **Playwright MCP 0.0.88**, your installed Chromium, a disposable form and Greenlight's guarded backend. It uses no service account or model API and visits only its own loopback page. Nothing is installed or started during ordinary Rust tests.

Requirements: Node 20+, npm, Chromium and the normal Rust build prerequisites. From the repository root:

```sh
npm --prefix examples/mcp4 ci --ignore-scripts
npm --prefix examples/mcp4 test
```

If Chromium is elsewhere, set `GL_MCP4_CHROMIUM=/absolute/path/to/chromium`. If Cargo is not on PATH, set `CARGO=/absolute/path/to/cargo`. The test uses an isolated in-memory browser profile. Ordinary runs retain the browser sandbox; only guests that require it should explicitly set `GL_MCP4_NO_SANDBOX=1`.

The runner starts services on random loopback ports, runs the ignored Rust integration test, saves evidence under `examples/mcp4/results/mcp4-<timestamp>/`, and stops its services. Each run starts with an empty in-memory submission list; no personal browser profile or external account is used. Do not expose these unauthenticated fixture ports publicly.

## What it checks

1. Discover the real MCP catalog, negotiate the supported version and validate selected schemas.
2. Navigate to the test page and read its accessibility snapshot through a normally approved tool call.
3. Deny a form click: no upstream MCP call or submission occurs.
4. Allow the click once: exactly one form submission is observed independently through the fixture's `/state` endpoint.
5. Submit again and deliberately drop the completed upstream reply. The fixture confirms the second effect, while Greenlight records uncertainty. No automatic replay occurs and the unresolved intent blocks further execution.
6. Explicitly acknowledge the observed effect; acknowledgement itself sends no call. Reopen the test page with a separately approved navigation, since reconnecting can close the old browser context. Rerun the immutable original click with user provenance, a new intent and no additional approval/model call, observing the third submission.

The approval replies are scripted **only inside the test**. Production approval behavior is unchanged. This pinned Playwright version returns a snapshot file link after navigation; the test requests `browser_snapshot` explicitly to obtain inline content, without following a file link. The mutation is a `browser_click` action using the fixture's stable unique CSS target. The test explicitly repairs the page before replaying that click. Ordinary clicks using transient element references may still receive stale-reference errors; Greenlight preserves those errors rather than silently reconstructing browser state or changing the request.

`ledger.json` contains the selected catalog, independent state snapshots, original/rerun intents and rerun result. `remote-state.json` preserves the fixture's final submission list, upstream tool count and dropped-response count, even if the Rust test fails. `run.json` records versions, source revision/dirty status, sandbox setting and test exit code. A zero exit status requires all assertions to pass, not just report collection.

## Acceptance boundary

This exercises **a real third-party MCP implementation and real browser**, through private test-only HTTP transport injection. Production registration remains HTTPS-only. It does not validate TLS, remote authentication, hosted-service connectivity or TUI rendering; it uses the shared backend and approval channel. The simulated fault is a lost reply after an observed effect, not a measured hosted-service timeout. [MCP-4](../../docs/76-mcp-integration-acceptance.md) stays open until the remaining verified-HTTPS acceptance is complete.
