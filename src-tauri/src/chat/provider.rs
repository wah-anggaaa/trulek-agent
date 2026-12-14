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
pub struct NativeToolResult {
    pub call_id: String,
    pub name: String,
    pub arguments: String,
    pub content: String,
}
#[derive(Clone, Debug)]
pub struct Context {
    pub locale: String,
    /// Completed text turns only, ordered oldest to newest. No tool/system messages.
    pub history: Vec<(String, String)>,
    pub user_text: String,
    /// Exposes only the host-defined read_file tool for this request.
    pub native_read_tool: bool,
    /// A host-produced result for the single approved call in this turn, encoded by the selected provider adapter.
    pub native_tool_result: Option<NativeToolResult>,
}
#[derive(Debug)]
pub enum Chunk {
    Text(String),
    ToolCall {
        id: String,
        name: String,
        arguments: String,
    },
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

/// Stable IDs. Existing OpenAI/DeepSeek credential namespaces remain unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(usize)]
pub enum ProviderPreset {
    OpenAi,
    DeepSeek,
    Anthropic,
    Gemini,
    OpenRouter,
    XAi,
    Groq,
    Mistral,
    Custom,
}
impl ProviderPreset {
    pub const ALL: [Self; 9] = [
        Self::OpenAi,
        Self::DeepSeek,
        Self::Anthropic,
        Self::Gemini,
        Self::OpenRouter,
        Self::XAi,
        Self::Groq,
        Self::Mistral,
        Self::Custom,
    ];
    pub fn origin(self) -> &'static str {
        match self {
            Self::OpenAi => "https://api.openai.com",
            Self::DeepSeek => "https://api.deepseek.com",
            Self::Anthropic => "https://api.anthropic.com",
            Self::Gemini => "https://generativelanguage.googleapis.com",
            Self::OpenRouter => "https://openrouter.ai",
            Self::XAi => "https://api.x.ai",
            Self::Groq => "https://api.groq.com",
            Self::Mistral => "https://api.mistral.ai",
            Self::Custom => "", // Custom origins come ONLY from validated ProviderConfig.
        }
    }
    pub fn base_url(self) -> &'static str {
        match self {
            Self::OpenAi => "https://api.openai.com/v1",
            Self::DeepSeek => "https://api.deepseek.com/v1",
            Self::Anthropic => "https://api.anthropic.com/v1",
            Self::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            Self::OpenRouter => "https://openrouter.ai/api/v1",
            Self::XAi => "https://api.x.ai/v1",
            Self::Groq => "https://api.groq.com/openai/v1",
            Self::Mistral => "https://api.mistral.ai/v1",
            Self::Custom => "",
        }
    }
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::OpenAi => "open_ai",
            Self::DeepSeek => "deep_seek",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
            Self::OpenRouter => "open_router",
            Self::XAi => "x_ai",
            Self::Groq => "groq",
            Self::Mistral => "mistral",
            Self::Custom => "custom",
        }
    }
    pub(crate) fn from_stored(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_str() == value)
    }
}
/// Untrusted IPC/storage input. Always rebuild through ProviderConfig::with_custom.
#[derive(Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CustomInput {
    pub name: String,
    pub base_url: String,
}
#[derive(Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomProvider {
    name: String,
    base_url: String,
}
impl CustomProvider {
    pub fn new(name: &str, base_url: &str) -> crate::error::Result<Self> {
        let bad = || crate::error::AppError::new("invalid_request");
        let name = name.trim();
        if name.is_empty()
            || name.chars().count() > 60
            || name.chars().any(char::is_control)
            || base_url.len() > 512
            || !base_url.is_ascii()
            || base_url.bytes().any(|b| b.is_ascii_whitespace())
            || base_url.contains(['%', '\\', '?', '#', '@'])
        {
            return Err(bad());
        }
        let url = reqwest::Url::parse(base_url).map_err(|_| bad())?;
        let host = url.host_str().ok_or_else(bad)?;
        // Reference-style endpoint policy (OpenCode-like): custom http/https endpoints to
        // any host, including loopback and LAN servers hosting local models. Injection and
        // credential guards stay: no userinfo, query, fragment, escapes, trailing dot or port 0.
        if !matches!(url.scheme(), "https" | "http")
            || !url.username().is_empty()
            || url.password().is_some()
            || host.ends_with('.')
            || url.port() == Some(0)
            || !url
                .path()
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~'))
        {
            return Err(bad());
        }
        Ok(Self {
            name: name.into(),
            base_url: url.as_str().trim_end_matches('/').into(),
        })
    }
    pub fn base_url(&self) -> &str {
        &self.base_url
    }
    pub fn name(&self) -> &str {
        &self.name
    }
}
/// Validated non-secret metadata, never permission to activate inference.
#[derive(Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    preset: ProviderPreset,
    model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    custom: Option<CustomProvider>,
}
impl std::fmt::Debug for ProviderConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProviderConfig")
            .field("preset", &self.preset)
            .field("metadata", &"[REDACTED]")
            .finish()
    }
}
impl ProviderConfig {
    pub fn new(preset: ProviderPreset, model: &str) -> crate::error::Result<Self> {
        Self::with_custom(preset, model, None)
    }
    pub fn with_custom(
        preset: ProviderPreset,
        model: &str,
        custom: Option<CustomInput>,
    ) -> crate::error::Result<Self> {
        let bad = || crate::error::AppError::new("invalid_request");
        if model.is_empty()
            || model.len() > 128
            || !model.as_bytes()[0].is_ascii_alphanumeric()
            || !model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/' | b':'))
            || model.contains("://")
        {
            return Err(bad());
        }
        let custom = match (preset, custom) {
            (ProviderPreset::Custom, Some(c)) => Some(CustomProvider::new(&c.name, &c.base_url)?),
            (ProviderPreset::Custom, None) => {
                return Err(bad());
            }
            (_, Some(_)) => {
                return Err(bad());
            }
            (_, None) => None,
        };
        Ok(Self {
            preset,
            model: model.into(),
            custom,
        })
    }
    pub fn preset(&self) -> ProviderPreset {
        self.preset
    }
    pub fn model(&self) -> &str {
        &self.model
    }
    pub fn custom(&self) -> Option<&CustomProvider> {
        self.custom.as_ref()
    }
    pub fn base_url(&self) -> &str {
        self.custom
            .as_ref()
            .map_or(self.preset.base_url(), |c| c.base_url())
    }
    pub fn origin(&self) -> String {
        reqwest::Url::parse(self.base_url())
            .expect("validated provider base")
            .origin()
            .ascii_serialization()
    }
}

