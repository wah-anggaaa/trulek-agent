use std::{cell::RefCell, collections::VecDeque, time::Duration};
use trulek_core::{
    chat::{
        provider::{Chunk, Context, Control, Failure, Provider, TextStream, UnavailableProvider},
        runner::{run_turn, ChatRuntime, EventKind},
        AccessMode,
    },
    storage::Storage,
};

struct MockProvider {
    steps: RefCell<VecDeque<std::result::Result<Chunk, Failure>>>,
    contexts: RefCell<Vec<Context>>,
    cancel_on_next: bool,
}
struct MockStream {
    steps: VecDeque<std::result::Result<Chunk, Failure>>,
    cancel: bool,
}
impl Provider for MockProvider {
    fn open(
        &self,
        context: &Context,
        _: &Control,
    ) -> std::result::Result<Box<dyn TextStream>, Failure> {
        self.contexts.borrow_mut().push(context.clone());
        Ok(Box::new(MockStream {
            steps: self.steps.borrow_mut().drain(..).collect(),
            cancel: self.cancel_on_next,
        }))
    }
}
impl TextStream for MockStream {
    fn next(&mut self, control: &Control) -> std::result::Result<Chunk, Failure> {
        if self.cancel {
            control.cancel();
        }
        self.steps.pop_front().unwrap_or(Err(Failure::Protocol))
    }
}
fn provider(steps: Vec<std::result::Result<Chunk, Failure>>) -> MockProvider {
    MockProvider {
        steps: RefCell::new(steps.into()),
        contexts: RefCell::new(Vec::new()),
        cancel_on_next: false,
    }
}
fn control() -> Control {
    Control::new(Duration::from_secs(10)).unwrap()
}
fn store() -> (tempfile::TempDir, Storage) {
    let temp = tempfile::tempdir().unwrap();
    let db = Storage::open(&temp.path().join("chat.db")).unwrap();
    (temp, db)
}
#[test]
fn streams_persisted_unicode_and_orders_events() {
    let (temp, mut db) = store();
    let session = db
        .create_session(None, "Percakapan", "id", AccessMode::Workspace)
        .unwrap();
    let p = provider(vec![
        Ok(Chunk::Text("Halo, ".into())),
        Ok(Chunk::Text("世界!".into())),
        Ok(Chunk::Done),
    ]);
    let mut events = Vec::new();
    let turn = run_turn(&mut db, &session.id, "Bantu saya", &p, &control(), |e| {
        events.push(e)
    })
    .unwrap();
    assert_eq!(turn.state, "completed");
    assert_eq!(turn.assistant_text, "Halo, 世界!");
    assert_eq!(
        events.iter().map(|e| e.sequence).collect::<Vec<_>>(),
        vec![1, 2, 3, 4]
    );
    assert!(matches!(events[0].kind, EventKind::TurnStarted));
    assert!(matches!(events[3].kind, EventKind::TurnCompleted));
    assert!(events
        .iter()
        .all(|e| e.turn_id == turn.id && e.session_id == session.id));
    assert_eq!(p.contexts.borrow()[0].locale, "id");
    drop(db);
    let db = Storage::open(&temp.path().join("chat.db")).unwrap();
    assert_eq!(
        db.list_turns(&session.id, 0).unwrap()[0].assistant_text,
        "Halo, 世界!"
    );
}
#[test]
fn provider_failure_retains_partial_without_false_completion() {
    let (_temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "en", AccessMode::ReadOnly)
        .unwrap();
    let p = provider(vec![Ok(Chunk::Text("partial".into())), Err(Failure::Io)]);
    let mut events = Vec::new();
    let result = run_turn(&mut db, &s.id, "hi", &p, &control(), |e| events.push(e)).unwrap();
    assert_eq!(result.state, "failed");
    assert_eq!(result.assistant_text, "partial");
    assert_eq!(result.error_code.as_deref(), Some("provider_io"));
    assert!(!events
        .iter()
        .any(|e| matches!(e.kind, EventKind::TurnCompleted)));
    assert!(matches!(
        events.last().unwrap().kind,
        EventKind::TurnFailed {
            code: "provider_io"
        }
    ));
}
#[test]
fn cancellation_discards_racing_delta_and_done() {
    let (_temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "id", AccessMode::Workspace)
        .unwrap();
    for chunk in [Chunk::Text("late".into()), Chunk::Done] {
        let mut p = provider(vec![Ok(chunk)]);
        p.cancel_on_next = true;
        let t = run_turn(&mut db, &s.id, "stop", &p, &control(), |_| {}).unwrap();
        assert_eq!(t.state, "cancelled");
        assert!(t.assistant_text.is_empty());
    }
}
#[test]
fn pre_cancel_never_opens_provider() {
    let (_temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "id", AccessMode::Workspace)
        .unwrap();
    let p = provider(vec![]);
    let c = control();
    c.cancel();
    let t = run_turn(&mut db, &s.id, "hi", &p, &c, |_| {}).unwrap();
    assert_eq!(t.state, "cancelled");
    assert!(p.contexts.borrow().is_empty());
}
#[test]
fn expired_control_never_opens_provider() {
    let (_temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "id", AccessMode::Workspace)
        .unwrap();
    let p = provider(vec![]);
    let c = Control::new(Duration::from_millis(1)).unwrap();
    std::thread::sleep(Duration::from_millis(5));
    let t = run_turn(&mut db, &s.id, "hi", &p, &c, |_| {}).unwrap();
    assert_eq!(t.error_code.as_deref(), Some("timeout"));
    assert!(p.contexts.borrow().is_empty());
}
#[test]
fn bounds_response_bytes_and_chunk_count() {
    let (_temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "en", AccessMode::Workspace)
        .unwrap();
    let p = provider(vec![Ok(Chunk::Text("é".repeat(131073)))]);
    let t = run_turn(&mut db, &s.id, "hi", &p, &control(), |_| {}).unwrap();
    assert_eq!(t.error_code.as_deref(), Some("output_limit"));
    assert!(t.assistant_text.is_empty());
    let p = provider((0..4097).map(|_| Ok(Chunk::Text(String::new()))).collect());
    let t = run_turn(&mut db, &s.id, "hi", &p, &control(), |_| {}).unwrap();
    assert_eq!(t.error_code.as_deref(), Some("output_limit"));
}
#[test]
fn eof_empty_response_and_nul_are_not_success() {
    let (_temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "id", AccessMode::Workspace)
        .unwrap();
    for steps in [
        vec![],
        vec![Ok(Chunk::Done)],
        vec![Ok(Chunk::Text("bad\0text".into()))],
    ] {
        let t = run_turn(&mut db, &s.id, "hi", &provider(steps), &control(), |_| {}).unwrap();
        assert_eq!(t.error_code.as_deref(), Some("provider_protocol"));
    }
}
#[test]
fn invalid_input_does_not_store_or_contact_provider() {
    let (_temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "id", AccessMode::Workspace)
        .unwrap();
    let p = provider(vec![]);
    for text in [
        String::new(),
        " \n ".into(),
        "a\0b".into(),
        "a".repeat(65537),
    ] {
        assert_eq!(
            run_turn(&mut db, &s.id, &text, &p, &control(), |_| {})
                .unwrap_err()
                .code,
            "invalid_request"
        );
    }
    assert!(db.list_turns(&s.id, 0).unwrap().is_empty());
    assert!(p.contexts.borrow().is_empty());
}
#[test]
fn only_completed_same_session_turns_enter_context() {
    let (_temp, mut db) = store();
    let a = db
        .create_session(None, "A", "id", AccessMode::Workspace)
        .unwrap();
    let b = db
        .create_session(None, "B", "en", AccessMode::Workspace)
        .unwrap();
    for (s, prompt, steps) in [
        (
            &a,
            "first",
            vec![Ok(Chunk::Text("answer".into())), Ok(Chunk::Done)],
        ),
        (&a, "failed", vec![Err(Failure::Auth)]),
        (
            &b,
            "private",
            vec![Ok(Chunk::Text("other".into())), Ok(Chunk::Done)],
        ),
    ] {
        run_turn(&mut db, &s.id, prompt, &provider(steps), &control(), |_| {}).unwrap();
    }
    let p = provider(vec![Ok(Chunk::Text("next".into())), Ok(Chunk::Done)]);
    run_turn(&mut db, &a.id, "second", &p, &control(), |_| {}).unwrap();
    assert_eq!(
        p.contexts.borrow()[0].history,
        vec![("first".into(), "answer".into())]
    );
}
#[test]
fn sessions_keep_project_identity_when_recents_are_trimmed() {
    let (_temp, mut db) = store();
    let project = db.remember("kept", "/synthetic/kept").unwrap();
    let s = db
        .create_session(Some(&project.id), "Session", "id", AccessMode::Workspace)
        .unwrap();
    for i in 0..25 {
        db.remember("other", &format!("/fixture/{i}")).unwrap();
    }
    assert_eq!(db.snapshot().unwrap().projects.len(), 20);
    assert_eq!(
        db.remember("kept", "/synthetic/kept").unwrap().id,
        project.id
    );
    assert_eq!(db.list_sessions(Some(&project.id), 0).unwrap()[0].id, s.id);
    assert!(db.list_sessions(None, 0).unwrap().is_empty());
}
#[test]
fn default_adapter_fails_closed_and_no_secrets_are_in_errors() {
    let (_temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "id", AccessMode::Workspace)
        .unwrap();
    let t = run_turn(
        &mut db,
        &s.id,
        "hi",
        &UnavailableProvider,
        &control(),
        |_| {},
    )
    .unwrap();
    assert_eq!(t.error_code.as_deref(), Some("provider_unavailable"));
    assert_eq!(t.state, "failed");
    assert!(t.assistant_text.is_empty());
}
#[test]
fn control_rejects_unbounded_timeout() {
    assert!(Control::new(Duration::ZERO).is_none());
    assert!(Control::new(Duration::from_secs(601)).is_none());
}

