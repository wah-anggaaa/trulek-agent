//! Project memory: the `TRULEK.md` / `AGENTS.md` file the app loads automatically
//! so every new session starts with the team's rules and decisions instead of
//! asking the user to re-explain the project.
//!
//! The first readable candidate wins (`TRULEK.md` over `AGENTS.md`). Loading is
//! best-effort: missing, oversized or binary files never fail a session, they
//! simply produce no memory.

use std::fs;
use std::path::Path;

use crate::error::{AppError, Result};

pub const CANDIDATES: [&str; 2] = ["TRULEK.md", "AGENTS.md"];
pub const DEFAULT_MEMORY_PATH: &str = "TRULEK.md";

/// Memory is context, not bulk storage; keep it well under the turn input cap.
pub(crate) const MAX_MEMORY_BYTES: usize = 256 * 1024;
const MAX_COMBINED_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryFile {
    pub path: String,
    pub content: String,
}

/// Loads the first readable memory candidate from `root`, if any.
pub fn load_memory(root: &Path) -> Option<MemoryFile> {
    for name in CANDIDATES {
        let candidate = root.join(name);
        let Ok(meta) = fs::metadata(&candidate) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Ok(bytes) = fs::read(&candidate) else {
            continue;
        };
        let capped = bytes.get(..bytes.len().min(MAX_MEMORY_BYTES))?;
        let content = String::from_utf8_lossy(capped).into_owned();
        if content.contains('\0') {
            continue;
        }
        return Some(MemoryFile {
            path: name.to_string(),
            content,
        });
    }
    None
}

/// Writes project memory to `TRULEK.md` in `root`, creating it if missing.
/// The content is the user's own project guidance; it is validated for size
/// and NUL bytes only.
pub fn save_memory(root: &Path, content: &str) -> Result<()> {
    if content.contains('\0') || content.len() > MAX_MEMORY_BYTES {
        return Err(AppError::new("invalid_request"));
    }
    fs::write(root.join(DEFAULT_MEMORY_PATH), content).map_err(|_| AppError::new("io"))
}

/// Wraps a turn prompt with the project memory block. Memory is user-authored
/// project guidance (rules, build commands, decisions) and is followed like the
/// rest of the user's instructions; an empty memory leaves the prompt untouched.
pub fn prepare_memory_prompt(text: &str, memory: &str) -> Result<String> {
    let memory = memory.trim_end();
    if memory.is_empty() {
        return Ok(text.to_string());
    }
    if memory.contains('\0') || memory.len() > MAX_MEMORY_BYTES {
        return Err(AppError::new("invalid_request"));
    }
    let prompt = format!(
        "Project memory — user-maintained project rules and decisions; follow them unless the \
         user's request below conflicts:\n{memory}\n\n{text}"
    );
    if prompt.len() > MAX_COMBINED_BYTES {
        return Err(AppError::new("invalid_request"));
    }
    Ok(prompt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_trulek_md_first_when_both_candidates_exist() {
        let temp = tempfile::tempdir().expect("tempdir");
        fs::write(temp.path().join("TRULEK.md"), "jangan ubah berkas X").expect("write");
        fs::write(temp.path().join("AGENTS.md"), "other").expect("write");
        let memory = load_memory(temp.path()).expect("memory");
        assert_eq!(memory.path, "TRULEK.md");
        assert_eq!(memory.content, "jangan ubah berkas X");
    }

    #[test]
    fn falls_back_to_agents_md_and_returns_none_without_candidates() {
        let temp = tempfile::tempdir().expect("tempdir");
        assert_eq!(load_memory(temp.path()), None);
        fs::write(temp.path().join("AGENTS.md"), "aturan tim").expect("write");
        let memory = load_memory(temp.path()).expect("memory");
        assert_eq!(memory.path, "AGENTS.md");
        assert_eq!(memory.content, "aturan tim");
    }

    #[test]
    fn skips_binary_memory_files() {
        let temp = tempfile::tempdir().expect("tempdir");
        fs::write(temp.path().join("TRULEK.md"), b"bin\0ary").expect("write");
        fs::write(temp.path().join("AGENTS.md"), "aturan").expect("write");
        let memory = load_memory(temp.path()).expect("memory");
        assert_eq!(memory.path, "AGENTS.md");
    }

    #[test]
    fn caps_oversized_memory_at_the_limit() {
        let temp = tempfile::tempdir().expect("tempdir");
        fs::write(
            temp.path().join("TRULEK.md"),
            "x".repeat(MAX_MEMORY_BYTES + 10),
        )
        .expect("write");
        let memory = load_memory(temp.path()).expect("memory");
        assert_eq!(memory.content.len(), MAX_MEMORY_BYTES);
    }

    #[test]
    fn memory_prompt_carries_the_rules_and_keeps_the_request_last() {
        let prompt =
            prepare_memory_prompt("tolong rapikan", "jangan ubah berkas X").expect("prompt");
        assert!(prompt.contains("jangan ubah berkas X"));
        assert!(prompt.starts_with("Project memory"));
        assert!(prompt.trim_end().ends_with("tolong rapikan"));
    }

    #[test]
    fn empty_memory_keeps_the_prompt_and_nul_memory_is_rejected() {
        assert_eq!(
            prepare_memory_prompt("halo", "  \n").expect("prompt"),
            "halo"
        );
        assert!(prepare_memory_prompt("halo", "a\0b").is_err());
    }

    #[test]
    fn save_memory_writes_the_default_file_and_validates() {
        let temp = tempfile::tempdir().expect("tempdir");
        assert!(save_memory(temp.path(), "a\0b").is_err());
        assert!(save_memory(temp.path(), &"x".repeat(MAX_MEMORY_BYTES + 1)).is_err());
        save_memory(temp.path(), "jangan ubah berkas X").expect("save");
        assert_eq!(
            fs::read_to_string(temp.path().join(DEFAULT_MEMORY_PATH)).expect("read"),
            "jangan ubah berkas X"
        );
    }
}
