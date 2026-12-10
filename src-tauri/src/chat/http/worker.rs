//! Caller-side deadlines must not join OS DNS/TLS/runtime teardown. Saturated or
//! stuck workers consume their fixed slots;we never spawn replacements/retries.
use super::{Chunk, Control, Failure, TextStream, POLL};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender, TrySendError},
        Arc, OnceLock,
    },
    time::Duration,
};

const WORKERS: usize = 4;
const BUFFERED_FRAMES: usize = 4;
type Task = Box<dyn FnOnce() + Send + 'static>;
struct Slot {
    sender: SyncSender<Task>,
    busy: Arc<AtomicBool>,
}
pub(super) struct Pool {
    slots: Vec<Slot>,
}
impl Pool {
    fn new(count: usize) -> Result<Self, Failure> {
        let mut slots = Vec::new();
        for index in 0..count {
            // One handoff to an idle worker,not an unbounded pending-job queue.
            let (sender, receiver) = sync_channel::<Task>(1);
            let busy = Arc::new(AtomicBool::new(false));
            let flag = busy.clone();
            std::thread::Builder::new()
                .name(format!("trulek-http-{index}"))
                .spawn(move || {
                    while let Ok(task) = receiver.recv() {
                        struct Release(Arc<AtomicBool>);
                        impl Drop for Release {
                            fn drop(&mut self) {
                                self.0.store(false, Ordering::Release);
                            }
                        }
                        let _release = Release(flag.clone());
                        // A panic cannot trigger a replacement-worker storm. HTTP
                        // jobs separately convert their unwind into a safe failure.
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(task));
                    }
                })
                .map_err(|_| Failure::Unavailable)?;
            slots.push(Slot { sender, busy });
        }
        Ok(Self { slots })
    }
    pub(super) fn global() -> Result<Arc<Self>, Failure> {
        static POOL: OnceLock<Result<Arc<Pool>, Failure>> = OnceLock::new();
        POOL.get_or_init(|| Self::new(WORKERS).map(Arc::new))
            .as_ref()
            .cloned()
            .map_err(|e| *e)
    }
    #[cfg(test)]
    pub(super) fn isolated() -> Arc<Self> {
        Arc::new(Self::new(1).unwrap())
    }
    pub(super) fn submit(&self, task: Task) -> Result<(), Failure> {
        let mut task = task;
        for slot in &self.slots {
            if slot
                .busy
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                continue;
            }
            match slot.sender.try_send(task) {
                Ok(()) => return Ok(()),
                // Full/disconnected means the slot must not be advertised as
                // idle. The current job will release it,or it stays offline.
                Err(TrySendError::Full(returned) | TrySendError::Disconnected(returned)) => {
                    task = returned
                }
            }
        }
        Err(Failure::Unavailable)
    }
}

#[derive(Clone)]
pub(super) struct JobControl {
    request: Control,
    abandoned: Arc<AtomicBool>,
}
impl JobControl {
    pub(super) fn guarded(&self, revoked: Arc<AtomicBool>) -> Self {
        Self {
            request: self.request.guarded(revoked),
            abandoned: self.abandoned.clone(),
        }
    }

