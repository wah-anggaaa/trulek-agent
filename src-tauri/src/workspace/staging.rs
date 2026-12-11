//! Candidate-file primitive, deliberately WITHOUT commit/rename or desktop IPC.
//! Not a sandbox against another process able to mutate the parent directory.
use super::{blocked, validate_relative_path, TextFile, Workspace};
use crate::error::{AppError, Result};
use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::{Dir, File, OpenOptions};
use std::io::Write;

const LIMIT: usize = 16 * 1024;

/// Owns one flushed sibling candidate. Original file is NEVER replaced here.
/// Explicit discard reports cleanup errors; Drop only makes a best-effort attempt.
/// Not serializable, clonable, or reconstructible from renderer/history data.
pub struct StagedReplacement {
    parent: Dir,
    name: String,
    file: Option<File>,
    removed: bool,
}
impl StagedReplacement {
    pub fn discard(mut self) -> Result<()> {
        self.cleanup()
    }
    fn cleanup(&mut self) -> Result<()> {
        // Windows requires closing our own handle before removing the file.
        self.file.take();
        if !self.removed {
            self.parent.remove_file(&self.name)?;
            self.removed = true;
        }
        Ok(())
    }
}
impl Drop for StagedReplacement {
    fn drop(&mut self) {
        let _ = self.cleanup();
    }
}

