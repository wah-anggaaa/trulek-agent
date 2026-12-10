//! Explicit OS-only adapter. Not registered in desktop startup/IPC yet.
//! No shell commands,environment-key/file fallback,unlock prompts or key logging.
use super::credentials::{CredentialError, CredentialStore, CredentialTarget, Secret};
use std::sync::Mutex;

// Serialize access across instances in this process. Exclusive application
// ownership/cross-process sequencing remains a separate lifecycle gate.
static OPERATIONS: Mutex<()> = Mutex::new(());
#[derive(Debug)]
pub struct OsCredentialStore;
impl CredentialStore for OsCredentialStore {
    fn read(&self, target: CredentialTarget) -> Result<Option<Vec<u8>>, CredentialError> {
        let _guard = OPERATIONS.lock().map_err(|_| CredentialError::Storage)?;
        platform::operate(target, Operation::Read)
    }
    fn replace(&self, target: CredentialTarget, secret: &Secret) -> Result<(), CredentialError> {
        let _guard = OPERATIONS.lock().map_err(|_| CredentialError::Storage)?;
        platform::operate(target, Operation::Replace(secret)).map(|_| ())
    }
    fn delete(&self, target: CredentialTarget) -> Result<(), CredentialError> {
        let _guard = OPERATIONS.lock().map_err(|_| CredentialError::Storage)?;
        platform::operate(target, Operation::Delete).map(|_| ())
    }
}
enum Operation<'a> {
    Read,
    Replace(&'a Secret),
    Delete,
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use crate::chat::credentials::MAX_CREDENTIAL_BYTES;
    use windows_sys::Win32::{
        Foundation::{
            GetLastError, ERROR_ACCESS_DENIED, ERROR_NOT_FOUND, ERROR_NO_SUCH_LOGON_SESSION,
        },
        Security::Credentials::{
            CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
            CRED_TYPE_GENERIC,
        },
    };
    use zeroize::{Zeroize, Zeroizing};
    fn native_error(code: u32) -> CredentialError {
        match code {
            ERROR_ACCESS_DENIED => CredentialError::Denied,
            ERROR_NO_SUCH_LOGON_SESSION => CredentialError::Unavailable,
            _ => CredentialError::Storage,
        }
    }
    struct NativeCredential(*mut CREDENTIALW);
    impl Drop for NativeCredential {
        fn drop(&mut self) {
            // SAFETY:CredReadW returned this allocation;we own it until CredFree.
            // Windows bounds generic blobs to 5*512 bytes (modern limit is 2560).
            unsafe {
                let c = &mut *self.0;
                if !c.CredentialBlob.is_null() && c.CredentialBlobSize <= 5120 {
                    std::slice::from_raw_parts_mut(c.CredentialBlob, c.CredentialBlobSize as usize)
                        .zeroize();
                }
                CredFree(self.0.cast());
            }
        }
    }
    pub(super) fn operate(
        target: CredentialTarget,
        op: Operation<'_>,
    ) -> Result<Option<Vec<u8>>, CredentialError> {
        let name: Vec<u16> = format!("{}:{}", target.service(), target.account())
            .encode_utf16()
            .chain(Some(0))
            .collect();
        // SAFETY:all strings are NUL-terminated and remain live for each call.
        // Native handles are guarded;blob length/null is checked before copying.
        unsafe {
            match op {
                Operation::Read => {
                    let mut ptr = std::ptr::null_mut();
                    if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) == 0 {
                        let code = GetLastError();
                        return if code == ERROR_NOT_FOUND {
                            Ok(None)
                        } else {
                            Err(native_error(code))
                        };
                    }
                    if ptr.is_null() {
                        return Err(CredentialError::Corrupt);
                    }
                    let guard = NativeCredential(ptr);
                    let c = &*guard.0;
                    if c.CredentialBlob.is_null()
                        || c.CredentialBlobSize == 0
                        || c.CredentialBlobSize as usize > MAX_CREDENTIAL_BYTES
                    {
                        return Err(CredentialError::Corrupt);
                    }
                    Ok(Some(
                        std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize)
                            .to_vec(),
                    ))
                }
                Operation::Replace(secret) => {
                    let mut bytes = Zeroizing::new(secret.expose_for_adapter().to_vec());
                    let mut c: CREDENTIALW = std::mem::zeroed();
                    c.Type = CRED_TYPE_GENERIC;
                    c.TargetName = name.as_ptr().cast_mut();
                    c.Persist = CRED_PERSIST_LOCAL_MACHINE;
                    c.CredentialBlobSize = bytes.len() as u32;
                    c.CredentialBlob = bytes.as_mut_ptr();
                    // CredWrite replaces this one item,never delete-before-write.
                    if CredWriteW(&c, 0) == 0 {
                        return Err(native_error(GetLastError()));
                    }
                    Ok(None)
                }
                Operation::Delete => {
                    if CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) == 0 {
                        let code = GetLastError();
                        if code != ERROR_NOT_FOUND {
                            return Err(native_error(code));
                        }
                    }
                    Ok(None)
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use crate::chat::credentials::MAX_CREDENTIAL_BYTES;
    use secret_service::{EncryptionType, SecretService};
    use std::{collections::HashMap, time::Duration};
    use zeroize::Zeroize;
    fn safe_error(error: secret_service::Error) -> CredentialError {
        // Never format the source error;it may carry native messages/data.
        match error {
            secret_service::Error::Locked => CredentialError::Locked,
            _ => CredentialError::Unavailable,
        }
    }
    pub(super) fn operate(
        target: CredentialTarget,
        op: Operation<'_>,
    ) -> Result<Option<Vec<u8>>, CredentialError> {
        // Dedicated worker thread avoids nesting a runtime in a Tauri async task.
        // No detached worker:join before returning;async DBus work has a deadline.
        std::thread::scope(|scope| {
            scope
                .spawn(move || {
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|_| CredentialError::Unavailable)?;
                    rt.block_on(async {
                        tokio::time::timeout(Duration::from_secs(5), async {
                            // DH encrypted session REQUIRED,never EncryptionType::Plain.
                            let service = SecretService::connect(EncryptionType::Dh)
                                .await
                                .map_err(safe_error)?;
                            let collection =
                                service.get_default_collection().await.map_err(safe_error)?;
                            collection.ensure_unlocked().await.map_err(safe_error)?;
                            let attrs = HashMap::from([
                                ("service", target.service()),
                                ("user", target.account()),
                                ("application", "app.trulek.desktop"),
                            ]);
                            let items = collection
                                .search_items(attrs.clone())
                                .await
                                .map_err(safe_error)?;
                            if items.len() > 1 {
                                return Err(CredentialError::Corrupt);
                            }
                            if let Some(item) = items.first() {
                                item.ensure_unlocked().await.map_err(safe_error)?;
                            }
                            match op {
                                Operation::Read => match items.first() {
                                    None => Ok(None),
                                    Some(item) => {
                                        // secret-service/zbus decode before our size check.
                                        // App-level post-decode bound,NOT a DBus preallocation bound.
                                        let mut bytes =
                                            item.get_secret().await.map_err(safe_error)?;
                                        if bytes.is_empty() || bytes.len() > MAX_CREDENTIAL_BYTES {
                                            bytes.zeroize();
                                            return Err(CredentialError::Corrupt);
                                        }
                                        Ok(Some(bytes))
                                    }
                                },
                                Operation::Replace(secret) => {
                                    if let Some(item) = items.first() {
                                        item.set_secret(secret.expose_for_adapter(), "text/plain")
                                            .await
                                            .map_err(safe_error)?;
                                    } else {
                                        collection
                                            .create_item(
                                                "TRULEK provider credential",
                                                attrs,
                                                secret.expose_for_adapter(),
                                                false,
                                                "text/plain",
                                            )
                                            .await
                                            .map_err(safe_error)?;
                                    }
                                    Ok(None)
                                }
                                Operation::Delete => {
                                    if let Some(item) = items.first() {
                                        item.delete().await.map_err(safe_error)?;
                                    }
                                    Ok(None)
                                }
                            }
                        })
                        .await
                        .map_err(|_| CredentialError::Unavailable)?
                    })
                })
                .join()
                .map_err(|_| CredentialError::Storage)?
        })
    }
}
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod platform {
    use super::*;
    pub(super) fn operate(
        _: CredentialTarget,
        _: Operation<'_>,
    ) -> Result<Option<Vec<u8>>, CredentialError> {
        Err(CredentialError::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::provider::ProviderPreset;
    #[test]
    #[ignore = "explicit isolated native store CI job only;never touch a developer keychain implicitly"]
    fn native_roundtrip() {
        let store = OsCredentialStore;
        let target = CredentialTarget::for_preset(ProviderPreset::OpenAi);
        // Refuse to overwrite an existing item,even in a misconfigured test env.
        assert!(store.read(target).unwrap().is_none());
        struct Cleanup(CredentialTarget);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = OsCredentialStore.delete(self.0);
            }
        }
        store
            .replace(
                target,
                &Secret::new(b"synthetic-native-first".to_vec()).unwrap(),
            )
            .unwrap();
        let _cleanup = Cleanup(target);
        assert_eq!(
            store.read(target).unwrap().unwrap(),
            b"synthetic-native-first"
        );
        store
            .replace(
                target,
                &Secret::new(b"synthetic-native-rotated".to_vec()).unwrap(),
            )
            .unwrap();
        assert_eq!(
            store.read(target).unwrap().unwrap(),
            b"synthetic-native-rotated"
        );
        store.delete(target).unwrap();
        store.delete(target).unwrap();
        assert!(store.read(target).unwrap().is_none());
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn missing_session_bus_fails_closed_in_isolated_child() {
        const CHILD: &str = "TRULEK_TEST_NO_BUS_CHILD";
        if std::env::var_os(CHILD).is_some() {
            assert!(matches!(
                OsCredentialStore.read(CredentialTarget::for_preset(ProviderPreset::OpenAi)),
                Err(CredentialError::Unavailable)
            ));
            return;
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "chat::native_credentials::tests::missing_session_bus_fails_closed_in_isolated_child"])
            .env(CHILD, "1").env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/trulek-test-bus")
            .status().unwrap();
        assert!(status.success());
    }
}

#[cfg(all(test, target_os = "linux"))]
mod locked_test {
    use super::*;
    use crate::chat::provider::ProviderPreset;
    #[test]
    #[ignore = "explicit isolated Secret Service CI session only"]
    fn native_locked_fails_closed() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let s = secret_service::SecretService::connect(secret_service::EncryptionType::Dh)
                .await
                .unwrap();
            s.get_default_collection()
                .await
                .unwrap()
                .lock()
                .await
                .unwrap();
        });
        assert_eq!(
            OsCredentialStore
                .read(CredentialTarget::for_preset(ProviderPreset::OpenAi))
                .unwrap_err(),
            CredentialError::Locked
        );
    }
}
