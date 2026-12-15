//! Git worktrees: isolated checkouts of a project so parallel sessions never
//! share a working tree.
//!
//! Managed worktrees live in the app-data area keyed by the canonical project
//! root — never inside the project — so linked checkouts never dirty its status
//! and survive restarts. Commands resolve every path here; the renderer only
//! ever supplies a validated worktree name.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{AppError, Result};
use crate::workspace::git_ops::{local, locate_project_git, valid_branch_name};

pub const GIT_REQUIRED: &str = "git_required";
pub const GIT_FAILED: &str = "git_failed";

const BRANCH_PREFIX: &str = "trulek/";
const MAX_NAME_CHARS: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeInfo {
    pub name: String,
    pub path: String,
    pub branch: String,
    pub head: String,
}

/// Worktree names become directory names and branch suffixes: a conservative
/// slug, plus the ref-format subset through `valid_branch_name`.
pub fn valid_worktree_name(name: &str) -> bool {
    if name.is_empty() || name.len() > MAX_NAME_CHARS {
        return false;
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return false;
    }
    if name.ends_with('.') || name.contains("..") {
        return false;
    }
    valid_branch_name(&format!("{BRANCH_PREFIX}{name}"))
}

fn validate_name(name: &str) -> Result<&str> {
    if valid_worktree_name(name) {
        Ok(name)
    } else {
        Err(AppError::new("invalid_request"))
    }
}

fn path_arg(path: &Path) -> Result<&str> {
    path.to_str()
        .ok_or_else(|| AppError::new("unsupported_name"))
}

/// Trusted `git` inside the project's own repository, nothing else.
fn trusted_git(project_root: &Path) -> Result<PathBuf> {
    locate_project_git(project_root).map_err(|error| {
        if error.code == "outside_workspace" {
            error
        } else {
            AppError::new(GIT_REQUIRED)
        }
    })
}

#[derive(Clone)]
pub struct WorktreeStore {
    root: PathBuf,
}