#[test]
fn refuses_overlapping_turn_and_recovers_only_explicitly() {
    let (temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "id", AccessMode::Workspace)
        .unwrap();
    let conn = rusqlite::Connection::open(temp.path().join("chat.db")).unwrap();
    conn.execute(
        include_str!("../src/chat/sql/begin_turn.sql"),
        rusqlite::params!["existing", s.id, "unfinished"],
    )
    .unwrap();
    drop(db);
    let mut db = Storage::open(&temp.path().join("chat.db")).unwrap();
    let p = provider(vec![]);
    assert_eq!(
        run_turn(&mut db, &s.id, "next", &p, &control(), |_| {})
            .unwrap_err()
            .code,
        "busy"
    );
    assert!(p.contexts.borrow().is_empty());
    assert_eq!(db.interrupt_orphaned_turns().unwrap(), 1);
    assert_eq!(db.turn("existing").unwrap().state, "interrupted");
    assert_eq!(db.interrupt_orphaned_turns().unwrap(), 0);
    let t = run_turn(
        &mut db,
        &s.id,
        "next",
        &UnavailableProvider,
        &control(),
        |_| {},
    )
    .unwrap();
    assert_eq!(t.ordinal, 2);
}
#[test]
fn persisted_delta_is_visible_before_event_and_terminal_is_durable() {
    let (temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "id", AccessMode::Workspace)
        .unwrap();
    let conn = rusqlite::Connection::open(temp.path().join("chat.db")).unwrap();
    let p = provider(vec![Ok(Chunk::Text("durable".into())), Ok(Chunk::Done)]);
    run_turn(&mut db, &s.id, "hi", &p, &control(), |event| {
        let (state, text): (String, String) = conn
            .query_row(
                "SELECT state,assistant_text FROM turns WHERE id=?1",
                [&event.turn_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        match event.kind {
            EventKind::TurnStarted => assert_eq!(state, "running"),
            EventKind::TextDelta { text: delta } => assert_eq!(text, delta),
            EventKind::TurnCompleted => {
                assert_eq!(state, "completed");
                assert_eq!(text, "durable");
            }
            _ => panic!("unexpected event"),
        }
    })
    .unwrap();
}
#[test]
fn storage_failure_never_emits_unpersisted_text_or_completion() {
    let (temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "id", AccessMode::Workspace)
        .unwrap();
    let conn = rusqlite::Connection::open(temp.path().join("chat.db")).unwrap();
    conn.execute_batch("CREATE TRIGGER reject_delta BEFORE UPDATE OF assistant_text ON turns BEGIN SELECT RAISE(ABORT,'test failure'); END;").unwrap();
    let p = provider(vec![Ok(Chunk::Text("not saved".into())), Ok(Chunk::Done)]);
    let mut events = Vec::new();
    assert_eq!(
        run_turn(&mut db, &s.id, "hi", &p, &control(), |e| events.push(e))
            .unwrap_err()
            .code,
        "storage"
    );
    assert_eq!(events.len(), 1);
    assert!(matches!(events[0].kind, EventKind::TurnStarted));
    let t = &db.list_turns(&s.id, 0).unwrap()[0];
    assert!(t.assistant_text.is_empty());
    assert_eq!(t.state, "running");
}
#[test]
fn context_budget_keeps_only_contiguous_recent_suffix() {
    let (_temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "id", AccessMode::Workspace)
        .unwrap();
    let p = provider(vec![Ok(Chunk::Text("a".repeat(200000))), Ok(Chunk::Done)]);
    run_turn(&mut db, &s.id, "first", &p, &control(), |_| {}).unwrap();
    let p = provider(vec![Ok(Chunk::Text("b".repeat(100000))), Ok(Chunk::Done)]);
    run_turn(&mut db, &s.id, "second", &p, &control(), |_| {}).unwrap();
    let p = provider(vec![Ok(Chunk::Text("ok".into())), Ok(Chunk::Done)]);
    run_turn(&mut db, &s.id, "third", &p, &control(), |_| {}).unwrap();
    let c = &p.contexts.borrow()[0];
    assert_eq!(c.history.len(), 1);
    assert_eq!(c.history[0].0, "second");
}
#[test]
fn session_validation_and_bounded_pagination() {
    let (_temp, mut db) = store();
    for (title, locale) in [("", "id"), ("Chat", "xx"), ("bad\nname", "en")] {
        assert!(db
            .create_session(None, title, locale, AccessMode::Workspace)
            .is_err());
    }
    assert!(db
        .create_session(Some("unknown"), "Chat", "id", AccessMode::Workspace)
        .is_err());
    for i in 0..55 {
        db.create_session(None, &format!("Chat {i}"), "id", AccessMode::Workspace)
            .unwrap();
    }
    assert_eq!(db.list_sessions(None, 0).unwrap().len(), 50);
    assert_eq!(db.list_sessions(None, 50).unwrap().len(), 5);
    let s = db.list_sessions(None, 0).unwrap().remove(0);
    for _ in 0..6 {
        let p = provider(vec![Ok(Chunk::Text("a".repeat(200000))), Ok(Chunk::Done)]);
        run_turn(&mut db, &s.id, "hi", &p, &control(), |_| {}).unwrap();
    }
    let page = db.list_turns(&s.id, 0).unwrap();
    assert_eq!(page.len(), 5);
    let next = db
        .list_turns(&s.id, page.last().unwrap().ordinal as u32)
        .unwrap();
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].ordinal, 6);
}

