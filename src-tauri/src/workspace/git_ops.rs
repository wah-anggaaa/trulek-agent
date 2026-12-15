//! Project Git actions behind the Perubahan panel: branch, commit, push and
//! "Buka PR". Local operations reuse the confined no-network runner from
//! `changes`; push and the GitHub CLI call get their own network-capable
//! runner because the review loop must reach the remote. Merging is never
//! performed here — that stays an explicit, separate user decision.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::changes::{git_with, git_with_timeout, locate_git};
use crate::error::{AppError, Result};

pub const GIT_FAILED: &str = "git_failed";
pub const GH_REQUIRED: &str = "gh_required";

const MAX_BRANCH_CHARS: usize = 200;
const MAX_MESSAGE_BYTES: usize = 4096;
const NETWORK_TIMEOUT_SECS: u64 = 60;

/// Conservative `git check-ref-format --branch` subset: reject anything that
/// could be ambiguous or hostile before it reaches the command line.
pub fn valid_branch_name(name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() || name.len() > MAX_BRANCH_CHARS {
        return false;
    }
    if name.starts_with('-') || name.starts_with('.') || name.starts_with('/') {
        return false;
    }
    if name.ends_with('/') || name.ends_with('.') || name.ends_with(".lock") {
        return false;
    }
    if name == "@" || name.contains("@{") {
        return false;
    }
    if name.contains("..") || name.contains("//") {
        return false;
    }
    !name
        .chars()
        .any(|c| c.is_control() || matches!(c, ' ' | '~' | '^' | ':' | '?' | '*' | '[' | '\\'))
}

pub fn valid_commit_message(message: &str) -> bool {
    let message = message.trim();
    !message.is_empty() && message.len() <= MAX_MESSAGE_BYTES && !message.contains('\0')
}

/// `gh pr create` arguments. The head branch is inferred by gh from the
/// checked-out branch and its remote tracking configuration.
pub fn pr_args(title: &str, body: &str, base: &str) -> Vec<String> {
    let mut args = vec![
        "pr".into(),
        "create".into(),
        "--title".into(),
        title.into(),
        "--body".into(),
        body.into(),
    ];
    if !base.trim().is_empty() {
        args.push("--base".into());
        args.push(base.trim().into());
    }
    args
}

pub(crate) fn locate_project_git(root: &Path) -> Result<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let executable = locate_git(root, std::env::split_paths(&path))?;
    // Never operate on a parent repository or a repo outside the project root.
    let top = git_with(&executable, root, &["rev-parse", "--show-toplevel"], &[])?;
    if Path::new(top.trim()).canonicalize()? != root.canonicalize()? {
        return Err(AppError::new("outside_workspace"));
    }
    Ok(executable)
}

pub(crate) fn local(executable: &Path, root: &Path, args: &[&str]) -> Result<String> {
    let result = git_with_timeout(executable, root, args, &[], NETWORK_TIMEOUT_SECS);
    result.map_err(|error| {
        if matches!(error.code, "invalid_state" | "unsupported_name") {
            AppError::new(GIT_FAILED)
        } else {
            error
        }
    })
}

/// Creates `name` from the current HEAD without touching the worktree.
pub fn create_branch(root: &Path, name: &str) -> Result<()> {
    if !valid_branch_name(name) {
        return Err(AppError::new("invalid_request"));
    }
    let executable = locate_project_git(root)?;
    local(
        &executable,
        root,
        &["check-ref-format", "--branch", name.trim()],
    )?;
    local(&executable, root, &["checkout", "-b", name.trim()])?;
    Ok(())
}

/// Stages everything and commits with the user's own Git identity.
/// Returns the new commit sha.
pub fn commit(root: &Path, message: &str) -> Result<String> {
    if !valid_commit_message(message) {
        return Err(AppError::new("invalid_request"));
    }
    let executable = locate_project_git(root)?;
    local(&executable, root, &["add", "-A"])?;
    local(&executable, root, &["commit", "-m", message.trim()])?;
    let sha = local(&executable, root, &["rev-parse", "HEAD"])?;
    Ok(sha.trim().to_string())
}

/// Pushes the current branch to `origin`, creating the upstream as needed.
pub fn push(root: &Path) -> Result<()> {
    let executable = locate_project_git(root)?;
    remote(
        &executable,
        root,
        &["push", "--set-upstream", "origin", "HEAD"],
    )?;
    Ok(())
}

