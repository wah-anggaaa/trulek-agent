//! Backend-only credential boundary. No OS adapter, IPC or plaintext fallback is
//! registered here. Injected stores are trusted backend code, never user input.
use super::provider::{ProviderConfig, ProviderPreset};
use std::{
    fmt,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use zeroize::Zeroizing;

pub const MAX_CREDENTIAL_BYTES: usize = 4096;

/// Deliberately carries no native error, path, key, URL or server response.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialError {
    InvalidSecret,
    Unavailable,
    Locked,
    Denied,
    Storage,
    Corrupt,
    OriginMismatch,
    Revoked,
}
impl CredentialError {
    pub fn code(self) -> &'static str {
        match self {
            Self::InvalidSecret => "credential_invalid",
            Self::Unavailable => "credential_unavailable",
            Self::Locked => "credential_locked",
            Self::Denied => "credential_denied",
            Self::Storage => "credential_storage",
            Self::Corrupt => "credential_corrupt",
            Self::OriginMismatch => "credential_origin_mismatch",
            Self::Revoked => "credential_revoked",
        }
    }
}
impl fmt::Display for CredentialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}
impl std::error::Error for CredentialError {}

type Result<T> = std::result::Result<T, CredentialError>;

/// Non-Clone, non-serializable owned key. Debug never reveals bytes or length.
/// Owned buffers are zeroized on drop,including rejected inputs. This is NOT
/// protected memory or a guarantee about copies inside OS/HTTP libraries.
/// Native adapters must bound buffers before allocation and scrub native copies.
///
/// ```compile_fail
/// use trulek_core::chat::credentials::Secret;
/// let key = Secret::new(b"synthetic".to_vec()).unwrap();
/// let _copy = key.clone();
/// ```
/// ```compile_fail
/// use trulek_core::chat::credentials::Secret;
/// fn requires_serialize<T: serde::Serialize>() {}
/// requires_serialize::<Secret>();
/// ```
pub struct Secret(Zeroizing<Vec<u8>>);
impl Secret {
    pub fn new(bytes: Vec<u8>) -> Result<Self> {
        let bytes = Zeroizing::new(bytes);
        // Do not trim, normalize, infer prefixes or permit header control bytes.
        // Visible ASCII only: no whitespace, NUL, CR/LF, DEL or Unicode.
        if bytes.is_empty()
            || bytes.len() > MAX_CREDENTIAL_BYTES
            || !bytes.iter().all(|b| (0x21..=0x7e).contains(b))
        {
            return Err(CredentialError::InvalidSecret);
        }
        Ok(Self(bytes))
    }
    /// Native store / HTTP adapter access only. Never log, serialize or persist
    /// this buffer outside the platform credential service. No implicit copies.
    pub fn expose_for_adapter(&self) -> &[u8] {
        &self.0
    }
}
impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret([REDACTED])")
    }
}

/// Only backend fixed presets can construct targets. Stable application namespace
/// and canonical origin account separate providers, not models/projects/paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CredentialTarget {
    preset: ProviderPreset,
    custom_digest: Option<[u8; 32]>,
}
impl CredentialTarget {
    pub fn for_preset(preset: ProviderPreset) -> Self {
        Self {
            preset,
            custom_digest: None,
        }
    }
    pub fn service(self) -> &'static str {
        "ai.trulek.provider.v1"
    }
    pub fn for_config(config: &ProviderConfig) -> Self {
        use sha2::{Digest, Sha256};
        Self {
            preset: config.preset(),
            custom_digest: config
                .custom()
                .map(|c| Sha256::digest(c.base_url().as_bytes()).into()),
        }
    }
    pub fn valid(self) -> bool {
        (self.preset == ProviderPreset::Custom) == self.custom_digest.is_some()
    }
    pub fn account(self) -> String {
        if let Some(digest) = self.custom_digest {
            let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
            return format!("custom:sha256:{hex}");
        }
        format!("{}:{}:443", self.preset.as_str(), self.preset.origin())
    }
    pub fn origin(self) -> &'static str {
        self.preset.origin()
    }
}

/// Implementations must use the selected OS credential store ONLY. No environment,
/// SQLite, config file, subprocess argument or process-global mock fallback.
/// Read MUST bound the native value before copying to this Vec; the vault also
/// validates on read. Locked/unavailable/denied/corrupt are errors,not 'missing'.
/// Replace is one-item atomic (failure preserves the prior key);delete is
/// idempotent and scoped to exactly this service/account. Never embed raw native
/// errors in diagnostics. No automatic retry of an uncertain native write.
pub trait CredentialStore: Send + Sync {
    fn read(&self, target: CredentialTarget) -> Result<Option<Vec<u8>>>;
    /// Separate opt-in permission: GET /models only, never inference/readback IPC.
    fn read_for_models(&self, _: CredentialTarget) -> Result<Option<Vec<u8>>> {
        Err(CredentialError::Unavailable)
    }
    fn replace(&self, target: CredentialTarget, secret: &Secret) -> Result<()>;
    fn delete(&self, target: CredentialTarget) -> Result<()>;
}

