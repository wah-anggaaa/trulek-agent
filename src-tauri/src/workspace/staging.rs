//! Backend-only candidate staging and guarded single-file publication.
//! Not a sandbox against another process mutating the parent path.
use super::{blocked, validate_relative_path, TextFile, Workspace};
use crate::error::{AppError, Result};
use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::{Dir, File, OpenOptions};
use std::io::Write;

const LIMIT: usize = 16 * 1024;

#[cfg(target_os = "linux")]
fn has_extended_attributes(file: &File) -> Result<bool> {
    use std::os::fd::AsRawFd;
    let count = unsafe { libc::flistxattr(file.as_raw_fd(), std::ptr::null_mut(), 0) };
    if count < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(count > 0)
}

/// Owns one flushed sibling candidate. Publication requires a backend one-shot
/// authorization; desktop IPC never accepts replacement bytes/path from renderer.
/// Explicit discard reports cleanup errors; Drop only makes a best-effort attempt.
/// Not serializable, clonable, or reconstructible from renderer/history data.
pub struct StagedReplacement {
    parent: Dir,
    name: String,
    #[cfg(unix)]
    target: String,
    before: String,
    after: String,
    #[cfg(windows)]
    target_path: std::path::PathBuf,
    #[cfg(windows)]
    candidate_path: std::path::PathBuf,
    #[cfg(unix)]
    original_dev: u64,
    #[cfg(unix)]
    original_ino: u64,
    #[cfg(unix)]
    original_mode: u32,
    #[cfg(unix)]
    original_uid: u32,
    #[cfg(unix)]
    original_gid: u32,
    file: Option<File>,
    removed: bool,
}
impl StagedReplacement {
    pub fn discard(mut self) -> Result<()> {
        self.cleanup()
    }

