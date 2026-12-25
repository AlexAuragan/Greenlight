//! Explicit export commands; callers supply captured text, never destination paths.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextExport {
    StoredText,
    Conversation,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordedExport {
    NativePatch,
    Verification,
}
pub(super) fn save_text(store: &Store, kind: TextExport, text: &str) -> Result<std::path::PathBuf> {
    use std::path::Path;
    let (prefix, extension, limit) = match kind {
        TextExport::StoredText => ("text-export", "txt", store.limits.blob_bytes),
        TextExport::Conversation => ("conversation", "md", store.limits.export_bytes),
    };
    crate::resource_limits::Budget::new(limit).charge(text.len())?;
    let name = format!("{prefix}-{}.{extension}", uuid::Uuid::new_v4());
    match kind {
        TextExport::StoredText => {
            let directory = store.directory_fd.create_dirs(Path::new("blobs"))?;
            directory
                .target(Path::new(&name))?
                .publish_new(text.as_bytes())?;
            Ok(store.directory.join("blobs").join(name))
        }
        TextExport::Conversation => {
            let parent = store
                .directory
                .parent()
                .context("Missing project state directory")?;
            let directory =
                crate::anchored_fs::Dir::open(parent)?.create_dirs(Path::new("exports"))?;
            directory
                .target(Path::new(&name))?
                .publish_new(text.as_bytes())?;
            Ok(parent.join("exports").join(name))
        }
    }
}
