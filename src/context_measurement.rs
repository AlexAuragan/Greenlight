//! Observation of prepared messages. Never rewrites input or decides whether to dispatch.
use crate::usage::{ModelMetadata, TokenCount};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Window {
    pub tokens: u64,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operating_cap: Option<u64>,
    #[serde(default)]
    pub safety_margin: u64,
}
impl Window {
    pub fn validate(&self) -> Result<()> {
        if self.tokens == 0 || self.source.trim().is_empty() || self.source.len() > 1024 {
            bail!("context_window requires positive tokens and a nonempty source (at most 1024 bytes)");
        }
        if self
            .operating_cap
            .is_some_and(|cap| cap == 0 || cap > self.tokens)
        {
            bail!("context_window operating_cap must be positive and no larger than tokens");
        }
        if self.safety_margin >= self.operating_cap.unwrap_or(self.tokens) {
            bail!("context_window safety_margin must be smaller than effective capacity");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Measurement {
    pub schema_version: u32,
    /// serde_json compact serialization of the ordered message values, version 1.
    pub serialization: String,
    pub messages_sha256: String,
    pub message_count: usize,
    pub serialized_bytes: usize,
    /// Complete serialized message values by protocol role, not inferred semantic sections.
    pub message_bytes_by_role: BTreeMap<String, usize>,
    pub array_overhead_bytes: usize,
    pub input_estimate: TokenCount,
    pub requested_output_tokens: u64,
    pub context_window: Option<Window>,
    pub input_allowance: Option<u64>,
    pub allowance_note: String,
}
impl Measurement {
    pub fn capture(
        messages: &[Value],
        estimate: &TokenCount,
        metadata: &ModelMetadata,
        output: u64,
    ) -> Result<Self> {
        let bytes = serde_json::to_vec(messages)?;
        let mut roles = BTreeMap::<String, usize>::new();
        let mut message_bytes = 0;
        for message in messages {
            let size = serde_json::to_vec(message)?.len();
            // Fixed vocabulary avoids promoting arbitrary role strings into report headings.
            let role = message
                .get("role")
                .and_then(Value::as_str)
                .filter(|role| {
                    matches!(
                        *role,
                        "system" | "developer" | "user" | "assistant" | "tool"
                    )
                })
                .unwrap_or("other");
            *roles.entry(role.into()).or_default() += size;
            message_bytes += size;
        }
        let window = metadata.context_window.clone();
        let allowance = window.as_ref().and_then(|w| {
            w.operating_cap
                .unwrap_or(w.tokens)
                .checked_sub(w.safety_margin)?
                .checked_sub(output)
                .filter(|n| *n > 0)
        });
        let note = if window.is_none() {
            "Context capacity unknown; no model-name inference."
        } else if allowance.is_none() {
            "Configured capacity leaves no positive input allowance after output reserve and margin. Observation only; dispatch policy unchanged."
        } else {
            "Estimated occupancy only; chat templates and server settings may differ. Cached input still occupies context."
        };
        Ok(Self {
            schema_version: 1,
            serialization: "serde_json:compact-message-array:v1".into(),
            messages_sha256: format!("{:x}", Sha256::digest(&bytes)),
            message_count: messages.len(),
            serialized_bytes: bytes.len(),
            message_bytes_by_role: roles,
            array_overhead_bytes: bytes.len() - message_bytes,
            input_estimate: estimate.clone(),
            requested_output_tokens: output,
            context_window: window,
            input_allowance: allowance,
            allowance_note: note.into(),
        })
    }
    pub fn display(&self) -> String {
        let estimate = self
            .input_estimate
            .value
            .map(|n| n.to_string())
            .unwrap_or_else(|| "unknown".into());
        let allowance = self
            .input_allowance
            .map(|n| n.to_string())
            .unwrap_or_else(|| "unknown/unavailable".into());
        let mut text = format!("Prepared context · observation only\n{} messages · {} serialized bytes\nOriginal input estimate: {} ({})\nRequested output reserve: {} tokens\nInput allowance: {} tokens\nMessage digest ({}): {}\n", self.message_count, self.serialized_bytes, estimate, self.input_estimate.source, self.requested_output_tokens, allowance, self.serialization, self.messages_sha256);
        if let Some(window) = &self.context_window {
            text.push_str(&format!(
                "Configured capacity: {} · source: {}\nOperating cap: {} · safety margin: {}\n",
                window.tokens,
                window.source,
                window.operating_cap.unwrap_or(window.tokens),
                window.safety_margin
            ));
        }
        for (role, bytes) in &self.message_bytes_by_role {
            text.push_str(&format!("{role} message bytes: {bytes}\n"));
        }
        text.push_str(&format!("Array overhead: {} bytes\n{}\nRoles do not distinguish human text from host/tool evidence carried in user messages.\n", self.array_overhead_bytes, self.allowance_note));
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn estimate() -> TokenCount {
        TokenCount {
            value: Some(12),
            source: "estimated:fixture".into(),
        }
    }
    #[test]
    fn exact_unicode_messages_and_overhead_without_mutation_or_inferred_semantics() {
        let messages = vec![
            json!({"role":"system","content":"Rules"}),
            json!({"role":"user","content":"工具 🦀\nresult"}),
            json!({"role":"unexpected","content":"hello"}),
        ];
        let original = messages.clone();
        let record =
            Measurement::capture(&messages, &estimate(), &ModelMetadata::default(), 100).unwrap();
        assert_eq!(messages, original);
        assert_eq!(
            record.serialized_bytes,
            serde_json::to_vec(&messages).unwrap().len()
        );
        assert_eq!(
            record.serialized_bytes,
            record.message_bytes_by_role.values().sum::<usize>() + record.array_overhead_bytes
        );
        assert_eq!(record.array_overhead_bytes, 4);
        assert!(record.message_bytes_by_role.contains_key("other"));
        assert!(record.context_window.is_none());
        assert!(record.input_allowance.is_none());
        let mut changed = messages.clone();
        changed[1]["content"] = json!("different");
        assert_ne!(
            record.messages_sha256,
            Measurement::capture(&changed, &estimate(), &ModelMetadata::default(), 100)
                .unwrap()
                .messages_sha256
        );
        assert_eq!(
            record.messages_sha256,
            format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&messages).unwrap())
            )
        );
    }
    #[test]
    fn window_validation_and_checked_output_allowance() {
        for raw in [
            json!({"tokens":0,"source":"fixture"}),
            json!({"tokens":100,"source":" "}),
            json!({"tokens":100,"source":"fixture","operating_cap":101}),
            json!({"tokens":100,"source":"fixture","safety_margin":100}),
        ] {
            assert!(serde_json::from_value::<Window>(raw)
                .unwrap()
                .validate()
                .is_err());
        }
        let metadata: ModelMetadata = serde_json::from_value(json!({"context_window":{"tokens":1000,"source":"local server config","operating_cap":800,"safety_margin":100}})).unwrap();
        metadata.validate().unwrap();
        assert_eq!(
            Measurement::capture(&[], &estimate(), &metadata, 200)
                .unwrap()
                .input_allowance,
            Some(500)
        );
        for output in [700, 701, u64::MAX] {
            let record = Measurement::capture(&[], &estimate(), &metadata, output).unwrap();
            assert!(record.input_allowance.is_none());
            assert!(record.allowance_note.contains("no positive"));
        }
        let unknown = TokenCount {
            value: None,
            source: "unknown".into(),
        };
        assert!(Measurement::capture(&[], &unknown, &metadata, 200)
            .unwrap()
            .display()
            .contains("estimate: unknown"));
    }
    #[test]
    fn historical_metadata_roundtrip_preserves_legacy_fingerprint_shape() {
        let metadata: ModelMetadata =
            serde_json::from_value(json!({"tokenizer":null,"pricing":null,"pricing_note":null}))
                .unwrap();
        assert!(metadata.context_window.is_none());
        assert!(serde_json::to_value(metadata)
            .unwrap()
            .get("context_window")
            .is_none());
    }
}
