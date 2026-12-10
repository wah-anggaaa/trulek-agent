use super::{
    provider::{Chunk, Context, Control, Failure, Provider},
    Turn, MAX_OUTPUT_BYTES,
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
    fs::{File, OpenOptions},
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
    ownership: Arc<File>,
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
