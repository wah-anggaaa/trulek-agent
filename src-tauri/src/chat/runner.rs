use super::{
    provider::{Chunk, Context, Control, Failure, Provider},
    OwnershipLock, Turn, MAX_OUTPUT_BYTES,
};
use crate::{
    error::{AppError, Result},
    storage::Storage,
};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventKind {
    TurnStarted,
    TextDelta { text: String },
    TurnCompleted,
    TurnFailed { code: &'static str },
    TurnCancelled,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub session_id: String,
    pub turn_id: String,
    pub sequence: u32,
    pub kind: EventKind,
}

/// A single bounded, text-only provider turn. No tools, credentials, network fallback or UI mocks.
/// Persist before emitting. A storage error returns immediately; no false completion is emitted.
/// The caller owns the worker and Control; do not hold the desktop-wide mutex while running I/O.
pub fn run_turn(
    store: &mut Storage,
    session_id: &str,
    text: &str,
    provider: &dyn Provider,
    control: &Control,
    emit: impl FnMut(Event),
) -> Result<Turn> {
    let prepared = prepare_turn(store, session_id, text)?;
    run_prepared(store, prepared, provider, control, emit)
}

struct PreparedTurn {
    turn: Turn,
    context: Context,
}
fn prepare_turn(store: &mut Storage, session_id: &str, text: &str) -> Result<PreparedTurn> {
    let session = store.session(session_id)?;
    let turn = store.begin_turn(session_id, text)?;
    let history = match store.completed_context(session_id, text.len()) {
        Ok(history) => history,
        Err(error) => {
            let _ = store.interrupt_turn(&turn.id);
            return Err(error);
        }
    };
    Ok(PreparedTurn {
        turn,
        context: Context {
            locale: session.locale,
            history,
            user_text: text.into(),
            native_read_tool: false,
            native_tool_result: None,
        },
    })
}
fn run_prepared(
    store: &mut Storage,
    prepared: PreparedTurn,
    provider: &dyn Provider,
    control: &Control,
    mut emit: impl FnMut(Event),
) -> Result<Turn> {
    let PreparedTurn { turn, context } = prepared;
    let mut sequence = 0;
    let mut event = |kind| {
        sequence += 1;
        emit(Event {
            session_id: turn.session_id.clone(),
            turn_id: turn.id.clone(),
            sequence,
            kind,
        });
    };
    event(EventKind::TurnStarted);
    let mut failure = control.check().err();
    if failure.is_none() {
        match provider.open(&context, control) {
            Err(cause) => failure = Some(cause),
            Ok(mut stream) => {
                let mut bytes = 0;
                let mut chunks = 0;
                loop {
                    if let Err(cause) = control.check() {
                        failure = Some(cause);
                        break;
                    }
                    let next = stream.next(control);
                    // Cancellation/timeout takes precedence over a simultaneous Done or delta.
                    if let Err(cause) = control.check() {
                        failure = Some(cause);
                        break;
                    }
                    match next {
                        Ok(Chunk::Done) => {
                            if bytes == 0 {
                                failure = Some(Failure::Protocol);
                            }
                            break;
                        }
                        Err(cause) => {
                            failure = Some(cause);
                            break;
                        }
                        Ok(Chunk::ToolCall { .. }) => {
                            failure = Some(Failure::Protocol);
                            break;
                        }
                        Ok(Chunk::Text(delta)) => {
                            chunks += 1;
                            if chunks > 4096 || bytes + delta.len() > MAX_OUTPUT_BYTES {
                                failure = Some(Failure::OutputLimit);
                                break;
                            }
                            if delta.contains('\0') {
                                failure = Some(Failure::Protocol);
                                break;
                            }
                            bytes += delta.len();
                            if !delta.is_empty() {
                                store.append_delta(&turn.id, &delta)?;
                                event(EventKind::TextDelta { text: delta });
                            }
                        }
                    }
                }
            }
        }
    }
    // Also catches an adapter returning an error after its deadline or after cancellation.
    if let Err(cause) = control.check() {
        failure = Some(cause);
    }
    let result = store.finish_turn(&turn.id, failure)?;
    event(match failure {
        None => EventKind::TurnCompleted,
        Some(Failure::Cancelled) => EventKind::TurnCancelled,
        Some(cause) => EventKind::TurnFailed { code: cause.code() },
    });
    Ok(result)
}

// Headless service boundary. Stored in this existing module intentionally: no test-only
// backend, no second HTTP server, and no new frontend/native command in this slice.
use std::{
    collections::HashMap,
    fs::OpenOptions,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    time::Duration,
};

const MAX_ACTIVE_TURNS: usize = 4;
const EVENT_QUEUE_CAPACITY: usize = 64;
struct ActiveTurn {
    id: String,
    control: Control,
}
struct RuntimeInner {
    path: PathBuf,
    active: Mutex<HashMap<String, ActiveTurn>>,
    closed: AtomicBool,
    recovered: usize,
    // Held by every worker's Arc,not just the public handle. Never unlink this file.
    ownership: Arc<OwnershipLock>,
}

/// One headless runtime, bounded to four active provider turns. Multiple runtime/process instances
/// opened with `open` share a cooperative sidecar lock and never recover globally.
/// `open_owned` requires an exclusive lock BEFORE migration/recovery. All workers
/// retain that lock even after the public runtime is dropped. Low-level Storage
/// writers do not participate:these are trusted backend APIs,not a security sandbox.
/// Event sinks must be nonblocking. Neither a stuck sink nor provider can be forcibly killed.
pub struct ChatRuntime {
    inner: Arc<RuntimeInner>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnTicket {
    pub session_id: String,
    pub turn_id: String,
}
/// Keep this handle until the turn finishes. Dropping it requests cancellation, not
/// immediate thread termination. A wait timeout also does NOT release a live worker.
pub struct TurnHandle {
    pub ticket: TurnTicket,
    control: Control,
    result: mpsc::Receiver<Result<Turn>>,
}
impl TurnHandle {
    pub fn cancel(&self) {
        self.control.cancel();
    }
    /// Nonblocking observation only;does not release/consume ownership. Read at
    /// most once after Some;the coordinator caches the result until explicit ack.
    pub fn try_result(&self) -> Option<Result<Turn>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(AppError::new("backend_failed"))),
        }
    }
    /// Ok(Turn), including failed/cancelled turns, acknowledges reservation release.
    /// backend_cleanup_failed means cleanup could not be confirmed. A wait timeout
    /// is only a cancellation request; no desktop mutex is held here.
    pub fn wait(self, timeout: Duration) -> Result<Turn> {
        match self.result.recv_timeout(timeout) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(AppError::new("timeout")),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(AppError::new("backend_failed")),
        }
    }
}
impl Drop for TurnHandle {
    fn drop(&mut self) {
        self.control.cancel();
    }
}