#[test]
fn migrates_existing_v1_database_without_resetting_project_or_language() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("state.db");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(include_str!("../migrations/0001_initial.sql"))
        .unwrap();
    conn.execute(
        "INSERT INTO projects VALUES ('p1','Kept','/synthetic/kept',1)",
        [],
    )
    .unwrap();
    conn.execute("INSERT INTO preferences VALUES ('locale','en')", [])
        .unwrap();
    drop(conn);
    let mut db = Storage::open(&path).unwrap();
    assert_eq!(db.snapshot().unwrap().locale, "en");
    let s = db
        .create_session(Some("p1"), "Chat", "en", AccessMode::Workspace)
        .unwrap();
    assert_eq!(s.project_id.as_deref(), Some("p1"));
    let conn = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(
        conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        3
    );
}

// Raffia-style service tests: real ChatRuntime + real temporary SQLite, fake
// provider only. Gates are explicit channels, not sleeps for worker ordering.
use std::sync::{mpsc, Arc};
struct GatedProvider {
    ready: mpsc::SyncSender<()>,
    release: RefCell<Option<mpsc::Receiver<()>>>,
}
struct GatedStream {
    ready: mpsc::SyncSender<()>,
    release: Option<mpsc::Receiver<()>>,
}
impl Provider for GatedProvider {
    fn open(&self, _: &Context, _: &Control) -> std::result::Result<Box<dyn TextStream>, Failure> {
        Ok(Box::new(GatedStream {
            ready: self.ready.clone(),
            release: self.release.borrow_mut().take(),
        }))
    }
}
impl TextStream for GatedStream {
    fn next(&mut self, _: &Control) -> std::result::Result<Chunk, Failure> {
        if let Some(release) = self.release.take() {
            self.ready.send(()).map_err(|_| Failure::Io)?;
            // Deliberately slow/non-cooperating fake: stop must NOT release the
            // slot until the test gate permits this call to return. Finite bound.
            release
                .recv_timeout(Duration::from_secs(5))
                .map_err(|_| Failure::Timeout)?;
            Ok(Chunk::Text("released".into()))
        } else {
            Ok(Chunk::Done)
        }
    }
}
fn gated() -> (
    Box<dyn Provider + Send>,
    mpsc::Receiver<()>,
    mpsc::SyncSender<()>,
) {
    let (ready_tx, ready) = mpsc::sync_channel(1);
    let (release, release_rx) = mpsc::sync_channel(1);
    (
        Box::new(GatedProvider {
            ready: ready_tx,
            release: RefCell::new(Some(release_rx)),
        }),
        ready,
        release,
    )
}
fn immediate() -> Box<dyn Provider + Send> {
    Box::new(provider(vec![
        Ok(Chunk::Text("answer".into())),
        Ok(Chunk::Done),
    ]))
}
fn wait_bound() -> Duration {
    Duration::from_secs(5)
}

