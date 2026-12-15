//! Read-only Git inspection. No shell interpretation, external diff/textconv,
//! pager, optional index writes or fsmonitor commands from repository config.
use crate::error::{AppError, Result};
use serde::Serialize;
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    pub status: String,
    pub diff: String,
    pub diff_unavailable: bool,
}
pub(crate) fn locate_git(root: &Path, paths: impl Iterator<Item = PathBuf>) -> Result<PathBuf> {
    let root = root.canonicalize()?;
    for directory in paths.filter(|p| p.is_absolute()) {
        let candidate = directory.join(if cfg!(windows) { "git.exe" } else { "git" });
        let Ok(candidate) = candidate.canonicalize() else {
            continue;
        };
        // Never let a project-local git binary or a relative PATH entry turn
        // read-only Changes into code execution in an untrusted current dir.
        if candidate.starts_with(&root) {
            continue;
        }
        let Ok(metadata) = candidate.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o111 == 0 {
                continue;
            }
        }
        return Ok(candidate);
    }
    Err(AppError::new("unavailable"))
}
pub(crate) fn git_with(
    executable: &Path,
    root: &Path,
    args: &[&str],
    overrides: &[String],
) -> Result<String> {
    git_with_timeout(executable, root, args, overrides, 5)
}

pub(crate) fn git_with_timeout(
    executable: &Path,
    root: &Path,
    args: &[&str],
    overrides: &[String],
    timeout_secs: u64,
) -> Result<String> {
    let mut command = Command::new(executable);
    command
        .args([
            "--no-pager",
            "--no-optional-locks",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=",
            "-c",
            "diff.external=",
        ])
        .args(overrides)
        .args(args)
        .current_dir(root)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        // Partial clones must not fetch missing objects, invoke remote/credential
        // helpers or contact a network merely by opening the Changes tab.
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command.spawn()?;
    let mut stdout = child.stdout.take().ok_or_else(|| AppError::new("io"))?;
    let (tx, rx) = mpsc::sync_channel(1);
    if thread::Builder::new()
        .name("trulek-git-output".into())
        .spawn(move || {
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
                        return Err(AppError::new("invalid_state"));
                    }
                    return String::from_utf8(bytes).map_err(|_| AppError::new("unsupported_name"));
                }
                if started.elapsed() > Duration::from_secs(timeout_secs) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(AppError::new("timeout"));
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
        if started.elapsed() > Duration::from_secs(timeout_secs) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(AppError::new("timeout"));
        }
        thread::sleep(Duration::from_millis(10));
    }
}
pub fn inspect(root: &Path) -> Result<Changes> {
    // Do not silently inspect a parent repository outside the selected project.
    let path = std::env::var_os("PATH").unwrap_or_default();
    let executable = locate_git(root, std::env::split_paths(&path))?;
    let top = git_with(&executable, root, &["rev-parse", "--show-toplevel"], &[])?;
    if Path::new(top.trim()).canonicalize()? != root.canonicalize()? {
        return Err(AppError::new("outside_workspace"));
    }
    // --no-textconv/--no-ext-diff alone do NOT prevent .gitattributes clean filters.
    // Override every configured filter before status/diff can read worktree blobs.
    let filters = match git_with(
        &executable,
        root,
        &[
            "config",
            "--null",
            "--name-only",
            "--get-regexp",
            r"^filter\..*\.(clean|process|required)$",
        ],
        &[],
    ) {
        Ok(keys) => keys,
        Err(e) if e.code == "invalid_state" => String::new(),
        Err(e) => return Err(e),
    };
    let mut overrides = Vec::new();
    for key in filters.split('\0').filter(|s| !s.is_empty()) {
        if key.len() > 256
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b))
        {
            return Err(AppError::new("invalid_state"));
        }
        overrides.push("-c".into());
        overrides.push(format!(
            "{key}={}",
            if key.ends_with(".required") {
                "false"
            } else {
                ""
            }
        ));
    }
    let git = |root: &Path, args: &[&str]| git_with(&executable, root, args, &overrides);
    let status = git(
        root,
        &[
            "status",
            "--short",
            "--untracked-files=normal",
            "--ignore-submodules=all",
            "--",
            ".",
        ],
    )?;
    match git(
        root,
        &[
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--ignore-submodules=all",
            "HEAD",
            "--",
            ".",
        ],
    ) {
        Ok(diff) => Ok(Changes {
            status,
            diff,
            diff_unavailable: false,
        }),
        Err(e) if e.code == "invalid_state" => Ok(Changes {
            status,
            diff: git(
                root,
                &[
                    "diff",
                    "--no-ext-diff",
                    "--no-textconv",
                    "--ignore-submodules=all",
                    "--cached",
                    "--",
                    ".",
                ],
            )?,
            diff_unavailable: true,
        }),
        Err(e) => Err(e),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_non_repository_without_shell() {
        let dir = tempfile::tempdir().unwrap();
        assert!(inspect(dir.path()).is_err());
    }
    #[test]
    fn status_and_diff_do_not_execute_worktree_clean_filters() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let run = |args: &[&str]| {
            assert!(Command::new("git")
                .args(args)
                .current_dir(root)
                .output()
                .unwrap()
                .status
                .success());
        };
        run(&["init"]);
        run(&["config", "user.email", "synthetic@example.invalid"]);
        run(&["config", "user.name", "Synthetic"]);
        std::fs::write(root.join("tracked.txt"), "before\n").unwrap();
        run(&["add", "tracked.txt"]);
        run(&["commit", "-m", "fixture"]);
        run(&[
            "config",
            "filter.danger.clean",
            "echo invoked > filter-must-not-run",
        ]);
        run(&[
            "config",
            "filter.danger.process",
            "echo invoked > filter-must-not-run",
        ]);
        run(&["config", "filter.danger.required", "true"]);
        std::fs::write(root.join(".gitattributes"), "*.txt filter=danger\n").unwrap();
        std::fs::write(root.join("tracked.txt"), "after\n").unwrap();
        let value = inspect(root).unwrap();
        assert!(value.status.contains("tracked.txt"));
        assert!(value.diff.contains("+after"));
        assert!(!root.join("filter-must-not-run").exists());
        let path = std::env::var_os("PATH").unwrap_or_default();
        let executable = locate_git(root, std::env::split_paths(&path)).unwrap();
        // Even explicit repository protocol permissions cannot bypass the
        // environment whitelist: this would otherwise read HEAD successfully.
        assert!(git_with(
            &executable,
            root,
            &[
                "-c",
                "protocol.file.allow=always",
                "ls-remote",
                root.to_str().unwrap()
            ],
            &[]
        )
        .is_err());
    }
    #[test]
    fn git_lookup_rejects_relative_path_and_project_owned_executables() {
        let dir = tempfile::tempdir().unwrap();
        let binary = dir
            .path()
            .join(if cfg!(windows) { "git.exe" } else { "git" });
        std::fs::write(binary, "not a trusted executable").unwrap();
        assert!(locate_git(
            dir.path(),
            [PathBuf::from("."), dir.path().to_path_buf()].into_iter()
        )
        .is_err());
    }
}
