# Provider TLS trust (GL-041)

Provider inference, model discovery and public pricing discovery share host-selected TLS trust. Greenlight keeps its built-in public roots and optionally adds certificates from inherited `SSL_CERT_FILE`:

```sh
SSL_CERT_FILE=/absolute/path/to/host-ca-bundle.pem greenlight
```

The CLI captures the bundle before project dotenv loads. The dotenv loader also captures first when used outside CLI startup. A missing variable is captured as absence; `.env` and `.greenlight/.env` cannot supply a missing host bundle, replace it or recover a rejected one. An embedding that skips capture uses built-in roots, never a later ambient variable. API credentials retain their separate documented dotenv precedence.

An explicitly configured path must be absolute and identify a regular PEM file, at most 1 MiB. Host-selected symlinks are allowed. Opening is nonblocking so a FIFO cannot hang startup; file type and the byte limit are checked on the opened object. Missing/unreadable files, directories, relative/empty paths, oversized files and bundles without valid certificates fail provider construction. Invalid DER also fails client construction, including when mixed with valid roots. There is no fallback to an insecure client or silently ignored invalid bundle.

Parsed certificate bytes or the loading error are frozen for this process. Default and named/routed providers, cloned requests and pricing clients reuse that snapshot; they do not reopen the path. To apply an environment or bundle change, including repair of an invalid bundle, restart Greenlight. A running process retains its captured roots even if the original file is removed. No CA bytes/private keys are written into configuration, usage, conversation dumps or error messages.

Certificate-chain and hostname validation remain enabled. This adds roots alongside public roots; it does not replace hostname checks or automatically discover a model's certificate. Provider timeout, redirect, retry, proxy and credential behavior retain their existing policies. MCP and tool/network clients have their own transport contracts.

The API compaction collector now captures the same host trust and uses the production provider client. Its former private CA adapter is removed. Public pricing discovery previously read a mutable ambient variable with a 2 MiB limit; it now follows this frozen 1 MiB host-only contract.

## Verification

Ordinary deterministic tests use a public test-only CA and localhost server certificate, without installing system trust or contacting a public service. Real CLI subprocesses verify successful HTTPS model discovery for default and selected named providers, hostname mismatch rejection, project/root and private dotenv isolation, invalid/relative host-path rejection, and no HTTP request when trust fails. Separate subprocess tests verify missing/invalid snapshots cannot be filled later and parsed certificates survive source-file removal. Bundle tests cover byte/type bounds, host symlinks and mixed invalid certificates. The disposable fixture server key is intentionally public and is used only by the loopback tests.


Run the focused checks without public services or model inference:

```sh
cargo test --locked --offline provider_trust::
cargo test --locked --offline --test provider_host_trust
```

A [production CLI probe](benchmarks/provider-host-ca-catalog.json) also successfully fetched DeepInfra's model catalogue using inherited host CA trust, without a private test client or inference request. It establishes current access, not the cause of the historical 401.
