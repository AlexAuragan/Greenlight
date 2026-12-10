//! Shared bounded permitted-source capture for isolated verification and child workspaces.
//! No symlinks, original Git, private state, credentials or generated dependencies.
//! Capturing a copy grants no authority to execute it or import changes.
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
pub(crate) const MAX_FILE: u64 = 4 * 1024 * 1024;
const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ENTRIES: usize = 20_000;

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub(crate) fn allowed(path: &Path) -> bool {
    crate::file_discovery::path_in_scope(path)
        && !path
            .components()
            .any(|part| crate::sandbox::is_sensitive(&part.as_os_str().to_string_lossy()))
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Input {
    pub hash: String,
    pub executable: bool,
}
// Capture whole permitted inputs with its own larger budget. No symlinks,
// devices, silent over-budget omissions, original Git or dependency directories.
pub(crate) fn capture(
    source: &crate::anchored_fs::Dir,
    destination: Option<&crate::anchored_fs::Dir>,
    stop: &AtomicBool,
) -> Result<(BTreeMap<String, Input>, Vec<String>)> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let mut pending = vec![(PathBuf::new(), 0)];
    let mut inputs = BTreeMap::new();
    let mut excluded = Vec::new();
    let mut entries = 0;
    let mut path_bytes = 0;
    let mut bytes = 0;
    while let Some((path, depth)) = pending.pop() {
        if stop.load(Ordering::SeqCst) {
            bail!("Source preparation cancelled; executor not launched");
        }
        if depth > 32 {
            bail!("Source snapshot exceeds depth 32");
        }
        let directory = source.open_dir(&path)?;
        for entry in directory.entries()? {
            if stop.load(Ordering::SeqCst) {
                bail!("Source preparation cancelled; executor not launched");
            }
            entries += 1;
            if entries > MAX_ENTRIES {
                bail!("Source snapshot exceeds 20000 entries; nothing was silently omitted");
            }
            let entry = entry?;
            let relative = path.join(entry.name);
            let name = relative
                .to_str()
                .context("Source requires UTF-8 source paths")?
                .to_owned();
            path_bytes += name.len();
            if path_bytes > 4 * 1024 * 1024 {
                bail!("Source path manifest exceeds 4 MiB; narrow the project");
            }
            if !allowed(&relative) {
                excluded.push(name);
                continue;
            }
            if entry.directory {
                if let Some(dest) = destination {
                    dest.create_dirs(&relative)?;
                }
                pending.push((relative, depth + 1));
            } else if entry.regular {
                let mut file = source.open_file(&relative)?;
                let before = file.metadata()?;
                if before.len() > MAX_FILE {
                    bail!("Source input {name} exceeds 4 MiB; no executor launched");
                }
                let mut content = Vec::new();
                (&mut file).take(MAX_FILE + 1).read_to_end(&mut content)?;
                let after = file.metadata()?;
                if content.len() as u64 > MAX_FILE
                    || before.len() != after.len()
                    || before.ctime() != after.ctime()
                    || before.ctime_nsec() != after.ctime_nsec()
                    || before.mtime() != after.mtime()
                    || before.mtime_nsec() != after.mtime_nsec()
                    || after.len() != content.len() as u64
                {
                    bail!("Source input {name} changed during capture; retry explicitly");
                }
                bytes += content.len() as u64;
                if bytes > MAX_BYTES {
                    bail!("Source snapshot exceeds 64 MiB; no executor launched");
                }
                let executable = before.mode() & 0o111 != 0;
                if let Some(dest) = destination {
                    dest.create_dirs(relative.parent().unwrap())?;
                    let mut out = dest.create_new(&relative)?;
                    out.write_all(&content)?;
                    out.set_permissions(std::fs::Permissions::from_mode(if executable {
                        0o700
                    } else {
                        0o600
                    }))?;
                }
                inputs.insert(
                    name,
                    Input {
                        hash: hash(&content),
                        executable,
                    },
                );
            } else {
                bail!("Source input {name} is a symlink/special file; provision a supported input instead");
            }
        }
    }
    excluded.sort();
    Ok((inputs, excluded))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{symlink, MetadataExt, PermissionsExt},
    };
    #[test]
    fn snapshots_filter_private_generated_paths_and_reject_symlinks_or_oversize() {
        let root = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        fs::write(root.path().join("script"), "#!/bin/sh\n").unwrap();
        fs::set_permissions(
            root.path().join("script"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        for name in [".git", ".greenlight", "node_modules"] {
            fs::create_dir(root.path().join(name)).unwrap();
            fs::write(root.path().join(name).join("secret"), "hidden").unwrap();
        }
        fs::write(root.path().join(".env"), "hidden").unwrap();
        let source = crate::anchored_fs::Dir::open(root.path()).unwrap();
        let (manifest, excluded) = capture(
            &source,
            Some(&crate::anchored_fs::Dir::open(dest.path()).unwrap()),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(manifest.len(), 1);
        assert!(manifest["script"].executable);
        assert_eq!(excluded.len(), 4);
        assert!(!dest.path().join(".git").exists());
        assert!(
            fs::metadata(dest.path().join("script"))
                .unwrap()
                .permissions()
                .mode()
                & 0o100
                != 0
        );
        symlink("/etc/passwd", root.path().join("alias")).unwrap();
        assert!(capture(&source, None, &AtomicBool::new(false))
            .unwrap_err()
            .to_string()
            .contains("symlink"));
        fs::remove_file(root.path().join("alias")).unwrap();
        fs::File::create(root.path().join("large"))
            .unwrap()
            .set_len(MAX_FILE + 1)
            .unwrap();
        assert!(capture(&source, None, &AtomicBool::new(false)).is_err());
        assert!(capture(&source, None, &AtomicBool::new(true)).is_err());
    }

    #[test]
    fn independent_copies_preserve_bytes_and_modes_without_live_or_sibling_writes() {
        let source_root = tempfile::tempdir().unwrap();
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        fs::create_dir(source_root.path().join("nested")).unwrap();
        fs::write(source_root.path().join("nested/file"), b"initial\0\xff").unwrap();
        let source = crate::anchored_fs::Dir::open(source_root.path()).unwrap();
        let (baseline, exclusions) = capture(
            &source,
            Some(&crate::anchored_fs::Dir::open(first.path()).unwrap()),
            &AtomicBool::new(false),
        )
        .unwrap();
        let (other, _) = capture(
            &source,
            Some(&crate::anchored_fs::Dir::open(second.path()).unwrap()),
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(baseline, other);
        assert!(exclusions.is_empty());
        assert_eq!(
            serde_json::to_value(&baseline["nested/file"]).unwrap(),
            serde_json::json!({"hash":hash(b"initial\0\xff"),"executable":false})
        );
        let original = fs::metadata(source_root.path().join("nested/file")).unwrap();
        let copied = fs::metadata(first.path().join("nested/file")).unwrap();
        assert_ne!(
            (original.dev(), original.ino()),
            (copied.dev(), copied.ino())
        );
        fs::write(first.path().join("nested/file"), "first proposal").unwrap();
        fs::write(first.path().join("new.txt"), "first only").unwrap();
        assert_eq!(
            fs::read(second.path().join("nested/file")).unwrap(),
            b"initial\0\xff"
        );
        assert_eq!(
            fs::read(source_root.path().join("nested/file")).unwrap(),
            b"initial\0\xff"
        );
        assert!(!second.path().join("new.txt").exists());
        assert!(!source_root.path().join("new.txt").exists());
        assert_eq!(
            baseline,
            capture(&source, None, &AtomicBool::new(false)).unwrap().0
        );
        fs::set_permissions(
            source_root.path().join("nested/file"),
            fs::Permissions::from_mode(0o700),
        )
        .unwrap();
        assert_ne!(
            baseline,
            capture(&source, None, &AtomicBool::new(false)).unwrap().0
        );
    }

    #[test]
    fn destination_aliases_refuse_capture_without_overwriting_outside_or_existing_files() {
        let root = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("nested")).unwrap();
        fs::write(root.path().join("nested/file"), "source").unwrap();
        fs::write(outside.path().join("file"), "outside").unwrap();
        symlink(outside.path(), destination.path().join("nested")).unwrap();
        let source = crate::anchored_fs::Dir::open(root.path()).unwrap();
        let target = crate::anchored_fs::Dir::open(destination.path()).unwrap();
        assert!(capture(&source, Some(&target), &AtomicBool::new(false)).is_err());
        assert_eq!(
            fs::read_to_string(outside.path().join("file")).unwrap(),
            "outside"
        );
        fs::remove_file(destination.path().join("nested")).unwrap();
        fs::create_dir(destination.path().join("nested")).unwrap();
        fs::hard_link(
            outside.path().join("file"),
            destination.path().join("nested/file"),
        )
        .unwrap();
        assert!(capture(&source, Some(&target), &AtomicBool::new(false)).is_err());
        assert_eq!(
            fs::read_to_string(outside.path().join("file")).unwrap(),
            "outside"
        );
        assert_eq!(
            fs::read_to_string(root.path().join("nested/file")).unwrap(),
            "source"
        );
    }
}