#[test]
fn runtime_rejects_overlap_without_storing_input_and_stop_waits_for_release() {
    let (temp, mut db) = store();
    let a = db
        .create_session(None, "A", "id", AccessMode::Workspace)
        .unwrap();
    let b = db
        .create_session(None, "B", "id", AccessMode::Workspace)
        .unwrap();
    let runtime = ChatRuntime::open(&temp.path().join("chat.db")).unwrap();
    let (p, ready, release) = gated();
    let first = runtime
        .start(&a.id, "first", p, wait_bound(), |_| {})
        .unwrap();
    ready.recv_timeout(wait_bound()).unwrap();
    assert_eq!(
        runtime
            .start(&a.id, "rejected", immediate(), wait_bound(), |_| {})
            .err()
            .unwrap()
            .code,
        "busy"
    );
    assert_eq!(db.list_turns(&a.id, 0).unwrap().len(), 1);
    let other = runtime
        .start(&b.id, "other", immediate(), wait_bound(), |_| {})
        .unwrap();
    assert_eq!(other.wait(wait_bound()).unwrap().state, "completed");
    assert!(runtime.stop(&a.id, &first.ticket.turn_id).unwrap());
    assert_eq!(runtime.active_count().unwrap(), 1);
    assert_eq!(
        runtime
            .start(&a.id, "still rejected", immediate(), wait_bound(), |_| {})
            .err()
            .unwrap()
            .code,
        "busy"
    );
    release.send(()).unwrap();
    let stopped = first.wait(wait_bound()).unwrap();
    assert_eq!(stopped.state, "cancelled");
    assert!(stopped.assistant_text.is_empty());
    assert_eq!(runtime.active_count().unwrap(), 0);
    runtime
        .start(&a.id, "next", immediate(), wait_bound(), |_| {})
        .unwrap()
        .wait(wait_bound())
        .unwrap();
    let turns = db.list_turns(&a.id, 0).unwrap();
    assert_eq!(
        turns
            .iter()
            .map(|t| t.user_text.as_str())
            .collect::<Vec<_>>(),
        vec!["first", "next"]
    );
    assert_eq!(turns[0].assistant_text, "");
    assert_eq!(turns[1].assistant_text, "answer");
}
#[test]
fn runtime_stale_stop_ticket_cannot_cancel_new_turn() {
    let (temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "id", AccessMode::Workspace)
        .unwrap();
    let runtime = ChatRuntime::open(&temp.path().join("chat.db")).unwrap();
    let old = runtime
        .start(&s.id, "first", immediate(), wait_bound(), |_| {})
        .unwrap();
    let old_id = old.ticket.turn_id.clone();
    old.wait(wait_bound()).unwrap();
    let (p, ready, release) = gated();
    let next = runtime
        .start(&s.id, "next", p, wait_bound(), |_| {})
        .unwrap();
    ready.recv_timeout(wait_bound()).unwrap();
    assert!(!runtime.stop(&s.id, &old_id).unwrap());
    assert!(!runtime.stop("other-session", &next.ticket.turn_id).unwrap());
    assert_eq!(runtime.active_count().unwrap(), 1);
    release.send(()).unwrap();
    assert_eq!(next.wait(wait_bound()).unwrap().state, "completed");
}
#[test]
fn runtime_dropped_handle_requests_stop_and_terminal_means_slot_released() {
    let (temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "id", AccessMode::Workspace)
        .unwrap();
    let runtime = Arc::new(ChatRuntime::open(&temp.path().join("chat.db")).unwrap());
    let (p, ready, release) = gated();
    let (done_tx, done) = mpsc::sync_channel(1);
    let observer = Arc::clone(&runtime);
    let handle = runtime
        .start(&s.id, "first", p, wait_bound(), move |event| {
            if matches!(event.kind, EventKind::TurnCancelled) {
                done_tx.send(observer.active_count().unwrap()).unwrap();
            }
        })
        .unwrap();
    ready.recv_timeout(wait_bound()).unwrap();
    drop(handle);
    assert_eq!(runtime.active_count().unwrap(), 1);
    release.send(()).unwrap();
    assert_eq!(done.recv_timeout(wait_bound()).unwrap(), 0);
    assert_eq!(db.list_turns(&s.id, 0).unwrap()[0].state, "cancelled");
}
#[test]
fn runtime_second_instance_uses_database_conflict_guard() {
    let (temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "id", AccessMode::Workspace)
        .unwrap();
    let path = temp.path().join("chat.db");
    let first_runtime = ChatRuntime::open(&path).unwrap();
    let second_runtime = ChatRuntime::open(&path).unwrap();
    let (p, ready, release) = gated();
    let first = first_runtime
        .start(&s.id, "first", p, wait_bound(), |_| {})
        .unwrap();
    ready.recv_timeout(wait_bound()).unwrap();
    assert_eq!(
        second_runtime
            .start(&s.id, "rejected", immediate(), wait_bound(), |_| {})
            .err()
            .unwrap()
            .code,
        "busy"
    );
    assert_eq!(db.list_turns(&s.id, 0).unwrap().len(), 1);
    assert_eq!(second_runtime.active_count().unwrap(), 0);
    release.send(()).unwrap();
    first.wait(wait_bound()).unwrap();
}
#[test]
fn runtime_bounds_workers_and_rejects_without_side_effects() {
    let (temp, mut db) = store();
    let runtime = ChatRuntime::open(&temp.path().join("chat.db")).unwrap();
    let mut live = Vec::new();
    for i in 0..4 {
        let s = db
            .create_session(None, &format!("Chat {i}"), "id", AccessMode::Workspace)
            .unwrap();
        let (p, ready, release) = gated();
        let handle = runtime
            .start(&s.id, "first", p, wait_bound(), |_| {})
            .unwrap();
        ready.recv_timeout(wait_bound()).unwrap();
        live.push((handle, release));
    }
    let extra = db
        .create_session(None, "Extra", "id", AccessMode::Workspace)
        .unwrap();
    assert_eq!(
        runtime
            .start(&extra.id, "rejected", immediate(), wait_bound(), |_| {})
            .err()
            .unwrap()
            .code,
        "busy"
    );
    assert!(db.list_turns(&extra.id, 0).unwrap().is_empty());
    for (handle, release) in live {
        release.send(()).unwrap();
        handle.wait(wait_bound()).unwrap();
    }
    assert_eq!(runtime.active_count().unwrap(), 0);
}
#[test]
fn runtime_storage_failure_interrupts_only_its_turn_and_emits_no_false_terminal() {
    let (temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "id", AccessMode::Workspace)
        .unwrap();
    let path = temp.path().join("chat.db");
    let runtime = ChatRuntime::open(&path).unwrap();
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("CREATE TRIGGER reject_worker_delta BEFORE UPDATE OF assistant_text ON turns BEGIN SELECT RAISE(ABORT,'test'); END;").unwrap();
    let (tx, events) = mpsc::channel();
    let handle = runtime
        .start(&s.id, "first", immediate(), wait_bound(), move |event| {
            tx.send(event).unwrap();
        })
        .unwrap();
    assert_eq!(handle.wait(wait_bound()).unwrap_err().code, "storage");
    assert_eq!(runtime.active_count().unwrap(), 0);
    let events = events.try_iter().collect::<Vec<_>>();
    assert_eq!(events.len(), 1);
    assert!(matches!(events[0].kind, EventKind::TurnStarted));
    assert_eq!(db.list_turns(&s.id, 0).unwrap()[0].state, "interrupted");
    conn.execute_batch("DROP TRIGGER reject_worker_delta;")
        .unwrap();
    assert_eq!(
        runtime
            .start(&s.id, "next", immediate(), wait_bound(), |_| {})
            .unwrap()
            .wait(wait_bound())
            .unwrap()
            .state,
        "completed"
    );
}
#[test]
fn runtime_wait_timeout_does_not_release_noncooperating_worker() {
    let (temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "id", AccessMode::Workspace)
        .unwrap();
    let runtime = ChatRuntime::open(&temp.path().join("chat.db")).unwrap();
    let (p, ready, release) = gated();
    let (done_tx, done) = mpsc::sync_channel(1);
    let handle = runtime
        .start(&s.id, "first", p, wait_bound(), move |event| {
            if matches!(event.kind, EventKind::TurnCancelled) {
                done_tx.send(()).unwrap();
            }
        })
        .unwrap();
    ready.recv_timeout(wait_bound()).unwrap();
    assert_eq!(handle.wait(Duration::ZERO).unwrap_err().code, "timeout");
    assert_eq!(runtime.active_count().unwrap(), 1);
    assert_eq!(
        runtime
            .start(&s.id, "rejected", immediate(), wait_bound(), |_| {})
            .err()
            .unwrap()
            .code,
        "busy"
    );
    release.send(()).unwrap();
    done.recv_timeout(wait_bound()).unwrap();
    assert_eq!(runtime.active_count().unwrap(), 0);
}
#[test]
fn runtime_invalid_timeout_or_input_never_stores_a_turn() {
    let (temp, mut db) = store();
    let s = db
        .create_session(None, "Chat", "id", AccessMode::Workspace)
        .unwrap();
    let runtime = ChatRuntime::open(&temp.path().join("chat.db")).unwrap();
    assert_eq!(
        runtime
            .start(&s.id, "first", immediate(), Duration::ZERO, |_| {})
            .err()
            .unwrap()
            .code,
        "invalid_request"
    );
    assert_eq!(
        runtime
            .start(&s.id, "  ", immediate(), wait_bound(), |_| {})
            .err()
            .unwrap()
            .code,
        "invalid_request"
    );
    assert_eq!(runtime.active_count().unwrap(), 0);
    assert!(db.list_turns(&s.id, 0).unwrap().is_empty());
}

