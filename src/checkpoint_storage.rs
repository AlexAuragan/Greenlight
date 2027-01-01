//! Versioned checkpoint storage, independent of executable checkpoint schemas.
//! Immutable linked message sequences share prefixes across checkpoints.
use crate::{continuation::Checkpoint, conversation_dump, store::Store};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};

const PREFIX: &[u8] = b"{\"_greenlight_checkpoint\":";
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
enum Part {
    Key(String),
    Index(usize),
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sequence {
    path: Vec<Part>,
    head: Option<String>,
    length: usize,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    _greenlight_checkpoint: u32,
    checkpoint: Value,
    conversations: Vec<Sequence>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    _greenlight_message_link: u32,
    length: usize,
    message: String,
    previous: Option<String>,
}
fn encode(value: &Value, limit: usize) -> Result<(String, Vec<u8>)> {
    let bytes = crate::resource_limits::json_bytes(value, limit)?;
    Ok((format!("{:x}", Sha256::digest(&bytes)), bytes))
}
fn extract(value: &mut Value, path: &mut Vec<Part>, groups: &mut Vec<(Vec<Part>, Vec<Value>)>) {
    match value {
        Value::Object(object) => {
            for (key, value) in object {
                path.push(Part::Key(key.clone()));
                if key == "messages" && value.is_array() {
                    let Value::Array(messages) = value.take() else {
                        unreachable!()
                    };
                    groups.push((path.clone(), messages));
                } else {
                    extract(value, path, groups);
                }
                path.pop();
            }
        }
        Value::Array(array) => {
            for (index, value) in array.iter_mut().enumerate() {
                path.push(Part::Index(index));
                extract(value, path, groups);
                path.pop();
            }
        }
        _ => {}
    }
}
fn insert(
    blobs: &mut BTreeMap<String, Vec<u8>>,
    budget: &mut crate::resource_limits::Budget,
    encoded: (String, Vec<u8>),
) -> Result<String> {
    let (id, bytes) = encoded;
    if !blobs.contains_key(&id) {
        budget.charge(bytes.len().saturating_add(160))?;
        blobs.insert(id.clone(), bytes);
    }
    Ok(id)
}
struct EncodedCheckpoint {
    id: String,
    blobs: BTreeMap<String, Vec<u8>>,
}
pub(crate) fn save(store: &Store, checkpoint: &Checkpoint) -> Result<String> {
    // Preparing references is an optional bounded encoding, never a new limit
    // on legacy-valid recovery data. I/O errors below must never trigger fallback.
    let encoded = prepare(store, checkpoint);
    let Some(encoded) = encoded.ok().flatten() else {
        return conversation_dump::save_message(store, &serde_json::to_value(checkpoint)?);
    };
    conversation_dump::save_encoded_messages(
        store,
        encoded
            .blobs
            .iter()
            .map(|(id, bytes)| (bytes.as_slice(), id.as_str())),
    )?;
    Ok(encoded.id)
}
fn prepare(store: &Store, checkpoint: &Checkpoint) -> Result<Option<EncodedCheckpoint>> {
    let mut stub = serde_json::to_value(checkpoint)?;
    let mut groups = Vec::new();
    extract(&mut stub, &mut Vec::new(), &mut groups);
    if groups.iter().all(|(_, messages)| messages.is_empty()) {
        return Ok(None);
    }
    let mut blobs = BTreeMap::new();
    let mut source = crate::resource_limits::Budget::new(store.limits.materialized_bytes);
    let mut output = crate::resource_limits::Budget::new(store.limits.materialized_bytes);
    output.charge(
        crate::resource_limits::json_bytes(&stub, store.limits.materialized_bytes)?.len(),
    )?;
    let mut conversations = Vec::new();
    for (path, messages) in groups {
        if messages.len() > store.limits.history_events || path.len() > 128 {
            bail!("Checkpoint message graph exceeds history_events/depth limits");
        }
        let length = messages.len();
        let mut head = None;
        for (index, message) in messages.into_iter().enumerate() {
            let encoded = encode(&message, store.limits.blob_bytes)?;
            output.charge(encoded.1.len().saturating_add(96))?;
            let message = insert(&mut blobs, &mut source, encoded)?;
            head = Some(insert(
                &mut blobs,
                &mut source,
                encode(
                    &serde_json::to_value(Link {
                        _greenlight_message_link: 1,
                        previous: head,
                        message,
                        length: index + 1,
                    })?,
                    store.limits.blob_bytes,
                )?,
            )?);
        }
        conversations.push(Sequence { path, head, length });
    }
    let envelope = Envelope {
        _greenlight_checkpoint: 1,
        checkpoint: stub,
        conversations,
    };
    let encoded = encode(&serde_json::to_value(&envelope)?, store.limits.blob_bytes)?;
    let id = insert(&mut blobs, &mut source, encoded)?;
    Ok(Some(EncodedCheckpoint { id, blobs }))
}

struct Reader<'a> {
    store: &'a Store,
    blobs: HashMap<String, Vec<u8>>,
    source: crate::resource_limits::Budget,
    output: crate::resource_limits::Budget,
}
impl Reader<'_> {
    fn bytes(&mut self, id: &str) -> Result<&[u8]> {
        if !self.blobs.contains_key(id) {
            let bytes = conversation_dump::verified_bytes(self.store, id)?;
            self.source.charge(bytes.len().saturating_add(160))?;
            self.blobs.insert(id.into(), bytes);
        }
        Ok(&self.blobs[id])
    }
    fn sequence(&mut self, sequence: &Sequence, expand: bool) -> Result<Vec<Value>> {
        if sequence.length > self.store.limits.history_events || sequence.path.len() > 128 {
            bail!("Checkpoint message graph exceeds history_events/depth limits");
        }
        let mut cursor = sequence.head.clone();
        let mut values = Vec::new();
        for length in (1..=sequence.length).rev() {
            let id = cursor.context("Missing checkpoint message link")?;
            let link: Link = serde_json::from_slice(self.bytes(&id)?)?;
            if link._greenlight_message_link != 1 || link.length != length {
                bail!("Invalid checkpoint message link/version/length");
            }
            let size = self.bytes(&link.message)?.len();
            self.output.charge(size.saturating_add(96))?;
            if expand {
                values.push(serde_json::from_slice(self.bytes(&link.message)?)?);
            }
            cursor = link.previous;
        }
        if cursor.is_some() {
            bail!("Checkpoint message sequence has an unexpected prefix");
        }
        values.reverse();
        Ok(values)
    }
}
fn read(store: &Store, bytes: &[u8], expand: bool) -> Result<Option<Value>> {
    if !bytes.starts_with(PREFIX) {
        return Ok(None);
    }
    let mut envelope: Envelope = serde_json::from_slice(bytes)?;
    if envelope._greenlight_checkpoint != 1 {
        bail!("Unsupported checkpoint storage version");
    }
    let mut reader = Reader {
        store,
        blobs: HashMap::new(),
        source: crate::resource_limits::Budget::new(store.limits.materialized_bytes),
        output: crate::resource_limits::Budget::new(store.limits.materialized_bytes),
    };
    reader.source.charge(bytes.len().saturating_add(160))?;
    reader.output.charge(
        crate::resource_limits::json_bytes(&envelope.checkpoint, store.limits.materialized_bytes)?
            .len(),
    )?;
    let mut paths = HashSet::new();
    for sequence in &envelope.conversations {
        if !paths.insert(sequence.path.clone())
            || sequence.path.last() != Some(&Part::Key("messages".into()))
        {
            bail!("Duplicate or invalid checkpoint message path");
        }
        let mut target = &mut envelope.checkpoint;
        for part in &sequence.path {
            target = match part {
                Part::Key(key) => target
                    .as_object_mut()
                    .and_then(|object| object.get_mut(key)),
                Part::Index(index) => target
                    .as_array_mut()
                    .and_then(|array| array.get_mut(*index)),
            }
            .context("Missing checkpoint message path")?;
        }
        if !target.is_null() {
            bail!("Checkpoint message slot is not empty");
        }
        let values = reader.sequence(sequence, expand)?;
        if expand {
            *target = Value::Array(values);
        }
    }
    Ok(Some(envelope.checkpoint))
}
impl Store {
    pub(crate) fn load_checkpoint(&self, id: &str) -> Result<Checkpoint> {
        let bytes = conversation_dump::verified_bytes(self, id)?;
        // Count all native deserializations, including source/provenance loads
        // previously performed through uninstrumented serde_json::from_value.
        #[cfg(test)]
        self.checkpoint_decodes
            .set(self.checkpoint_decodes.get() + 1);
        match read(self, &bytes, true)? {
            Some(value) => Ok(serde_json::from_value(value)?),
            None => Ok(serde_json::from_slice(&bytes)?),
        }
    }
    pub(crate) fn verify_checkpoint_storage(&self, id: &str) -> Result<()> {
        let bytes = conversation_dump::verified_bytes(self, id)?;
        read(self, &bytes, false)?;
        Ok(())
    }
}