/// Explicit fail-closed implementation until native adapters pass their gates.
/// It does not consult env/files/DB,even when credentials might exist elsewhere.
#[derive(Debug)]
pub struct UnavailableCredentialStore;
impl CredentialStore for UnavailableCredentialStore {
    fn read(&self, _: CredentialTarget) -> Result<Option<Vec<u8>>> {
        Err(CredentialError::Unavailable)
    }
    fn replace(&self, _: CredentialTarget, _: &Secret) -> Result<()> {
        Err(CredentialError::Unavailable)
    }
    fn delete(&self, _: CredentialTarget) -> Result<()> {
        Err(CredentialError::Unavailable)
    }
}

/// Holds no metadata DB handle. A key write never changes the active preset/model.
/// Config clearing is separate from key deletion. UI success/readiness is NOT
/// implied by this boundary;each future request must resolve a fresh lease.
pub struct CredentialVault<S: CredentialStore> {
    store: S,
    generations: Mutex<[Arc<AtomicBool>; ProviderPreset::ALL.len()]>,
}
impl<S: CredentialStore> CredentialVault<S> {
    pub fn new(store: S) -> Self {
        Self {
            store,
            generations: Mutex::new(std::array::from_fn(|_| Arc::new(AtomicBool::new(false)))),
        }
    }
    pub fn replace(&self, preset: ProviderPreset, secret: Secret) -> Result<()> {
        let config =
            ProviderConfig::new(preset, "catalog").map_err(|_| CredentialError::InvalidSecret)?;
        self.replace_for(&config, secret)
    }
    pub(crate) fn replace_for(&self, config: &ProviderConfig, secret: Secret) -> Result<()> {
        let preset = config.preset();
        let mut generations = self
            .generations
            .lock()
            .map_err(|_| CredentialError::Storage)?;
        Self::invalidate(&mut generations, preset);
        self.store
            .replace(CredentialTarget::for_config(config), &secret)
    }
    pub fn delete(&self, preset: ProviderPreset) -> Result<()> {
        let config =
            ProviderConfig::new(preset, "catalog").map_err(|_| CredentialError::InvalidSecret)?;
        self.delete_for(&config)
    }
    pub(crate) fn delete_for(&self, config: &ProviderConfig) -> Result<()> {
        let mut generations = self
            .generations
            .lock()
            .map_err(|_| CredentialError::Storage)?;
        Self::invalidate(&mut generations, config.preset());
        self.store.delete(CredentialTarget::for_config(config))
    }
    fn index(preset: ProviderPreset) -> usize {
        preset as usize
    }
    fn invalidate(
        generations: &mut [Arc<AtomicBool>; ProviderPreset::ALL.len()],
        preset: ProviderPreset,
    ) {
        let slot = &mut generations[Self::index(preset)];
        slot.store(true, Ordering::Release);
        *slot = Arc::new(AtomicBool::new(false));
    }
    /// Call BEFORE a trusted config mutation/shutdown. Does not mutate native keys
    /// or metadata. Applies to this vault's existing leases/transports only.
    pub fn revoke_all(&self) -> Result<()> {
        let mut generations = self
            .generations
            .lock()
            .map_err(|_| CredentialError::Storage)?;
        for preset in ProviderPreset::ALL {
            Self::invalidate(&mut generations, preset);
        }
        Ok(())
    }
    /// None is genuine absence only. Reads are never cached,including failures.
    /// Own the validated config snapshot,so changing SQLite later cannot rebind
    /// an in-flight key to a new origin. Mutations through THIS vault revoke old
    /// generations before attempting I/O,including failed/uncertain writes. Fresh
    /// resolve reads actual store state;no retry or cached success is implied.
    /// Other vaults/external edits/low-level SQLite writes do not auto-notify us.
    pub fn resolve(&self, config: ProviderConfig) -> Result<Option<CredentialLease>> {
        self.resolve_with(config, false)
    }
    pub(crate) fn resolve_models(&self, config: ProviderConfig) -> Result<Option<CredentialLease>> {
        self.resolve_with(config, true)
    }
    fn resolve_with(
        &self,
        config: ProviderConfig,
        models_only: bool,
    ) -> Result<Option<CredentialLease>> {
        let generations = self
            .generations
            .lock()
            .map_err(|_| CredentialError::Storage)?;
        let revoked = generations[Self::index(config.preset())].clone();
        let target = CredentialTarget::for_config(&config);
        let bytes = if models_only {
            self.store.read_for_models(target)?
        } else {
            self.store.read(target)?
        };
        match bytes {
            None => Ok(None),
            Some(bytes) => {
                let secret = Secret::new(bytes).map_err(|_| CredentialError::Corrupt)?;
                Ok(Some(CredentialLease {
                    config,
                    secret,
                    revoked,
                }))
            }
        }
    }
}
// Never format a store:an injected/native adapter may contain raw secret state.
impl<S: CredentialStore> fmt::Debug for CredentialVault<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CredentialVault([REDACTED])")
    }
}

