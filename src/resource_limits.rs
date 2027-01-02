//! Explicit UTF-8 materialization budgets; never trim a full evidence record silently.
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
#[derive(Debug)]
pub struct Exceeded(pub String);
impl std::fmt::Display for Exceeded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Exceeded {}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    pub source_bytes: usize,
    pub expanded_prompt_bytes: usize,
    pub blob_bytes: usize,
    pub materialized_bytes: usize,
    pub history_events: usize,
    pub export_bytes: usize,
    pub export_events: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            source_bytes: 1 << 20,
            expanded_prompt_bytes: 1 << 20,
            blob_bytes: 32 << 20,
            materialized_bytes: 64 << 20,
            history_events: 100_000,
            export_bytes: 128 << 20,
            export_events: 100_000,
        }
    }
}
impl Limits {
    pub fn validate(&self) -> Result<()> {
        if [
            self.source_bytes,
            self.expanded_prompt_bytes,
            self.blob_bytes,
            self.materialized_bytes,
            self.history_events,
            self.export_bytes,
            self.export_events,
        ]
        .contains(&0)
        {
            bail!("resource limits must be positive");
        }
        Ok(())
    }
}
pub struct Budget {
    pub used: usize,
    limit: usize,
}
impl Budget {
    pub fn new(limit: usize) -> Self {
        Self { used: 0, limit }
    }
    pub fn remaining(&self) -> usize {
        self.limit - self.used
    }
    pub fn charge(&mut self, bytes: usize) -> Result<()> {
        if bytes > self.remaining() {
            return Err(Exceeded(format!("Materialized evidence exceeds {} bytes; recorded data is unchanged. Increase limits.materialized_bytes/export_bytes and restart to read it in full.", self.limit)).into());
        }
        self.used += bytes;
        Ok(())
    }
}

/// Serialization refuses excess output before extending the allocation.
pub fn json_bytes(value: &impl Serialize, limit: usize) -> Result<Vec<u8>> {
    bounded_json(value, limit, false)
}
pub fn json_pretty_bytes(value: &impl Serialize, limit: usize) -> Result<Vec<u8>> {
    bounded_json(value, limit, true)
}
fn bounded_json(value: &impl Serialize, limit: usize, pretty: bool) -> Result<Vec<u8>> {
    struct Writer {
        bytes: Vec<u8>,
        limit: usize,
    }
    impl std::io::Write for Writer {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            if data.len() > self.limit.saturating_sub(self.bytes.len()) {
                return Err(std::io::Error::other(
                    "JSON exceeds configured byte budget; no full export was produced",
                ));
            }
            self.bytes.extend_from_slice(data);
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut writer = Writer {
        bytes: Vec::new(),
        limit,
    };
    if pretty {
        serde_json::to_writer_pretty(&mut writer, value)?;
    } else {
        serde_json::to_writer(&mut writer, value)?;
    }
    Ok(writer.bytes)
}

pub struct Text {
    bytes: String,
    limit: usize,
    exceeded: bool,
}
impl Text {
    pub fn new(limit: usize) -> Self {
        Self {
            bytes: String::new(),
            limit,
            exceeded: false,
        }
    }
    pub fn push_str(&mut self, text: &str) {
        if text.len() > self.limit.saturating_sub(self.bytes.len()) {
            self.exceeded = true;
        } else if !self.exceeded {
            self.bytes.push_str(text);
        }
    }
    pub fn remaining(&self) -> usize {
        if self.exceeded {
            0
        } else {
            self.limit - self.bytes.len()
        }
    }
    pub fn push_repeat(&mut self, text: &str, count: usize) {
        if self.exceeded || text.is_empty() {
            return;
        }
        if text
            .len()
            .checked_mul(count)
            .is_none_or(|bytes| bytes > self.remaining())
        {
            self.exceeded = true;
            return;
        }
        for _ in 0..count {
            self.bytes.push_str(text);
        }
    }
    /// Stream formatting through the same bound, without a temporary formatted String.
    pub fn push_fmt(&mut self, args: std::fmt::Arguments<'_>) {
        if !self.exceeded && std::fmt::write(self, args).is_err() {
            self.exceeded = true;
        }
    }
    pub fn finish(self) -> Result<String> {
        if self.exceeded {
            bail!("Evidence rendering exceeds its configured byte budget; no partial full export or evidence output was produced. Increase limits.materialized_bytes/export_bytes and restart.");
        }
        Ok(self.bytes)
    }
}

impl std::fmt::Write for Text {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        self.push_str(text);
        if self.exceeded {
            Err(std::fmt::Error)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formatted_text_checks_utf8_bytes_and_never_returns_a_partial_result() {
        let text = "é🚦";
        let mut out = Text::new(text.len());
        out.push_fmt(format_args!("{text}"));
        assert_eq!(out.finish().unwrap(), text);
        let mut out = Text::new(text.len() - 1);
        out.push_fmt(format_args!("{text}"));
        assert!(out.bytes.is_empty());
        assert!(out.finish().is_err());
    }
    #[test]
    fn pretty_json_and_fences_are_bounded_before_extension() {
        let value = serde_json::json!({"literal": "é🚦\n\"".repeat(1024)});
        let expected = serde_json::to_vec_pretty(&value).unwrap();
        assert_eq!(json_pretty_bytes(&value, expected.len()).unwrap(), expected);
        assert!(json_pretty_bytes(&value, expected.len() - 1).is_err());
        assert!(json_pretty_bytes(&value, 1).is_err());
        let mut out = Text::new(4);
        out.push_repeat("é", 2);
        assert_eq!(out.finish().unwrap(), "éé");
        let mut out = Text::new(4);
        out.push_repeat("", usize::MAX);
        out.push_repeat("`", usize::MAX);
        assert!(out.bytes.is_empty());
        assert!(out.finish().is_err());
    }
    #[test]
    fn formatting_stops_before_later_arguments_after_exceeding_limit() {
        struct MustNotRender;
        impl std::fmt::Display for MustNotRender {
            fn fmt(&self, _: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                panic!("formatting should already have stopped")
            }
        }
        let mut out = Text::new(1);
        out.push_fmt(format_args!(
            "{}{}",
            "large borrowed evidence", MustNotRender
        ));
        out.push_fmt(format_args!("{}", MustNotRender));
        assert!(out.bytes.is_empty());
        assert!(out.finish().is_err());
    }
}