#[test]
fn runtime_provider_failures_keep_partial_text_release_slot_and_allow_next_turn() {
    let (temp, mut db) = store();
    let session = db
        .create_session(None, "Failures", "id", AccessMode::Workspace)
        .unwrap();
    let runtime = ChatRuntime::open(&temp.path().join("chat.db")).unwrap();
    for cause in [
        Failure::Auth,
        Failure::RateLimit,
        Failure::Io,
        Failure::Protocol,
        Failure::Timeout,
    ] {
        let (tx, events) = mpsc::channel();
        let handle = runtime
            .start(
                &session.id,
                "accepted",
                Box::new(provider(vec![
                    Ok(Chunk::Text("partial".into())),
                    Err(cause),
                ])),
                wait_bound(),
                move |event| {
                    tx.send(event).unwrap();
                },
            )
            .unwrap();
        let turn = handle.wait(wait_bound()).unwrap();
        assert_eq!(turn.state, "failed");
        assert_eq!(turn.error_code.as_deref(), Some(cause.code()));
        assert_eq!(turn.assistant_text, "partial");
        assert_eq!(runtime.active_count().unwrap(), 0);
        let events = events.try_iter().collect::<Vec<_>>();
        assert_eq!(events.len(), 3);
        assert!(
            matches!(events.last().unwrap().kind, EventKind::TurnFailed { code } if code == cause.code())
        );
        assert_eq!(
            db.list_turns(&session.id, 0).unwrap().last().unwrap().state,
            "failed"
        );
        assert_eq!(
            runtime
                .start(&session.id, "next", immediate(), wait_bound(), |_| {})
                .unwrap()
                .wait(wait_bound())
                .unwrap()
                .state,
            "completed"
        );
    }
}

#[test]
fn runtime_open_failure_has_safe_terminal_and_releases_reservation() {
    let (temp, mut db) = store();
    let session = db
        .create_session(None, "Unavailable", "en", AccessMode::Workspace)
        .unwrap();
    let runtime = ChatRuntime::open(&temp.path().join("chat.db")).unwrap();
    let (tx, events) = mpsc::channel();
    let turn = runtime
        .start(
            &session.id,
            "first",
            Box::new(UnavailableProvider),
            wait_bound(),
            move |event| {
                tx.send(event).unwrap();
            },
        )
        .unwrap()
        .wait(wait_bound())
        .unwrap();
    assert_eq!(turn.state, "failed");
    assert_eq!(turn.error_code.as_deref(), Some("provider_unavailable"));
    assert_eq!(runtime.active_count().unwrap(), 0);
    let events = events.try_iter().collect::<Vec<_>>();
    assert_eq!(events.len(), 2);
    assert!(matches!(
        events[1].kind,
        EventKind::TurnFailed {
            code: "provider_unavailable"
        }
    ));
    assert_eq!(
        runtime
            .start(&session.id, "next", immediate(), wait_bound(), |_| {})
            .unwrap()
            .wait(wait_bound())
            .unwrap()
            .state,
        "completed"
    );
}

#[test]
fn runtime_drop_cancels_worker_without_claiming_it_has_stopped() {
    let (temp, mut db) = store();
    let session = db
        .create_session(None, "Drop", "id", AccessMode::Workspace)
        .unwrap();
    let path = temp.path().join("chat.db");
    let runtime = ChatRuntime::open(&path).unwrap();
    let (p, ready, release) = gated();
    let handle = runtime
        .start(&session.id, "first", p, wait_bound(), |_| {})
        .unwrap();
    ready.recv_timeout(wait_bound()).unwrap();
    drop(runtime);
    let replacement = ChatRuntime::open(&path).unwrap();
    assert_eq!(
        replacement
            .start(&session.id, "rejected", immediate(), wait_bound(), |_| {})
            .err()
            .unwrap()
            .code,
        "busy"
    );
    assert_eq!(db.list_turns(&session.id, 0).unwrap().len(), 1);
    release.send(()).unwrap();
    assert_eq!(handle.wait(wait_bound()).unwrap().state, "cancelled");
    assert_eq!(
        replacement
            .start(&session.id, "next", immediate(), wait_bound(), |_| {})
            .unwrap()
            .wait(wait_bound())
            .unwrap()
            .state,
        "completed"
    );
}

