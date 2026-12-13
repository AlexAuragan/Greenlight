# Local Ollama through the OpenAI-compatible API

Greenlight can use a locally installed Ollama model through its existing chat
transport. No separate child runtime, tokenizer or Ollama-native action protocol
is needed. The configured model must still follow Greenlight's YAML action
protocol; model size and context capacity affect success.

In a project's `.greenlight/config.yaml`:

```yaml
provider:
  base_url: http://localhost:11434/v1
  auth: none
  model: qwen3.5:9b
  reasoning_effort: none
  max_tokens: 4096
  pricing_discovery: false
```

You can also keep hosted settings in `provider:` and select a named local profile:

```yaml
provider:
  model: deepseek-ai/DeepSeek-V4-Flash-0731
  # Existing hosted settings remain here.
provider_profile: local
provider_profiles:
  local:
    base_url: http://localhost:11434/v1
    auth: none
    model: qwen3.5:9b
    reasoning_effort: none
    max_tokens: 4096
    pricing_discovery: false
```

Use `provider_profile: default` (or remove that selector) to use `provider:` again.
Restart Greenlight after selecting a profile. No automatic fallback occurs if the
selected endpoint is unavailable. Existing explicit workflow/role/child model names
still apply and must exist on the selected endpoint. Project-wide selection is the fallback; optional `provider_roles` and workflow/step/task
`provider_profile` selectors can route specific requests. See [provider profiles](71-provider-routing-plan.md).

Keep the project's other settings. Restart Greenlight after changing provider
configuration. `greenlight models` lists installed models via `/v1/models`, without
inference or automatic downloads. The provider screen states that no API key is
loaded or sent. No dummy key or shell export is required. Existing providers keep
bearer authentication by default; omit `auth` to preserve their behavior.

`auth: none` is an explicit choice for a configured HTTP(S) endpoint. Omitting its
URL is rejected so keyless setup cannot silently use the default DeepInfra URL.
It rejects URL credentials, queries and fragments. It does not capture an environment API key or attach an Authorization header.
For an authenticated proxy, use the default bearer mode and explicitly configure
`api_key_env` for that proxy. Local and hosted/cloud Ollama are different
configurations: this recipe addresses the local server.

`reasoning_effort` is optional and passed through unchanged. `none` is useful for
a small local model during action-protocol testing. Remove it if the installed
Ollama/model version does not support it; omission preserves provider defaults.
Thinking settings are model-specific. Context size is controlled by Ollama; if
needed, create an alias with an appropriate `PARAMETER num_ctx` and select that
alias in Greenlight. No automatic server configuration or model pull occurs.

Chat uses `/v1/chat/completions`, including `max_tokens`, streaming SSE and
`stream_options.include_usage`. Model-reported prompt/output counts enter the
same usage ledger as hosted calls. Missing counts remain unknown or estimated by
the existing fallback; cached input is not guessed. Local execution is not
assigned a fictitious zero dollar price: hardware/energy costs are outside the
API ledger, and price estimates stay unknown unless explicitly configured.
Errors retain exact bounded/redacted diagnostics and the existing retry controls.
A cold model or slow CPU may reach the existing 120-second request timeout.

For the ready-made manual test, use [prepare-test.py](../examples/gl021/prepare-test.py)
and the [walkthrough](../examples/gl021/MANUAL-TEST.md). The default is
`qwen3.5:9b`, not the larger installed model. Run this on the machine serving
Ollama; `localhost` on a cloud development machine is a different server.

Compatibility was checked against Ollama's official
[OpenAI compatibility reference](https://docs.ollama.com/api/openai-compatibility)
([versioned repository source](https://github.com/ollama/ollama/blob/main/docs/api/openai-compatibility.mdx)):
local-server ignored API keys, chat completions, model listing, reasoning effort,
streaming and usage inclusion. Automated loopback HTTP tests exercise these
transport paths with Ollama-shaped responses; they do not claim a live inference
run against the user's machine.

For the opt-in fixed-task YAML/JSON report-contract experiment, see the
[protocol comparison](70-report-protocol-comparison.md). It uses synthetic evidence
and local inference only; it does not change the production protocol.