impl Workspace {
    /// Backend primitive only. Caller must supply a validated backend snapshot,
    /// not renderer replacement bytes. There is no publication/commit operation.
    pub(crate) fn stage_replacement(
        &self,
        snapshot: &TextFile,
        proposed: &str,
    ) -> Result<StagedReplacement> {
        self.stage_with(snapshot, proposed, |file, bytes| {
            file.write_all(bytes)?;
            file.sync_all()?;
            Ok(())
        })
    }
    fn stage_with(
        &self,
        snapshot: &TextFile,
        proposed: &str,
        write: impl FnOnce(&mut File, &[u8]) -> Result<()>,
    ) -> Result<StagedReplacement> {
        validate_relative_path(&snapshot.path)?;
        if snapshot.content.len() > LIMIT || proposed.len() > LIMIT || snapshot.content == proposed
        {
            return Err(AppError::new("invalid_request"));
        }
        if proposed
            .bytes()
            .any(|b| b < 32 && !matches!(b, b'\t' | b'\n' | b'\r'))
        {
            return Err(AppError::new("binary_file"));
        }
        // Resolve one component at a time, pinning a parent capability, rather
        // than using an ambient absolute path or following directory symlinks.
        let mut parent = self.dir.try_clone()?;
        let components: Vec<_> = snapshot.path.split('/').collect();
        for component in &components[..components.len() - 1] {
            if blocked(&parent.symlink_metadata(component)?) {
                return Err(AppError::new("outside_workspace"));
            }
            parent = parent.open_dir_nofollow(component)?;
        }
        let leaf = components[components.len() - 1];
        let pinned = Workspace {
            dir: parent.try_clone()?,
        };
        let current = pinned.read_bounded(leaf, LIMIT as u64)?;
        if current.content != snapshot.content {
            return Err(AppError::new("file_changed"));
        }
        let name = format!(".trulek-candidate-{}.tmp", uuid::Uuid::new_v4());
        let mut options = OpenOptions::new();
        options
            .write(true)
            .create_new(true)
            .follow(FollowSymlinks::No);
        #[cfg(unix)]
        {
            use cap_std::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = parent.open_with(&name, &options)?;
        let mut staged = StagedReplacement {
            parent,
            name,
            file: Some(file),
            removed: false,
        };
        // RAII also cleans up after a partial write, sync failure, or panic.
        write(staged.file.as_mut().unwrap(), proposed.as_bytes())?;
        // Detect ordinary edits while staging. Still NOT atomic compare-and-swap:
        // a concurrent writer can act after this check. No commit API is exposed.
        if pinned.read_bounded(leaf, LIMIT as u64)?.content != snapshot.content {
            return Err(AppError::new("file_changed"));
        }
        Ok(staged)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn fixture() -> (tempfile::TempDir, Workspace, TextFile) {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir(temp.path().join("src")).unwrap();
        fs::write(temp.path().join("src/a.txt"), "old\n").unwrap();
        let workspace = Workspace::open(temp.path()).unwrap();
        let snapshot = workspace.read("src/a.txt").unwrap();
        (temp, workspace, snapshot)
    }
    fn entries(temp: &tempfile::TempDir) -> usize {
        fs::read_dir(temp.path().join("src")).unwrap().count()
    }
    #[test]
    fn candidate_is_flushed_private_and_discard_never_changes_original() {
        let (temp, workspace, snapshot) = fixture();
        let candidate = workspace.stage_replacement(&snapshot, "new\n").unwrap();
        assert_eq!(entries(&temp), 2);
        assert_eq!(
            fs::read_to_string(temp.path().join("src").join(&candidate.name)).unwrap(),
            "new\n"
        );
        assert_eq!(workspace.read("src/a.txt").unwrap().content, "old\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(temp.path().join("src").join(&candidate.name))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        candidate.discard().unwrap();
        assert_eq!(entries(&temp), 1);
        let candidate = workspace.stage_replacement(&snapshot, "other\n").unwrap();
        drop(candidate);
        assert_eq!(entries(&temp), 1);
        assert_eq!(workspace.read("src/a.txt").unwrap().content, "old\n");
    }
    #[test]
    fn partial_write_and_flush_errors_remove_candidate() {
        let (temp, workspace, snapshot) = fixture();
        for partial in [false, true] {
            let result = workspace.stage_with(&snapshot, "new\n", |file, bytes| {
                if partial {
                    file.write_all(&bytes[..1])?;
                }
                Err(AppError::new("io"))
            });
            assert_eq!(result.err().unwrap().code, "io");
            assert_eq!(entries(&temp), 1);
            assert_eq!(workspace.read("src/a.txt").unwrap().content, "old\n");
        }
    }
    #[test]
    fn unwinding_cleans_candidate_but_explicit_discard_reports_failure() {
        let (temp, workspace, snapshot) = fixture();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = workspace.stage_with(&snapshot, "new", |file, bytes| {
                file.write_all(bytes)?;
                panic!("injected staging panic");
            });
        }));
        assert!(result.is_err());
        assert_eq!(entries(&temp), 1);
        let candidate = workspace.stage_replacement(&snapshot, "new").unwrap();
        // Simulate external deletion to exercise explicit cleanup failure.
        // Close our handle first for Windows before injecting the deletion.
        let mut candidate = candidate;
        candidate.file.take();
        fs::remove_file(temp.path().join("src").join(&candidate.name)).unwrap();
        assert_eq!(candidate.discard().unwrap_err().code, "not_found");
        assert_eq!(workspace.read("src/a.txt").unwrap().content, "old\n");
    }
    #[test]
    fn drift_before_and_during_staging_preserves_external_edit() {
        let (temp, workspace, snapshot) = fixture();
        fs::write(temp.path().join("src/a.txt"), "external").unwrap();
        assert_eq!(
            workspace
                .stage_replacement(&snapshot, "new")
                .err()
                .unwrap()
                .code,
            "file_changed"
        );
        assert_eq!(entries(&temp), 1);
        fs::write(temp.path().join("src/a.txt"), "old\n").unwrap();
        let result = workspace.stage_with(&snapshot, "new", |file, bytes| {
            file.write_all(bytes)?;
            file.sync_all()?;
            fs::write(temp.path().join("src/a.txt"), "external")?;
            Ok(())
        });
        assert_eq!(result.err().unwrap().code, "file_changed");
        assert_eq!(entries(&temp), 1);
        assert_eq!(workspace.read("src/a.txt").unwrap().content, "external");
    }
    #[test]
    fn invalid_and_large_candidates_create_no_artifacts() {
        let (temp, workspace, snapshot) = fixture();
        for value in ["old\n".to_owned(), "\0".to_owned(), "a".repeat(LIMIT + 1)] {
            assert!(workspace.stage_replacement(&snapshot, &value).is_err());
            assert_eq!(entries(&temp), 1);
        }
        let invalid = TextFile {
            path: "../outside".into(),
            content: "old".into(),
            bytes: 3,
        };
        assert!(workspace.stage_replacement(&invalid, "new").is_err());
    }
    #[test]
    fn hardlinked_original_is_not_mutated_by_staging() {
        let (temp, workspace, snapshot) = fixture();
        fs::hard_link(temp.path().join("src/a.txt"), temp.path().join("alias.txt")).unwrap();
        let staged = workspace.stage_replacement(&snapshot, "new").unwrap();
        assert_eq!(
            fs::read_to_string(temp.path().join("alias.txt")).unwrap(),
            "old\n"
        );
        staged.discard().unwrap();
        assert_eq!(entries(&temp), 1);
    }
    #[cfg(unix)]
    #[test]
    fn symlink_parent_and_leaf_cannot_create_outside_candidates() {
        use std::os::unix::fs::symlink;
        let (temp, workspace, snapshot) = fixture();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("a.txt"), "old\n").unwrap();
        fs::remove_file(temp.path().join("src/a.txt")).unwrap();
        symlink(outside.path().join("a.txt"), temp.path().join("src/a.txt")).unwrap();
        assert!(workspace.stage_replacement(&snapshot, "new").is_err());
        fs::remove_file(temp.path().join("src/a.txt")).unwrap();
        fs::remove_dir(temp.path().join("src")).unwrap();
        symlink(outside.path(), temp.path().join("src")).unwrap();
        assert!(workspace.stage_replacement(&snapshot, "new").is_err());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 1);
        assert_eq!(
            fs::read_to_string(outside.path().join("a.txt")).unwrap(),
            "old\n"
        );
    }
}