#[test]
fn runtime_cleanup_failure_is_reported_and_durable_guard_blocks_unsafe_retry() {
    let (temp, mut db) = store();
    let session = db
        .create_session(None, "Cleanup", "id", AccessMode::Workspace)
        .unwrap();
    let other = db
        .create_session(None, "Other", "en", AccessMode::Workspace)
        .unwrap();
    let path = temp.path().join("chat.db");
    let runtime = ChatRuntime::open(&path).unwrap();
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("CREATE TRIGGER reject_delta BEFORE UPDATE OF assistant_text ON turns BEGIN SELECT RAISE(ABORT,'synthetic'); END; CREATE TRIGGER reject_interrupt BEFORE UPDATE OF state ON turns WHEN NEW.state='interrupted' BEGIN SELECT RAISE(ABORT,'synthetic'); END;").unwrap();
    let (tx, events) = mpsc::channel();
    let handle = runtime
        .start(
            &session.id,
            "first",
            immediate(),
            wait_bound(),
            move |event| {
                tx.send(event).unwrap();
            },
        )
        .unwrap();
    assert_eq!(
        handle.wait(wait_bound()).unwrap_err().code,
        "backend_cleanup_failed"
    );
    assert_eq!(runtime.active_count().unwrap(), 0);
    let rows = db.list_turns(&session.id, 0).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].state, "running");
    let events = events.try_iter().collect::<Vec<_>>();
    assert_eq!(events.len(), 1);
    assert!(matches!(events[0].kind, EventKind::TurnStarted));
    conn.execute_batch("DROP TRIGGER reject_delta; DROP TRIGGER reject_interrupt;")
        .unwrap();
    assert_eq!(
        runtime
            .start(
                &session.id,
                "unsafe retry",
                immediate(),
                wait_bound(),
                |_| {}
            )
            .err()
            .unwrap()
            .code,
        "busy"
    );
    assert_eq!(db.list_turns(&session.id, 0).unwrap().len(), 1);
    assert_eq!(
        runtime
            .start(&other.id, "independent", immediate(), wait_bound(), |_| {})
            .unwrap()
            .wait(wait_bound())
            .unwrap()
            .state,
        "completed"
    );
    // Even after storage is fixed, opening/using the runtime must NOT perform
    // blanket orphan recovery. No exclusive process ownership has been acquired.
    assert_eq!(db.list_turns(&session.id, 0).unwrap()[0].state, "running");
}

struct DropObservedProvider {
    dropped: Arc<std::sync::atomic::AtomicBool>,
}
impl Drop for DropObservedProvider {
    fn drop(&mut self) {
        self.dropped
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }
}
impl Provider for DropObservedProvider {
    fn open(&self, _: &Context, _: &Control) -> std::result::Result<Box<dyn TextStream>, Failure> {
        Ok(Box::new(MockStream {
            steps: vec![Ok(Chunk::Text("answer".into())), Ok(Chunk::Done)].into(),
            cancel: false,
        }))
    }
}
#[test]
fn runtime_terminal_observes_provider_drop_and_persisted_completion() {
    let (temp, mut db) = store();
    let session = db
        .create_session(None, "Resources", "id", AccessMode::Workspace)
        .unwrap();
    let path = temp.path().join("chat.db");
    let runtime = Arc::new(ChatRuntime::open(&path).unwrap());
    let dropped = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let observed_drop = Arc::clone(&dropped);
    let observer = Arc::clone(&runtime);
    let session_id = session.id.clone();
    let (tx, observation) = mpsc::sync_channel(1);
    let handle = runtime
        .start(
            &session.id,
            "first",
            Box::new(DropObservedProvider { dropped }),
            wait_bound(),
            move |event| {
                if matches!(event.kind, EventKind::TurnCompleted) {
                    let reader = Storage::open(&path).unwrap();
                    let rows = reader.list_turns(&session_id, 0).unwrap();
                    tx.send((
                        observed_drop.load(std::sync::atomic::Ordering::SeqCst),
                        observer.active_count().unwrap(),
                        rows[0].state.clone(),
                    ))
                    .unwrap();
                }
            },
        )
        .unwrap();
    assert_eq!(handle.wait(wait_bound()).unwrap().state, "completed");
    assert_eq!(
        observation.recv_timeout(wait_bound()).unwrap(),
        (true, 0, "completed".into())
    );
}