struct WorkerReservation {
    inner: Arc<RuntimeInner>,
    ticket: TurnTicket,
    released: bool,
}
impl WorkerReservation {
    fn release(&mut self, interrupt: bool) -> Result<()> {
        if self.released {
            return Ok(());
        }
        // Target only this worker's ID. This is idempotent and leaves terminal rows
        // untouched; failure leaves a DB running row that blocks unsafe retries.
        let cleanup = if interrupt {
            Storage::open(&self.inner.path)
                .and_then(|store| store.interrupt_turn(&self.ticket.turn_id))
        } else {
            Ok(())
        };
        // Release memory ownership even if durable cleanup fails. The DB guard
        // remains authoritative; never silently recover all running turns.
        let released = if let Ok(mut active) = self.inner.active.lock() {
            if active
                .get(&self.ticket.session_id)
                .is_some_and(|a| a.id == self.ticket.turn_id)
            {
                active.remove(&self.ticket.session_id);
            }
            Ok(())
        } else {
            Err(AppError::new("backend_cleanup_failed"))
        };
        self.released = true;
        cleanup
            .and(released)
            .map_err(|_| AppError::new("backend_cleanup_failed"))
    }
}
impl Drop for WorkerReservation {
    fn drop(&mut self) {
        // Unwind fallback only. Normal completion observes errors explicitly.
        // This does not suppress/redact the process panic hook.
        let _ = self.release(true);
    }
}
impl ChatRuntime {
    /// Trusted app-data path only. Shared ownership,NO restart recovery;preserved
    /// for headless/low-level callers. Conflicts with an exclusive owned runtime.
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_inner(path, false)
    }
    /// Acquire exclusive cooperative ownership before migration/recovery. Recovery
    /// failure returns no runtime and releases the lock;never steal based on PID,
    /// timestamp,timeout or an apparently abandoned running row.
    pub fn open_owned(path: &Path) -> Result<Self> {
        Self::open_inner(path, true)
    }
    fn open_inner(path: &Path, exclusive: bool) -> Result<Self> {
        let path = match std::fs::symlink_metadata(path) {
            Ok(_) => path.canonicalize()?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let parent = path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new("."));
                parent.canonicalize()?.join(
                    path.file_name()
                        .ok_or_else(|| AppError::new("invalid_request"))?,
                )
            }
            Err(e) => return Err(e.into()),
        };
        let mut name = path.as_os_str().to_os_string();
        name.push(".owner.lock");
        let lock_path = PathBuf::from(name);
        if let Ok(meta) = std::fs::symlink_metadata(&lock_path) {
            if !meta.is_file() || meta.file_type().is_symlink() {
                return Err(AppError::new("io"));
            }
        }
        // Protected local app-data directory is a precondition. Never truncate,
        // delete/recreate or put PID/paths/secrets in this persistent sidecar.
        let ownership = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(lock_path)?;
        let lock = if exclusive {
            ownership.try_lock()
        } else {
            ownership.try_lock_shared()
        };
        lock.map_err(|e| match e {
            std::fs::TryLockError::WouldBlock => AppError::new("busy"),
            _ => AppError::new("io"),
        })?;
        let ownership = OwnershipLock::from_locked_file(ownership);
        let store = Storage::open(&path)?;
        let recovered = if exclusive {
            store.interrupt_orphaned_turns()?
        } else {
            0
        };
        drop(store);
        Ok(Self {
            inner: Arc::new(RuntimeInner {
                path,
                active: Mutex::new(HashMap::new()),
                closed: AtomicBool::new(false),
                recovered,
                ownership: Arc::new(ownership),
            }),
        })
    }
    pub fn recovered_count(&self) -> usize {
        self.inner.recovered
    }
    /// Close admission and request cancellation without joining native/provider
    /// work. Return active count,NOT a promise of completed shutdown. Workers keep
    /// the ownership lock until their actual exit,including noncooperating calls.
    pub fn shutdown(&self) -> Result<usize> {
        let active = self
            .inner
            .active
            .lock()
            .map_err(|_| AppError::new("busy"))?;
        self.inner.closed.store(true, Ordering::Release);
        for turn in active.values() {
            turn.control.cancel();
        }
        Ok(active.len())
    }
    /// Cancel without closing admission. Coordinator serializes mutation/restart
    /// admission separately;this does not release live reservations or join.
    pub fn cancel_all(&self) -> Result<usize> {
        let active = self
            .inner
            .active
            .lock()
            .map_err(|_| AppError::new("busy"))?;
        for turn in active.values() {
            turn.control.cancel();
        }
        Ok(active.len())
    }
    pub fn active_count(&self) -> Result<usize> {
        Ok(self
            .inner
            .active
            .lock()
            .map_err(|_| AppError::new("busy"))?
            .len())
    }
    /// Stop is an ID-scoped request. It never frees the reservation before the
    /// provider actually returns; a stale turn ticket cannot stop a newer turn.
    pub fn stop(&self, session_id: &str, turn_id: &str) -> Result<bool> {
        let active = self
            .inner
            .active
            .lock()
            .map_err(|_| AppError::new("busy"))?;
        if let Some(turn) = active.get(session_id).filter(|t| t.id == turn_id) {
            turn.control.cancel();
            Ok(true)
        } else {
            Ok(false)
        }
    }
    /// Preferred transport boundary for native IPC adapters: worker event delivery
    /// never blocks or invokes renderer/application callbacks. Keep both the handle
    /// and receiver alive. On overflow/disconnect request cancellation of this ID;
    /// persisted history and the handle result, NOT event receipt, are authoritative.
    /// A full/disconnected queue may omit even the terminal notification. Drain it
    /// or reload history after acknowledgment; never infer completion from silence.
    pub fn start_buffered(
        &self,
        session_id: &str,
        text: &str,
        provider: Box<dyn Provider + Send>,
        timeout: Duration,
    ) -> Result<(TurnHandle, mpsc::Receiver<Event>)> {
        let (sender, receiver) = mpsc::sync_channel(EVENT_QUEUE_CAPACITY);
        let inner = Arc::clone(&self.inner);
        let handle = self.start(session_id, text, provider, timeout, move |event| {
            let session_id = event.session_id.clone();
            let turn_id = event.turn_id.clone();
            if sender.try_send(event).is_err() {
                // No callback recursion or blocking send; stale IDs cannot cancel
                // work started after terminal reservation release.
                if let Ok(active) = inner.active.lock() {
                    if let Some(turn) = active.get(&session_id).filter(|t| t.id == turn_id) {
                        turn.control.cancel();
                    }
                }
            }
        })?;
        Ok((handle, receiver))
    }
    /// Low-level trusted sink API. Prefer start_buffered for IPC integration.
    pub fn start(
        &self,
        session_id: &str,
        text: &str,
        provider: Box<dyn Provider + Send>,
        timeout: Duration,
        mut emit: impl FnMut(Event) + Send + 'static,
    ) -> Result<TurnHandle> {
        // Control clones retained by detached HTTP/native transport work must
        // keep the OS lock too,even AFTER the turn worker has acknowledged cancel.
        let control = Control::new(timeout)
            .ok_or_else(|| AppError::new("invalid_request"))?
            .retain_owner(Arc::clone(&self.inner.ownership));
        let mut active = self
            .inner
            .active
            .lock()
            .map_err(|_| AppError::new("busy"))?;
        if self.inner.closed.load(Ordering::Acquire) {
            return Err(AppError::new("backend_closed"));
        }
        if active.contains_key(session_id) || active.len() >= MAX_ACTIVE_TURNS {
            return Err(AppError::new("busy"));
        }
        let mut store = Storage::open(&self.inner.path)?;
        // Claim synchronously before returning the ticket. A conflict is rejected
        // without appending a second user message, including across DB connections.
        let prepared = prepare_turn(&mut store, session_id, text)?;
        let ticket = TurnTicket {
            session_id: session_id.into(),
            turn_id: prepared.turn.id.clone(),
        };
        active.insert(
            session_id.into(),
            ActiveTurn {
                id: ticket.turn_id.clone(),
                control: control.clone(),
            },
        );
        let worker_inner = Arc::clone(&self.inner);
        let worker_ticket = ticket.clone();
        let worker_control = control.clone();
        let (sender, result) = mpsc::sync_channel(1);
        let spawned = std::thread::Builder::new()
            .name("trulek-turn".into())
            .spawn(move || {
                let mut reservation = WorkerReservation {
                    inner: worker_inner,
                    ticket: worker_ticket,
                    released: false,
                };
                let mut terminal = None;
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let result = run_prepared(
                        &mut store,
                        prepared,
                        provider.as_ref(),
                        &worker_control,
                        |event| {
                            if matches!(
                                event.kind,
                                EventKind::TurnCompleted
                                    | EventKind::TurnCancelled
                                    | EventKind::TurnFailed { .. }
                            ) {
                                terminal = Some(event);
                            } else {
                                emit(event);
                            }
                        },
                    );
                    // Provider/stream resources have returned before reservation cleanup.
                    // Publish the terminal notification only after the slot is reusable.
                    drop(provider);
                    drop(store);
                    result
                }))
                .unwrap_or_else(|_| Err(AppError::new("backend_failed")));
                let cleanup = reservation.release(result.is_err());
                drop(reservation);
                let result = match cleanup {
                    Ok(()) => {
                        if let Some(event) = terminal.filter(|_| result.is_ok()) {
                            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                emit(event)
                            }))
                            .is_err()
                            {
                                let _ = sender.send(Err(AppError::new("backend_failed")));
                                return;
                            }
                        }
                        result
                    }
                    Err(error) => Err(error),
                };
                let _ = sender.send(result);
            });
        if spawned.is_err() {
            active.remove(session_id);
            drop(active);
            if let Ok(store) = Storage::open(&self.inner.path) {
                let _ = store.interrupt_turn(&ticket.turn_id);
            }
            return Err(AppError::new("backend_failed"));
        }
        drop(active);
        Ok(TurnHandle {
            ticket,
            control,
            result,
        })
    }
}
impl Drop for ChatRuntime {
    fn drop(&mut self) {
        // No join. Inner and cooperative ownership survive until all workers exit.
        let _ = self.shutdown();
    }
}