#[cfg(test)]
mod provider_metadata_tests {
    use super::*;
    #[test]
    fn all_presets_have_stable_ids_and_valid_bases() {
        for preset in ProviderPreset::ALL {
            assert_eq!(ProviderPreset::from_stored(preset.as_str()), Some(preset));
            assert_eq!(serde_json::to_value(preset).unwrap(), preset.as_str());
            if preset != ProviderPreset::Custom {
                let config = ProviderConfig::new(preset, "model-id").unwrap();
                assert_eq!(config.origin(), preset.origin());
                assert!(config.custom().is_none());
            }
        }
    }
    #[test]
    fn custom_urls_allow_local_endpoints_but_reject_credentials_and_ambiguous_urls() {
        let c = CustomProvider::new(" My gateway ", "https://API.EXAMPLE.COM:443/api/v1/").unwrap();
        assert_eq!(c.name(), "My gateway");
        assert_eq!(c.base_url(), "https://api.example.com/api/v1");
        for (url, canonical) in [
            ("http://api.example.com/v1", "http://api.example.com/v1"),
            ("http://localhost:11434/v1", "http://localhost:11434/v1"),
            ("http://127.0.0.1:8080/v1", "http://127.0.0.1:8080/v1"),
            ("https://[::1]/v1", "https://[::1]/v1"),
            ("https://gateway.local/v1", "https://gateway.local/v1"),
            ("https://gateway.internal/v1", "https://gateway.internal/v1"),
        ] {
            let accepted = CustomProvider::new("test", url).unwrap();
            assert_eq!(accepted.base_url(), canonical, "{url}");
        }
        for url in [
            "ftp://api.example.com/v1",
            "https://api.example.com./v1",
            "https://key@api.example.com/v1",
            "https://api.example.com/v1?key=secret",
            "https://api.example.com/v1#fragment",
            "https://api.example.com/%2f",
            "https://api.example.com:0/v1",
        ] {
            assert!(CustomProvider::new("test", url).is_err(), "{url}");
        }
        assert!(ProviderConfig::new(ProviderPreset::Custom, "model").is_err());
        assert!(ProviderConfig::with_custom(
            ProviderPreset::OpenAi,
            "model",
            Some(CustomInput {
                name: "test".into(),
                base_url: "https://api.example.com/v1".into()
            })
        )
        .is_err());
    }
}
