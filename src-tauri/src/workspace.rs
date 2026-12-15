pub mod checkpoint;
pub mod git_ops;
pub mod memory;
pub mod staging;
pub mod worktree;
use crate::error::{AppError, Result};
use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt};
use cap_std::{
    ambient_authority,
    fs::{Dir, OpenOptions},
};
use serde::Serialize;
use std::{
    io::Read,
    path::{Path, PathBuf},
};

pub const MAX_TEXT_BYTES: u64 = 256 * 1024;
const MAX_ENTRIES: usize = 2000;
#[derive(Debug, Serialize)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub kind: &'static str,
}
/// Bounded sample, not a complete sorted snapshot. Counts describe scanned entries only.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirectoryListing {
    pub entries: Vec<Entry>,
    pub truncated: bool,
    pub skipped_entries: usize,
}
#[derive(Debug, Serialize)]
pub struct TextFile {
    pub path: String,
    pub content: String,
    pub bytes: usize,
}

/// A directory capability, never a renderer-supplied ambient root.
/// All symlinks/reparse points are deliberately unavailable in this first slice.
pub struct Workspace {
    dir: Dir,
    // Canonical display path is retained for the Windows ReplaceFileW bridge;
    // the capability handle remains authoritative for all validation/reads.
    pub(crate) root: PathBuf,
}
impl Workspace {
    pub fn open(root: &Path) -> Result<Self> {
        let root = std::fs::canonicalize(root)?;
        Ok(Self {
            dir: Dir::open_ambient_dir(&root, ambient_authority())?,
            root,
        })
    }
    fn checked(&self, path: &str, allow_empty: bool) -> Result<PathBuf> {
        if path.is_empty() {
            return if allow_empty {
                Ok(PathBuf::from("."))
            } else {
                Err(AppError::new("invalid_path"))
            };
        }
        validate_relative_path(path)?;
        let mut relative = PathBuf::new();
        for component in path.split('/') {
            relative.push(component);
            let metadata = self.dir.symlink_metadata(&relative)?;
            if blocked(&metadata) {
                return Err(AppError::new("outside_workspace"));
            }
        }
        Ok(relative)
    }
    /// Probe directory access without requiring every entry to be displayable.
    pub fn probe(&self) -> Result<()> {
        drop(self.dir.read_dir(".")?);
        Ok(())
    }
    pub fn list(&self, path: &str) -> Result<DirectoryListing> {
        let checked = self.checked(path, true)?;
        let mut entries = Vec::new();
        let mut truncated = false;
        let mut skipped_entries = 0;
        for (index, entry) in self.dir.read_dir(checked)?.enumerate() {
            if index >= MAX_ENTRIES {
                truncated = true;
                break;
            }
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                skipped_entries += 1;
                continue;
            };
            let relative = if path.is_empty() {
                name.clone()
            } else {
                format!("{path}/{name}")
            };
            // Do not create ambiguous replacement names or return unreadable paths.
            if validate_relative_path(&relative).is_err() {
                skipped_entries += 1;
                continue;
            }
            let metadata = match self.dir.symlink_metadata(&relative) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    skipped_entries += 1;
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            let kind = if blocked(&metadata) || (!metadata.is_dir() && !metadata.is_file()) {
                "blocked"
            } else if metadata.is_dir() {
                "directory"
            } else {
                "file"
            };
            entries.push(Entry {
                name,
                path: relative,
                kind,
            });
        }
        entries.sort_by(|a, b| {
            (a.kind != "directory")
                .cmp(&(b.kind != "directory"))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(DirectoryListing {
            entries,
            truncated,
            skipped_entries,
        })
    }
    pub fn read(&self, path: &str) -> Result<TextFile> {
        self.read_bounded(path, MAX_TEXT_BYTES)
    }
    pub(crate) fn read_bounded(&self, path: &str, max_bytes: u64) -> Result<TextFile> {
        let checked = self.checked(path, false)?;
        if !self.dir.metadata(&checked)?.is_file() {
            return Err(AppError::new("not_file"));
        }
        let mut options = OpenOptions::new();
        options.read(true).follow(FollowSymlinks::No);
        // Avoid blocking on a file swapped for a FIFO between stat and open.
        #[cfg(unix)]
        {
            use cap_std::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NONBLOCK);
        }
        let file = self.dir.open_with(checked, &options)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(AppError::new("not_file"));
        }
        if metadata.len() > max_bytes {
            return Err(AppError::new("too_large"));
        }
        let mut bytes = Vec::new();
        file.take(max_bytes + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > max_bytes {
            return Err(AppError::new("too_large"));
        }
        if bytes
            .iter()
            .any(|b| *b < 32 && !matches!(*b, b'\t' | b'\n' | b'\r'))
        {
            return Err(AppError::new("binary_file"));
        }
        let size = bytes.len();
        let content = String::from_utf8(bytes).map_err(|_| AppError::new("binary_file"))?;
        Ok(TextFile {
            path: path.into(),
            content,
            bytes: size,
        })
    }
}
/// Validate the displayable relative path before asking for user approval.
/// This does not inspect the filesystem or replace checks at open time.
pub(crate) fn validate_relative_path(path: &str) -> Result<()> {
    if path.len() > 4096
        || path.contains(['\\', ':', '\0'])
        || path.chars().any(char::is_control)
        || path.split('/').any(|s| {
            s.is_empty() || s == "." || s == ".." || s.ends_with(['.', ' ']) || reserved_name(s)
        })
    {
        return Err(AppError::new("invalid_path"));
    }
    Ok(())
}
fn blocked(metadata: &cap_std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use cap_std::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    metadata.file_type().is_symlink()
}

// Deny DOS device names on every platform for consistent IPC behavior.
fn reserved_name(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ((base.starts_with("COM") || base.starts_with("LPT"))
        && base.len() == 4
        && matches!(base.as_bytes()[3], b'1'..=b'9'))
}