    pub(super) fn check(&self) -> Result<(), Failure> {
        self.request.check()?;
        if self.abandoned.load(Ordering::Acquire) {
            Err(Failure::Cancelled)
        } else {
            Ok(())
        }
    }
    pub(super) fn remaining(&self) -> Result<Duration, Failure> {
        self.check()?;
        self.request.remaining()
    }
}
pub(super) enum Frame {
    Ready,
    Chunk(Chunk),
    Failed(Failure),
}
#[derive(Clone)]
pub(super) struct Sender {
    sender: SyncSender<Frame>,
    pub(super) control: JobControl,
}
impl Sender {
    pub(super) fn send(&self, mut frame: Frame) -> Result<(), Failure> {
        loop {
            self.control.check()?;
            match self.sender.try_send(frame) {
                Ok(()) => return Ok(()),
                Err(TrySendError::Disconnected(_)) => return Err(Failure::Cancelled),
                Err(TrySendError::Full(returned)) => frame = returned,
            }
            std::thread::sleep(POLL.min(self.control.remaining()?));
        }
    }
}
/// Owns only a bounded receiver and an abort flag,no runtime/thread JoinHandle.
pub(super) struct Frames {
    receiver: Receiver<Frame>,
    control: Control,
    abandoned: Arc<AtomicBool>,
    ready: bool,
    terminal: bool,
}
impl Frames {
    pub(super) fn pipe(control: Control) -> (Self, Sender) {
        let (sender, receiver) = sync_channel(BUFFERED_FRAMES);
        let abandoned = Arc::new(AtomicBool::new(false));
        (
            Self {
                receiver,
                control: control.clone(),
                abandoned: abandoned.clone(),
                ready: false,
                terminal: false,
            },
            Sender {
                sender,
                control: JobControl {
                    request: control,
                    abandoned,
                },
            },
        )
    }
    fn receive(&self, control: &Control) -> Result<Frame, Failure> {
        loop {
            self.control.check()?;
            control.check()?;
            let result = self.receiver.recv_timeout(POLL.min(control.remaining()?));
            control.check()?;
            self.control.check()?;
            match result {
                Ok(Frame::Failed(failure)) => return Err(failure),
                Ok(frame) => return Ok(frame),
                Err(RecvTimeoutError::Disconnected) => return Err(Failure::Io),
                Err(RecvTimeoutError::Timeout) => continue,
            }
        }
    }
    pub(super) fn wait_ready(&mut self, control: &Control) -> Result<(), Failure> {
        match self.receive(control)? {
            Frame::Ready if !self.ready => {
                self.ready = true;
                Ok(())
            }
            _ => Err(Failure::Protocol),
        }
    }
}
impl Drop for Frames {
    fn drop(&mut self) {
        // Do NOT cancel the turn's shared Control:normal Done/drop must remain
        // successful. Only this producer is abandoned;Drop never joins it.
        self.abandoned.store(true, Ordering::Release);
    }
}
impl TextStream for Frames {
    fn next(&mut self, control: &Control) -> Result<Chunk, Failure> {
        if !self.ready || self.terminal {
            return Err(Failure::Protocol);
        }
        let result = match self.receive(control) {
            Ok(Frame::Chunk(chunk)) => Ok(chunk),
            Ok(_) => Err(Failure::Protocol),
            Err(error) => Err(error),
        };
        if result.is_err() || matches!(result, Ok(Chunk::Done)) {
            self.terminal = true;
            self.abandoned.store(true, Ordering::Release);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{Condvar, Mutex},
        time::Instant,
    };
    struct Gate(Arc<(Mutex<bool>, Condvar)>);
    impl Gate {
        fn new() -> Self {
            Self(Arc::new((Mutex::new(false), Condvar::new())))
        }
        fn release(&self) {
            let (lock, cv) = &*self.0;
            *lock.lock().unwrap() = true;
            cv.notify_all();
        }
    }
    impl Drop for Gate {
        fn drop(&mut self) {
            self.release();
        }
    }
    fn hold(gate: Arc<(Mutex<bool>, Condvar)>) {
        let (lock, cv) = &*gate;
        let mut released = lock.lock().unwrap();
        while !*released {
            released = cv.wait(released).unwrap();
        }
    }
    fn control() -> Control {
        Control::new(Duration::from_secs(3)).unwrap()
    }
    fn idle(pool: &Pool) {
        let start = Instant::now();
        while pool.slots.iter().any(|s| s.busy.load(Ordering::Acquire)) {
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "worker did not release after test gate opened"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    fn saturation_has_no_pending_queue_or_replacement_workers() {
        let pool = Pool::new(2).unwrap();
        let gate = Gate::new();
        let (ack, received) = sync_channel(2);
        for _ in 0..2 {
            let blocked = gate.0.clone();
            let ack = ack.clone();
            pool.submit(Box::new(move || {
                ack.send(()).unwrap();
                hold(blocked);
            }))
            .unwrap();
        }
        received.recv_timeout(Duration::from_secs(2)).unwrap();
        received.recv_timeout(Duration::from_secs(2)).unwrap();
        let ran = Arc::new(AtomicBool::new(false));
        for _ in 0..32 {
            let ran = ran.clone();
            assert_eq!(
                pool.submit(Box::new(move || {
                    ran.store(true, Ordering::Release);
                }))
                .unwrap_err(),
                Failure::Unavailable
            );
        }
        assert_eq!(pool.slots.len(), 2);
        assert!(!ran.load(Ordering::Acquire));
        gate.release();
        idle(&pool);
        assert!(!ran.load(Ordering::Acquire));
    }
    #[test]
    fn caller_deadline_and_drop_do_not_join_blocked_initialization() {
        let pool = Pool::isolated();
        let gate = Gate::new();
        let blocked = gate.0.clone();
        let c = Control::new(Duration::from_millis(100)).unwrap();
        let (mut frames, sender) = Frames::pipe(c.clone());
        let (ack, started) = sync_channel(1);
        pool.submit(Box::new(move || {
            let _keep_channel_open = sender;
            ack.send(()).unwrap();
            hold(blocked);
        }))
        .unwrap();
        started.recv_timeout(Duration::from_secs(2)).unwrap();
        let start = Instant::now();
        assert_eq!(frames.wait_ready(&c).unwrap_err(), Failure::Timeout);
        assert!(start.elapsed() < Duration::from_secs(1));
        let start = Instant::now();
        drop(frames);
        assert!(start.elapsed() < Duration::from_millis(250));
        assert_eq!(
            pool.submit(Box::new(|| {})).unwrap_err(),
            Failure::Unavailable
        );
        gate.release();
        idle(&pool);
    }
    #[test]
    fn runtime_shutdown_waiting_for_os_work_stays_on_busy_worker() {
        let pool = Pool::isolated();
        let gate = Gate::new();
        let blocked = gate.0.clone();
        let c = Control::new(Duration::from_millis(100)).unwrap();
        let (mut frames, sender) = Frames::pipe(c.clone());
        let (ack, started) = sync_channel(1);
        pool.submit(Box::new(move || {
            let _keep_channel_open = sender;
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .max_blocking_threads(1)
                .build()
                .unwrap();
            rt.spawn_blocking(move || {
                ack.send(()).unwrap();
                hold(blocked);
            });
            // Reproduces the original hazard:Drop waits for blocking DNS-like
            // work. It must hold this slot,never block the stream consumer.
            drop(rt);
        }))
        .unwrap();
        started.recv_timeout(Duration::from_secs(2)).unwrap();
        let start = Instant::now();
        assert_eq!(frames.wait_ready(&c).unwrap_err(), Failure::Timeout);
        drop(frames);
        assert!(start.elapsed() < Duration::from_secs(1));
        assert_eq!(
            pool.submit(Box::new(|| {})).unwrap_err(),
            Failure::Unavailable
        );
        gate.release();
        idle(&pool);
    }
    #[test]
    fn cancellation_after_ready_is_bounded_while_producer_cannot_progress() {
        let pool = Pool::isolated();
        let gate = Gate::new();
        let blocked = gate.0.clone();
        let c = control();
        let (mut frames, sender) = Frames::pipe(c.clone());
        pool.submit(Box::new(move || {
            sender.send(Frame::Ready).unwrap();
            hold(blocked);
        }))
        .unwrap();
        frames.wait_ready(&c).unwrap();
        c.cancel();
        let start = Instant::now();
        assert_eq!(frames.next(&c).unwrap_err(), Failure::Cancelled);
        drop(frames);
        assert!(start.elapsed() < Duration::from_millis(250));
        assert_eq!(
            pool.submit(Box::new(|| {})).unwrap_err(),
            Failure::Unavailable
        );
        gate.release();
        idle(&pool);
    }
    #[test]
    fn abandoning_one_stream_does_not_cancel_shared_turn_control() {
        let pool = Pool::isolated();
        let gate = Gate::new();
        let blocked = gate.0.clone();
        let c = control();
        let (mut frames, sender) = Frames::pipe(c.clone());
        let producer_control = sender.control.clone();
        pool.submit(Box::new(move || {
            sender.send(Frame::Ready).unwrap();
            hold(blocked);
        }))
        .unwrap();
        frames.wait_ready(&c).unwrap();
        drop(frames);
        assert!(c.check().is_ok());
        assert_eq!(producer_control.check().unwrap_err(), Failure::Cancelled);
        gate.release();
        idle(&pool);
    }
    #[test]
    fn bounded_backpressure_exits_when_consumer_drops() {
        use std::sync::atomic::AtomicUsize;
        let pool = Pool::isolated();
        let c = control();
        let (mut frames, sender) = Frames::pipe(c.clone());
        let count = Arc::new(AtomicUsize::new(0));
        let progress = count.clone();
        let (ack, filled) = sync_channel(1);
        pool.submit(Box::new(move || {
            sender.send(Frame::Ready).unwrap();
            for n in 0..64 {
                if sender
                    .send(Frame::Chunk(Chunk::Text("synthetic".into())))
                    .is_err()
                {
                    break;
                }
                progress.fetch_add(1, Ordering::AcqRel);
                if n + 1 == BUFFERED_FRAMES {
                    ack.send(()).unwrap();
                }
            }
        }))
        .unwrap();
        frames.wait_ready(&c).unwrap();
        filled.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(count.load(Ordering::Acquire), BUFFERED_FRAMES);
        drop(frames);
        idle(&pool);
        assert_eq!(count.load(Ordering::Acquire), BUFFERED_FRAMES);
        assert!(c.check().is_ok());
    }
    #[test]
    fn worker_panic_is_not_completion_and_slot_is_reused_without_respawn() {
        let pool = Pool::isolated();
        let c = control();
        let (mut frames, sender) = Frames::pipe(c.clone());
        let (ids, received) = sync_channel(2);
        let first = ids.clone();
        pool.submit(Box::new(move || {
            let _keep_channel_open = sender;
            first.send(std::thread::current().id()).unwrap();
            panic!("synthetic transport-worker fault");
        }))
        .unwrap();
        let original = received.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(frames.wait_ready(&c).unwrap_err(), Failure::Io);
        idle(&pool);
        pool.submit(Box::new(move || {
            ids.send(std::thread::current().id()).unwrap();
        }))
        .unwrap();
        assert_eq!(
            original,
            received.recv_timeout(Duration::from_secs(2)).unwrap()
        );
        idle(&pool);
    }
    #[test]
    fn done_drop_and_failure_frames_preserve_turn_semantics() {
        let c = control();
        let (mut frames, sender) = Frames::pipe(c.clone());
        sender.send(Frame::Ready).unwrap();
        sender.send(Frame::Chunk(Chunk::Done)).unwrap();
        frames.wait_ready(&c).unwrap();
        assert!(matches!(frames.next(&c).unwrap(), Chunk::Done));
        drop(frames);
        assert!(c.check().is_ok());
        let (mut frames, sender) = Frames::pipe(c.clone());
        sender.send(Frame::Ready).unwrap();
        sender
            .send(Frame::Chunk(Chunk::Text("partial".into())))
            .unwrap();
        sender.send(Frame::Failed(Failure::Protocol)).unwrap();
        frames.wait_ready(&c).unwrap();
        assert!(matches!(frames.next(&c).unwrap(), Chunk::Text(_)));
        assert_eq!(frames.next(&c).unwrap_err(), Failure::Protocol);
        assert_eq!(frames.next(&c).unwrap_err(), Failure::Protocol);
        assert!(c.check().is_ok());
    }
    #[test]
    fn pipe_retains_original_revocation_guard_even_with_unguarded_consumer_control() {
        let c = control();
        let token = Arc::new(AtomicBool::new(false));
        let guarded = c.guarded(token.clone());
        let (mut frames, sender) = Frames::pipe(guarded);
        sender.send(Frame::Ready).unwrap();
        frames.wait_ready(&c).unwrap();
        sender.send(Frame::Chunk(Chunk::Done)).unwrap();
        token.store(true, Ordering::Release);
        assert_eq!(frames.next(&c).unwrap_err(), Failure::Cancelled);
        assert_eq!(
            sender.send(Frame::Chunk(Chunk::Done)).unwrap_err(),
            Failure::Cancelled
        );
        assert!(c.check().is_ok());
    }
    #[test]
    fn disconnect_or_out_of_order_frame_never_means_done() {
        let c = control();
        let (mut frames, sender) = Frames::pipe(c.clone());
        drop(sender);
        assert_eq!(frames.wait_ready(&c).unwrap_err(), Failure::Io);
        let (mut frames, sender) = Frames::pipe(c.clone());
        sender.send(Frame::Chunk(Chunk::Done)).unwrap();
        assert_eq!(frames.wait_ready(&c).unwrap_err(), Failure::Protocol);
    }
}