/// App-owned lifecycle boundary. Trusted Rust injection only;no renderer paths,
/// custom endpoints,activation switches or providers enter this constructor.
pub mod service {
    use super::*;
    use crate::chat::{
        credentials::{CredentialLease, CredentialStore, CredentialVault, Secret},
        provider::{ProviderConfig, ProviderPreset, TextStream},
        MAX_INPUT_BYTES,
    };
    const MAX_TICKETS: usize = 4;
    const POLL_EVENTS: usize = 32;
    /// build must be local/bounded;network belongs in Provider::open on a worker.
    /// Factories separate text transport selection from coordinator ownership.
    pub trait TransportFactory: Send + Sync {
        fn enabled(&self) -> bool;
        fn build(
            &self,
            lease: CredentialLease,
        ) -> std::result::Result<Box<dyn Provider + Send>, Failure>;
    }
    /// Text inference only. No tools or process/file access is granted to model output.
    pub struct LiveTextTransport;
    impl TransportFactory for LiveTextTransport {
        fn enabled(&self) -> bool {
            cfg!(any(target_os = "windows", target_os = "linux"))
        }
        fn build(
            &self,
            lease: CredentialLease,
        ) -> std::result::Result<Box<dyn Provider + Send>, Failure> {
            Ok(Box::new(crate::chat::http::HttpTextProvider::new(lease)?))
        }
    }
    pub struct DisabledTransport;
    impl TransportFactory for DisabledTransport {
        fn enabled(&self) -> bool {
            false
        }
        fn build(
            &self,
            _: CredentialLease,
        ) -> std::result::Result<Box<dyn Provider + Send>, Failure> {
            Err(Failure::Unavailable)
        }
    }
    struct Lifecycle {
        epoch: Arc<AtomicBool>,
        blocked: bool,
    }
    struct Pending {
        handle: TurnHandle,
        events: mpsc::Receiver<Event>,
        outcome: Option<Completion>,
        read: Option<Arc<super::super::read_agent::ReadAccess>>,
        review_staged: bool,
    }
    impl Pending {
        fn refresh(&mut self) {
            if self.outcome.is_none() {
                self.outcome = self.handle.try_result().map(|r| match r {
                    Ok(turn) => Completion::Finished { turn },
                    Err(error) => Completion::Failed { code: error.code },
                });
            }
        }
    }
    #[derive(Clone, Debug, Serialize)]
    #[serde(tag = "status", rename_all = "snake_case")]
    pub enum Completion {
        Finished { turn: Turn },
        Failed { code: &'static str },
    }
    #[derive(Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Poll {
        pub events: Vec<Event>,
        pub outcome: Option<Completion>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub read_approval: Option<super::super::read_agent::ReadApproval>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub change_review: Option<super::super::review_store::ChangeReview>,
    }
    #[derive(Debug, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Status {
        pub config: Option<ProviderConfig>,
        /// Compile-time/backend construction policy,NOT keychain readiness.
        pub live_enabled: bool,
        pub blocked: bool,
        pub closed: bool,
        pub recovered_turns: usize,
        pub pending_tickets: usize,
    }
    /// Never format this object:store/factory may contain secret state.
    pub struct Coordinator<S: CredentialStore, F: TransportFactory> {
        runtime: ChatRuntime,
        vault: CredentialVault<S>,
        factory: F,
        lifecycle: Mutex<Lifecycle>,
        pending: Mutex<HashMap<String, Pending>>,
        reviews: Mutex<super::super::review_store::ReviewStore>,
        closed: Arc<AtomicBool>,
        model_fetching: Arc<AtomicBool>,
    }
    struct ModelAdmission(Arc<AtomicBool>);
    impl Drop for ModelAdmission {
        fn drop(&mut self) {
            self.0.store(false, Ordering::Release);
        }
    }
    struct GuardedProvider {
        provider: Box<dyn Provider + Send>,
        epoch: Arc<AtomicBool>,
        shutdown: Arc<AtomicBool>,
    }
    struct GuardedStream {
        stream: Box<dyn TextStream>,
        control: Control,
    }
    impl Provider for GuardedProvider {
        fn open(
            &self,
            context: &Context,
            control: &Control,
        ) -> std::result::Result<Box<dyn TextStream>, Failure> {
            let guarded = control
                .guarded(self.epoch.clone())
                .guarded(self.shutdown.clone());
            guarded.check()?;
            let stream = self.provider.open(context, &guarded)?;
            guarded.check()?;
            Ok(Box::new(GuardedStream {
                stream,
                control: guarded,
            }))
        }
    }
    impl TextStream for GuardedStream {
        fn next(&mut self, control: &Control) -> std::result::Result<Chunk, Failure> {
            control.check()?;
            self.control.check()?;
            let result = self.stream.next(&self.control);
            control.check()?;
            self.control.check()?;
            result
        }
    }
    fn valid_id(id: &str) -> Result<()> {
        if id.is_empty() || id.len() > 64 || id.contains('\0') {
            Err(AppError::new("invalid_request"))
        } else {
            Ok(())
        }
    }
    impl<S: CredentialStore, F: TransportFactory> Coordinator<S, F> {
        pub fn open(path: &Path, store: S, factory: F) -> Result<Self> {
            Ok(Self {
                runtime: ChatRuntime::open_owned(path)?,
                vault: CredentialVault::new(store),
                factory,
                lifecycle: Mutex::new(Lifecycle {
                    epoch: Arc::new(AtomicBool::new(false)),
                    blocked: false,
                }),
                pending: Mutex::new(HashMap::new()),
                reviews: Mutex::new(super::super::review_store::ReviewStore::default()),
                closed: Arc::new(AtomicBool::new(false)),
                model_fetching: Arc::new(AtomicBool::new(false)),
            })
        }
        fn gate(&self) -> Result<std::sync::MutexGuard<'_, Lifecycle>> {
            let guard = self
                .lifecycle
                .try_lock()
                .map_err(|_| AppError::new("busy"))?;
            if self.closed.load(Ordering::Acquire) {
                return Err(AppError::new("backend_closed"));
            }
            Ok(guard)
        }
        pub fn status(&self) -> Result<Status> {
            // Status is also nonblocking with respect to management operations.
            let state = self
                .lifecycle
                .try_lock()
                .map_err(|_| AppError::new("busy"))?;
            let pending = self.pending.try_lock().map_err(|_| AppError::new("busy"))?;
            Ok(Status {
                config: Storage::open(&self.runtime.inner.path)?.provider_config()?,
                live_enabled: self.factory.enabled(),
                blocked: state.blocked,
                closed: self.closed.load(Ordering::Acquire),
                recovered_turns: self.runtime.recovered_count(),
                pending_tickets: pending.len(),
            })
        }
        fn mutate(
            &self,
            operation: impl FnOnce(&CredentialVault<S>, &mut Storage) -> Result<()>,
        ) -> Result<()> {
            let mut state = self.gate()?;
            // Fail closed even if storage/native write fails. No automatic retry
            // or fresh admission until a subsequent explicit mutation succeeds.
            state.blocked = true;
            state.epoch.store(true, Ordering::Release);
            self.runtime.cancel_all()?;
            self.vault
                .revoke_all()
                .map_err(|e| AppError::new(e.code()))?;
            let mut db = Storage::open(&self.runtime.inner.path)?;
            operation(&self.vault, &mut db)?;
            state.epoch = Arc::new(AtomicBool::new(false));
            state.blocked = false;
            Ok(())
        }
        pub fn set_config(&self, config: ProviderConfig) -> Result<()> {
            self.mutate(|_, db| db.set_provider_config(&config))
        }
        pub fn clear_config(&self) -> Result<()> {
            self.mutate(|_, db| db.clear_provider_config())
        }
        /// Shared revocation path for trusted callers and validated fixed-preset
        /// native management IPC. Never returns a secret or enables transport.
        pub fn replace_key(&self, preset: ProviderPreset, secret: Secret) -> Result<()> {
            self.replace_key_config(ProviderConfig::new(preset, "catalog")?, secret)
        }
        pub fn replace_key_config(&self, config: ProviderConfig, secret: Secret) -> Result<()> {
            self.mutate(|vault, _| {
                vault
                    .replace_for(&config, secret)
                    .map_err(|e| AppError::new(e.code()))
            })
        }
        pub fn delete_key(&self, preset: ProviderPreset) -> Result<()> {
            self.delete_key_config(ProviderConfig::new(preset, "catalog")?)
        }
        pub fn delete_key_config(&self, config: ProviderConfig) -> Result<()> {
            self.mutate(|vault, _| {
                vault
                    .delete_for(&config)
                    .map_err(|e| AppError::new(e.code()))
            })
        }
        /// Explicit catalog request only. No chat admission, history or config mutation.
        pub fn fetch_models(self: &Arc<Self>, preset: ProviderPreset) -> Result<Vec<String>>
        where
            S: 'static,
            F: 'static,
        {
            self.fetch_models_config(ProviderConfig::new(preset, "catalog")?)
        }
        pub fn fetch_models_config(self: &Arc<Self>, config: ProviderConfig) -> Result<Vec<String>>
        where
            S: 'static,
            F: 'static,
        {
            let state = self.gate()?;
            if state.blocked {
                return Err(AppError::new("provider_unavailable"));
            }
            self.model_fetching
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .map_err(|_| AppError::new("busy"))?;
            let admission = ModelAdmission(self.model_fetching.clone());
            let control = Control::new(Duration::from_secs(15))
                .unwrap()
                .guarded(state.epoch.clone())
                .guarded(self.closed.clone())
                .retain_owner(self.runtime.inner.ownership.clone());
            drop(state);
            let this = self.clone();
            let checked = control.clone();
            crate::chat::http::fetch_models(
                control,
                move || {
                    let state = this.gate()?;
                    checked.check().map_err(|e| AppError::new(e.code()))?;
                    if state.blocked {
                        return Err(AppError::new("provider_unavailable"));
                    }
                    let lease = this
                        .vault
                        .resolve_models(config)
                        .map_err(|e| AppError::new(e.code()))?
                        .ok_or_else(|| AppError::new("provider_auth"))?;
                    checked.check().map_err(|e| AppError::new(e.code()))?;
                    Ok(lease)
                },
                admission,
            )
        }
        pub fn start(&self, session_id: &str, text: &str, timeout: Duration) -> Result<TurnTicket> {
            self.start_inner(session_id, text, timeout, None)
        }
        pub fn start_read(
            &self,
            session_id: &str,
            text: &str,
            timeout: Duration,
            roots: Arc<std::collections::HashMap<String, crate::workspace::Workspace>>,
        ) -> Result<TurnTicket> {
            self.start_read_mode(session_id, text, timeout, roots, false)
        }
        pub fn start_read_mode(
            &self,
            session_id: &str,
            text: &str,
            timeout: Duration,
            roots: Arc<std::collections::HashMap<String, crate::workspace::Workspace>>,
            review_only: bool,
        ) -> Result<TurnTicket> {
            valid_id(session_id)?;
            let session = Storage::open(&self.runtime.inner.path)?.session(session_id)?;
            let read = if review_only {
                super::super::read_agent::ReadAccess::new_review(session, roots)?
            } else {
                super::super::read_agent::ReadAccess::new(session, roots)?
            };
            self.start_inner(session_id, text, timeout, Some(read))
        }
        fn start_inner(
            &self,
            session_id: &str,
            text: &str,
            timeout: Duration,
            read: Option<Arc<super::super::read_agent::ReadAccess>>,
        ) -> Result<TurnTicket> {
            valid_id(session_id)?;
            if text.trim().is_empty()
                || text.len() > MAX_INPUT_BYTES
                || text.contains('\0')
                || Control::new(timeout).is_none()
            {
                return Err(AppError::new("invalid_request"));
            }
            let state = self.gate()?;
            if state.blocked {
                return Err(AppError::new("provider_unavailable"));
            }
            // Disabled production returns BEFORE touching native store/history.
            if !self.factory.enabled() {
                return Err(AppError::new("provider_unavailable"));
            }
            let mut pending = self.pending.try_lock().map_err(|_| AppError::new("busy"))?;
            if pending.len() >= MAX_TICKETS {
                return Err(AppError::new("busy"));
            }
            let config = Storage::open(&self.runtime.inner.path)?
                .provider_config()?
                .ok_or_else(|| AppError::new("provider_unavailable"))?;
            let lease = self
                .vault
                .resolve(config)
                .map_err(|e| AppError::new(e.code()))?
                .ok_or_else(|| AppError::new("provider_auth"))?;
            let provider = self
                .factory
                .build(lease)
                .map_err(|e| AppError::new(e.code()))?;
            let provider = match &read {
                Some(access) => access.wrap(provider),
                None => provider,
            };
            let provider = Box::new(GuardedProvider {
                provider,
                epoch: state.epoch.clone(),
                shutdown: self.closed.clone(),
            });
            let (handle, events) = self
                .runtime
                .start_buffered(session_id, text, provider, timeout)?;
            let ticket = handle.ticket.clone();
            pending.insert(
                ticket.turn_id.clone(),
                Pending {
                    handle,
                    events,
                    outcome: None,
                    read,
                    review_staged: false,
                },
            );
            Ok(ticket)
        }
        pub fn stop(&self, session_id: &str, turn_id: &str) -> Result<bool> {
            valid_id(session_id)?;
            valid_id(turn_id)?;
            self.runtime.stop(session_id, turn_id)
        }
        /// Recovery metadata only, bounded by MAX_TICKETS. Does not touch keys,
        /// drain events, acknowledge results or infer worker completion.
        pub fn pending_tickets(&self) -> Result<Vec<TurnTicket>> {
            let pending = self.pending.try_lock().map_err(|_| AppError::new("busy"))?;
            let mut tickets: Vec<_> = pending.values().map(|p| p.handle.ticket.clone()).collect();
            tickets.sort_by(|a, b| a.turn_id.cmp(&b.turn_id));
            Ok(tickets)
        }
        /// Pull-based native delivery,no per-turn forwarding threads/unbounded
        /// webview push queue. At most4 tickets (INCLUDING completed-unacked),
        /// 64frames per ticket,32events per poll. History/result is authoritative.
        pub fn poll(&self, session_id: &str, turn_id: &str) -> Result<Poll> {
            valid_id(session_id)?;
            valid_id(turn_id)?;
            let mut pending = self.pending.try_lock().map_err(|_| AppError::new("busy"))?;
            let p = pending
                .get_mut(turn_id)
                .filter(|p| p.handle.ticket.session_id == session_id)
                .ok_or_else(|| AppError::new("not_found"))?;
            let events = p.events.try_iter().take(POLL_EVENTS).collect();
            p.refresh();
            let change_review = self.stage_review(p)?;
            Ok(Poll {
                events,
                outcome: p.outcome.clone(),
                change_review,
                read_approval: if p.outcome.is_none() {
                    p.read
                        .as_ref()
                        .map(|read| read.pending())
                        .transpose()?
                        .flatten()
                } else {
                    None
                },
            })
        }
        fn stage_review(
            &self,
            pending: &mut Pending,
        ) -> Result<Option<super::super::review_store::ChangeReview>> {
            if !matches!(&pending.outcome, Some(Completion::Finished { turn }) if turn.state == "completed")
            {
                return Ok(None);
            }
            let ticket = &pending.handle.ticket;
            let mut store = self.reviews.try_lock().map_err(|_| AppError::new("busy"))?;
            if !pending.review_staged {
                if let Some(prepared) = pending
                    .read
                    .as_ref()
                    .map(|read| read.take_review())
                    .transpose()?
                    .flatten()
                {
                    store.insert(
                        &ticket.session_id,
                        &ticket.turn_id,
                        &prepared.project_id,
                        prepared.roots,
                        prepared.proposal,
                        std::time::Instant::now(),
                    );
                }
                pending.review_staged = true;
            }
            Ok(store.get(
                &ticket.session_id,
                &ticket.turn_id,
                std::time::Instant::now(),
            ))
        }
        pub fn change_review(
            &self,
            session_id: &str,
            turn_id: &str,
        ) -> Result<Option<super::super::review_store::ChangeReview>> {
            valid_id(session_id)?;
            valid_id(turn_id)?;
            if self.closed.load(Ordering::Acquire) {
                return Err(AppError::new("backend_closed"));
            }
            Ok(self
                .reviews
                .try_lock()
                .map_err(|_| AppError::new("busy"))?
                .get(session_id, turn_id, std::time::Instant::now()))
        }
        /// Called on a bounded filesystem worker, never under the Service lock.
        /// Re-check cache residency/TTL after I/O; no authority survives this call.
        pub fn preflight_change_review(
            &self,
            session_id: &str,
            turn_id: &str,
            proposal_id: &str,
            roots: &super::super::review_store::Roots,
        ) -> Result<super::super::review_store::ChangePreflight> {
            valid_id(session_id)?;
            valid_id(turn_id)?;
            valid_id(proposal_id)?;
            if self.closed.load(Ordering::Acquire) {
                return Err(AppError::new("backend_closed"));
            }
            let job = self
                .reviews
                .try_lock()
                .map_err(|_| AppError::new("busy"))?
                .preflight_job(
                    session_id,
                    turn_id,
                    proposal_id,
                    roots,
                    std::time::Instant::now(),
                )?;
            let result = job.run()?;
            if self.closed.load(Ordering::Acquire) {
                return Err(AppError::new("backend_closed"));
            }
            self.reviews
                .try_lock()
                .map_err(|_| AppError::new("busy"))?
                .preflight_job(
                    session_id,
                    turn_id,
                    proposal_id,
                    roots,
                    std::time::Instant::now(),
                )?;
            Ok(result)
        }
        pub fn request_change_apply(
            &self,
            session_id: &str,
            turn_id: &str,
            proposal_id: &str,
            roots: &super::super::review_store::Roots,
        ) -> Result<super::super::apply_authorization::ApplyRequest> {
            valid_id(session_id)?;
            valid_id(turn_id)?;
            valid_id(proposal_id)?;
            if self.closed.load(Ordering::Acquire) {
                return Err(AppError::new("backend_closed"));
            }
            self.reviews
                .try_lock()
                .map_err(|_| AppError::new("busy"))?
                .request_apply(
                    session_id,
                    turn_id,
                    proposal_id,
                    roots,
                    std::time::Instant::now(),
                )
        }
        pub fn decide_change_apply(
            &self,
            request: &super::super::apply_authorization::ApplyRequest,
            approve: bool,
            roots: &super::super::review_store::Roots,
        ) -> Result<Option<super::super::apply_authorization::AuthorizedCandidate>> {
            valid_id(&request.session_id)?;
            valid_id(&request.turn_id)?;
            valid_id(&request.proposal_id)?;
            valid_id(&request.request_id)?;
            if self.closed.load(Ordering::Acquire) {
                return Err(AppError::new("backend_closed"));
            }
            self.reviews
                .try_lock()
                .map_err(|_| AppError::new("busy"))?
                .decide_apply(request, approve, roots, std::time::Instant::now())
        }
        pub fn decide_change_review(
            &self,
            session_id: &str,
            turn_id: &str,
            proposal_id: &str,
            accept: bool,
            roots: &super::super::review_store::Roots,
        ) -> Result<super::super::review_store::ChangeReview> {
            valid_id(session_id)?;
            valid_id(turn_id)?;
            valid_id(proposal_id)?;
            if self.closed.load(Ordering::Acquire) {
                return Err(AppError::new("backend_closed"));
            }
            self.reviews
                .try_lock()
                .map_err(|_| AppError::new("busy"))?
                .decide(
                    session_id,
                    turn_id,
                    proposal_id,
                    accept,
                    roots,
                    std::time::Instant::now(),
                )
        }
        pub fn decide_read(
            &self,
            session_id: &str,
            turn_id: &str,
            request_id: &str,
            approve: bool,
            roots: &Arc<std::collections::HashMap<String, crate::workspace::Workspace>>,
        ) -> Result<()> {
            valid_id(session_id)?;
            valid_id(turn_id)?;
            valid_id(request_id)?;
            let mut pending = self.pending.try_lock().map_err(|_| AppError::new("busy"))?;
            let p = pending
                .get_mut(turn_id)
                .filter(|p| p.handle.ticket.session_id == session_id)
                .ok_or_else(|| AppError::new("not_found"))?;
            p.refresh();
            if p.outcome.is_some() {
                return Err(AppError::new("not_found"));
            }
            p.read
                .as_ref()
                .ok_or_else(|| AppError::new("permission_denied"))?
                .decide(roots, request_id, approve)
        }
        /// Ack only after actual result receipt,not merely terminal-event receipt.
        /// Explicitly discards any unread events;never releases a live worker.
        pub fn acknowledge(&self, session_id: &str, turn_id: &str) -> Result<()> {
            valid_id(session_id)?;
            valid_id(turn_id)?;
            let mut pending = self.pending.try_lock().map_err(|_| AppError::new("busy"))?;
            let p = pending
                .get_mut(turn_id)
                .filter(|p| p.handle.ticket.session_id == session_id)
                .ok_or_else(|| AppError::new("not_found"))?;
            p.refresh();
            if p.outcome.is_none() {
                return Err(AppError::new("busy"));
            }
            self.stage_review(p)?;
            pending.remove(turn_id);
            Ok(())
        }
        /// Does not acquire lifecycle/native-operation mutex;stop/shutdown remain
        /// available while an OS key operation is blocked. No join or false drain.
        pub fn shutdown(&self) -> Result<usize> {
            self.closed.store(true, Ordering::Release);
            self.runtime.shutdown()
        }
    }
    impl<S: CredentialStore, F: TransportFactory> Drop for Coordinator<S, F> {
        fn drop(&mut self) {
            let _ = self.shutdown();
        }
    }
}
