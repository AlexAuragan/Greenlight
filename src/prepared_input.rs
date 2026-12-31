//! Immutable local encoding of one borrowed or owned ordered message array.
//! No provider settings, permissions, prices or dispatch decisions are retained.
use anyhow::Result;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{borrow::Cow, collections::BTreeMap, ops::Range};

#[cfg(test)]
thread_local! {
    pub(crate) static CONSTRUCTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A request has either raw values or their matching immutable encoding, never
/// two independently supplied versions that could disagree.
#[derive(Clone, Copy)]
pub(crate) enum Input<'a> {
    Values(&'a [Value]),
    Prepared(&'a PreparedInput<'a>),
}
impl Input<'_> {
    pub fn values(&self) -> &[Value] {
        match self {
            Self::Values(values) => values,
            Self::Prepared(input) => input.values(),
        }
    }
}

pub(crate) struct PreparedInput<'a> {
    values: Cow<'a, [Value]>,
    json: String,
    digest: String,
    items: Vec<(Range<usize>, String)>,
    roles: BTreeMap<String, usize>,
}
impl<'a> PreparedInput<'a> {
    pub fn new(values: &'a [Value]) -> Result<Self> {
        Self::encode(Cow::Borrowed(values))
    }
    pub fn owned(values: Vec<Value>) -> Result<PreparedInput<'static>> {
        PreparedInput::encode(Cow::Owned(values))
    }
    fn encode(values: Cow<'a, [Value]>) -> Result<Self> {
        #[cfg(test)]
        CONSTRUCTIONS.with(|count| count.set(count.get() + 1));
        let mut bytes = vec![b'['];
        let mut items = Vec::with_capacity(values.len());
        let mut roles = BTreeMap::new();
        for (index, value) in values.iter().enumerate() {
            if index > 0 {
                bytes.push(b',');
            }
            let start = bytes.len();
            serde_json::to_writer(&mut bytes, value)?;
            let end = bytes.len();
            let digest = format!("{:x}", Sha256::digest(&bytes[start..end]));
            let role = value
                .get("role")
                .and_then(Value::as_str)
                .filter(|role| {
                    matches!(
                        *role,
                        "system" | "developer" | "user" | "assistant" | "tool"
                    )
                })
                .unwrap_or("other");
            *roles.entry(role.into()).or_default() += end - start;
            items.push((start..end, digest));
        }
        bytes.push(b']');
        Ok(Self {
            values,
            digest: format!("{:x}", Sha256::digest(&bytes)),
            json: String::from_utf8(bytes)?,
            items,
            roles,
        })
    }
    pub fn values(&self) -> &[Value] {
        &self.values
    }
    pub fn json(&self) -> &str {
        &self.json
    }
    pub fn digest(&self) -> &str {
        &self.digest
    }
    pub fn roles(&self) -> &BTreeMap<String, usize> {
        &self.roles
    }
    pub fn encoded_messages(&self) -> impl Iterator<Item = (&[u8], &str)> {
        self.items
            .iter()
            .map(|(range, digest)| (&self.json.as_bytes()[range.clone()], digest.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn owned_stage_input_survives_its_local_source_and_matches_borrowed_encoding() {
        let input = {
            let values = vec![
                json!({"role":"system","content":"Stage instructions"}),
                json!({"role":"user","content":"工具 🦀"}),
            ];
            PreparedInput::owned(values).unwrap()
        };
        let borrowed = PreparedInput::new(input.values()).unwrap();
        assert_eq!(input.json(), borrowed.json());
        assert_eq!(input.digest(), borrowed.digest());
        assert_eq!(input.roles(), borrowed.roles());
        assert_eq!(
            input.encoded_messages().collect::<Vec<_>>(),
            borrowed.encoded_messages().collect::<Vec<_>>()
        );
        assert_eq!(
            serde_json::from_str::<Vec<Value>>(input.json()).unwrap(),
            input.values()
        );
    }

    #[test]
    fn prepared_encoding_preserves_exact_values_hashes_roles_and_empty_arrays() {
        let mut values = vec![
            json!({"role":"system","content":"Rules\n\"quoted\""}),
            json!({"role":"user","content":"工具 🦀,[]","extra":{"b":2,"a":1}}),
            json!({"role":"unexpected","content":null}),
            json!([true, 1.25, "raw"]),
        ];
        let input = PreparedInput::new(&values).unwrap();
        assert_eq!(
            input.json().as_bytes(),
            serde_json::to_vec(&values).unwrap()
        );
        assert_eq!(
            input.digest(),
            format!("{:x}", Sha256::digest(serde_json::to_vec(&values).unwrap()))
        );
        assert_eq!(input.values(), values);
        for ((bytes, digest), value) in input.encoded_messages().zip(&values) {
            assert_eq!(bytes, serde_json::to_vec(value).unwrap());
            assert_eq!(digest, format!("{:x}", Sha256::digest(bytes)));
        }
        assert_eq!(
            input.roles()["other"],
            serde_json::to_vec(&values[2]).unwrap().len()
                + serde_json::to_vec(&values[3]).unwrap().len()
        );
        assert_eq!(
            input.json().len() - input.roles().values().sum::<usize>(),
            values.len() + 1
        );
        let old_digest = input.digest().to_owned();
        drop(input);
        values[1]["content"] = json!("changed");
        assert_ne!(PreparedInput::new(&values).unwrap().digest(), old_digest);
        let empty = PreparedInput::new(&[]).unwrap();
        assert_eq!(empty.json(), "[]");
        assert!(empty.roles().is_empty());
        assert_eq!(empty.encoded_messages().count(), 0);
    }

    #[test]
    fn prepared_trace_keeps_limits_exact_hashes_and_partial_publication_semantics() {
        let root = tempfile::tempdir().unwrap();
        let mut store = crate::store::Store::open(root.path()).unwrap();
        let session = store.create("demo", "Goal", "work").unwrap();
        let values = [
            json!({"role":"system","content":"small"}),
            json!({"role":"user","content":"x".repeat(4096)}),
        ];
        let input = PreparedInput::new(&values).unwrap();
        let before = store.history(&session).unwrap();
        store.limits.blob_bytes = 1024;
        assert!(crate::conversation_dump::record_prepared_request(
            &store, &session, "work", "call", "coding", "fixture", &input
        )
        .is_err());
        assert_eq!(
            store.history(&session).unwrap(),
            before,
            "failed publication records no request"
        );
        let (_, first) = input.encoded_messages().next().unwrap();
        assert_eq!(
            crate::conversation_dump::load_message(&store, first).unwrap(),
            values[0]
        );
        store.limits.blob_bytes = 8192;
        crate::conversation_dump::record_prepared_request(
            &store, &session, "work", "call", "coding", "fixture", &input,
        )
        .unwrap();
        let event: Value =
            serde_json::from_str(&store.history(&session).unwrap().last().unwrap().3).unwrap();
        let references = input
            .encoded_messages()
            .map(|(_, id)| json!(id))
            .collect::<Vec<_>>();
        assert_eq!(event["messages"], json!(references));
        let metadata = crate::usage::ModelMetadata::default();
        let actual = crate::usage::Counts::estimated_serialized("fixture", &metadata, input.json());
        let expected = crate::usage::Counts::estimated("fixture", &metadata, &values);
        assert_eq!(
            serde_json::to_value(actual).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }
}
