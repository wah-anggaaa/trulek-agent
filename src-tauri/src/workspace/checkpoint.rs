//! Shadow-git checkpoints: byte-exact snapshots of a project root for rollback.
//!
//! The shadow repository lives in the app-data area keyed by the canonical project
//! root — never inside the project — so snapshots survive application restarts and
//! never touch the user's own repository or history. The feature requires the
//! project folder to be a Git repository and a trusted `git` binary ("fitur butuh
//! git"). All invocations reuse the confined read-only runner from `changes`.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::changes::{git_with, locate_git};
use crate::error::{AppError, Result};

pub const GIT_REQUIRED: &str = "git_required";

const MAX_LABEL_CHARS: usize = 200;
const MAIN_REF: &str = "refs/heads/main";
const AUTHOR_NAME: &str = "trulek-checkpoint";
const AUTHOR_EMAIL: &str = "checkpoint@trulek.local";

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotInfo {
    pub id: String,
    pub label: String,
    pub time_ms: i64,
}

#[derive(Clone)]
pub struct CheckpointStore {
    root: PathBuf,
}

impl CheckpointStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The feature is enabled only for real project folders that are Git
    /// repositories on a machine that has `git`. Anything else reports the
    /// stable `git_required` error so the UI can explain "fitur butuh git".
    pub fn ensure_git(project_root: &Path) -> Result<()> {
        Self::executable(project_root).map(|_| ())
    }

    pub fn snapshot(&self, project_root: &Path, label: &str) -> Result<SnapshotInfo> {
        let label = validate_label(label)?;
        let executable = Self::executable(project_root)?;
        let shadow = self.shadow_dir(project_root)?;
        self.ensure_shadow(&executable, &shadow)?;
        let shadow_str = path_arg(&shadow)?;
        let work_str = path_arg(project_root)?;
        let overrides = overrides();
        git_with(
            &executable,
            project_root,
            &[
                "--git-dir",
                shadow_str,
                "--work-tree",
                work_str,
                "add",
                "-A",
                "--",
                ".",
                ":(exclude).git",
                ":(exclude).git/**",
            ],
            &overrides,
        )?;
        let tree = git_with(
            &executable,
            project_root,
            &[
                "--git-dir",
                shadow_str,
                "--work-tree",
                work_str,
                "write-tree",
            ],
            &overrides,
        )?;
        let tree = tree.trim().to_owned();
        let parent = self.current_head(&executable, &shadow)?;
        let mut commit_args: Vec<&str> = vec!["--git-dir", shadow_str, "commit-tree"];
        commit_args.push(tree.as_str());
        if let Some(parent) = &parent {
            commit_args.push("-p");
            commit_args.push(parent.as_str());
        }
        commit_args.push("-m");
        commit_args.push(label.as_str());
        let commit = git_with(&executable, project_root, &commit_args, &overrides)?;
        let commit = commit.trim().to_owned();
        git_with(
            &executable,
            project_root,
            &[
                "--git-dir",
                shadow_str,
                "update-ref",
                MAIN_REF,
                commit.as_str(),
            ],
            &overrides,
        )?;
        Ok(SnapshotInfo {
            id: commit,
            label,
            time_ms: now_ms()?,
        })
    }

    /// Newest first. Labels and timestamps come from the shadow commits.
    pub fn list(&self, project_root: &Path) -> Result<Vec<SnapshotInfo>> {
        let executable = Self::executable(project_root)?;
        let shadow = self.shadow_dir(project_root)?;
        if !shadow.join("HEAD").exists() {
            return Ok(Vec::new());
        }
        if self.current_head(&executable, &shadow)?.is_none() {
            return Ok(Vec::new());
        }
        let shadow_str = path_arg(&shadow)?;
        let log = git_with(
            &executable,
            project_root,
            &[
                "--git-dir",
                shadow_str,
                "log",
                "--format=%H%x09%ct%x09%s",
                MAIN_REF,
            ],
            &overrides(),
        )?;
        parse_log(&log)
    }

    /// Restores every file recorded in the snapshot to its exact snapshot bytes,
    /// including recreating files deleted since. Files created after the snapshot
    /// are left in place. Returns the restored relative paths.
    pub fn restore(&self, project_root: &Path, snapshot_id: &str) -> Result<Vec<String>> {
        let snapshot_id = validate_id(snapshot_id)?;
        let executable = Self::executable(project_root)?;
        let shadow = self.shadow_dir(project_root)?;
        self.ensure_shadow(&executable, &shadow)?;
        let shadow_str = path_arg(&shadow)?;
        let verify_id = format!("{snapshot_id}^{{commit}}");
        let commit = git_with(
            &executable,
            project_root,
            &[
                "--git-dir",
                shadow_str,
                "rev-parse",
                "--verify",
                verify_id.as_str(),
            ],
            &[],
        );
        let commit = match commit {
            Ok(commit) => commit.trim().to_owned(),
            Err(error) if error.code == "invalid_state" => {
                return Err(AppError::new("not_found"));
            }
            Err(error) => return Err(error),
        };
        let work_str = path_arg(project_root)?;
        let overrides = overrides();
        git_with(
            &executable,
            project_root,
            &[
                "--git-dir",
                shadow_str,
                "--work-tree",
                work_str,
                "checkout",
                commit.as_str(),
                "--",
                ".",
                ":(exclude).git",
                ":(exclude).git/**",
            ],
            &overrides,
        )?;
        let manifest = git_with(
            &executable,
            project_root,
            &[
                "--git-dir",
                shadow_str,
                "ls-tree",
                "-r",
                "-z",
                "--name-only",
                commit.as_str(),
            ],
            &overrides,
        )?;
        let mut paths = Vec::new();
        for entry in manifest.split('\0') {
            if !entry.is_empty() {
                paths.push(entry.to_owned());
            }
        }
        Ok(paths)
    }

    fn executable(project_root: &Path) -> Result<PathBuf> {
        if !project_root.is_dir() {
            return Err(AppError::new("not_found"));
        }
        if !project_root.join(".git").exists() {
            return Err(AppError::new(GIT_REQUIRED));
        }
        let path = std::env::var_os("PATH").unwrap_or_default();
        locate_git(project_root, std::env::split_paths(&path))
            .map_err(|_| AppError::new(GIT_REQUIRED))
    }

    fn shadow_dir(&self, project_root: &Path) -> Result<PathBuf> {
        let canonical = project_root.canonicalize();
        let canonical = canonical.unwrap_or_else(|_| project_root.to_path_buf());
        let mut hasher = Sha256::new();
        hasher.update(canonical.to_string_lossy().as_bytes());
        let digest = hasher.finalize();
        let key: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(self.root.join(format!("{key}.git")))
    }

    fn ensure_shadow(&self, executable: &Path, shadow: &Path) -> Result<()> {
        if shadow.join("HEAD").exists() {
            return Ok(());
        }
        std::fs::create_dir_all(self.root.as_path())?;
        let parent = shadow.parent().ok_or_else(|| AppError::new("not_found"))?;
        std::fs::create_dir_all(parent)?;
        let shadow_str = path_arg(shadow)?;
        git_with(
            executable,
            self.root.as_path(),
            &["init", "--bare", "--quiet", shadow_str],
            &overrides(),
        )?;
        for (key, value) in [("user.name", AUTHOR_NAME), ("user.email", AUTHOR_EMAIL)] {
            git_with(
                executable,
                self.root.as_path(),
                &["--git-dir", shadow_str, "config", key, value],
                &[],
            )?;
        }
        let info = shadow.join("info");
        std::fs::create_dir_all(&info)?;
        std::fs::write(info.join("exclude"), ".git\n.git/\n")?;
        Ok(())
    }

    fn current_head(&self, executable: &Path, shadow: &Path) -> Result<Option<String>> {
        let shadow_str = path_arg(shadow)?;
        let head = git_with(
            executable,
            self.root.as_path(),
            &["--git-dir", shadow_str, "rev-parse", MAIN_REF],
            &[],
        );
        match head {
            Ok(head) if !head.trim().is_empty() => Ok(Some(head.trim().to_owned())),
            Ok(_) => Ok(None),
            Err(error) if error.code == "invalid_state" => Ok(None),
            Err(error) => Err(error),
        }
    }
}

