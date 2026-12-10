use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

/// Safe provider categories only. Do not put URLs, tokens or raw server bodies in errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Unavailable,
    Auth,
    RateLimit,
    Io,
    Protocol,
    Timeout,
    Cancelled,
    OutputLimit,
}
impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Self::Unavailable => "provider_unavailable",
            Self::Auth => "provider_auth",
            Self::RateLimit => "provider_rate_limit",
            Self::Io => "provider_io",
            Self::Protocol => "provider_protocol",
            Self::Timeout => "timeout",
            Self::Cancelled => "cancelled",
            Self::OutputLimit => "output_limit",
        }
    }
}
#[derive(Clone)]
pub struct Control {
    cancelled: Arc<AtomicBool>,
    deadline: Instant,
    revocations: Vec<Arc<AtomicBool>>,
    // Independent lease,not RuntimeInner:avoids an active-Control ownership cycle.
    _owner: Option<Arc<super::OwnershipLock>>,
}
impl Control {
    pub fn new(timeout: Duration) -> Option<Self> {
        if timeout.is_zero() || timeout > Duration::from_secs(600) {
            return None;
        }
        Some(Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            deadline: Instant::now().checked_add(timeout)?,
            revocations: Vec::new(),
            _owner: None,
        })
    }
    pub(crate) fn retain_owner(mut self, owner: Arc<super::OwnershipLock>) -> Self {
        self._owner = Some(owner);
        self
    }
    pub(crate) fn guarded(&self, revoked: Arc<AtomicBool>) -> Self {
        let mut guarded = self.clone();
        guarded.revocations.push(revoked);
        guarded
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }
    pub fn check(&self) -> Result<(), Failure> {
        if self.cancelled.load(Ordering::SeqCst)
            || self.revocations.iter().any(|r| r.load(Ordering::Acquire))
        {
            Err(Failure::Cancelled)
        } else if Instant::now() >= self.deadline {
            Err(Failure::Timeout)
        } else {
            Ok(())
        }
    }
    pub fn remaining(&self) -> Result<Duration, Failure> {
        self.check()?;
        Ok(self.deadline.saturating_duration_since(Instant::now()))
    }
}
#[derive(Clone, Debug)]
pub struct Context {
    pub locale: String,
    /// Completed text turns only, ordered oldest to newest. No tool/system messages.
    pub history: Vec<(String, String)>,
    pub user_text: String,
}
#[derive(Debug)]
pub enum Chunk {
    Text(String),
    Done,
}
/// Implementations MUST observe control while blocked in I/O, not just between chunks.
/// Disconnect/EOF without Done is Protocol; never infer completion from a socket close.
pub trait TextStream {
    fn next(&mut self, control: &Control) -> Result<Chunk, Failure>;
}
pub trait Provider {
    fn open(&self, context: &Context, control: &Control) -> Result<Box<dyn TextStream>, Failure>;
}
/// Default fail-closed adapter. Real HTTP/credential-store integration is a later gate.
pub struct UnavailableProvider;
impl Provider for UnavailableProvider {
    fn open(&self, _: &Context, _: &Control) -> Result<Box<dyn TextStream>, Failure> {
        Err(Failure::Unavailable)
    }
}

/// Backend-owned, fixed origins only. Custom URLs, HTTP, proxies, headers and
/// credential input are deliberately not part of this metadata type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderPreset {
    OpenAi,
    DeepSeek,
}
impl ProviderPreset {
    /// Canonical HTTPS origin used by backend-owned credential targets only.
    /// Never take a caller-provided origin as transport authorization.
    pub fn origin(self) -> &'static str {
        match self {
            Self::OpenAi => "https://api.openai.com",
            Self::DeepSeek => "https://api.deepseek.com",
        }
    }
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::OpenAi => "open_ai",
            Self::DeepSeek => "deep_seek",
        }
    }
    pub(crate) fn from_stored(value: &str) -> Option<Self> {
        match value {
            "open_ai" => Some(Self::OpenAi),
            "deep_seek" => Some(Self::DeepSeek),
            _ => None,
        }
    }
}

/// Validated non-secret metadata, not provider readiness or permission to send.
/// Private fields and no Deserialize implementation prevent validation bypass.
/// An eventual IPC command must construct it through `new`, not trust raw JSON.
#[derive(Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    preset: ProviderPreset,
    model: String,
}
impl std::fmt::Debug for ProviderConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Even a field intended as non-secret metadata may contain pasted text.
        f.debug_struct("ProviderConfig")
            .field("preset", &self.preset)
            .field("model", &"[REDACTED]")
            .finish()
    }
}
impl ProviderConfig {
    pub fn new(preset: ProviderPreset, model: &str) -> crate::error::Result<Self> {
        // Intentionally conservative ASCII IDs, byte-bounded. Model is a future
        // JSON value, never a URL/path/header. No trimming or inferred fallback.
        if model.is_empty()
            || model.len() > 128
            || !model.as_bytes()[0].is_ascii_alphanumeric()
            || !model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/' | b':'))
            || model.contains("://")
        {
            return Err(crate::error::AppError::new("invalid_request"));
        }
        Ok(Self {
            preset,
            model: model.into(),
        })
    }
    pub fn preset(&self) -> ProviderPreset {
        self.preset
    }
    pub fn model(&self) -> &str {
        &self.model
    }
    pub fn base_url(&self) -> &'static str {
        match self.preset {
            ProviderPreset::OpenAi => "https://api.openai.com/v1",
            ProviderPreset::DeepSeek => "https://api.deepseek.com/v1",
        }
    }
}
