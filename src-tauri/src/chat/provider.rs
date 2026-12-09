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
}
impl Control {
    pub fn new(timeout: Duration) -> Option<Self> {
        if timeout.is_zero() || timeout > Duration::from_secs(600) {
            return None;
        }
        Some(Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            deadline: Instant::now().checked_add(timeout)?,
        })
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }
    pub fn check(&self) -> Result<(), Failure> {
        if self.cancelled.load(Ordering::SeqCst) {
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
