//! Backend-only text-turn slice. No mock provider is registered in production.
//! Session content is local SQLite data; never treat it as authority to run tools.
pub mod apply_authorization;
pub mod credentials;
pub mod http;
pub mod native_credentials;
pub mod provider;
pub mod read_agent;
mod repository;
pub mod review_store;
pub mod runner;
pub mod workspace_tool;

use serde::{Deserialize, Serialize};

pub const MAX_INPUT_BYTES: usize = 65_536;
pub const MAX_OUTPUT_BYTES: usize = 262_144;
pub const MAX_CONTEXT_BYTES: usize = 262_144;

/// Independent process-local lease shared by the runtime and detached Controls.
/// Closing a descriptor alone can leave its OS lock alive in a forked child until
/// exec. Unlock explicitly only when the last Arc lease is gone, never on shutdown
/// or public runtime drop while workers still retain their Controls.
pub(crate) struct OwnershipLock {
    file: std::fs::File,
}
impl OwnershipLock {
    pub(crate) fn from_locked_file(file: std::fs::File) -> Self {
        Self { file }
    }
}
impl Drop for OwnershipLock {
    fn drop(&mut self) {
        // Best effort; File drop still closes our descriptor if unlock fails.
        // Never unlink/recreate the sidecar or revoke a surviving worker lease.
        let _ = self.file.unlock();
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessMode {
    ReadOnly,
    Workspace,
}
impl AccessMode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::Workspace => "workspace",
        }
    }
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub locale: String,
    pub backend: String,
    pub access_mode: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub id: String,
    pub session_id: String,
    pub ordinal: i64,
    pub state: String,
    pub user_text: String,
    pub assistant_text: String,
    pub error_code: Option<String>,
}

#[cfg(test)]
mod ownership_tests {
    use super::{provider::Control, OwnershipLock};
    use std::{fs::OpenOptions, sync::Arc, time::Duration};

    fn lock_file(path: &std::path::Path) -> std::fs::File {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .unwrap()
    }

    #[test]
    fn last_ownership_lease_unlocks_with_a_duplicate_descriptor_still_open() {
        for exclusive in [false, true] {
            let temp = tempfile::tempdir().unwrap();
            let path = temp.path().join("owner.lock");
            let file = lock_file(&path);
            if exclusive {
                file.try_lock().unwrap();
            } else {
                file.try_lock_shared().unwrap();
            }
            // try_clone shares the locked file description, just like an inherited
            // pre-exec descriptor on Unix. Keep it alive throughout reacquisition.
            let inherited = file.try_clone().unwrap();
            let owner = OwnershipLock::from_locked_file(file);
            let contender = lock_file(&path);
            assert!(matches!(
                contender.try_lock(),
                Err(std::fs::TryLockError::WouldBlock)
            ));
            drop(owner);
            contender.try_lock().unwrap();
            contender.unlock().unwrap();
            drop(inherited);
        }
    }

    #[test]
    fn control_clones_keep_lock_until_the_last_ownership_lease_drops() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("owner.lock");
        let file = lock_file(&path);
        file.try_lock().unwrap();
        let inherited = file.try_clone().unwrap();
        let owner = Arc::new(OwnershipLock::from_locked_file(file));
        let control = Control::new(Duration::from_secs(10))
            .unwrap()
            .retain_owner(Arc::clone(&owner));
        let detached = control.clone();
        let contender = lock_file(&path);
        drop(owner);
        assert!(matches!(
            contender.try_lock(),
            Err(std::fs::TryLockError::WouldBlock)
        ));
        control.cancel();
        drop(control);
        assert!(matches!(
            contender.try_lock(),
            Err(std::fs::TryLockError::WouldBlock)
        ));
        drop(detached);
        contender.try_lock().unwrap();
        contender.unlock().unwrap();
        drop(inherited);
    }
}
