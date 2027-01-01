# Checkpoint message storage

R05's checkpoint delivery separates the on-disk encoding from the executable `continuation::Checkpoint`. Native execution schemas 1–16 and their existing permission, fingerprint, projection, phase and exact-retry rules are unchanged. `checkpoint_storage` owns storage preparation, dual-format loading, reference integrity and export traversal; `continuation` still owns execution recovery/publication policy. Raw JSON message loading does not automatically interpret checkpoint-shaped user messages.

## New records and shared prefixes

Eligible new checkpoints store a version-1 envelope with `_greenlight_checkpoint: 1`, native metadata and a table of conversation paths/heads/lengths. Message arrays become storage slots only; the native loader reconstructs the original arrays before deserializing the executable frame. Each message remains an exact, compact JSON value in the existing SHA-256-addressed `trace-HASH.json` store. Link records contain `_greenlight_message_link: 1`, a message reference, the previous link and the sequence length. Identical message sequences have identical heads, including the duplicate top-level/coding-frame conversation. Appending a message adds a message payload and prefix link instead of rewriting every earlier payload into the new checkpoint.

Only complete `messages` arrays are extracted. Their contents remain opaque JSON values, including literal nested `messages` fields or objects shaped like a storage envelope. Object-key/index path components retain their distinct types. Phase-specific frame state, question/report text and other native metadata remain in each snapshot. Thus the message-sequence component shares append-only prefixes; this is not a universal linear-space claim for all growing metadata or arbitrary edited conversations. Link files add filesystem entries, and storage-byte tests do not measure allocated filesystem blocks or whole-app latency.

## Publication, bounded fallback and recovery

Preparation is pure and bounded. Each message/link/envelope must fit the blob limit; graph source bytes and reconstructed conversation bytes have separate materialization budgets, and link counts/depth are bounded. Empty-message checkpoints or preparations that do not fit those encoding bounds use the existing bounded inline format. This preserves legacy-valid large native metadata when a smaller derived/materialization budget makes the optimized representation unsuitable. A publication I/O or integrity error never triggers that fallback.

Payloads, links and the envelope publish through the existing atomic no-replace immutable-file group, with file data sync before rename and a directory barrier before successful references escape. Only then can continuation/archive/summary rows publish under their native transaction rules. Failure can leave complete unreferenced files, but no successful active slot or derived summary; retry verifies them afresh. No automatic corruption repair, migration, deletion or garbage collection is added.

`Store::load_checkpoint` first verifies the actual stored bytes, then reads either legacy inline JSON directly or the versioned envelope. Reference loading checks every required file's checksum, supported versions, path/slot identity, duplicate paths, exact descending sequence lengths and end-of-prefix. Missing/corrupt/malformed/over-budget input is an error; no conversation is truncated or replaced. Native execution guards run on the reconstructed checkpoint as before. Reducing resource limits can make a previously stored graph unavailable under those limits; readers do not silently relax them.

Older inline records remain unchanged and reopen through the same loader. New reference records require this updated build; older binaries cannot execute their envelope as an old native frame. Native execution schema numbers are not repurposed as storage-format versions. Legacy fingerprint and compaction identities remain intact. Child compaction retains the exact recorded supervisor reference, including legacy supervisors, rather than rewriting the source identity into a different encoding.

## Inspection and retention

Reviewer summaries verify the envelope and all declared links/message payloads on every observation without constructing a native frame. Compacted/legacy paths still perform their required native provenance validation. The centralized native-decode counter now includes source/provenance deserializations previously performed outside the generic loader's instrumentation: the compacted fixture records one overview plus two source-frame decodes, while ordinary summary reads still record zero. This is corrected measurement coverage, not removal of source checks.

Full dumps that already follow child-plan supervisor references now include the original envelope, reachable link records and exact payloads. Dictionary entries retain their actual content hashes; the dump does not substitute expanded synthetic JSON under the envelope's hash. Missing/corrupt graph parts remain diagnostics; resource overflow refuses a full export. Usual model-request message references and child transcript readers still identify the same message values.

Future retention must follow all historical continuation/archive references, child-plan supervisors, compaction candidates/source checkpoints, ordinary plan/trace references and each linked sequence's previous/message edges. Deleting a currently unselected prefix can break an archived run; live-slot reachability alone is insufficient. No such deletion is implemented here.

## Native validation

The regression suite covers inline/reference round trips and real saved-slot reopen across frame kinds; Unicode, literal envelope-shaped values and nested data; shared prefixes across growing checkpoints; missing/corrupt messages and links, malformed versions/paths/counts and byte bounds; original-hash export traversal and overflow; failed group durability before slot publication; and native large-metadata fallback. Existing saved/manual retries, retained responses, root/child compaction, legacy identities, questions, private writers, source drift, stop and permission cases remain enabled. The synthetic append fixture stores eight payloads, eight links and eight small checkpoints, with materially fewer serialized file bytes than repeated inline vectors. No provider inference or external-service test is needed.

This completes the targeted R05 storage item. It does not implement retention, generic compression, cached integrity decisions or automatic workflow replay.