/// Export raw storage records and exact messages, never synthetic rehashed values.
pub(crate) fn export_graph(
    store: &Store,
    source: &Value,
    messages: &mut BTreeMap<String, Value>,
    budget: &mut crate::resource_limits::Budget,
) -> Result<()> {
    if source.get("_greenlight_checkpoint").is_none() {
        return Ok(());
    }
    let envelope: Envelope = serde_json::from_value(source.clone())?;
    if envelope._greenlight_checkpoint != 1 {
        bail!("Unsupported checkpoint storage version");
    }
    for sequence in envelope.conversations {
        if sequence.length > store.limits.history_events {
            bail!(crate::resource_limits::Exceeded(
                "Checkpoint export link count exceeds limits; full dump refused".into()
            ));
        }
        let mut cursor = sequence.head;
        for length in (1..=sequence.length).rev() {
            let id = cursor.context("Missing checkpoint export link")?;
            export_value(store, &id, messages, budget)?;
            let node: Link = serde_json::from_value(messages[&id].clone())?;
            if node._greenlight_message_link != 1 || node.length != length {
                bail!("Invalid checkpoint export link");
            }
            export_value(store, &node.message, messages, budget)?;
            cursor = node.previous;
        }
        if cursor.is_some() {
            bail!("Unexpected checkpoint export prefix");
        }
    }
    Ok(())
}
fn export_value(
    store: &Store,
    id: &str,
    values: &mut BTreeMap<String, Value>,
    budget: &mut crate::resource_limits::Budget,
) -> Result<()> {
    if values.contains_key(id) {
        return Ok(());
    }
    // Validate IDs before touching a path; metadata preflight precedes payload allocation.
    if id.len() != 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        bail!("Invalid checkpoint export reference");
    }
    let file = store
        .directory_fd
        .open_dir(std::path::Path::new("blobs"))?
        .open_file(std::path::Path::new(&format!("trace-{id}.json")))?;
    let size = usize::try_from(file.metadata()?.len())?;
    if size > store.limits.blob_bytes || size > budget.remaining() {
        bail!(crate::resource_limits::Exceeded(
            "Checkpoint export exceeds blob/export byte limits; full dump refused".into()
        ));
    }
    let value = conversation_dump::load_message(store, id)?;
    budget.charge(crate::resource_limits::json_bytes(&value, budget.remaining())?.len())?;
    values.insert(id.into(), value);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{continuation::Frame, store::Session};
    use serde_json::json;
    fn fixture() -> (tempfile::TempDir, Store, Session) {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path()).unwrap();
        let session = store.create("demo", "Exact recovery", "work").unwrap();
        (root, store, session)
    }
    fn checkpoint(s: &Session, messages: Vec<Value>) -> Checkpoint {
        Checkpoint {
            schema_version: 1,
            id: "checkpoint".into(),
            session: s.id.clone(),
            branch: s.active_branch.clone(),
            step: s.current_step.clone(),
            attempt: None,
            purpose: "coding".into(),
            model: "fixture".into(),
            frame: Frame::Coding {
                projection: None,
                messages: messages.clone(),
                response: Some(("retained exact response".into(), 17)),
            },
            messages,
            interaction: None,
            checks: vec![Ok(())],
            fingerprint: "recorded fingerprint".into(),
            cooldown_until: None,
        }
    }
    #[test]
    fn legacy_and_linked_checkpoints_roundtrip_without_reinterpreting_literal_messages() {
        let (_root, store, session) = fixture();
        let values = vec![
            json!({"role":"user","content":"工具 🦀\nexact"}),
            json!({"_greenlight_checkpoint":1,"checkpoint":"literal","conversations":[]}),
            json!({"role":"user","content":{"messages":["literal nested field"]}}),
        ];
        let cp = checkpoint(&session, values);
        let legacy =
            conversation_dump::save_message(&store, &serde_json::to_value(&cp).unwrap()).unwrap();
        let linked = save(&store, &cp).unwrap();
        assert_ne!(legacy, linked);
        for id in [&legacy, &linked] {
            assert_eq!(
                serde_json::to_value(store.load_checkpoint(id).unwrap()).unwrap(),
                serde_json::to_value(&cp).unwrap()
            );
            store.checkpoint_decodes.set(0);
            store.verify_checkpoint_storage(id).unwrap();
            assert_eq!(
                store.checkpoint_decodes.get(),
                0,
                "integrity checking constructs no native frame"
            );
        }
        let envelope: Envelope =
            serde_json::from_slice(&conversation_dump::verified_bytes(&store, &linked).unwrap())
                .unwrap();
        assert_eq!(envelope.conversations.len(), 2);
        assert_eq!(
            envelope.conversations[0].head,
            envelope.conversations[1].head
        );
        assert!(envelope.checkpoint["messages"].is_null());
    }
    #[test]
    fn legacy_and_reference_frames_reopen_through_real_saved_slots() {
        let (root, store, session) = fixture();
        let messages = vec![json!({"role":"user","content":"exact saved messages"})];
        let frames = vec![
            Frame::None,
            Frame::Coding {
                projection: None,
                messages: messages.clone(),
                response: Some(("retained response".into(), 19)),
            },
            Frame::Verify {
                summary: "verification context".into(),
            },
            Frame::Deviation {
                outcome: crate::engine::Outcome::Deviation("kind".into(), "details".into()),
            },
            Frame::ParallelReview {
                baseline: "baseline".into(),
                jobs: vec![crate::parallel_review::Job {
                    provider_profile: None,
                    agent: Some(Default::default()),
                    id: "child".into(),
                    output: "report.md".into(),
                    model: "fixture".into(),
                    messages: messages.clone(),
                    report: None,
                }],
            },
            Frame::Manager,
        ];
        for (index, frame) in frames.into_iter().enumerate() {
            let mut cp = checkpoint(&session, messages.clone());
            cp.id = format!("frame-{index}");
            let manager = matches!(&frame, Frame::Manager);
            cp.purpose = if manager { "manager" } else { "coding" }.into();
            cp.schema_version = if matches!(&frame, Frame::ParallelReview { .. }) {
                16
            } else {
                1
            };
            cp.frame = frame;
            let legacy =
                conversation_dump::save_message(&store, &serde_json::to_value(&cp).unwrap())
                    .unwrap();
            let linked = save(&store, &cp).unwrap();
            for id in [legacy, linked] {
                store
                    .event(
                        &session,
                        Some("work"),
                        "continuation.state",
                        &json!({"manager":manager,"blob":id}).to_string(),
                    )
                    .unwrap();
                let reopened = Store::open(root.path()).unwrap();
                let loaded = reopened
                    .pending_continuation(&session, manager)
                    .unwrap()
                    .unwrap();
                assert_eq!(
                    serde_json::to_value(&loaded).unwrap(),
                    serde_json::to_value(&cp).unwrap()
                );
                let target = reopened.saved_request(&session, manager).unwrap().unwrap();
                assert_eq!(target.reference, id);
                assert_eq!(
                    reopened
                        .captured_continuation(&session, &target)
                        .unwrap()
                        .id,
                    cp.id
                );
            }
        }
    }

    #[test]
    fn failed_graph_barrier_publishes_no_slot_and_retry_verifies_orphan_files() {
        let (_root, store, session) = fixture();
        store
            .directory_fd
            .create_dirs(std::path::Path::new("blobs"))
            .unwrap();
        let cp = checkpoint(&session, vec![json!({"role":"user","content":"original"})]);
        crate::anchored_fs::FAIL_DIRECTORY_SYNC.with(|fail| fail.set(true));
        assert!(store.save_continuation(&session, &cp).is_err());
        assert!(store
            .pending_continuation(&session, false)
            .unwrap()
            .is_none());
        assert_eq!(
            store
                .db
                .query_row("SELECT count(*) FROM checkpoint_summaries", [], |row| row
                    .get::<_, usize>(
                    0
                ))
                .unwrap(),
            0
        );
        assert!(!crate::anchored_fs::FAIL_DIRECTORY_SYNC.with(|fail| fail.get()));
        store.save_continuation(&session, &cp).unwrap();
        assert_eq!(
            store
                .pending_continuation(&session, false)
                .unwrap()
                .unwrap()
                .messages,
            cp.messages
        );
    }

    #[test]
    fn append_checkpoints_share_payloads_and_prefix_links_instead_of_growing_copies() {
        let (_root, store, session) = fixture();
        let mut messages = Vec::new();
        let mut old_bytes = 0;
        let mut ids = Vec::new();
        for index in 0..8 {
            messages.push(
                json!({"role":"user","content":format!("{index}: {}", "evidence".repeat(1024))}),
            );
            let cp = checkpoint(&session, messages.clone());
            old_bytes += serde_json::to_vec(&cp).unwrap().len();
            ids.push(save(&store, &cp).unwrap());
        }
        let files = store
            .directory_fd
            .open_dir(std::path::Path::new("blobs"))
            .unwrap()
            .entries()
            .unwrap()
            .collect::<Result<Vec<_>>>()
            .unwrap();
        assert_eq!(
            files.len(),
            24,
            "eight payloads, eight prefix links and eight small checkpoints"
        );
        let bytes = files
            .iter()
            .map(|file| {
                std::fs::metadata(store.directory.join("blobs").join(&file.name))
                    .unwrap()
                    .len() as usize
            })
            .sum::<usize>();
        assert!(bytes * 3 < old_bytes);
        for (index, id) in ids.iter().enumerate() {
            assert_eq!(
                store.load_checkpoint(id).unwrap().messages,
                messages[..index + 1]
            );
        }
    }
    #[test]
    fn missing_corrupt_and_malformed_dependencies_never_restore_or_verify_successfully() {
        let (_root, store, session) = fixture();
        let cp = checkpoint(
            &session,
            vec![json!({"role":"user","content":"must remain exact"})],
        );
        let id = save(&store, &cp).unwrap();
        let mut envelope: Envelope =
            serde_json::from_slice(&conversation_dump::verified_bytes(&store, &id).unwrap())
                .unwrap();
        let head = envelope.conversations[0].head.as_ref().unwrap();
        let link: Link = conversation_dump::load_json(&store, head).unwrap();
        let path = store
            .directory
            .join("blobs")
            .join(format!("trace-{}.json", link.message));
        let original = std::fs::read(&path).unwrap();
        std::fs::write(&path, b"corrupt").unwrap();
        assert!(store.load_checkpoint(&id).is_err());
        assert!(store.verify_checkpoint_storage(&id).is_err());
        std::fs::remove_file(&path).unwrap();
        assert!(store.verify_checkpoint_storage(&id).is_err());
        std::fs::write(&path, original).unwrap();
        store.verify_checkpoint_storage(&id).unwrap();
        let node_path = store
            .directory
            .join("blobs")
            .join(format!("trace-{head}.json"));
        let node_bytes = std::fs::read(&node_path).unwrap();
        std::fs::remove_file(&node_path).unwrap();
        assert!(store.load_checkpoint(&id).is_err());
        assert!(store.verify_checkpoint_storage(&id).is_err());
        std::fs::write(&node_path, node_bytes).unwrap();
        envelope._greenlight_checkpoint = 2;
        let unknown =
            conversation_dump::save_message(&store, &serde_json::to_value(&envelope).unwrap())
                .unwrap();
        assert!(store.load_checkpoint(&unknown).is_err());
        envelope._greenlight_checkpoint = 1;
        envelope.conversations[0].length += 1;
        let wrong =
            conversation_dump::save_message(&store, &serde_json::to_value(&envelope).unwrap())
                .unwrap();
        assert!(store.verify_checkpoint_storage(&wrong).is_err());
        envelope.conversations[0].length -= 1;
        envelope.conversations[1].path = envelope.conversations[0].path.clone();
        let duplicate =
            conversation_dump::save_message(&store, &serde_json::to_value(&envelope).unwrap())
                .unwrap();
        assert!(store.load_checkpoint(&duplicate).is_err());
    }
    #[test]
    fn graph_reads_and_writes_keep_explicit_materialization_and_count_bounds() {
        let (_root, mut store, session) = fixture();
        let cp = checkpoint(
            &session,
            vec![json!({"role":"user","content":"x".repeat(4096)})],
        );
        let id = save(&store, &cp).unwrap();
        store.limits.materialized_bytes = 2048;
        assert!(store.load_checkpoint(&id).is_err());
        assert!(store.verify_checkpoint_storage(&id).is_err());
        store.limits.materialized_bytes = 64 << 20;
        store.limits.blob_bytes = 2048;
        assert!(store.load_checkpoint(&id).is_err());
        store.limits.blob_bytes = 32 << 20;
        store.limits.history_events = 0;
        assert!(store.verify_checkpoint_storage(&id).is_err());
        let fallback = save(&store, &cp).unwrap();
        assert!(!conversation_dump::verified_bytes(&store, &fallback)
            .unwrap()
            .starts_with(PREFIX));
        assert_eq!(
            store.load_checkpoint(&fallback).unwrap().messages,
            cp.messages
        );
    }
    #[test]
    fn dumps_export_original_storage_records_and_all_reachable_messages_with_bounds() {
        let (_root, mut store, session) = fixture();
        let cp = checkpoint(
            &session,
            vec![json!({"role":"user","content":"x".repeat(4096)})],
        );
        let id = save(&store, &cp).unwrap();
        store
            .event(
                &session,
                Some("work"),
                "context.child-plan",
                &json!({"supervisor":id,"messages":[],"retained_messages":[]}).to_string(),
            )
            .unwrap();
        let dump = conversation_dump::Dump::load(&store, &session.id, None, false).unwrap();
        assert_eq!(dump.messages.len(), 3);
        for (id, value) in &dump.messages {
            assert_eq!(
                format!("{:x}", Sha256::digest(serde_json::to_vec(value).unwrap())),
                *id
            );
        }
        store.limits.export_bytes = 2048;
        assert!(conversation_dump::Dump::load(&store, &session.id, None, false).is_err());
    }
}