fn overrides() -> Vec<String> {
    vec![
        "-c".to_owned(),
        "core.autocrlf=false".to_owned(),
        "-c".to_owned(),
        "core.safecrlf=false".to_owned(),
        "-c".to_owned(),
        "core.fileMode=false".to_owned(),
    ]
}

fn parse_log(text: &str) -> Result<Vec<SnapshotInfo>> {
    let mut snapshots = Vec::new();
    for line in text.lines() {
        let mut parts = line.splitn(3, '\t');
        let (Some(id), Some(secs), Some(label)) = (parts.next(), parts.next(), parts.next()) else {
            return Err(AppError::new("io"));
        };
        let secs: i64 = secs.parse().map_err(|_| AppError::new("io"))?;
        snapshots.push(SnapshotInfo {
            id: id.to_owned(),
            label: label.to_owned(),
            time_ms: secs * 1000,
        });
    }
    Ok(snapshots)
}

fn now_ms() -> Result<i64> {
    let now = std::time::SystemTime::now();
    let since_epoch = now.duration_since(std::time::UNIX_EPOCH);
    let since_epoch = since_epoch.map_err(|_| AppError::new("io"))?;
    i64::try_from(since_epoch.as_millis()).map_err(|_| AppError::new("io"))
}

fn validate_label(label: &str) -> Result<String> {
    let label = label.trim();
    if label.is_empty() || label.chars().count() > MAX_LABEL_CHARS {
        return Err(AppError::new("invalid_request"));
    }
    if label.chars().any(char::is_control) {
        return Err(AppError::new("invalid_request"));
    }
    Ok(label.to_owned())
}