/// Opens a pull request through the GitHub CLI and returns its URL.
pub fn create_pr(root: &Path, title: &str, body: &str, base: &str) -> Result<String> {
    if title.trim().is_empty() || title.len() > 4096 || title.contains('\0') {
        return Err(AppError::new("invalid_request"));
    }
    if body.contains('\0') || body.len() > 65_536 {
        return Err(AppError::new("invalid_request"));
    }
    // Reject early against the project repo before reaching out to GitHub.
    locate_project_git(root)?;
    let args = pr_args(title.trim(), body, base);
    let output = Command::new("gh")
        .args(args)
        .current_dir(root)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                AppError::new(GH_REQUIRED)
            } else {
                AppError::new("io")
            }
        })?;
    if !output.status.success() {
        return Err(AppError::new(GIT_FAILED));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .map(str::trim)
        .find(|line| line.starts_with("https://"))
        .map(str::to_string)
        .ok_or_else(|| AppError::new(GIT_FAILED))
}

/// Network-capable runner for push: remote helpers and https/ssh stay allowed,
/// but credential prompts can never hang a UI action.
fn remote(executable: &Path, root: &Path, args: &[&str]) -> Result<String> {
    use std::sync::mpsc;
    use std::thread;

    let mut command = Command::new(executable);
    command
        .args([
            "--no-pager",
            "--no-optional-locks",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=",
        ])
        .args(args)
        .current_dir(root)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command.spawn().map_err(|_| AppError::new("io"))?;
    let mut stdout = child.stdout.take().ok_or_else(|| AppError::new("io"))?;
    let (tx, rx) = mpsc::sync_channel(1);
    if thread::Builder::new()
        .name("trulek-git-remote".into())
        .spawn(move || {
            use std::io::Read;
            let mut bytes = Vec::new();
            let result = stdout.by_ref().take(1_048_577).read_to_end(&mut bytes);
            let _ = tx.send((result, bytes));
        })
        .is_err()
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err(AppError::new("io"));
    }
    let started = Instant::now();
    loop {
        if let Ok((result, bytes)) = rx.try_recv() {
            if let Err(error) = result {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error.into());
            }
            if bytes.len() > 1_048_576 {
                let _ = child.kill();
                let _ = child.wait();
                return Err(AppError::new("too_large"));
            }
            loop {
                if let Some(status) = child.try_wait()? {
                    if !status.success() {
                        return Err(AppError::new(GIT_FAILED));
                    }
                    return String::from_utf8(bytes).map_err(|_| AppError::new(GIT_FAILED));
                }
                if started.elapsed() > Duration::from_secs(NETWORK_TIMEOUT_SECS) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(AppError::new("timeout"));
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
        if started.elapsed() > Duration::from_secs(NETWORK_TIMEOUT_SECS) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(AppError::new("timeout"));
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_names_follow_the_ref_format_subset() {
        assert!(valid_branch_name("feature/checkout"));
        assert!(valid_branch_name("fix-1.2"));
        assert!(!valid_branch_name(""));
        assert!(!valid_branch_name(" two words"));
        assert!(!valid_branch_name("-leading"));
        assert!(!valid_branch_name("has..dots"));
        assert!(!valid_branch_name("bad~char"));
        assert!(!valid_branch_name("name.lock"));
        assert!(!valid_branch_name("has@{brace"));
        assert!(!valid_branch_name(&"x".repeat(MAX_BRANCH_CHARS + 1)));
    }

    #[test]
    fn commit_messages_must_carry_real_text() {
        assert!(valid_commit_message("fix: handle empty input"));
        assert!(!valid_commit_message("   "));
        assert!(!valid_commit_message("a\0b"));
    }

    #[test]
    fn pr_args_only_add_a_base_when_asked() {
        assert_eq!(
            pr_args("T", "B", "").join(" "),
            "pr create --title T --body B"
        );
        assert_eq!(
            pr_args("T", "B", "m").join(" "),
            "pr create --title T --body B --base m"
        );
    }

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
        temp.path().to_path_buf()
    }

    #[test]
    fn creates_a_branch_and_commits_the_worktree_with_a_real_git() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = init_repo(&temp);
        create_branch(&root, "fitur/baru").expect("branch");
        std::fs::write(root.join("notes.txt"), "isi baru").expect("write");
        let sha = commit(&root, "perbarui notes").expect("commit");
        assert_eq!(sha.len(), 40);
        let git = locate_project_git(&root).expect("git");
        let shown = git_with(&git, &root, &["branch", "--show-current"], &[]);
        assert_eq!(shown.expect("branch").trim(), "fitur/baru");
    }

    #[test]
    fn rejects_empty_messages_and_bad_branch_names_before_touching_git() {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = init_repo(&temp);
        assert_eq!(commit(&root, "  ").unwrap_err().code, "invalid_request");
        assert_eq!(
            create_branch(&root, "bad name").unwrap_err().code,
            "invalid_request"
        );
    }
}