impl WorktreeStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Managed base directory for one project: app-data/worktrees/<key>/.
    fn project_dir(&self, project_root: &Path) -> Result<PathBuf> {
        let canonical = project_root.canonicalize();
        let canonical = canonical.unwrap_or_else(|_| project_root.to_path_buf());
        let mut hasher = Sha256::new();
        hasher.update(canonical.to_string_lossy().as_bytes());
        let digest = hasher.finalize();
        let key: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(self.root.join(key))
    }

    /// The renderer never submits paths: only the confined name resolves here.
    pub fn path_for(&self, project_root: &Path, name: &str) -> Result<PathBuf> {
        Ok(self.project_dir(project_root)?.join(validate_name(name)?))
    }

    /// Creates a linked checkout on branch `trulek/<name>`, reusing that branch
    /// (with its history) when a previous worktree already made it.
    pub fn add(&self, project_root: &Path, name: &str) -> Result<WorktreeInfo> {
        let name = validate_name(name)?;
        let executable = trusted_git(project_root)?;
        let base = self.project_dir(project_root)?;
        std::fs::create_dir_all(&base)?;
        let dest = base.join(name);
        if dest.exists() {
            return Err(AppError::new("invalid_state"));
        }
        let branch = format!("{BRANCH_PREFIX}{name}");
        let dest_str = path_arg(&dest)?;
        let listed = local(&executable, project_root, &["branch", "--list", &branch])?;
        if listed.trim().is_empty() {
            local(
                &executable,
                project_root,
                &["worktree", "add", "-b", &branch, dest_str],
            )?;
        } else {
            local(
                &executable,
                project_root,
                &["worktree", "add", dest_str, &branch],
            )?;
        }
        self.list(project_root)?
            .into_iter()
            .find(|info| info.name == name)
            .ok_or_else(|| AppError::new(GIT_FAILED))
    }

    /// Only worktrees managed for this project are listed; the main checkout
    /// and any foreign linked worktrees stay out of the renderer's reach.
    pub fn list(&self, project_root: &Path) -> Result<Vec<WorktreeInfo>> {
        let executable = trusted_git(project_root)?;
        let base = self.project_dir(project_root)?;
        let raw = local(
            &executable,
            project_root,
            &["worktree", "list", "--porcelain"],
        )?;
        // Windows may hand back 8.3 short names where git prints the long form
        // (or the reverse), so membership is decided on canonical paths.
        let base_cmp = base.canonicalize().unwrap_or_else(|_| base.clone());
        let mut infos = Vec::new();
        for block in raw.split("\n\n") {
            let mut path: Option<String> = None;
            let mut head: Option<String> = None;
            let mut branch: Option<String> = None;
            for line in block.lines() {
                if let Some(value) = line.strip_prefix("worktree ") {
                    path = Some(value.to_string());
                } else if let Some(value) = line.strip_prefix("HEAD ") {
                    head = Some(value.to_string());
                } else if let Some(value) = line.strip_prefix("branch ") {
                    branch = Some(
                        value
                            .strip_prefix("refs/heads/")
                            .unwrap_or(value)
                            .to_string(),
                    );
                }
            }
            let (Some(path), Some(head), Some(branch)) = (path, head, branch) else {
                continue;
            };
            let parsed = PathBuf::from(&path);
            let normalized = parsed.canonicalize().unwrap_or_else(|_| parsed.clone());
            if normalized.parent() != Some(base_cmp.as_path()) {
                continue;
            }
            let Some(name) = parsed.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !valid_worktree_name(name) {
                continue;
            }
            infos.push(WorktreeInfo {
                name: name.to_string(),
                path,
                branch,
                head,
            });
        }
        infos.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(infos)
    }

    /// Removes the linked checkout but keeps its branch, so re-adding the same
    /// name later restores the same history. Dirty worktrees are never forced.
    pub fn remove(&self, project_root: &Path, name: &str) -> Result<()> {
        let dest = self.path_for(project_root, name)?;
        if !dest.exists() {
            return Err(AppError::new("not_found"));
        }
        let executable = trusted_git(project_root)?;
        local(
            &executable,
            project_root,
            &["worktree", "remove", path_arg(&dest)?],
        )?;
        local(&executable, project_root, &["worktree", "prune"])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    fn init_repo(temp: &tempfile::TempDir) -> PathBuf {
        for args in [
            vec!["init"],
            vec!["config", "user.name", "Trulek Test"],
            vec!["config", "user.email", "test@trulek.local"],
            vec!["config", "commit.gpgsign", "false"],
        ] {
            let status = Command::new("git")
                .args(args)
                .current_dir(temp.path())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .expect("git runs in tests");
            assert!(status.success());
        }
        std::fs::write(temp.path().join("notes.txt"), "isi awal").expect("write");
        for args in [vec!["add", "-A"], vec!["commit", "-m", "awal"]] {
            let status = Command::new("git")
                .args(args)
                .current_dir(temp.path())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .expect("git runs in tests");
            assert!(status.success());
        }
        temp.path().to_path_buf()
    }

    fn porcelain(root: &Path) -> String {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let executable = crate::changes::locate_git(root, std::env::split_paths(&path))
            .expect("git runs in tests");
        crate::changes::git_with(&executable, root, &["status", "--porcelain"], &[])
            .expect("status runs")
    }

    #[test]
    fn worktree_names_are_conservative_slugs() {
        assert!(valid_worktree_name("review-2"));
        assert!(valid_worktree_name("sesi.2"));
        assert!(!valid_worktree_name(""));
        assert!(!valid_worktree_name("dua kata"));
        assert!(!valid_worktree_name("../escape"));
        assert!(!valid_worktree_name(".hidden"));
        assert!(!valid_worktree_name("trailing."));
        assert!(!valid_worktree_name(&"x".repeat(MAX_NAME_CHARS + 1)));
    }

    #[test]
    fn adds_a_worktree_with_its_own_isolated_git_status() {
        let temp = tempfile::tempdir().expect("tempdir");
        let project = tempfile::tempdir().expect("tempdir");
        let root = init_repo(&project);
        let store = WorktreeStore::new(temp.path().join("worktrees"));
        let info = store.add(&root, "review").expect("add");
        assert_eq!(info.name, "review");
        assert_eq!(info.branch, "trulek/review");
        assert_eq!(info.head.len(), 40);
        let dest = PathBuf::from(&info.path);
        assert!(dest.join("notes.txt").exists());
        std::fs::write(dest.join("baru.txt"), "isi").expect("write");
        assert!(!porcelain(&dest).trim().is_empty());
        assert_eq!(porcelain(&root), "");
    }

    #[test]
    fn lists_only_managed_worktrees() {
        let temp = tempfile::tempdir().expect("tempdir");
        let project = tempfile::tempdir().expect("tempdir");
        let root = init_repo(&project);
        let store = WorktreeStore::new(temp.path().join("worktrees"));
        assert!(store.list(&root).expect("list").is_empty());
        store.add(&root, "satu").expect("add");
        store.add(&root, "dua").expect("add");
        let names: Vec<String> = store
            .list(&root)
            .expect("list")
            .into_iter()
            .map(|info| info.name)
            .collect();
        assert_eq!(names, vec!["dua".to_string(), "satu".to_string()]);
    }

    #[test]
    fn rejects_bad_names_and_duplicates() {
        let temp = tempfile::tempdir().expect("tempdir");
        let project = tempfile::tempdir().expect("tempdir");
        let root = init_repo(&project);
        let store = WorktreeStore::new(temp.path().join("worktrees"));
        assert_eq!(
            store.add(&root, "bad name").unwrap_err().code,
            "invalid_request"
        );
        assert_eq!(store.add(&root, "..").unwrap_err().code, "invalid_request");
        store.add(&root, "sama").expect("add");
        assert_eq!(store.add(&root, "sama").unwrap_err().code, "invalid_state");
    }

    #[test]
    fn removes_the_worktree_but_keeps_its_branch_history() {
        let temp = tempfile::tempdir().expect("tempdir");
        let project = tempfile::tempdir().expect("tempdir");
        let root = init_repo(&project);
        let store = WorktreeStore::new(temp.path().join("worktrees"));
        let info = store.add(&root, "kembali").expect("add");
        let dest = PathBuf::from(&info.path);
        std::fs::write(dest.join("kerja.txt"), "isi").expect("write");
        let status = Command::new("git")
            .args(["add", "-A"])
            .current_dir(&dest)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("git runs in tests");
        assert!(status.success());
        let status = Command::new("git")
            .args(["commit", "-m", "kerja di worktree"])
            .current_dir(&dest)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("git runs in tests");
        assert!(status.success());
        store.remove(&root, "kembali").expect("remove");
        assert!(!dest.exists());
        assert!(store.list(&root).expect("list").is_empty());
        let back = store.add(&root, "kembali").expect("re-add");
        assert!(PathBuf::from(&back.path).join("kerja.txt").exists());
    }
}
