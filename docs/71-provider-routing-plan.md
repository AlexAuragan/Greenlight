# GL-022 provider selection and context scope

Recorded 2026-12-12 after the child protocol-reliability slice. Named provider selection is not implemented yet. This plan bounds the remaining work instead of combining provider routing, compaction, retrieval and MCP into one change.

## Current boundary and prerequisite fix

`ProviderConfig` describes one OpenAI-compatible endpoint, authentication policy, model default, output cap, optional reasoning/service-tier settings and model metadata. `Engine::open` creates one provider. Coding/verification/manager/summarizer roles and workflow/child model overrides select model names, but still use that endpoint. Changing a model name does not select another provider or switch from DeepInfra to Ollama.

`dispatch_prepared_call` already accepts a concrete provider transport. Its usage metadata previously mixed that transport with `Engine.cfg.provider`: catalog discovery, provider-origin attribution and configured rates came from the default, and service-tier accounting could inherit the default's tier. This is corrected first: the transport that sends the request owns endpoint, pricing metadata, output cap and requested tier. Session budgets, ownership, cancellation and retry authority remain engine-wide. No named-provider config or automatic fallback is introduced by this fix.

The regression deliberately supplies a different transport with the same model name, different endpoint/rates and opposing tier settings. It checks actual-provider attribution, no default pricing/tier leakage, unknown local prices staying unknown, and preserved token accounting. No inference or external catalog is requested.

## Design constraints

- Keep existing `provider:` configuration and model-role strings working unchanged.
- Resolve a provider configuration once at worker startup and capture its credentials then. No automatic provider fallback, model pull, hot credential reload or silent switch after an error.
- Treat provider/profile identity and model identity separately. The same model string at two endpoints may have different prices, limits, authentication and tokenizer metadata.
- Keep one existing request/usage/retry path. A small resolver/registry may return configured `Provider` instances; a new provider execution engine or generic plugin framework is unnecessary.
- Persist the selected profile and a non-secret configuration identity with resumable work before sending. Reopen/retry must not silently resolve a saved request against another endpoint. Configuration changes require the existing fresh-attempt/recovery rules.
- Do not put keys in checkpoints, logs or profile identities. Existing masked credential summaries remain display-only. `auth: none` stays explicit and must not load a bearer key from another profile.
- Catalog discovery and configured pricing belong to the selected transport. Unknown usage/cost is never zero; local inference is not assigned free API pricing. Session budgets still aggregate all providers/purposes/branches.
- Provider selection does not change tools, project ownership, approval policy, workspace access or verification authority.

## Delivery order

1. **Transport-owned accounting prerequisite — implemented on the feature branch.** Fix origin/rates/tier attribution and exercise mismatching-default cases. Preserve current single-provider behavior.
2. **Named configuration and explicit project-level selection — next bounded implementation.** Add named profiles alongside the existing default, with validation and a resolver. Require explicit endpoint/auth for named profiles; reject unknown names before dispatch. Select one active profile at project startup, including manager/verification/summarizer/children. Update effective defaults, model listing, credentials display, pricing and continuation identity together. No live switching or per-step profile choice in this slice.
3. **Per-role/workflow/child routing — separate follow-up.** Introduce explicit provider selectors without encoding endpoints in model strings. Define inheritance and precedence once, and persist the resolved route in child jobs/continuations. Confirm nested model defaults cannot unexpectedly move a request to another provider. Preserve provider/profile identity in request accounting and diagnostic views.
4. **Context compaction — design gate after routing.** Establish context/window measurements and a durable summary/provenance contract before dropping any messages from prepared input. Keep complete original dispatch/error/tool evidence in storage; summaries are model-authored context, never permission or verification. Exclude unresolved approvals/questions, pending responses and replay-sensitive tool boundaries from automatic rewriting. Exact retries reuse the prepared context; compaction starts only at a new explicit request boundary and respects existing resource budgets. No automatic compaction is implemented by this plan.
5. **Bounded retrieval and opt-in MCP — later independent slices.** Retrieval uses project-scoped reads and budgets; MCP needs explicit tool registration, server trust/configuration, permission enforcement and audit attribution. Neither may be inferred from provider capabilities or enabled as a side effect of context compaction.

The exact profile field names and selector precedence must be finalized with the configuration implementation. The scope above is the delivery contract; it does not advertise unimplemented YAML fields as usable settings.

## Acceptance for project-level profiles

Use loopback servers and scripted responses; paid inference is unnecessary. Existing config produces the same effective provider. Two profiles with identical model names keep distinct authentication, prices and endpoints. Keyless requests carry no Authorization header; bearer credentials cannot leak between profiles. The effective profile is shown without secrets. Manager, coding, verification, summarizer and child requests use the chosen project profile. Removed/changed profiles are rejected on saved-request resume before dispatch. Retry sends the same prepared messages/settings, and an unavailable provider never falls back to another profile. Token/cost reservations, error diagnostics and ownership behavior remain on the existing shared engine path.

This provider work can proceed independently of GL-038's frontend boundary; chat-first UI implementation still depends on GL-038. No broad UI redesign belongs in provider selection.