/// Immutable config+secret snapshot,not a Serialize/Clone type or IPC response.
/// The eventual HTTP adapter MUST derive origin from its actual parsed URL,not
/// caller/UI strings,disable redirects and avoid credential-bearing diagnostics.
/// This guard alone is NOT evidence of a safe or implemented HTTP transport.
///
/// ```compile_fail
/// use trulek_core::chat::credentials::CredentialLease;
/// fn requires_clone<T: Clone>() {}
/// requires_clone::<CredentialLease>();
/// ```
/// ```compile_fail
/// use trulek_core::chat::credentials::CredentialLease;
/// fn requires_serialize<T: serde::Serialize>() {}
/// requires_serialize::<CredentialLease>();
/// ```
pub struct CredentialLease {
    config: ProviderConfig,
    secret: Secret,
    revoked: Arc<AtomicBool>,
}
impl CredentialLease {
    pub(crate) fn revocation(&self) -> Arc<AtomicBool> {
        self.revoked.clone()
    }
    pub fn config(&self) -> &ProviderConfig {
        &self.config
    }
    pub fn endpoint(&self) -> String {
        format!("{}/chat/completions", self.config.base_url())
    }
    /// Exact canonical HTTPS origin,no URL normalization/userinfo/subdomains.
    /// Full URL,explicit port and differently-cased strings are rejected here;
    /// future transport is responsible for deriving its canonical parsed origin.
    pub fn api_key_for_origin(&self, actual_origin: &str) -> Result<&[u8]> {
        if actual_origin != self.config.origin() {
            return Err(CredentialError::OriginMismatch);
        }
        if self.revoked.load(Ordering::Acquire) {
            return Err(CredentialError::Revoked);
        }
        Ok(self.secret.expose_for_adapter())
    }
}
impl fmt::Debug for CredentialLease {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CredentialLease")
            .field("config", &self.config)
            .field("secret", &self.secret)
            .finish()
    }
}

#[cfg(test)]
mod custom_target_tests {
    use super::*;
    use crate::chat::provider::CustomInput;
    #[derive(Default)]
    struct Memory(Mutex<std::collections::HashMap<String, Vec<u8>>>);
    impl CredentialStore for Memory {
        fn read(&self, t: CredentialTarget) -> Result<Option<Vec<u8>>> {
            Ok(self.0.lock().unwrap().get(&t.account()).cloned())
        }
        fn replace(&self, t: CredentialTarget, s: &Secret) -> Result<()> {
            self.0
                .lock()
                .unwrap()
                .insert(t.account(), s.expose_for_adapter().to_vec());
            Ok(())
        }
        fn delete(&self, t: CredentialTarget) -> Result<()> {
            self.0.lock().unwrap().remove(&t.account());
            Ok(())
        }
    }
    fn config(name: &str, base: &str) -> ProviderConfig {
        ProviderConfig::with_custom(
            ProviderPreset::Custom,
            "test",
            Some(CustomInput {
                name: name.into(),
                base_url: base.into(),
            }),
        )
        .unwrap()
    }
    #[test]
    fn custom_keys_are_bound_to_canonical_full_base_not_name_or_model() {
        let a = config("a", "https://api.example.com/v1/");
        let renamed = config("renamed", "https://API.EXAMPLE.COM:443/v1");
        let b = config("a", "https://api.example.com/other/v1");
        assert_eq!(
            CredentialTarget::for_config(&a),
            CredentialTarget::for_config(&renamed)
        );
        assert_ne!(
            CredentialTarget::for_config(&a),
            CredentialTarget::for_config(&b)
        );
        assert!(!CredentialTarget::for_preset(ProviderPreset::Custom).valid());
        let vault = CredentialVault::new(Memory::default());
        vault
            .replace_for(&a, Secret::new(b"synthetic-custom".to_vec()).unwrap())
            .unwrap();
        assert!(vault.resolve(b).unwrap().is_none());
        let lease = vault.resolve(renamed.clone()).unwrap().unwrap();
        assert_eq!(
            lease.api_key_for_origin("https://api.example.com").unwrap(),
            b"synthetic-custom"
        );
        assert_eq!(
            lease
                .api_key_for_origin("https://evil.example.com")
                .unwrap_err(),
            CredentialError::OriginMismatch
        );
        vault.delete_for(&renamed).unwrap();
        assert_eq!(
            lease
                .api_key_for_origin("https://api.example.com")
                .unwrap_err(),
            CredentialError::Revoked
        );
        assert!(vault.resolve(a).unwrap().is_none());
    }
}