    /// Publish one staged regular file. Linux renames through the pinned parent
    /// handle; Windows uses ReplaceFileW to preserve target security metadata.
    /// Neither is external-writer CAS or a crash-recovery journal. Permission /
    /// ACL metadata has platform-specific limitations documented in the product
    /// docs; a successful return means visible, not necessarily crash-durable.
    pub(crate) fn publish_guarded(
        mut self,
        before_publish: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        #[cfg(windows)]
        {
            let pinned = Workspace {
                dir: self.parent.try_clone()?,
                root: self.target_path.parent().unwrap().to_path_buf(),
            };
            if pinned
                .read_bounded(
                    self.target_path
                        .file_name()
                        .unwrap()
                        .to_str()
                        .ok_or_else(|| AppError::new("invalid_path"))?,
                    LIMIT as u64,
                )?
                .content
                != self.before
            {
                return Err(AppError::new("file_changed"));
            }
            if pinned
                .read_bounded(
                    self.candidate_path
                        .file_name()
                        .unwrap()
                        .to_str()
                        .ok_or_else(|| AppError::new("invalid_path"))?,
                    LIMIT as u64,
                )?
                .content
                != self.after
            {
                return Err(AppError::new("file_changed"));
            }
            self.file.take();
            before_publish()?;
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::Storage::FileSystem::ReplaceFileW;
            let target: Vec<u16> = self
                .target_path
                .as_os_str()
                .encode_wide()
                .chain(Some(0))
                .collect();
            let candidate: Vec<u16> = self
                .candidate_path
                .as_os_str()
                .encode_wide()
                .chain(Some(0))
                .collect();
            let replaced = unsafe {
                ReplaceFileW(
                    target.as_ptr(),
                    candidate.as_ptr(),
                    std::ptr::null(),
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if replaced == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            self.removed = true;
            Ok(())
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = &mut self;
            Err(AppError::new("invalid_state"))
        }
        #[cfg(unix)]
        {
            let pinned = Workspace {
                dir: self.parent.try_clone()?,
                root: std::path::PathBuf::new(),
            };
            let metadata = pinned.dir.symlink_metadata(&self.target)?;
            if blocked(&metadata) || !metadata.is_file() {
                return Err(AppError::new("file_changed"));
            }
            use cap_std::fs::MetadataExt;
            if metadata.dev() != self.original_dev || metadata.ino() != self.original_ino {
                return Err(AppError::new("file_changed"));
            }
            // Keep the candidate private while staged. Require same ownership;
            // restore ordinary permission bits through its pinned handle after
            // the atomic rename. ACL/xattrs are not yet preserved.
            let candidate_metadata = self.file.as_ref().unwrap().metadata()?;
            if metadata.mode() & 0o777 != self.original_mode
                || metadata.uid() != self.original_uid
                || metadata.gid() != self.original_gid
                || candidate_metadata.uid() != self.original_uid
                || candidate_metadata.gid() != self.original_gid
            {
                return Err(AppError::new("invalid_state"));
            }
            if pinned.read_bounded(&self.target, LIMIT as u64)?.content != self.before {
                return Err(AppError::new("file_changed"));
            }
            if pinned.read_bounded(&self.name, LIMIT as u64)?.content != self.after {
                return Err(AppError::new("file_changed"));
            }
            #[cfg(target_os = "linux")]
            {
                let mut options = OpenOptions::new();
                options.read(true).follow(FollowSymlinks::No);
                let target = self.parent.open_with(&self.target, &options)?;
                if has_extended_attributes(&target)?
                    || has_extended_attributes(self.file.as_ref().unwrap())?
                {
                    return Err(AppError::new("unsupported_metadata"));
                }
            }
            // All bytes were flushed at staging time. Unix permits renaming an
            // open file; retain the handle to restore mode without re-resolving
            // the target path after publication.
            before_publish()?;
            self.parent.rename(&self.name, &self.parent, &self.target)?;
            self.removed = true;
            use cap_std::fs::PermissionsExt;
            self.file
                .as_ref()
                .unwrap()
                .set_permissions(cap_std::fs::Permissions::from_mode(self.original_mode))?;
            self.file.as_ref().unwrap().sync_all()?;
            Ok(())
        }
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
    /// not renderer replacement bytes. This does not grant publication authority.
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
            root: self.root.clone(),
        };
        let current = pinned.read_bounded(leaf, LIMIT as u64)?;
        #[cfg(unix)]
        let (original_mode, original_dev, original_ino, original_uid, original_gid) = {
            use cap_std::fs::MetadataExt;
            let metadata = pinned.dir.symlink_metadata(leaf)?;
            if blocked(&metadata) || !metadata.is_file() {
                return Err(AppError::new("file_changed"));
            }
            (
                metadata.mode() & 0o777,
                metadata.dev(),
                metadata.ino(),
                metadata.uid(),
                metadata.gid(),
            )
        };
        if current.content != snapshot.content {
            return Err(AppError::new("file_changed"));
        }
        #[cfg(target_os = "linux")]
        {
            let mut options = OpenOptions::new();
            options.read(true).follow(FollowSymlinks::No);
            let target = parent.open_with(leaf, &options)?;
            if has_extended_attributes(&target)? {
                return Err(AppError::new("unsupported_metadata"));
            }
        }
        let name = format!(".trulek-candidate-{}.tmp", uuid::Uuid::new_v4());
        #[cfg(windows)]
        let (target_path, candidate_path) = {
            let target_path = self.root.join(&snapshot.path);
            let candidate_path = target_path
                .parent()
                .ok_or_else(|| AppError::new("invalid_path"))?
                .join(&name);
            (target_path, candidate_path)
        };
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
            #[cfg(unix)]
            target: leaf.to_owned(),
            before: snapshot.content.clone(),
            after: proposed.to_owned(),
            #[cfg(windows)]
            target_path,
            #[cfg(windows)]
            candidate_path,
            #[cfg(unix)]
            original_dev,
            #[cfg(unix)]
            original_ino,
            #[cfg(unix)]
            original_mode,
            #[cfg(unix)]
            original_uid,
            #[cfg(unix)]
            original_gid,
            file: Some(file),
            removed: false,
        };
        // RAII also cleans up after a partial write, sync failure, or panic.
        write(staged.file.as_mut().unwrap(), proposed.as_bytes())?;
        #[cfg(target_os = "linux")]
        if has_extended_attributes(staged.file.as_ref().unwrap())? {
            return Err(AppError::new("unsupported_metadata"));
        }
        // Detect ordinary edits while staging. Still NOT atomic compare-and-swap:
        // a concurrent writer can act after this check and before publish.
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
    #[cfg(target_os = "linux")]
    fn open_test_file(path: &std::path::Path) -> File {
        let parent =
            Dir::open_ambient_dir(path.parent().unwrap(), cap_std::ambient_authority()).unwrap();
        let mut options = OpenOptions::new();
        options.read(true).write(true);
        parent
            .open_with(path.file_name().unwrap(), &options)
            .unwrap()
    }
    #[cfg(target_os = "linux")]
    fn set_test_xattr(file: &File) {
        use std::{ffi::CString, os::fd::AsRawFd};
        let name = CString::new("user.trulek-agent-test").unwrap();
        let value = b"test";
        let result = unsafe {
            libc::fsetxattr(
                file.as_raw_fd(),
                name.as_ptr(),
                value.as_ptr().cast(),
                value.len(),
                0,
            )
        };
        assert_eq!(result, 0, "test filesystem must support user xattrs");
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn refuses_apply_when_target_or_candidate_has_extended_attributes() {
        let (temp, workspace, snapshot) = fixture();
        let target_path = temp.path().join("src/a.txt");
        let target = open_test_file(&target_path);
        set_test_xattr(&target);
        assert_eq!(
            workspace
                .stage_replacement(&snapshot, "new\n")
                .err()
                .unwrap()
                .code,
            "unsupported_metadata"
        );
        assert_eq!(entries(&temp), 1);
        assert_eq!(workspace.read("src/a.txt").unwrap().content, "old\n");
        drop(target);

        let (temp, workspace, snapshot) = fixture();
        let staged = workspace.stage_replacement(&snapshot, "new\n").unwrap();
        let target = open_test_file(&temp.path().join("src/a.txt"));
        set_test_xattr(&target);
        assert_eq!(
            staged.publish_guarded(|| Ok(())).err().unwrap().code,
            "unsupported_metadata"
        );
        assert_eq!(entries(&temp), 1);
        assert_eq!(workspace.read("src/a.txt").unwrap().content, "old\n");
        drop(target);

        let (temp, workspace, snapshot) = fixture();
        let staged = workspace.stage_replacement(&snapshot, "new\n").unwrap();
        set_test_xattr(staged.file.as_ref().unwrap());
        assert_eq!(
            staged.publish_guarded(|| Ok(())).err().unwrap().code,
            "unsupported_metadata"
        );
        assert_eq!(entries(&temp), 1);
        assert_eq!(workspace.read("src/a.txt").unwrap().content, "old\n");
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
    #[cfg(unix)]
    #[test]
    fn publish_rechecks_snapshot_and_replaces_target_with_flushed_candidate() {
        use std::os::unix::fs::PermissionsExt;
        let (temp, workspace, snapshot) = fixture();
        fs::set_permissions(
            temp.path().join("src/a.txt"),
            fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        let original_mode = fs::metadata(temp.path().join("src/a.txt"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        let staged = workspace.stage_replacement(&snapshot, "new\n").unwrap();
        assert_eq!(entries(&temp), 2);
        staged.publish_guarded(|| Ok(())).unwrap();
        assert_eq!(entries(&temp), 1);
        assert_eq!(workspace.read("src/a.txt").unwrap().content, "new\n");
        assert_eq!(
            fs::metadata(temp.path().join("src/a.txt"))
                .unwrap()
                .permissions()
                .mode()
                & 0o7777,
            original_mode
        );

        let snapshot = workspace.read("src/a.txt").unwrap();
        let staged = workspace.stage_replacement(&snapshot, "next\n").unwrap();
        fs::write(temp.path().join("src/a.txt"), "external\n").unwrap();
        assert_eq!(
            staged.publish_guarded(|| Ok(())).err().unwrap().code,
            "file_changed"
        );
        assert_eq!(entries(&temp), 1);
        assert_eq!(workspace.read("src/a.txt").unwrap().content, "external\n");

        let snapshot = workspace.read("src/a.txt").unwrap();
        let staged = workspace.stage_replacement(&snapshot, "later\n").unwrap();
        fs::write(temp.path().join("src/replacement"), "external\n").unwrap();
        fs::set_permissions(
            temp.path().join("src/replacement"),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        fs::rename(
            temp.path().join("src/replacement"),
            temp.path().join("src/a.txt"),
        )
        .unwrap();
        assert_eq!(
            staged.publish_guarded(|| Ok(())).err().unwrap().code,
            "file_changed"
        );
        assert_eq!(entries(&temp), 1);
        assert_eq!(workspace.read("src/a.txt").unwrap().content, "external\n");
    }

    #[cfg(unix)]
    #[test]
    fn publish_detects_modified_candidate_bytes() {
        use std::os::unix::fs::PermissionsExt;
        let (temp, workspace, snapshot) = fixture();
        fs::set_permissions(
            temp.path().join("src/a.txt"),
            fs::Permissions::from_mode(0o600),
        )
        .unwrap();
        let staged = workspace.stage_replacement(&snapshot, "new\n").unwrap();
        fs::write(temp.path().join("src").join(&staged.name), "tampered\n").unwrap();
        assert_eq!(
            staged.publish_guarded(|| Ok(())).err().unwrap().code,
            "file_changed"
        );
        assert_eq!(entries(&temp), 1);
        assert_eq!(workspace.read("src/a.txt").unwrap().content, "old\n");
    }

    #[cfg(unix)]
    #[test]
    fn publish_restores_common_permission_modes_after_private_staging() {
        use std::os::unix::fs::PermissionsExt;
        let (temp, workspace, snapshot) = fixture();
        let target = temp.path().join("src/a.txt");
        fs::set_permissions(&target, fs::Permissions::from_mode(0o644)).unwrap();
        workspace
            .stage_replacement(&snapshot, "new\n")
            .unwrap()
            .publish_guarded(|| Ok(()))
            .unwrap();
        assert_eq!(workspace.read("src/a.txt").unwrap().content, "new\n");
        assert_eq!(
            fs::metadata(target).unwrap().permissions().mode() & 0o777,
            0o644
        );
    }

    #[cfg(windows)]
    #[test]
    fn publish_uses_replace_file_and_rechecks_drift() {
        let (temp, workspace, snapshot) = fixture();
        let target = temp.path().join("src/a.txt");
        let attributes_before = {
            use std::os::windows::fs::MetadataExt;
            fs::metadata(&target).unwrap().file_attributes()
        };
        workspace
            .stage_replacement(&snapshot, "new\n")
            .unwrap()
            .publish_guarded(|| Ok(()))
            .unwrap();
        assert_eq!(entries(&temp), 1);
        assert_eq!(workspace.read("src/a.txt").unwrap().content, "new\n");
        let attributes_after = {
            use std::os::windows::fs::MetadataExt;
            fs::metadata(&target).unwrap().file_attributes()
        };
        assert_eq!(attributes_after, attributes_before);

        let snapshot = workspace.read("src/a.txt").unwrap();
        let staged = workspace.stage_replacement(&snapshot, "later\n").unwrap();
        fs::write(&target, "external\n").unwrap();
        assert_eq!(
            staged.publish_guarded(|| Ok(())).err().unwrap().code,
            "file_changed"
        );
        assert_eq!(entries(&temp), 1);
        assert_eq!(workspace.read("src/a.txt").unwrap().content, "external\n");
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