#[test]
fn buffered_runtime_orders_events_and_handle_confirms_durable_completion() {
    let (temp, mut db) = store();
    let session = db
        .create_session(None, "Buffered", "id", AccessMode::Workspace)
        .unwrap();
    let runtime = ChatRuntime::open(&temp.path().join("chat.db")).unwrap();
    let (handle, events) = runtime
        .start_buffered(&session.id, "first", immediate(), wait_bound())
        .unwrap();
    let turn_id = handle.ticket.turn_id.clone();
    assert_eq!(handle.wait(wait_bound()).unwrap().state, "completed");
    let events = events.try_iter().collect::<Vec<_>>();
    assert_eq!(
        events.iter().map(|e| e.sequence).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert!(events
        .iter()
        .all(|e| e.turn_id == turn_id && e.session_id == session.id));
    assert!(matches!(events[0].kind, EventKind::TurnStarted));
    assert!(matches!(events[1].kind, EventKind::TextDelta { .. }));
    assert!(matches!(events[2].kind, EventKind::TurnCompleted));
    assert_eq!(
        db.list_turns(&session.id, 0).unwrap()[0].assistant_text,
        "answer"
    );
    assert_eq!(runtime.active_count().unwrap(), 0);
}

#[test]
fn buffered_runtime_overflow_cancels_without_blocking_worker_or_storing_next_input() {
    let (temp, mut db) = store();
    let session = db
        .create_session(None, "Overflow", "en", AccessMode::Workspace)
        .unwrap();
    let runtime = ChatRuntime::open(&temp.path().join("chat.db")).unwrap();
    let mut chunks = (0..128)
        .map(|_| Ok(Chunk::Text("x".into())))
        .collect::<Vec<_>>();
    chunks.push(Ok(Chunk::Done));
    // This test intentionally persists 64 separate deltas. Windows fsync on
    // hosted CI can exceed the short channel-gate bound used by other tests.
    // Keep the queue full deterministically; do not confuse slow storage with
    // the overflow cancellation that this test is meant to exercise.
    let overflow_bound = Duration::from_secs(90);
    let (handle, events) = runtime
        .start_buffered(
            &session.id,
            "first",
            Box::new(provider(chunks)),
            overflow_bound,
        )
        .unwrap();
    // Deliberately do not drain. No timing-dependent sleeps or reader thread.
    let turn = handle.wait(Duration::from_secs(120)).unwrap();
    assert_eq!(turn.state, "cancelled");
    assert_eq!(turn.assistant_text.len(), 64);
    let queued = events.try_iter().collect::<Vec<_>>();
    assert_eq!(queued.len(), 64);
    assert!(queued.iter().all(|e| !matches!(
        e.kind,
        EventKind::TurnCompleted | EventKind::TurnCancelled | EventKind::TurnFailed { .. }
    )));
    assert_eq!(runtime.active_count().unwrap(), 0);
    let rows = db.list_turns(&session.id, 0).unwrap();
    assert_eq!(rows[0].state, "cancelled");
    assert_eq!(rows[0].assistant_text, turn.assistant_text);
    let (next, _events) = runtime
        .start_buffered(&session.id, "next", immediate(), wait_bound())
        .unwrap();
    assert_eq!(next.wait(wait_bound()).unwrap().state, "completed");
}

#[test]
fn buffered_runtime_disconnected_receiver_cancels_only_its_turn() {
    let (temp, mut db) = store();
    let session = db
        .create_session(None, "Disconnect", "id", AccessMode::Workspace)
        .unwrap();
    let other = db
        .create_session(None, "Other", "en", AccessMode::Workspace)
        .unwrap();
    let runtime = ChatRuntime::open(&temp.path().join("chat.db")).unwrap();
    let (p, ready, release) = gated();
    let (handle, events) = runtime
        .start_buffered(&session.id, "first", p, wait_bound())
        .unwrap();
    ready.recv_timeout(wait_bound()).unwrap();
    drop(events);
    let (independent, _events) = runtime
        .start_buffered(&other.id, "other", immediate(), wait_bound())
        .unwrap();
    assert_eq!(independent.wait(wait_bound()).unwrap().state, "completed");
    release.send(()).unwrap();
    let turn = handle.wait(wait_bound()).unwrap();
    assert_eq!(turn.state, "cancelled");
    // One persisted delta can precede detection of the disconnected consumer.
    assert_eq!(turn.assistant_text, "released");
    assert_eq!(runtime.active_count().unwrap(), 0);
    assert_eq!(db.list_turns(&other.id, 0).unwrap()[0].state, "completed");
}

#[test]
fn state_code_constraint_rejects_null_even_on_direct_insert_and_update() {
    let (temp, mut db) = store();
    let session = db
        .create_session(None, "Audit", "id", AccessMode::Workspace)
        .unwrap();
    let conn = rusqlite::Connection::open(temp.path().join("chat.db")).unwrap();
    for state in ["running", "completed", "cancelled", "interrupted", "failed"] {
        for code in [
            None,
            Some("cancelled"),
            Some("interrupted"),
            Some("provider_io"),
            Some("raw-secret"),
        ] {
            let valid = match state {
                "running" | "completed" => code.is_none(),
                "cancelled" => code == Some("cancelled"),
                "interrupted" => code == Some("interrupted"),
                "failed" => matches!(code, Some("cancelled" | "interrupted" | "provider_io")),
                _ => unreachable!(),
            };
            let result = conn.execute("INSERT INTO turns(id,session_id,ordinal,state,user_text,error_code) VALUES ('audit',?1,1,?2,'hi',?3)", rusqlite::params![session.id, state, code]);
            assert_eq!(result.is_ok(), valid, "insert {state} {code:?}");
            conn.execute("DELETE FROM turns WHERE id='audit'", [])
                .unwrap();
            conn.execute("INSERT INTO turns(id,session_id,ordinal,state,user_text) VALUES ('audit',?1,1,'running','hi')", [&session.id]).unwrap();
            let result = conn.execute(
                include_str!("../src/chat/sql/finish_turn.sql"),
                rusqlite::params![state, code, "audit"],
            );
            assert_eq!(result.is_ok(), valid, "update {state} {code:?}");
            conn.execute("DELETE FROM turns WHERE id='audit'", [])
                .unwrap();
        }
    }
}

#[test]
fn v2_integrity_upgrade_preserves_rows_indexes_and_foreign_keys() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("legacy.db");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(include_str!("../migrations/0001_initial.sql"))
        .unwrap();
    conn.execute_batch(include_str!("../migrations/0002_chat.sql"))
        .unwrap();
    conn.execute_batch(
        "INSERT INTO projects VALUES ('p','Kept','/synthetic',1);
        INSERT INTO preferences VALUES ('locale','en');
        INSERT INTO sessions VALUES ('s','p','Audit','en','builtin','workspace',1);
        INSERT INTO turns VALUES ('done','s',1,'completed','question','answer',NULL);
        INSERT INTO turns VALUES ('live','s',2,'running','pending','partial',NULL);",
    )
    .unwrap();
    drop(conn);
    let db = Storage::open(&path).unwrap();
    assert_eq!(db.snapshot().unwrap().locale, "en");
    assert_eq!(db.turn("done").unwrap().assistant_text, "answer");
    assert_eq!(db.turn("live").unwrap().state, "running");
    assert_eq!(db.turn("live").unwrap().assistant_text, "partial");
    assert_eq!(db.session("s").unwrap().project_id.as_deref(), Some("p"));
    drop(db);
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
    assert_eq!(
        conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        3
    );
    for query in [
        "UPDATE turns SET state='cancelled' WHERE id='live'",
        "INSERT INTO turns VALUES ('extra','s',3,'running','hi','',NULL)",
        "INSERT INTO turns VALUES ('dup','s',1,'completed','hi','a',NULL)",
        "DELETE FROM sessions WHERE id='s'",
    ] {
        assert!(conn.execute(query, []).is_err(), "{query}");
    }
    assert!(!conn
        .prepare("PRAGMA foreign_key_check")
        .unwrap()
        .exists([])
        .unwrap());
    assert!(Storage::open(&path).is_ok());
}

