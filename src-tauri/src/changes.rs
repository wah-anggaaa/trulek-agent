//! Read-only Git inspection. No shell interpretation, external diff/textconv,
//! pager, optional index writes or fsmonitor commands from repository config.
use crate::error::{AppError, Result};
use serde::Serialize;
use std::{
    io::Read,
    path::Path,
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
fn git(root: &Path, args: &[&str]) -> Result<String> {
    let mut command = Command::new("git");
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
            result?;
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
                if started.elapsed() > Duration::from_secs(5) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(AppError::new("timeout"));
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
        if started.elapsed() > Duration::from_secs(5) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(AppError::new("timeout"));
        }
        thread::sleep(Duration::from_millis(10));
    }
}
pub fn inspect(root: &Path) -> Result<Changes> {
    // Do not silently inspect a parent repository outside the selected project.
    let top = git(root, &["rev-parse", "--show-toplevel"])?;
    if Path::new(top.trim()).canonicalize()? != root.canonicalize()? {
        return Err(AppError::new("outside_workspace"));
    }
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
}