fn validate_id(snapshot_id: &str) -> Result<String> {
    let valid = snapshot_id.len() >= 7
        && snapshot_id.len() <= 64
        && snapshot_id.bytes().all(|byte| byte.is_ascii_hexdigit());
    if !valid {
        return Err(AppError::new("invalid_request"));
    }
    Ok(snapshot_id.to_owned())
}

fn path_arg(path: &Path) -> Result<&str> {
    path.to_str()
        .ok_or_else(|| AppError::new("invalid_request"))
}

/// Snapshot label for an applied change: "Apply <path>" with control
/// characters stripped and the length capped to the label budget.
pub fn apply_label(path: &str) -> String {
    let cleaned: String = path
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let label = format!("Apply {cleaned}");
    let label = label.trim();
    label.chars().take(MAX_LABEL_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init_project(temp: &tempfile::TempDir) -> PathBuf {
        let root = temp.path().join("project");
        std::fs::create_dir_all(&root).expect("project dir");
        let mut command = std::process::Command::new("git");
        command.args(["init", "--quiet"]);
        command.current_dir(&root);
        let out = command.output().expect("git init");
        assert!(out.status.success(), "git init must succeed");
        root
    }

    fn write(root: &Path, name: &str, bytes: &[u8]) {
        let path = root.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("parent");
        }
        std::fs::write(path, bytes).expect("write");
    }

    fn binary_bytes() -> Vec<u8> {
        (0u8..=255).cycle().take(1024).collect()
    }

    #[test]
    fn restore_returns_exact_bytes_after_edits_and_deletions() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = init_project(&temp);
        let store = CheckpointStore::new(temp.path().join("checkpoints"));
        let original_a = "héllo\nworld\n".as_bytes();
        let original_b = binary_bytes();
        write(&root, "a.txt", original_a);
        write(&root, "nested/b.bin", &original_b);
        write(&root, "keep.txt", b"keep\n");
        let first = store.snapshot(&root, "initial").expect("snapshot");

        write(&root, "a.txt", b"changed\n");
        std::fs::remove_file(root.join("nested/b.bin")).expect("remove");
        write(&root, "new.txt", b"added later\n");
        let second = store.snapshot(&root, "second").expect("snapshot");
        assert_ne!(first.id, second.id);

        let restored = store.restore(&root, &first.id).expect("restore");
        let read_a = std::fs::read(root.join("a.txt")).expect("a");
        assert_eq!(read_a, original_a);
        let read_b = std::fs::read(root.join("nested/b.bin")).expect("b");
        assert_eq!(read_b, original_b, "binary content must be byte-per-byte");
        let read_keep = std::fs::read(root.join("keep.txt")).expect("keep");
        assert_eq!(read_keep, b"keep\n");
        assert!(
            restored.contains(&"nested/b.bin".to_owned()),
            "manifest lists restored files: {restored:?}"
        );
        let has_git = restored
            .iter()
            .any(|path| path == ".git" || path.starts_with(".git/"));
        assert!(!has_git, "shadow metadata never recorded: {restored:?}");
    }

    #[test]
    fn snapshots_persist_across_store_instances() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = init_project(&temp);
        let checkpoints = temp.path().join("checkpoints");
        write(&root, "data.txt", b"v1\n");
        let first = {
            let store = CheckpointStore::new(&checkpoints);
            store.snapshot(&root, "before restart").expect("snapshot")
        };
        let store = CheckpointStore::new(&checkpoints);
        let listed = store.list(&root).expect("list");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, first.id);
        assert_eq!(listed[0].label, "before restart");
        write(&root, "data.txt", b"v2\n");
        store.restore(&root, &first.id).expect("restore");
        let read = std::fs::read(root.join("data.txt")).expect("data");
        assert_eq!(read, b"v1\n");
    }

    #[test]
    fn non_git_project_reports_git_required() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path().join("plain");
        std::fs::create_dir_all(&root).expect("plain dir");
        write(&root, "file.txt", b"x\n");
        let store = CheckpointStore::new(temp.path().join("checkpoints"));
        let snapshot_err = store.snapshot(&root, "label").expect_err("snapshot");
        assert_eq!(snapshot_err.code, GIT_REQUIRED);
        let list_err = store.list(&root).expect_err("list");
        assert_eq!(list_err.code, GIT_REQUIRED);
        let restore_err = store.restore(&root, "abcdef1").expect_err("restore");
        assert_eq!(restore_err.code, GIT_REQUIRED);
    }

    #[test]
    fn unknown_or_malformed_snapshot_is_rejected() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = init_project(&temp);
        let store = CheckpointStore::new(temp.path().join("checkpoints"));
        write(&root, "a.txt", b"a\n");
        store.snapshot(&root, "initial").expect("snapshot");
        let malformed = store.restore(&root, "not-hex!!").expect_err("malformed");
        assert_eq!(malformed.code, "invalid_request");
        let unknown = store
            .restore(&root, "deadbeefdeadbeef")
            .expect_err("unknown");
        assert_eq!(unknown.code, "not_found");
    }

    #[test]
    fn list_is_newest_first_with_labels_and_time() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = init_project(&temp);
        let store = CheckpointStore::new(temp.path().join("checkpoints"));
        write(&root, "a.txt", b"1\n");
        let first = store.snapshot(&root, "first step").expect("first");
        write(&root, "a.txt", b"2\n");
        let second = store.snapshot(&root, "second step").expect("second");
        let listed = store.list(&root).expect("list");
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, second.id);
        assert_eq!(listed[0].label, "second step");
        assert_eq!(listed[1].id, first.id);
        assert_eq!(listed[1].label, "first step");
        assert!(listed[0].time_ms >= listed[1].time_ms);
    }

    #[test]
    fn labels_are_validated() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = init_project(&temp);
        let store = CheckpointStore::new(temp.path().join("checkpoints"));
        write(&root, "a.txt", b"a\n");
        let long = "x".repeat(201);
        for label in ["", "   ", "two\nlines", long.as_str()] {
            let err = store.snapshot(&root, label).expect_err("invalid label");
            assert_eq!(err.code, "invalid_request");
        }
    }

    #[test]
    fn restore_only_touches_snapshot_files() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = init_project(&temp);
        let store = CheckpointStore::new(temp.path().join("checkpoints"));
        write(&root, "tracked.txt", b"old\n");
        let first = store.snapshot(&root, "initial").expect("snapshot");
        write(&root, "tracked.txt", b"new\n");
        write(&root, "added.txt", b"mine\n");
        store.restore(&root, &first.id).expect("restore");
        let read_tracked = std::fs::read(root.join("tracked.txt")).expect("t");
        assert_eq!(read_tracked, b"old\n");
        let read_added = std::fs::read(root.join("added.txt")).expect("a");
        assert_eq!(read_added, b"mine\n");
    }
}

#[cfg(test)]
mod label_tests {
    use super::*;

    #[test]
    fn apply_label_strips_control_chars_and_caps_length() {
        assert_eq!(apply_label("notes.txt"), "Apply notes.txt");
        assert_eq!(apply_label("a\nb\tc"), "Apply a b c");
        let long = "x".repeat(400);
        let label = apply_label(&long);
        assert!(label.chars().count() <= MAX_LABEL_CHARS);
        assert!(label.starts_with("Apply "));
    }

    #[test]
    fn snapshot_info_serializes_camel_case() {
        let info = SnapshotInfo {
            id: "abc1234".to_owned(),
            label: "Apply x".to_owned(),
            time_ms: 7,
        };
        let json = serde_json::to_string(&info).expect("json");
        assert_eq!(json, r#"{"id":"abc1234","label":"Apply x","timeMs":7}"#);
    }
}
