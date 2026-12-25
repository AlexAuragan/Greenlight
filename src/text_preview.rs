//! Bounded, terminal-safe plain text; no widgets, storage or execution policy.
// Bound display work independently of the workflow's configurable artifact limit.
pub(crate) const MAX_BYTES: usize = 256 * 1024;
pub(crate) const MAX_LINES: usize = 4096;
pub(crate) const MAX_LINE_BYTES: usize = 8192;
pub(crate) const TRUNCATED: &str = "[Preview truncated at display limits. Use CLI history/artifact exports for complete recorded content.]";

/// Terminal presentation only. Keep source bytes untouched in the store.
pub(crate) fn preview(source: &str) -> (String, bool) {
    let mut result = String::with_capacity(source.len().min(MAX_BYTES));
    let mut lines = 1;
    let mut line_bytes = 0;
    let mut chars = source.char_indices().peekable();
    while let Some((offset, ch)) = chars.next() {
        if offset >= MAX_BYTES {
            return (result, true);
        }
        // Normalize CRLF, but make a lone carriage return visible.
        if ch == '\r' && chars.peek().is_some_and(|(_, next)| *next == '\n') {
            continue;
        }
        let mut encoded = [0u8; 4];
        let escaped;
        let visible: &str = match ch {
            '\n' => "\n",
            '\t' => "    ",
            ch if ch.is_control()
                || matches!(ch,'\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') =>
            {
                escaped = format!("\\u{{{:04x}}}", ch as u32);
                &escaped
            }
            _ => ch.encode_utf8(&mut encoded),
        };
        if result.len() + visible.len() > MAX_BYTES
            || (ch != '\n' && line_bytes + visible.len() > MAX_LINE_BYTES)
            || (ch == '\n' && lines >= MAX_LINES)
        {
            return (result, true);
        }
        result.push_str(visible);
        if ch == '\n' {
            lines += 1;
            line_bytes = 0;
        } else {
            line_bytes += visible.len();
        }
    }
    (result, false)
}

/// Literal, terminal-safe preview with the same limits as Markdown.
pub(crate) fn raw(source: &str) -> String {
    let (mut text, truncated) = preview(source);
    if truncated {
        text.push('\n');
        text.push_str(TRUNCATED);
    }
    text
}