#[test]
fn malformed_legacy_state_fails_upgrade_without_repair_or_partial_migration() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("invalid.db");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(include_str!("../migrations/0001_initial.sql"))
        .unwrap();
    conn.execute_batch(include_str!("../migrations/0002_chat.sql"))
        .unwrap();
    conn.execute_batch(
        "INSERT INTO sessions VALUES ('s',NULL,'Audit','id','builtin','workspace',1);
        INSERT INTO turns VALUES ('bad','s',1,'cancelled','hi','kept',NULL);",
    )
    .unwrap();
    assert!(Storage::open(&path).is_err());
    assert_eq!(
        conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert_eq!(
        conn.query_row("SELECT assistant_text FROM turns WHERE id='bad'", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "kept"
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name='turns_v2'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
}

// Backend2 configuration slice: production validation/persistence, not a second
// backend. No network or OS credential store is called by these tests.
#[test]
fn provider_config_is_bounded_metadata_with_fixed_https_origins() {
    use trulek_core::chat::provider::{ProviderConfig, ProviderPreset};
    for (preset, endpoint) in [
        (ProviderPreset::OpenAi, "https://api.openai.com/v1"),
        (ProviderPreset::DeepSeek, "https://api.deepseek.com/v1"),
    ] {
        let config = ProviderConfig::new(preset, "owner/model-v1.2:free").unwrap();
        assert_eq!(config.preset(), preset);
        assert_eq!(config.model(), "owner/model-v1.2:free");
        assert_eq!(config.base_url(), endpoint);
        assert!(!format!("{config:?}").contains(config.model()));
        assert!(ProviderConfig::new(preset, &"m".repeat(128)).is_ok());
        for model in [
            "",
            " ",
            " model",
            "model ",
            "model\n",
            "model\0",
            "m\todel",
            "model?key=value",
            "https://host",
            "../model",
            "-model",
            "é",
        ] {
            let error = ProviderConfig::new(preset, model).unwrap_err();
            assert_eq!(error.code, "invalid_request");
            assert!(!format!("{error:?}").contains("key=value"));
        }
        assert_eq!(
            ProviderConfig::new(preset, &"m".repeat(129))
                .unwrap_err()
                .code,
            "invalid_request"
        );
    }
}

#[test]
fn provider_config_persists_reopens_updates_and_clears_without_touching_chat() {
    use trulek_core::chat::provider::{ProviderConfig, ProviderPreset};
    let (temp, mut db) = store();
    assert!(db.provider_config().unwrap().is_none());
    db.set_locale("en").unwrap();
    let session = db
        .create_session(None, "Kept", "en", AccessMode::ReadOnly)
        .unwrap();
    let first = ProviderConfig::new(ProviderPreset::OpenAi, "gpt-example").unwrap();
    db.set_provider_config(&first).unwrap();
    drop(db);
    let path = temp.path().join("chat.db");
    let mut db = Storage::open(&path).unwrap();
    assert_eq!(db.provider_config().unwrap(), Some(first));
    let second = ProviderConfig::new(ProviderPreset::DeepSeek, "deepseek-chat").unwrap();
    db.set_provider_config(&second).unwrap();
    assert_eq!(db.provider_config().unwrap(), Some(second));
    db.clear_provider_config().unwrap();
    db.clear_provider_config().unwrap();
    assert!(db.provider_config().unwrap().is_none());
    assert_eq!(db.snapshot().unwrap().locale, "en");
    assert_eq!(db.session(&session.id).unwrap().title, "Kept");
    drop(db);
    assert!(Storage::open(&path)
        .unwrap()
        .provider_config()
        .unwrap()
        .is_none());
}

#[test]
fn provider_config_rejects_incomplete_unknown_or_malformed_stored_metadata() {
    let (temp, db) = store();
    let conn = rusqlite::Connection::open(temp.path().join("chat.db")).unwrap();
    for (preset, model) in [
        (Some("open_ai"), None),
        (None, Some("model")),
        (Some("custom_https"), Some("model")),
        (Some("https://untrusted.example"), Some("model")),
        (Some("open_ai"), Some(" bad-model")),
        (Some("deep_seek"), Some("")),
    ] {
        conn.execute(
            "DELETE FROM preferences WHERE key IN ('chat.provider_preset','chat.provider_model')",
            [],
        )
        .unwrap();
        for (key, value) in [
            ("chat.provider_preset", preset),
            ("chat.provider_model", model),
        ] {
            if let Some(value) = value {
                conn.execute(
                    "INSERT INTO preferences(key,value) VALUES (?1,?2)",
                    [key, value],
                )
                .unwrap();
            }
        }
        assert_eq!(db.provider_config().unwrap_err().code, "storage");
    }
}

#[test]
fn provider_config_failed_second_write_rolls_back_both_fields() {
    use trulek_core::chat::provider::{ProviderConfig, ProviderPreset};
    let (temp, mut db) = store();
    let before = ProviderConfig::new(ProviderPreset::OpenAi, "first-model").unwrap();
    db.set_provider_config(&before).unwrap();
    let conn = rusqlite::Connection::open(temp.path().join("chat.db")).unwrap();
    conn.execute_batch("CREATE TRIGGER reject_model_update BEFORE UPDATE ON preferences WHEN NEW.key='chat.provider_model' BEGIN SELECT RAISE(FAIL,'synthetic config failure'); END;").unwrap();
    let after = ProviderConfig::new(ProviderPreset::DeepSeek, "second-model").unwrap();
    assert_eq!(db.set_provider_config(&after).unwrap_err().code, "storage");
    assert_eq!(db.provider_config().unwrap(), Some(before.clone()));
    // A separate reader must also observe the entire old configuration.
    assert_eq!(
        Storage::open(&temp.path().join("chat.db"))
            .unwrap()
            .provider_config()
            .unwrap(),
        Some(before)
    );
}

#[test]
fn saved_provider_metadata_does_not_enable_or_change_the_fail_closed_adapter() {
    use trulek_core::chat::provider::{ProviderConfig, ProviderPreset};
    let (_temp, mut db) = store();
    db.set_provider_config(&ProviderConfig::new(ProviderPreset::OpenAi, "model").unwrap())
        .unwrap();
    let s = db
        .create_session(None, "No inference", "id", AccessMode::Workspace)
        .unwrap();
    let t = run_turn(
        &mut db,
        &s.id,
        "hello",
        &UnavailableProvider,
        &control(),
        |_| {},
    )
    .unwrap();
    assert_eq!(t.error_code.as_deref(), Some("provider_unavailable"));
    assert!(t.assistant_text.is_empty());
}
