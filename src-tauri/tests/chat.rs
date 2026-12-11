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
    let owned = ChatRuntime::open_owned(&temp.path().join("chat.db")).unwrap();
    assert_eq!(owned.recovered_count(), 1);
    assert_eq!(db.turn("existing").unwrap().state, "interrupted");
    drop(owned);
    let owned = ChatRuntime::open_owned(&temp.path().join("chat.db")).unwrap();
    assert_eq!(owned.recovered_count(), 0);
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

// In-memory fault injection only. This mock is NOT an OS credential backend and
// must never be selected by application startup,IPC,environment or config flags.
mod credential_boundary {
    use super::{control, run_turn, store, AccessMode, UnavailableProvider};
    use std::{
        collections::BTreeMap,
        sync::{Arc, Mutex},
    };
    use trulek_core::chat::{
        credentials::{
            CredentialError, CredentialStore, CredentialTarget, CredentialVault, Secret,
            UnavailableCredentialStore, MAX_CREDENTIAL_BYTES,
        },
        provider::{ProviderConfig, ProviderPreset},
    };

    #[derive(Debug, Default)]
    struct State {
        values: BTreeMap<(&'static str, String), Vec<u8>>,
        calls: Vec<(&'static str, CredentialTarget)>,
        read_error: Option<CredentialError>,
        write_error: Option<CredentialError>,
        delete_error: Option<CredentialError>,
    }
    #[derive(Clone, Debug, Default)]
    struct MockStore(Arc<Mutex<State>>);
    impl MockStore {
        fn seed(&self, preset: ProviderPreset, bytes: &[u8]) {
            let target = CredentialTarget::for_preset(preset);
            self.0
                .lock()
                .unwrap()
                .values
                .insert((target.service(), target.account()), bytes.to_vec());
        }
    }
    impl CredentialStore for MockStore {
        fn read(&self, target: CredentialTarget) -> Result<Option<Vec<u8>>, CredentialError> {
            let mut state = self.0.lock().unwrap();
            state.calls.push(("read", target));
            if let Some(error) = state.read_error {
                return Err(error);
            }
            Ok(state
                .values
                .get(&(target.service(), target.account()))
                .cloned())
        }
        fn replace(
            &self,
            target: CredentialTarget,
            secret: &Secret,
        ) -> Result<(), CredentialError> {
            let mut state = self.0.lock().unwrap();
            state.calls.push(("replace", target));
            if let Some(error) = state.write_error {
                return Err(error);
            }
            state.values.insert(
                (target.service(), target.account()),
                secret.expose_for_adapter().to_vec(),
            );
            Ok(())
        }
        fn delete(&self, target: CredentialTarget) -> Result<(), CredentialError> {
            let mut state = self.0.lock().unwrap();
            state.calls.push(("delete", target));
            if let Some(error) = state.delete_error {
                return Err(error);
            }
            state.values.remove(&(target.service(), target.account()));
            Ok(())
        }
    }
    fn config(preset: ProviderPreset) -> ProviderConfig {
        ProviderConfig::new(preset, "test-model").unwrap()
    }
    fn secret(value: &str) -> Secret {
        Secret::new(value.as_bytes().to_vec()).unwrap()
    }
    fn read_key(vault: &CredentialVault<MockStore>, preset: ProviderPreset) -> Option<Vec<u8>> {
        vault
            .resolve(config(preset))
            .unwrap()
            .map(|lease| lease.api_key_for_origin(preset.origin()).unwrap().to_vec())
    }

    #[test]
    fn secret_validates_every_byte_without_trimming_or_header_injection() {
        for b in 0..=u8::MAX {
            let result = Secret::new(vec![b]);
            if (0x21..=0x7e).contains(&b) {
                assert_eq!(result.unwrap().expose_for_adapter(), &[b]);
            } else {
                assert_eq!(result.unwrap_err(), CredentialError::InvalidSecret);
            }
        }
        for bad in [
            "",
            " padded",
            "padded ",
            "a\r\nb",
            "Bearer token",
            "a\0b",
            "鍵",
        ] {
            assert_eq!(
                Secret::new(bad.as_bytes().to_vec()).unwrap_err(),
                CredentialError::InvalidSecret
            );
        }
        assert_eq!(secret("sk-._~+/=123").expose_for_adapter(), b"sk-._~+/=123");
    }

    #[test]
    fn secret_is_byte_bounded_and_diagnostics_hide_content_and_length() {
        let small = secret("sensitive-marker");
        let large = Secret::new(vec![b'X'; MAX_CREDENTIAL_BYTES]).unwrap();
        assert_eq!(format!("{small:?}"), "Secret([REDACTED])");
        assert_eq!(format!("{small:?}"), format!("{large:?}"));
        assert_eq!(
            Secret::new(vec![b'X'; MAX_CREDENTIAL_BYTES + 1]).unwrap_err(),
            CredentialError::InvalidSecret
        );
    }

    #[test]
    fn targets_have_fixed_origin_specific_identity_not_model_or_project() {
        let openai = CredentialTarget::for_preset(ProviderPreset::OpenAi);
        let deepseek = CredentialTarget::for_preset(ProviderPreset::DeepSeek);
        assert_eq!(openai.service(), "ai.trulek.provider.v1");
        assert_eq!(deepseek.service(), openai.service());
        assert_eq!(openai.account(), "open_ai:https://api.openai.com:443");
        assert_eq!(deepseek.account(), "deep_seek:https://api.deepseek.com:443");
        assert_ne!(openai, deepseek);
        assert_ne!(openai.origin(), deepseek.origin());
        for preset in [ProviderPreset::OpenAi, ProviderPreset::DeepSeek] {
            assert_eq!(config(preset).base_url(), format!("{}/v1", preset.origin()));
            assert_eq!(
                CredentialTarget::for_preset(preset).origin(),
                preset.origin()
            );
        }
    }

    #[test]
    fn missing_is_not_an_error_or_inferred_provider_fallback() {
        let backend = MockStore::default();
        backend.seed(ProviderPreset::OpenAi, b"other-provider-only");
        let vault = CredentialVault::new(backend.clone());
        assert!(vault
            .resolve(config(ProviderPreset::DeepSeek))
            .unwrap()
            .is_none());
        assert_eq!(
            backend.0.lock().unwrap().calls,
            vec![(
                "read",
                CredentialTarget::for_preset(ProviderPreset::DeepSeek)
            )]
        );
    }

    #[test]
    fn writes_and_reads_are_separate_for_each_origin() {
        let vault = CredentialVault::new(MockStore::default());
        vault
            .replace(ProviderPreset::OpenAi, secret("openai-synthetic"))
            .unwrap();
        vault
            .replace(ProviderPreset::DeepSeek, secret("deepseek-synthetic"))
            .unwrap();
        assert_eq!(
            read_key(&vault, ProviderPreset::OpenAi).unwrap(),
            b"openai-synthetic"
        );
        assert_eq!(
            read_key(&vault, ProviderPreset::DeepSeek).unwrap(),
            b"deepseek-synthetic"
        );
    }

    #[test]
    fn successful_rotation_revokes_prior_leases_and_changes_future_reads() {
        let vault = CredentialVault::new(MockStore::default());
        vault
            .replace(ProviderPreset::OpenAi, secret("before"))
            .unwrap();
        let existing = vault
            .resolve(config(ProviderPreset::OpenAi))
            .unwrap()
            .unwrap();
        vault
            .replace(ProviderPreset::OpenAi, secret("after"))
            .unwrap();
        assert_eq!(read_key(&vault, ProviderPreset::OpenAi).unwrap(), b"after");
        assert_eq!(
            existing
                .api_key_for_origin(ProviderPreset::OpenAi.origin())
                .unwrap_err(),
            CredentialError::Revoked
        );
    }

    #[test]
    fn failed_mock_rotation_preserves_old_value_and_is_not_retried() {
        let backend = MockStore::default();
        backend.seed(ProviderPreset::OpenAi, b"retained");
        backend.0.lock().unwrap().write_error = Some(CredentialError::Denied);
        let vault = CredentialVault::new(backend.clone());
        assert_eq!(
            vault
                .replace(ProviderPreset::OpenAi, secret("rejected"))
                .unwrap_err(),
            CredentialError::Denied
        );
        assert_eq!(
            read_key(&vault, ProviderPreset::OpenAi).unwrap(),
            b"retained"
        );
        assert_eq!(
            backend
                .0
                .lock()
                .unwrap()
                .calls
                .iter()
                .filter(|(op, _)| *op == "replace")
                .count(),
            1
        );
    }

    #[test]
    fn delete_is_scoped_and_idempotent() {
        let vault = CredentialVault::new(MockStore::default());
        vault
            .replace(ProviderPreset::OpenAi, secret("delete-me"))
            .unwrap();
        vault
            .replace(ProviderPreset::DeepSeek, secret("keep-me"))
            .unwrap();
        vault.delete(ProviderPreset::OpenAi).unwrap();
        vault.delete(ProviderPreset::OpenAi).unwrap();
        assert!(read_key(&vault, ProviderPreset::OpenAi).is_none());
        assert_eq!(
            read_key(&vault, ProviderPreset::DeepSeek).unwrap(),
            b"keep-me"
        );
    }

    #[test]
    fn failed_delete_does_not_claim_absence_or_retry() {
        let backend = MockStore::default();
        backend.seed(ProviderPreset::DeepSeek, b"still-present");
        backend.0.lock().unwrap().delete_error = Some(CredentialError::Locked);
        let vault = CredentialVault::new(backend.clone());
        assert_eq!(
            vault.delete(ProviderPreset::DeepSeek).unwrap_err(),
            CredentialError::Locked
        );
        assert_eq!(
            read_key(&vault, ProviderPreset::DeepSeek).unwrap(),
            b"still-present"
        );
        assert_eq!(
            backend
                .0
                .lock()
                .unwrap()
                .calls
                .iter()
                .filter(|(op, _)| *op == "delete")
                .count(),
            1
        );
    }

    #[test]
    fn all_store_failures_propagate_for_each_operation_without_fallback() {
        for error in [
            CredentialError::Unavailable,
            CredentialError::Locked,
            CredentialError::Denied,
            CredentialError::Storage,
            CredentialError::Corrupt,
        ] {
            let backend = MockStore::default();
            backend.seed(ProviderPreset::OpenAi, b"must-not-return");
            {
                let mut state = backend.0.lock().unwrap();
                state.read_error = Some(error);
                state.write_error = Some(error);
                state.delete_error = Some(error);
            }
            let vault = CredentialVault::new(backend.clone());
            assert_eq!(
                vault.resolve(config(ProviderPreset::OpenAi)).unwrap_err(),
                error
            );
            assert_eq!(
                vault
                    .replace(ProviderPreset::OpenAi, secret("new"))
                    .unwrap_err(),
                error
            );
            assert_eq!(vault.delete(ProviderPreset::OpenAi).unwrap_err(), error);
            assert_eq!(backend.0.lock().unwrap().calls.len(), 3);
        }
    }

    #[test]
    fn reads_revalidate_corrupt_or_oversized_store_values() {
        for bytes in [
            vec![],
            b"line\r\ninjection".to_vec(),
            vec![0xff],
            vec![b'k'; MAX_CREDENTIAL_BYTES + 1],
        ] {
            let backend = MockStore::default();
            backend.seed(ProviderPreset::OpenAi, &bytes);
            let vault = CredentialVault::new(backend.clone());
            assert_eq!(
                vault.resolve(config(ProviderPreset::OpenAi)).unwrap_err(),
                CredentialError::Corrupt
            );
            assert_eq!(backend.0.lock().unwrap().calls.len(), 1);
        }
    }

    #[test]
    fn absence_values_and_errors_are_not_cached() {
        let backend = MockStore::default();
        let vault = CredentialVault::new(backend.clone());
        assert!(vault
            .resolve(config(ProviderPreset::OpenAi))
            .unwrap()
            .is_none());
        backend.seed(ProviderPreset::OpenAi, b"fresh");
        assert_eq!(read_key(&vault, ProviderPreset::OpenAi).unwrap(), b"fresh");
        backend.0.lock().unwrap().read_error = Some(CredentialError::Locked);
        assert_eq!(
            vault.resolve(config(ProviderPreset::OpenAi)).unwrap_err(),
            CredentialError::Locked
        );
        backend.0.lock().unwrap().read_error = None;
        backend.seed(ProviderPreset::OpenAi, b"unlocked-and-rotated");
        assert_eq!(
            read_key(&vault, ProviderPreset::OpenAi).unwrap(),
            b"unlocked-and-rotated"
        );
        assert_eq!(backend.0.lock().unwrap().calls.len(), 4);
    }

    #[test]
    fn lease_refuses_other_origin_or_noncanonical_authorization() {
        let vault = CredentialVault::new(MockStore::default());
        vault
            .replace(ProviderPreset::OpenAi, secret("origin-bound"))
            .unwrap();
        let lease = vault
            .resolve(config(ProviderPreset::OpenAi))
            .unwrap()
            .unwrap();
        assert_eq!(
            lease.api_key_for_origin("https://api.openai.com").unwrap(),
            b"origin-bound"
        );
        for origin in [
            "",
            "https://api.deepseek.com",
            "http://api.openai.com",
            "https://api.openai.com:443",
            "https://api.openai.com:444",
            "https://API.OPENAI.COM",
            "https://api.openai.com/",
            "https://api.openai.com/v1",
            "https://api.openai.com.evil.test",
            "https://api.openai.com@evil.test",
            "https://evil.test@api.openai.com",
            "https://api.openai.com\r\n",
        ] {
            assert_eq!(
                lease.api_key_for_origin(origin).unwrap_err(),
                CredentialError::OriginMismatch
            );
        }
    }

    #[test]
    fn both_leases_bind_model_and_fixed_endpoint_without_cross_provider_reuse() {
        let vault = CredentialVault::new(MockStore::default());
        for preset in [ProviderPreset::OpenAi, ProviderPreset::DeepSeek] {
            vault.replace(preset, secret("synthetic-key")).unwrap();
            let config = config(preset);
            let expected_endpoint = format!("{}/chat/completions", config.base_url());
            let lease = vault.resolve(config.clone()).unwrap().unwrap();
            assert_eq!(lease.config(), &config);
            assert_eq!(lease.endpoint(), expected_endpoint);
            assert_eq!(
                lease.api_key_for_origin(preset.origin()).unwrap(),
                b"synthetic-key"
            );
            let other = if preset == ProviderPreset::OpenAi {
                ProviderPreset::DeepSeek
            } else {
                ProviderPreset::OpenAi
            };
            assert_eq!(
                lease.api_key_for_origin(other.origin()).unwrap_err(),
                CredentialError::OriginMismatch
            );
        }
    }

    #[test]
    fn debug_never_formats_adapter_state_key_or_pasted_model() {
        let backend = MockStore::default();
        backend.seed(ProviderPreset::OpenAi, b"unique-sensitive-key-marker");
        let vault = CredentialVault::new(backend);
        let config = ProviderConfig::new(ProviderPreset::OpenAi, "sensitive-model-marker").unwrap();
        let lease = vault.resolve(config).unwrap().unwrap();
        let debug = format!("{vault:?} {lease:?}");
        assert!(!debug.contains("unique-sensitive-key-marker"));
        assert!(!debug.contains("sensitive-model-marker"));
        assert!(!debug.contains("values"));
        assert!(debug.contains("[REDACTED]"));
    }

    #[test]
    fn diagnostic_codes_are_fixed_and_do_not_attach_native_details() {
        for (error, code) in [
            (CredentialError::InvalidSecret, "credential_invalid"),
            (CredentialError::Unavailable, "credential_unavailable"),
            (CredentialError::Locked, "credential_locked"),
            (CredentialError::Denied, "credential_denied"),
            (CredentialError::Storage, "credential_storage"),
            (CredentialError::Corrupt, "credential_corrupt"),
            (CredentialError::Revoked, "credential_revoked"),
            (
                CredentialError::OriginMismatch,
                "credential_origin_mismatch",
            ),
        ] {
            assert_eq!(error.code(), code);
            assert_eq!(error.to_string(), code);
            assert!(std::error::Error::source(&error).is_none());
        }
    }

    #[test]
    fn unavailable_backend_fails_closed_for_all_operations() {
        let vault = CredentialVault::new(UnavailableCredentialStore);
        for preset in [ProviderPreset::OpenAi, ProviderPreset::DeepSeek] {
            assert_eq!(
                vault.resolve(config(preset)).unwrap_err(),
                CredentialError::Unavailable
            );
            assert_eq!(
                vault.replace(preset, secret("never-persist")).unwrap_err(),
                CredentialError::Unavailable
            );
            assert_eq!(
                vault.delete(preset).unwrap_err(),
                CredentialError::Unavailable
            );
        }
    }

    #[test]
    fn credential_lifecycle_does_not_write_sqlite_or_enable_provider() {
        let (temp, mut db) = store();
        let original = config(ProviderPreset::OpenAi);
        db.set_provider_config(&original).unwrap();
        let backend = MockStore::default();
        let vault = CredentialVault::new(backend);
        let marker = "synthetic-secret-never-in-sqlite";
        vault
            .replace(ProviderPreset::OpenAi, secret(marker))
            .unwrap();
        let lease = vault
            .resolve(db.provider_config().unwrap().unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(
            lease
                .api_key_for_origin(ProviderPreset::OpenAi.origin())
                .unwrap(),
            marker.as_bytes()
        );
        let changed = config(ProviderPreset::DeepSeek);
        db.set_provider_config(&changed).unwrap();
        assert_eq!(lease.config(), &original);
        assert_eq!(
            lease
                .api_key_for_origin(ProviderPreset::DeepSeek.origin())
                .unwrap_err(),
            CredentialError::OriginMismatch
        );
        assert!(vault
            .resolve(db.provider_config().unwrap().unwrap())
            .unwrap()
            .is_none());
        db.clear_provider_config().unwrap();
        assert_eq!(
            read_key(&vault, ProviderPreset::OpenAi).unwrap(),
            marker.as_bytes()
        );
        vault.delete(ProviderPreset::OpenAi).unwrap();
        assert!(read_key(&vault, ProviderPreset::OpenAi).is_none());
        assert!(db.provider_config().unwrap().is_none());
        let session = db
            .create_session(None, "Still unavailable", "en", AccessMode::ReadOnly)
            .unwrap();
        let turn = run_turn(
            &mut db,
            &session.id,
            "hello",
            &UnavailableProvider,
            &control(),
            |_| {},
        )
        .unwrap();
        assert_eq!(turn.error_code.as_deref(), Some("provider_unavailable"));
        drop(db);
        for entry in std::fs::read_dir(temp.path()).unwrap() {
            let bytes = std::fs::read(entry.unwrap().path()).unwrap();
            assert!(!bytes.windows(marker.len()).any(|w| w == marker.as_bytes()));
        }
    }
    #[test]
    fn failed_mutations_revoke_old_leases_but_fresh_reads_observe_actual_store() {
        for deleting in [false, true] {
            let backend = MockStore::default();
            backend.seed(ProviderPreset::OpenAi, b"retained");
            let vault = CredentialVault::new(backend.clone());
            let old = vault
                .resolve(config(ProviderPreset::OpenAi))
                .unwrap()
                .unwrap();
            {
                let mut state = backend.0.lock().unwrap();
                state.write_error = Some(CredentialError::Denied);
                state.delete_error = Some(CredentialError::Denied);
            }
            let result = if deleting {
                vault.delete(ProviderPreset::OpenAi)
            } else {
                vault.replace(ProviderPreset::OpenAi, secret("new"))
            };
            assert_eq!(result.unwrap_err(), CredentialError::Denied);
            assert_eq!(
                old.api_key_for_origin(ProviderPreset::OpenAi.origin())
                    .unwrap_err(),
                CredentialError::Revoked
            );
            assert_eq!(
                read_key(&vault, ProviderPreset::OpenAi).unwrap(),
                b"retained"
            );
            assert_eq!(backend.0.lock().unwrap().calls.len(), 3);
        }
    }
    #[test]
    fn deletion_revokes_only_its_origin_and_explicit_config_revoke_covers_both() {
        let backend = MockStore::default();
        for p in [ProviderPreset::OpenAi, ProviderPreset::DeepSeek] {
            backend.seed(p, b"synthetic");
        }
        let vault = CredentialVault::new(backend);
        let a = vault
            .resolve(config(ProviderPreset::OpenAi))
            .unwrap()
            .unwrap();
        let b = vault
            .resolve(config(ProviderPreset::DeepSeek))
            .unwrap()
            .unwrap();
        vault.delete(ProviderPreset::OpenAi).unwrap();
        assert_eq!(
            a.api_key_for_origin(ProviderPreset::OpenAi.origin())
                .unwrap_err(),
            CredentialError::Revoked
        );
        assert!(b
            .api_key_for_origin(ProviderPreset::DeepSeek.origin())
            .is_ok());
        vault.revoke_all().unwrap();
        assert_eq!(
            b.api_key_for_origin(ProviderPreset::DeepSeek.origin())
                .unwrap_err(),
            CredentialError::Revoked
        );
        assert!(vault
            .resolve(config(ProviderPreset::OpenAi))
            .unwrap()
            .is_none());
        assert_eq!(
            read_key(&vault, ProviderPreset::DeepSeek).unwrap(),
            b"synthetic"
        );
    }
}

// Ownership uses real OS file locks on the same test database,including child
// processes. No real keys,external network or desktop startup is used.
fn seed_orphan(path: &std::path::Path, session: &str, id: &str) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute(
        include_str!("../src/chat/sql/begin_turn.sql"),
        rusqlite::params![id, session, "unfinished"],
    )
    .unwrap();
    conn.execute(
        include_str!("../src/chat/sql/append_delta.sql"),
        rusqlite::params!["persisted partial", id],
    )
    .unwrap();
}
fn owned_busy(path: &std::path::Path) {
    assert!(matches!(ChatRuntime::open_owned(path), Err(e) if e.code=="busy"));
}
fn ownership_child(path: &std::path::Path, mode: &str, session: &str) {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "owned_runtime_child_probe", "--nocapture"])
        .env("TRULEK_TEST_OWNER_PATH", path)
        .env("TRULEK_TEST_OWNER_MODE", mode)
        .env("TRULEK_TEST_OWNER_SESSION", session)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "child failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
#[test]
fn owned_runtime_child_probe() {
    let Some(path) = std::env::var_os("TRULEK_TEST_OWNER_PATH") else {
        return;
    };
    let path = std::path::PathBuf::from(path);
    match std::env::var("TRULEK_TEST_OWNER_MODE").unwrap().as_str() {
        "exclusive-blocked" => owned_busy(&path),
        "shared-blocked" => assert!(matches!(ChatRuntime::open(&path),Err(e) if e.code=="busy")),
        "crash" => {
            let _owner = ChatRuntime::open_owned(&path).unwrap();
            struct Crash;
            struct CrashStream(bool);
            impl Provider for Crash {
                fn open(&self, _: &Context, _: &Control) -> Result<Box<dyn TextStream>, Failure> {
                    Ok(Box::new(CrashStream(false)))
                }
            }
            impl TextStream for CrashStream {
                fn next(&mut self, _: &Control) -> Result<Chunk, Failure> {
                    if self.0 {
                        std::process::exit(0)
                    }
                    self.0 = true;
                    Ok(Chunk::Text("durable-before-process-exit".into()))
                }
            }
            let mut db = Storage::open(&path).unwrap();
            let session = std::env::var("TRULEK_TEST_OWNER_SESSION").unwrap();
            let _ = run_turn(&mut db, &session, "crash input", &Crash, &control(), |_| {});
            panic!("fault fixture must exit without destructors");
        }
        _ => panic!("unknown isolated test mode"),
    }
}
#[test]
fn owned_runtime_excludes_shared_and_exclusive_instances_before_recovery() {
    let (temp, mut db) = store();
    let path = temp.path().join("chat.db");
    let s = db
        .create_session(None, "lock", "id", AccessMode::ReadOnly)
        .unwrap();
    seed_orphan(&path, &s.id, "pending");
    let shared = ChatRuntime::open(&path).unwrap();
    owned_busy(&path);
    assert_eq!(db.turn("pending").unwrap().state, "running");
    ownership_child(&path, "exclusive-blocked", "");
    drop(shared);
    let owner = ChatRuntime::open_owned(&path).unwrap();
    assert_eq!(owner.recovered_count(), 1);
    owned_busy(&path);
    assert!(matches!(ChatRuntime::open(&path),Err(e) if e.code=="busy"));
    ownership_child(&path, "exclusive-blocked", "");
    ownership_child(&path, "shared-blocked", "");
    drop(owner);
    let owner = ChatRuntime::open_owned(&path).unwrap();
    assert_eq!(owner.recovered_count(), 0);
    assert_eq!(
        db.turn("pending").unwrap().assistant_text,
        "persisted partial"
    );
}
#[test]
fn owned_runtime_recovers_after_real_process_exit_without_destructors() {
    let (temp, mut db) = store();
    let path = temp.path().join("chat.db");
    let s = db
        .create_session(None, "crash", "id", AccessMode::ReadOnly)
        .unwrap();
    let completed = run_turn(
        &mut db,
        &s.id,
        "before",
        immediate().as_ref(),
        &control(),
        |_| {},
    )
    .unwrap();
    ownership_child(&path, "crash", &s.id);
    let rows = db.list_turns(&s.id, 0).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].state, "running");
    assert_eq!(rows[1].assistant_text, "durable-before-process-exit");
    let owner = ChatRuntime::open_owned(&path).unwrap();
    assert_eq!(owner.recovered_count(), 1);
    let recovered = db.turn(&rows[1].id).unwrap();
    assert_eq!(recovered.state, "interrupted");
    assert_eq!(recovered.error_code.as_deref(), Some("interrupted"));
    assert_eq!(recovered.assistant_text, rows[1].assistant_text);
    assert_eq!(db.turn(&completed.id).unwrap().state, "completed");
    let result = owner
        .start(&s.id, "after", immediate(), wait_bound(), |_| {})
        .unwrap()
        .wait(wait_bound())
        .unwrap();
    assert_eq!(result.state, "completed");
}
#[test]
fn owned_runtime_lock_precedes_database_creation_and_never_truncates_sidecar() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("fresh.db");
    let sidecar = temp.path().join("fresh.db.owner.lock");
    std::fs::write(&sidecar, b"synthetic-persistent-marker").unwrap();
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&sidecar)
        .unwrap();
    file.try_lock().unwrap();
    owned_busy(&path);
    assert!(!path.exists());
    // Parallel native tests may fork while this descriptor is open. Explicit
    // unlock matches OwnershipLock; close alone can leave an inherited OFD
    // holding the test lock until the child execs/exits.
    file.unlock().unwrap();
    drop(file);
    drop(ChatRuntime::open_owned(&path).unwrap());
    assert_eq!(
        std::fs::read(sidecar).unwrap(),
        b"synthetic-persistent-marker"
    );
}
#[test]
fn owned_runtime_recovery_failure_rolls_back_all_rows_and_releases_lock() {
    let (temp, mut db) = store();
    let path = temp.path().join("chat.db");
    for id in ["orphan-a", "orphan-b"] {
        let s = db
            .create_session(None, id, "id", AccessMode::ReadOnly)
            .unwrap();
        seed_orphan(&path, &s.id, id);
    }
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("CREATE TRIGGER deny_recovery BEFORE UPDATE ON turns WHEN NEW.id='orphan-b' BEGIN SELECT RAISE(ABORT,'synthetic recovery fault'); END;").unwrap();
    assert!(matches!(ChatRuntime::open_owned(&path),Err(e) if e.code=="storage"));
    for id in ["orphan-a", "orphan-b"] {
        assert_eq!(db.turn(id).unwrap().state, "running");
    }
    let shared = ChatRuntime::open(&path).unwrap();
    drop(shared);
    conn.execute_batch("DROP TRIGGER deny_recovery;").unwrap();
    assert_eq!(ChatRuntime::open_owned(&path).unwrap().recovered_count(), 2);
}
#[test]
fn owned_runtime_drop_and_shutdown_keep_lock_until_noncooperating_worker_exits() {
    let (temp, mut db) = store();
    let path = temp.path().join("chat.db");
    let s = db
        .create_session(None, "shutdown", "id", AccessMode::ReadOnly)
        .unwrap();
    let owner = ChatRuntime::open_owned(&path).unwrap();
    let (p, ready, release) = gated();
    let handle = owner.start(&s.id, "live", p, wait_bound(), |_| {}).unwrap();
    ready.recv_timeout(wait_bound()).unwrap();
    assert_eq!(owner.shutdown().unwrap(), 1);
    assert!(
        matches!(owner.start(&s.id,"not stored",immediate(),wait_bound(), |_|{}),Err(e) if e.code=="backend_closed")
    );
    assert_eq!(db.list_turns(&s.id, 0).unwrap().len(), 1);
    drop(owner);
    owned_busy(&path);
    assert_eq!(db.turn(&handle.ticket.turn_id).unwrap().state, "running");
    release.send(()).unwrap();
    assert_eq!(handle.wait(wait_bound()).unwrap().state, "cancelled");
    // Result delivery precedes thread stack exit;wait for the actual OS lock,
    // not merely active_count. Bounded retry is TEST-only,never recovery policy.
    let until = std::time::Instant::now() + wait_bound();
    loop {
        match ChatRuntime::open_owned(&path) {
            Ok(next) => {
                assert_eq!(next.recovered_count(), 0);
                break;
            }
            Err(e) => {
                assert_eq!(e.code, "busy");
                assert!(std::time::Instant::now() < until);
                std::thread::yield_now();
            }
        }
    }
}
#[test]
fn owned_runtime_canonical_aliases_share_lock() {
    let (temp, _db) = store();
    let path = temp.path().join("chat.db");
    let _owner = ChatRuntime::open_owned(&path).unwrap();
    std::fs::create_dir(temp.path().join("nested")).unwrap();
    owned_busy(&temp.path().join("nested").join("..").join("chat.db"));
    #[cfg(unix)]
    {
        let link = temp.path().join("alias.db");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        owned_busy(&link);
    }
}
#[test]
fn owned_runtime_rejects_sidecar_symlink_or_directory_without_touching_database() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("fresh.db");
    std::fs::create_dir(temp.path().join("fresh.db.owner.lock")).unwrap();
    assert!(ChatRuntime::open_owned(&path).is_err());
    assert!(!path.exists());
    #[cfg(unix)]
    {
        let other = temp.path().join("other.db");
        std::os::unix::fs::symlink(&path, temp.path().join("other.db.owner.lock")).unwrap();
        assert!(ChatRuntime::open_owned(&other).is_err());
        assert!(!other.exists());
    }
}
#[test]
fn runtime_catches_provider_open_stream_and_drop_panics_without_false_terminal() {
    struct Fault(u8);
    struct FaultStream(u8, bool);
    impl Provider for Fault {
        fn open(&self, _: &Context, _: &Control) -> Result<Box<dyn TextStream>, Failure> {
            assert_ne!(self.0, 0, "synthetic open fault");
            Ok(Box::new(FaultStream(self.0, false)))
        }
    }
    impl TextStream for FaultStream {
        fn next(&mut self, _: &Control) -> Result<Chunk, Failure> {
            if !self.1 {
                self.1 = true;
                return Ok(Chunk::Text("partial".into()));
            }
            assert_ne!(self.0, 1, "synthetic stream fault");
            Ok(Chunk::Done)
        }
    }
    impl Drop for Fault {
        fn drop(&mut self) {
            assert_ne!(self.0, 2, "synthetic provider drop fault");
        }
    }
    for mode in [0, 1, 2] {
        let (temp, mut db) = store();
        let path = temp.path().join("chat.db");
        let s = db
            .create_session(None, "fault", "id", AccessMode::ReadOnly)
            .unwrap();
        let runtime = ChatRuntime::open_owned(&path).unwrap();
        let events = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = events.clone();
        let handle = runtime
            .start(
                &s.id,
                "input",
                Box::new(Fault(mode)),
                wait_bound(),
                move |e| sink.lock().unwrap().push(e),
            )
            .unwrap();
        let id = handle.ticket.turn_id.clone();
        assert_eq!(
            handle.wait(wait_bound()).unwrap_err().code,
            "backend_failed"
        );
        assert_eq!(runtime.active_count().unwrap(), 0);
        let row = db.turn(&id).unwrap();
        assert_eq!(
            row.state,
            if mode == 2 {
                "completed"
            } else {
                "interrupted"
            }
        );
        if mode == 1 {
            assert_eq!(row.assistant_text, "partial");
        }
        assert!(!events
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e.kind, EventKind::TurnCompleted)));
        assert_eq!(
            runtime
                .start(&s.id, "retry", immediate(), wait_bound(), |_| {})
                .unwrap()
                .wait(wait_bound())
                .unwrap()
                .state,
            "completed"
        );
    }
}
#[test]
fn runtime_catches_sink_panics_and_acknowledges_released_reservation() {
    for terminal in [false, true] {
        let (temp, mut db) = store();
        let s = db
            .create_session(None, "sink", "id", AccessMode::ReadOnly)
            .unwrap();
        let runtime = ChatRuntime::open_owned(&temp.path().join("chat.db")).unwrap();
        let handle = runtime
            .start(&s.id, "input", immediate(), wait_bound(), move |e| {
                if terminal == matches!(e.kind, EventKind::TurnCompleted) {
                    panic!("synthetic sink fault");
                }
            })
            .unwrap();
        let id = handle.ticket.turn_id.clone();
        assert_eq!(
            handle.wait(wait_bound()).unwrap_err().code,
            "backend_failed"
        );
        assert_eq!(runtime.active_count().unwrap(), 0);
        assert_eq!(
            db.turn(&id).unwrap().state,
            if terminal { "completed" } else { "interrupted" }
        );
    }
}

#[test]
fn detached_transport_control_retains_owner_after_turn_ack_and_runtime_drop() {
    struct Retain(mpsc::SyncSender<Control>);
    impl Provider for Retain {
        fn open(&self, _: &Context, c: &Control) -> Result<Box<dyn TextStream>, Failure> {
            self.0.send(c.clone()).unwrap();
            Ok(Box::new(MockStream {
                steps: vec![Ok(Chunk::Text("completed".into())), Ok(Chunk::Done)].into(),
                cancel: false,
            }))
        }
    }
    let (temp, mut db) = store();
    let path = temp.path().join("chat.db");
    let s = db
        .create_session(None, "transport", "id", AccessMode::ReadOnly)
        .unwrap();
    let owner = ChatRuntime::open_owned(&path).unwrap();
    let (tx, rx) = mpsc::sync_channel(1);
    let handle = owner
        .start(&s.id, "input", Box::new(Retain(tx)), wait_bound(), |_| {})
        .unwrap();
    let transport_control = rx.recv_timeout(wait_bound()).unwrap();
    assert_eq!(handle.wait(wait_bound()).unwrap().state, "completed");
    drop(owner);
    owned_busy(&path);
    drop(transport_control);
    let until = std::time::Instant::now() + wait_bound();
    loop {
        match ChatRuntime::open_owned(&path) {
            Ok(owner) => {
                assert_eq!(owner.recovered_count(), 0);
                break;
            }
            Err(e) => {
                assert_eq!(e.code, "busy");
                assert!(std::time::Instant::now() < until);
                std::thread::yield_now();
            }
        }
    }
}

// Real coordinator/runtime/SQLite,only store/transport fault-injected. Never a
// startup-selectable mock. Native handler compilation is separate from manual IPC.
mod coordinator_boundary {
    use super::*;
    use std::{
        collections::BTreeMap,
        sync::{
            atomic::{AtomicUsize, Ordering},
            Mutex,
        },
    };
    use trulek_core::chat::{
        credentials::{
            CredentialError, CredentialLease, CredentialStore, CredentialTarget, Secret,
            UnavailableCredentialStore,
        },
        provider::{ProviderConfig, ProviderPreset},
        runner::{
            service::{Completion, Coordinator, DisabledTransport, TransportFactory},
            TurnTicket,
        },
    };
    #[derive(Default)]
    struct StoreState {
        values: BTreeMap<String, Vec<u8>>,
        failure: Option<CredentialError>,
        reads: usize,
        writes: usize,
    }
    #[derive(Clone, Default)]
    struct Store(Arc<Mutex<StoreState>>);
    impl Store {
        fn seeded() -> Self {
            let s = Self::default();
            for p in [ProviderPreset::OpenAi, ProviderPreset::DeepSeek] {
                s.0.lock().unwrap().values.insert(
                    CredentialTarget::for_preset(p).account(),
                    b"synthetic-coordinator-key".to_vec(),
                );
            }
            s
        }
    }
    impl CredentialStore for Store {
        fn read(&self, t: CredentialTarget) -> Result<Option<Vec<u8>>, CredentialError> {
            let mut s = self.0.lock().unwrap();
            s.reads += 1;
            if let Some(e) = s.failure {
                return Err(e);
            }
            Ok(s.values.get(&t.account()).cloned())
        }
        fn replace(&self, t: CredentialTarget, k: &Secret) -> Result<(), CredentialError> {
            let mut s = self.0.lock().unwrap();
            s.writes += 1;
            if let Some(e) = s.failure {
                return Err(e);
            }
            s.values
                .insert(t.account(), k.expose_for_adapter().to_vec());
            Ok(())
        }
        fn delete(&self, t: CredentialTarget) -> Result<(), CredentialError> {
            let mut s = self.0.lock().unwrap();
            s.writes += 1;
            if let Some(e) = s.failure {
                return Err(e);
            }
            s.values.remove(&t.account());
            Ok(())
        }
    }
    struct Factory {
        next: Mutex<Option<Box<dyn Provider + Send>>>,
        builds: Arc<AtomicUsize>,
    }
    impl Factory {
        fn new(p: Option<Box<dyn Provider + Send>>) -> Self {
            Self {
                next: Mutex::new(p),
                builds: Arc::new(AtomicUsize::new(0)),
            }
        }
    }
    impl TransportFactory for Factory {
        fn enabled(&self) -> bool {
            true
        }
        fn build(&self, lease: CredentialLease) -> Result<Box<dyn Provider + Send>, Failure> {
            // Test fake still exercises real validated lease/origin access.
            lease
                .api_key_for_origin(lease.config().preset().origin())
                .map_err(|_| Failure::Auth)?;
            self.builds.fetch_add(1, Ordering::SeqCst);
            Ok(self.next.lock().unwrap().take().unwrap_or_else(immediate))
        }
    }
    type Service = Coordinator<Store, Factory>;
    fn config() -> ProviderConfig {
        ProviderConfig::new(ProviderPreset::OpenAi, "test-model").unwrap()
    }
    fn finish<S: CredentialStore, F: TransportFactory>(
        c: &Coordinator<S, F>,
        t: &TurnTicket,
    ) -> (Completion, Vec<trulek_core::chat::runner::Event>) {
        let until = std::time::Instant::now() + wait_bound();
        let mut events = Vec::new();
        loop {
            let p = c.poll(&t.session_id, &t.turn_id).unwrap();
            assert!(p.events.len() <= 32);
            events.extend(p.events);
            if let Some(result) = p.outcome {
                return (result, events);
            }
            assert!(
                std::time::Instant::now() < until,
                "coordinator did not acknowledge"
            );
            // Do not busy-spin across parallel tests: yield_now may immediately
            // reschedule this thread on Windows and starve the worker we await.
            // This is bounded polling, not a sleep used to order worker events.
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    fn turn(outcome: Completion) -> trulek_core::chat::Turn {
        match outcome {
            Completion::Finished { turn } => turn,
            other => panic!("unexpected {other:?}"),
        }
    }
    fn setup(
        p: Option<Box<dyn Provider + Send>>,
    ) -> (tempfile::TempDir, Storage, Service, String, Store) {
        let (temp, mut db) = store();
        let s = db
            .create_session(None, "coordinator", "id", AccessMode::ReadOnly)
            .unwrap();
        let backend = Store::seeded();
        let c = Coordinator::open(
            &temp.path().join("chat.db"),
            backend.clone(),
            Factory::new(p),
        )
        .unwrap();
        c.set_config(config()).unwrap();
        (temp, db, c, s.id, backend)
    }
    #[test]
    fn backend_proposal_survives_ack_and_review_acceptance_never_writes() {
        struct ReviewProvider;
        impl Provider for ReviewProvider {
            fn open(
                &self,
                context: &Context,
                control: &Control,
            ) -> std::result::Result<Box<dyn TextStream>, Failure> {
                let text = if context.user_text.contains("For this review-only task") {
                    r#"{"before":"original","after":"proposed"}"#
                } else {
                    r#"{"name":"read_file","arguments":{"paths":["README.md"]}}"#
                };
                provider(vec![Ok(Chunk::Text(text.into())), Ok(Chunk::Done)]).open(context, control)
            }
        }
        for direct_ack in [false, true] {
            let (temp, mut db, c, _, _) = setup(Some(Box::new(ReviewProvider)));
            let root = temp.path().join("project");
            std::fs::create_dir(&root).unwrap();
            std::fs::write(root.join("README.md"), "original\n").unwrap();
            let project = db.remember("project", root.to_str().unwrap()).unwrap();
            let session = db
                .create_session(Some(&project.id), "review", "id", AccessMode::ReadOnly)
                .unwrap();
            let roots = Arc::new(std::collections::HashMap::from([(
                project.id,
                trulek_core::workspace::Workspace::open(&root).unwrap(),
            )]));
            let ticket = c
                .start_read_mode(
                    &session.id,
                    "Propose a change",
                    wait_bound(),
                    roots.clone(),
                    true,
                )
                .unwrap();
            let deadline = std::time::Instant::now() + wait_bound();
            let request = loop {
                let poll = c.poll(&session.id, &ticket.turn_id).unwrap();
                if let Some(request) = poll.read_approval {
                    break request;
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(1));
            };
            assert!(c
                .change_review(&session.id, &ticket.turn_id)
                .unwrap()
                .is_none());
            c.decide_read(
                &session.id,
                &ticket.turn_id,
                &request.request_id,
                true,
                &roots,
            )
            .unwrap();
            if !direct_ack {
                assert_eq!(turn(finish(&c, &ticket).0).state, "completed");
            }
            loop {
                match c.acknowledge(&session.id, &ticket.turn_id) {
                    Ok(()) => break,
                    Err(error) => assert_eq!(error.code, "busy"),
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(c.pending_tickets().unwrap().is_empty());
            let view = c
                .change_review(&session.id, &ticket.turn_id)
                .unwrap()
                .unwrap();
            assert_eq!(view.before, "original");
            assert_eq!(view.after, "proposed");
            assert!(c
                .change_review("wrong-session", &ticket.turn_id)
                .unwrap()
                .is_none());
            c.decide_change_review(
                &session.id,
                &ticket.turn_id,
                &view.proposal_id,
                true,
                &roots,
            )
            .unwrap();
            assert_eq!(
                c.decide_change_review(
                    &session.id,
                    &ticket.turn_id,
                    &view.proposal_id,
                    true,
                    &roots
                )
                .unwrap_err()
                .code,
                "invalid_state"
            );
            assert_eq!(
                std::fs::read_to_string(root.join("README.md")).unwrap(),
                "original\n"
            );
            let checked = c
                .preflight_change_review(&session.id, &ticket.turn_id, &view.proposal_id, &roots)
                .unwrap();
            assert_eq!(checked.current_bytes, 9);
            assert_eq!(checked.proposed_bytes, 9);
            std::fs::write(root.join("README.md"), "original\nexternal").unwrap();
            assert_eq!(
                c.preflight_change_review(&session.id, &ticket.turn_id, &view.proposal_id, &roots)
                    .unwrap_err()
                    .code,
                "file_changed"
            );
            assert_eq!(
                std::fs::read_to_string(root.join("README.md")).unwrap(),
                "original\nexternal"
            );
            c.shutdown().unwrap();
            assert_eq!(
                c.change_review(&session.id, &ticket.turn_id)
                    .unwrap_err()
                    .code,
                "backend_closed"
            );
        }
    }
    #[test]
    fn production_read_consent_is_ticket_scoped_and_denial_persists_cancellation() {
        let plan = r#"{"name":"read_file","arguments":{"paths":["README.md"]}}"#;
        let (temp, mut db, c, _, _) = setup(Some(Box::new(provider(vec![
            Ok(Chunk::Text(plan.into())),
            Ok(Chunk::Done),
        ]))));
        let root = temp.path().join("project");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("README.md"), "Synthetic private content").unwrap();
        let project = db.remember("project", root.to_str().unwrap()).unwrap();
        let session = db
            .create_session(Some(&project.id), "read", "id", AccessMode::ReadOnly)
            .unwrap();
        let roots = Arc::new(std::collections::HashMap::from([(
            project.id,
            trulek_core::workspace::Workspace::open(&root).unwrap(),
        )]));
        let ticket = c
            .start_read(
                &session.id,
                "Explain README.md",
                wait_bound(),
                roots.clone(),
            )
            .unwrap();
        let deadline = std::time::Instant::now() + wait_bound();
        let request = loop {
            let poll = c.poll(&session.id, &ticket.turn_id).unwrap();
            if let Some(request) = poll.read_approval {
                break request;
            }
            assert!(poll.outcome.is_none());
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(
            c.decide_read(
                "wrong-session",
                &ticket.turn_id,
                &request.request_id,
                true,
                &roots
            )
            .unwrap_err()
            .code,
            "not_found"
        );
        let changed = Arc::new(std::collections::HashMap::new());
        assert_eq!(
            c.decide_read(
                &session.id,
                &ticket.turn_id,
                &request.request_id,
                true,
                &changed
            )
            .unwrap_err()
            .code,
            "outside_workspace"
        );
        c.decide_read(
            &session.id,
            &ticket.turn_id,
            &request.request_id,
            false,
            &roots,
        )
        .unwrap();
        let (result, _) = finish(&c, &ticket);
        assert_eq!(turn(result).state, "cancelled");
        assert_eq!(
            db.turn(&ticket.turn_id).unwrap().error_code.as_deref(),
            Some("cancelled")
        );
        assert!(c
            .poll(&session.id, &ticket.turn_id)
            .unwrap()
            .read_approval
            .is_none());
        assert!(c
            .decide_read(
                &session.id,
                &ticket.turn_id,
                &request.request_id,
                true,
                &roots
            )
            .is_err());
    }
    #[test]
    fn read_mode_without_an_approved_project_never_reads_credentials() {
        let (_temp, _db, c, id, backend) = setup(None);
        let reads = backend.0.lock().unwrap().reads;
        assert_eq!(
            c.start_read(
                &id,
                "Explain",
                wait_bound(),
                Arc::new(std::collections::HashMap::new())
            )
            .unwrap_err()
            .code,
            "outside_workspace"
        );
        assert_eq!(backend.0.lock().unwrap().reads, reads);
        assert!(c.pending_tickets().unwrap().is_empty());
    }
    #[test]
    fn disabled_native_policy_never_touches_keys_history_or_transport() {
        let (temp, mut db) = store();
        let session = db
            .create_session(None, "disabled", "id", AccessMode::ReadOnly)
            .unwrap();
        let backend = Store::seeded();
        let c = Coordinator::open(
            &temp.path().join("chat.db"),
            backend.clone(),
            DisabledTransport,
        )
        .unwrap();
        c.set_config(config()).unwrap();
        let status = c.status().unwrap();
        assert!(!status.live_enabled);
        assert!(!status.blocked);
        assert_eq!(
            c.start(&session.id, "not appended", wait_bound())
                .unwrap_err()
                .code,
            "provider_unavailable"
        );
        assert!(db.list_turns(&session.id, 0).unwrap().is_empty());
        assert_eq!(backend.0.lock().unwrap().reads, 0);
        let value = serde_json::to_string(&status).unwrap();
        assert!(!value.contains("synthetic-coordinator-key"));
        assert_eq!(status.pending_tickets, 0);
        c.clear_config().unwrap();
        assert!(c.status().unwrap().config.is_none());
    }
    #[test]
    fn coordinator_owns_before_recovery_and_preserves_history() {
        let (temp, mut db) = store();
        let path = temp.path().join("chat.db");
        let s = db
            .create_session(None, "orphan", "id", AccessMode::ReadOnly)
            .unwrap();
        seed_orphan(&path, &s.id, "coordinator-orphan");
        let c = Coordinator::open(&path, UnavailableCredentialStore, DisabledTransport).unwrap();
        assert_eq!(c.status().unwrap().recovered_turns, 1);
        assert_eq!(
            db.turn("coordinator-orphan").unwrap().assistant_text,
            "persisted partial"
        );
        owned_busy(&path);
        ownership_child(&path, "exclusive-blocked", "");
    }
    #[test]
    fn polling_orders_persisted_events_caches_outcome_and_ack_is_id_scoped() {
        let (_temp, db, c, id, _) = setup(None);
        let t = c.start(&id, "hello", wait_bound()).unwrap();
        let discovered = c.pending_tickets().unwrap();
        assert_eq!(discovered.len(), 1);
        assert_eq!(discovered[0].turn_id, t.turn_id);
        let (result, events) = finish(&c, &t);
        let result = turn(result);
        assert_eq!(result.state, "completed");
        assert_eq!(db.turn(&t.turn_id).unwrap().assistant_text, "answer");
        assert_eq!(
            events.iter().map(|e| e.sequence).collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        assert!(matches!(events[0].kind, EventKind::TurnStarted));
        assert!(matches!(events[2].kind, EventKind::TurnCompleted));
        assert!(c.poll(&id, &t.turn_id).unwrap().outcome.is_some());
        assert_eq!(
            c.acknowledge("wrong-session", &t.turn_id).unwrap_err().code,
            "not_found"
        );
        c.acknowledge(&id, &t.turn_id).unwrap();
        assert_eq!(c.poll(&id, &t.turn_id).unwrap_err().code, "not_found");
        assert!(!c.stop(&id, &t.turn_id).unwrap());
        assert_eq!(c.status().unwrap().pending_tickets, 0);
    }
    #[test]
    fn pending_ticket_discovery_is_bounded_non_draining_and_does_not_read_credentials() {
        let (_temp, _db, c, id, backend) = setup(None);
        assert!(c.pending_tickets().unwrap().is_empty());
        let mut ids = Vec::new();
        for _ in 0..4 {
            let ticket = c.start(&id, "recovery", wait_bound()).unwrap();
            let _ = finish(&c, &ticket);
            ids.push(ticket.turn_id);
        }
        ids.sort();
        let reads = backend.0.lock().unwrap().reads;
        let tickets = c.pending_tickets().unwrap();
        assert_eq!(
            tickets
                .iter()
                .map(|t| t.turn_id.clone())
                .collect::<Vec<_>>(),
            ids
        );
        assert!(tickets.iter().all(|t| t.session_id == id));
        assert_eq!(backend.0.lock().unwrap().reads, reads);
        assert_eq!(c.status().unwrap().pending_tickets, 4);
        for ticket in tickets {
            // Discovery never acknowledges or consumes a cached outcome.
            assert!(c
                .poll(&ticket.session_id, &ticket.turn_id)
                .unwrap()
                .outcome
                .is_some());
            c.acknowledge(&ticket.session_id, &ticket.turn_id).unwrap();
        }
        assert!(c.pending_tickets().unwrap().is_empty());
    }
    #[test]
    fn completed_unacknowledged_tickets_bound_admission_before_another_key_read() {
        let (_temp, db, c, id, backend) = setup(None);
        let mut tickets = Vec::new();
        for _ in 0..4 {
            let t = c.start(&id, "input", wait_bound()).unwrap();
            assert_eq!(turn(finish(&c, &t).0).state, "completed");
            tickets.push(t);
        }
        let reads = backend.0.lock().unwrap().reads;
        assert_eq!(
            c.start(&id, "overflow", wait_bound()).unwrap_err().code,
            "busy"
        );
        assert_eq!(backend.0.lock().unwrap().reads, reads);
        assert_eq!(db.list_turns(&id, 0).unwrap().len(), 4);
        c.acknowledge(&id, &tickets[0].turn_id).unwrap();
        let next = c.start(&id, "next", wait_bound()).unwrap();
        assert_eq!(turn(finish(&c, &next).0).state, "completed");
        assert!(!c.stop(&id, &tickets[0].turn_id).unwrap());
    }
    #[test]
    fn config_change_cancels_live_turn_before_new_admission_without_freeing_worker() {
        let (p, ready, release) = gated();
        let (_temp, db, c, id, _) = setup(Some(p));
        let t = c.start(&id, "live", wait_bound()).unwrap();
        ready.recv_timeout(wait_bound()).unwrap();
        let discovered = c.pending_tickets().unwrap();
        assert_eq!(discovered.len(), 1);
        assert_eq!(discovered[0].turn_id, t.turn_id);
        assert_eq!(c.acknowledge(&id, &t.turn_id).unwrap_err().code, "busy");
        c.set_config(ProviderConfig::new(ProviderPreset::DeepSeek, "new-model").unwrap())
            .unwrap();
        assert_eq!(
            c.start(&id, "not appended", wait_bound()).unwrap_err().code,
            "busy"
        );
        assert_eq!(db.list_turns(&id, 0).unwrap().len(), 1);
        release.send(()).unwrap();
        let result = turn(finish(&c, &t).0);
        assert_eq!(result.state, "cancelled");
        assert!(result.assistant_text.is_empty());
        c.acknowledge(&id, &t.turn_id).unwrap();
        let next = c.start(&id, "new", wait_bound()).unwrap();
        assert_eq!(turn(finish(&c, &next).0).state, "completed");
        assert_eq!(
            c.status().unwrap().config.unwrap().preset(),
            ProviderPreset::DeepSeek
        );
    }
    #[test]
    fn failed_key_mutation_blocks_admission_cancels_active_and_never_retries() {
        let (p, ready, release) = gated();
        let (_temp, db, c, id, backend) = setup(Some(p));
        let t = c.start(&id, "live", wait_bound()).unwrap();
        ready.recv_timeout(wait_bound()).unwrap();
        backend.0.lock().unwrap().failure = Some(CredentialError::Denied);
        assert_eq!(
            c.replace_key(
                ProviderPreset::OpenAi,
                Secret::new(b"new".to_vec()).unwrap()
            )
            .unwrap_err()
            .code,
            "credential_denied"
        );
        assert!(c.status().unwrap().blocked);
        assert_eq!(backend.0.lock().unwrap().writes, 1);
        let reads = backend.0.lock().unwrap().reads;
        assert_eq!(
            c.start(&id, "rejected", wait_bound()).unwrap_err().code,
            "provider_unavailable"
        );
        assert_eq!(backend.0.lock().unwrap().reads, reads);
        release.send(()).unwrap();
        assert_eq!(turn(finish(&c, &t).0).state, "cancelled");
        assert_eq!(db.list_turns(&id, 0).unwrap().len(), 1);
        backend.0.lock().unwrap().failure = None;
        // Only a subsequent explicit successful mutation unblocks;status/read did not.
        c.set_config(config()).unwrap();
        assert!(!c.status().unwrap().blocked);
        assert_eq!(backend.0.lock().unwrap().writes, 1);
    }
    #[test]
    fn failed_config_transaction_retains_old_pair_but_blocks_until_explicit_success() {
        let (temp, _db, c, id, _) = setup(None);
        let path = temp.path().join("chat.db");
        let sql = rusqlite::Connection::open(path).unwrap();
        sql.execute_batch("CREATE TRIGGER fail_model BEFORE UPDATE ON preferences WHEN NEW.key='chat.provider_model' BEGIN SELECT RAISE(ABORT,'synthetic metadata fault'); END;").unwrap();
        assert_eq!(
            c.set_config(ProviderConfig::new(ProviderPreset::DeepSeek, "changed").unwrap())
                .unwrap_err()
                .code,
            "storage"
        );
        assert_eq!(c.status().unwrap().config.unwrap(), config());
        assert!(c.status().unwrap().blocked);
        assert_eq!(
            c.start(&id, "not stored", wait_bound()).unwrap_err().code,
            "provider_unavailable"
        );
        sql.execute_batch("DROP TRIGGER fail_model;").unwrap();
        c.clear_config().unwrap();
        assert!(!c.status().unwrap().blocked);
        assert!(c.status().unwrap().config.is_none());
    }
    #[test]
    fn absent_corrupt_and_native_failure_preflight_never_append_user_input() {
        let (temp, db, c, id, backend) = setup(None);
        let path = temp.path().join("chat.db");
        c.clear_config().unwrap();
        assert_eq!(
            c.start(&id, "missing config", wait_bound())
                .unwrap_err()
                .code,
            "provider_unavailable"
        );
        c.set_config(config()).unwrap();
        backend.0.lock().unwrap().values.clear();
        assert_eq!(
            c.start(&id, "missing key", wait_bound()).unwrap_err().code,
            "provider_auth"
        );
        backend.0.lock().unwrap().failure = Some(CredentialError::Locked);
        assert_eq!(
            c.start(&id, "locked key", wait_bound()).unwrap_err().code,
            "credential_locked"
        );
        let sql = rusqlite::Connection::open(path).unwrap();
        sql.execute(
            "UPDATE preferences SET value='http://untrusted' WHERE key='chat.provider_preset'",
            [],
        )
        .unwrap();
        assert_eq!(
            c.start(&id, "corrupt config", wait_bound())
                .unwrap_err()
                .code,
            "storage"
        );
        assert!(db.list_turns(&id, 0).unwrap().is_empty());
        assert_eq!(c.status().unwrap_err().code, "storage");
    }
    #[test]
    fn validation_fails_before_native_io_or_ticket_reservation() {
        let (_temp, db, c, id, backend) = setup(None);
        for (s, text, timeout) in [
            (&id[..], "", wait_bound()),
            (&id[..], "nul\0input", wait_bound()),
            (&id[..], "input", Duration::ZERO),
            ("", "input", wait_bound()),
        ] {
            assert_eq!(
                c.start(s, text, timeout).unwrap_err().code,
                "invalid_request"
            );
        }
        assert_eq!(
            c.start(&id, &"x".repeat(65_537), wait_bound())
                .unwrap_err()
                .code,
            "invalid_request"
        );
        assert_eq!(backend.0.lock().unwrap().reads, 0);
        assert!(db.list_turns(&id, 0).unwrap().is_empty());
        assert_eq!(
            c.poll(&id, &"x".repeat(65)).unwrap_err().code,
            "invalid_request"
        );
        assert_eq!(c.stop(&id, "").unwrap_err().code, "invalid_request");
    }
    #[test]
    fn shutdown_and_stop_do_not_wait_for_blocked_management_native_operation() {
        struct BlockStore {
            inner: Store,
            ready: mpsc::SyncSender<()>,
            release: Mutex<mpsc::Receiver<()>>,
        }
        impl CredentialStore for BlockStore {
            fn read(&self, t: CredentialTarget) -> Result<Option<Vec<u8>>, CredentialError> {
                self.inner.read(t)
            }
            fn replace(&self, t: CredentialTarget, k: &Secret) -> Result<(), CredentialError> {
                self.ready.send(()).unwrap();
                self.release
                    .lock()
                    .unwrap()
                    .recv_timeout(wait_bound())
                    .unwrap();
                self.inner.replace(t, k)
            }
            fn delete(&self, t: CredentialTarget) -> Result<(), CredentialError> {
                self.inner.delete(t)
            }
        }
        let (temp, mut db) = store();
        let s = db
            .create_session(None, "blocked", "id", AccessMode::ReadOnly)
            .unwrap();
        let path = temp.path().join("chat.db");
        let (p, ready_turn, release_turn) = gated();
        let (ready_tx, ready) = mpsc::sync_channel(1);
        let (release, rx) = mpsc::sync_channel(1);
        let c = Arc::new(
            Coordinator::open(
                &path,
                BlockStore {
                    inner: Store::seeded(),
                    ready: ready_tx,
                    release: Mutex::new(rx),
                },
                Factory::new(Some(p)),
            )
            .unwrap(),
        );
        c.set_config(config()).unwrap();
        let t = c.start(&s.id, "live", wait_bound()).unwrap();
        ready_turn.recv_timeout(wait_bound()).unwrap();
        let worker = c.clone();
        let mutation = std::thread::spawn(move || {
            worker.replace_key(
                ProviderPreset::OpenAi,
                Secret::new(b"rotated".to_vec()).unwrap(),
            )
        });
        ready.recv_timeout(wait_bound()).unwrap();
        assert_eq!(
            c.start(&s.id, "busy", wait_bound()).unwrap_err().code,
            "busy"
        );
        assert_eq!(c.status().unwrap_err().code, "busy");
        assert!(c.stop(&s.id, &t.turn_id).unwrap());
        assert_eq!(c.shutdown().unwrap(), 1);
        owned_busy(&path);
        release.send(()).unwrap();
        mutation.join().unwrap().unwrap();
        release_turn.send(()).unwrap();
        assert_eq!(turn(finish(c.as_ref(), &t).0).state, "cancelled");
        assert!(c.status().unwrap().closed);
        assert_eq!(
            c.start(&s.id, "closed", wait_bound()).unwrap_err().code,
            "backend_closed"
        );
        assert_eq!(db.list_turns(&s.id, 0).unwrap().len(), 1);
    }
    struct Burst {
        count: usize,
        finished: RefCell<Option<mpsc::SyncSender<()>>>,
    }
    struct BurstStream {
        remaining: usize,
        finished: Option<mpsc::SyncSender<()>>,
    }
    impl Provider for Burst {
        fn open(&self, _: &Context, _: &Control) -> Result<Box<dyn TextStream>, Failure> {
            Ok(Box::new(BurstStream {
                remaining: self.count,
                finished: self.finished.borrow_mut().take(),
            }))
        }
    }
    impl TextStream for BurstStream {
        fn next(&mut self, _: &Control) -> Result<Chunk, Failure> {
            if self.remaining == 0 {
                Ok(Chunk::Done)
            } else {
                self.remaining -= 1;
                Ok(Chunk::Text("x".into()))
            }
        }
    }
    impl Drop for BurstStream {
        fn drop(&mut self) {
            if let Some(tx) = self.finished.take() {
                let _ = tx.send(());
            }
        }
    }
    #[test]
    fn poll_is_bounded_to_32_and_overflow_cancels_instead_of_growing_queue() {
        for count in [40, 200] {
            let (tx, finished) = mpsc::sync_channel(1);
            let (_temp, db, c, id, _) = setup(Some(Box::new(Burst {
                count,
                finished: RefCell::new(Some(tx)),
            })));
            // Same write-heavy fixture budget as the existing buffered-runtime
            // overflow test:64 separate durable commits can exceed5s on Windows.
            // This is NOT a request-deadline/cancellation latency test. Production
            // IPC stays120s and existing deadline tests are unchanged.
            let t = c.start(&id, "input", Duration::from_secs(90)).unwrap();
            finished.recv_timeout(Duration::from_secs(120)).unwrap();
            let first = c.poll(&id, &t.turn_id).unwrap();
            assert_eq!(first.events.len(), 32);
            let mut events = first.events;
            let outcome = match first.outcome {
                Some(r) => r,
                None => {
                    let (r, rest) = finish(&c, &t);
                    events.extend(rest);
                    r
                }
            };
            // Even if result arrived with first poll,remaining frames are bounded/drainable.
            loop {
                let p = c.poll(&id, &t.turn_id).unwrap();
                if p.events.is_empty() {
                    break;
                }
                events.extend(p.events);
            }
            let row = turn(outcome);
            assert_eq!(db.turn(&t.turn_id).unwrap().state, row.state);
            assert_eq!(
                row.state,
                if count == 40 {
                    "completed"
                } else {
                    "cancelled"
                },
                "unexpected error category: {:?}",
                row.error_code
            );
            assert!(events.len() <= 65);
            assert!(events.windows(2).all(|w| w[0].sequence < w[1].sequence));
            if count == 40 {
                assert_eq!(row.assistant_text.len(), 40);
                assert_eq!(events.len(), 42);
            }
        }
    }
    #[test]
    fn epoch_revokes_detached_control_even_after_turn_completion_and_holds_owner() {
        struct Retain(mpsc::SyncSender<Control>);
        impl Provider for Retain {
            fn open(&self, ctx: &Context, c: &Control) -> Result<Box<dyn TextStream>, Failure> {
                self.0.send(c.clone()).unwrap();
                immediate().open(ctx, c)
            }
        }
        for shutdown in [false, true] {
            let (tx, rx) = mpsc::sync_channel(1);
            let (temp, _db, c, id, _) = setup(Some(Box::new(Retain(tx))));
            let t = c.start(&id, "input", wait_bound()).unwrap();
            let retained = rx.recv_timeout(wait_bound()).unwrap();
            assert_eq!(turn(finish(&c, &t).0).state, "completed");
            assert!(retained.check().is_ok());
            if shutdown {
                c.shutdown().unwrap();
            } else {
                c.clear_config().unwrap();
            }
            assert_eq!(retained.check().unwrap_err(), Failure::Cancelled);
            c.acknowledge(&id, &t.turn_id).unwrap();
            drop(c);
            owned_busy(&temp.path().join("chat.db"));
            drop(retained);
        }
    }
    #[test]
    fn key_delete_keeps_metadata_and_history_and_requires_fresh_resolve() {
        let (_temp, db, c, id, backend) = setup(None);
        let t = c.start(&id, "before", wait_bound()).unwrap();
        assert_eq!(turn(finish(&c, &t).0).state, "completed");
        c.acknowledge(&id, &t.turn_id).unwrap();
        c.delete_key(ProviderPreset::OpenAi).unwrap();
        assert_eq!(c.status().unwrap().config.unwrap(), config());
        assert_eq!(
            c.start(&id, "after", wait_bound()).unwrap_err().code,
            "provider_auth"
        );
        assert_eq!(db.list_turns(&id, 0).unwrap().len(), 1);
        assert_eq!(backend.0.lock().unwrap().writes, 1);
        c.replace_key(
            ProviderPreset::OpenAi,
            Secret::new(b"new".to_vec()).unwrap(),
        )
        .unwrap();
        let t = c.start(&id, "fresh", wait_bound()).unwrap();
        assert_eq!(turn(finish(&c, &t).0).state, "completed");
    }
    #[test]
    fn management_writes_do_not_enable_transport_read_keys_or_persist_key_bytes() {
        let (temp, mut db) = store();
        let path = temp.path().join("chat.db");
        let session = db
            .create_session(None, "managed", "id", AccessMode::ReadOnly)
            .unwrap();
        let backend = Store::default();
        let c = Coordinator::open(&path, backend.clone(), DisabledTransport).unwrap();
        c.set_config(config()).unwrap();
        const KEY: &str = "synthetic-management-never-in-sqlite";
        c.replace_key(
            ProviderPreset::OpenAi,
            trulek_core::chat::native_credentials::management_secret(KEY.into()).unwrap(),
        )
        .unwrap();
        assert!(!c.status().unwrap().live_enabled);
        assert!(
            matches!(c.start(&session.id,"must not persist",wait_bound()),Err(e) if e.code=="provider_unavailable")
        );
        assert_eq!(backend.0.lock().unwrap().reads, 0);
        assert!(db.list_turns(&session.id, 0).unwrap().is_empty());
        c.delete_key(ProviderPreset::OpenAi).unwrap();
        assert_eq!(c.status().unwrap().config.unwrap().model(), "test-model");
        assert!(!serde_json::to_string(&c.status().unwrap())
            .unwrap()
            .contains(KEY));
        assert!(!std::fs::read(path)
            .unwrap()
            .windows(KEY.len())
            .any(|w| w == KEY.as_bytes()));
        assert_eq!(backend.0.lock().unwrap().writes, 2);
    }
    #[test]
    fn catalog_permission_is_separate_from_inference_read_and_never_mutates_chat() {
        let (temp, mut db) = store();
        let session = db
            .create_session(None, "catalog", "id", AccessMode::ReadOnly)
            .unwrap();
        let backend = Store::seeded();
        let c = Arc::new(
            Coordinator::open(
                &temp.path().join("chat.db"),
                backend.clone(),
                DisabledTransport,
            )
            .unwrap(),
        );
        c.set_config(config()).unwrap();
        assert_eq!(
            c.fetch_models(ProviderPreset::OpenAi).unwrap_err().code,
            "credential_unavailable"
        );
        assert_eq!(backend.0.lock().unwrap().reads, 0);
        assert!(!c.status().unwrap().live_enabled);
        assert_eq!(c.status().unwrap().config.unwrap(), config());
        assert_eq!(c.status().unwrap().pending_tickets, 0);
        assert!(db.list_turns(&session.id, 0).unwrap().is_empty());
    }
    #[test]
    fn catalog_native_stall_retains_admission_and_owner_but_shutdown_never_waits() {
        use std::thread;
        struct CatalogStore {
            ready: mpsc::SyncSender<()>,
            release: Mutex<mpsc::Receiver<()>>,
        }
        impl CredentialStore for CatalogStore {
            fn read(&self, _: CredentialTarget) -> Result<Option<Vec<u8>>, CredentialError> {
                panic!("inference read forbidden")
            }
            fn read_for_models(
                &self,
                _: CredentialTarget,
            ) -> Result<Option<Vec<u8>>, CredentialError> {
                self.ready.send(()).unwrap();
                self.release
                    .lock()
                    .unwrap()
                    .recv_timeout(wait_bound())
                    .unwrap();
                Err(CredentialError::Denied)
            }
            fn replace(&self, _: CredentialTarget, _: &Secret) -> Result<(), CredentialError> {
                panic!("unexpected write")
            }
            fn delete(&self, _: CredentialTarget) -> Result<(), CredentialError> {
                panic!("unexpected delete")
            }
        }
        let (temp, _db) = store();
        let path = temp.path().join("chat.db");
        let (tx, ready) = mpsc::sync_channel(1);
        let (release, rx) = mpsc::sync_channel(1);
        let c = Arc::new(
            Coordinator::open(
                &path,
                CatalogStore {
                    ready: tx,
                    release: Mutex::new(rx),
                },
                DisabledTransport,
            )
            .unwrap(),
        );
        let other = c.clone();
        let caller = thread::spawn(move || other.fetch_models(ProviderPreset::OpenAi));
        ready.recv_timeout(wait_bound()).unwrap();
        let at = std::time::Instant::now();
        assert_eq!(
            c.fetch_models(ProviderPreset::OpenAi).unwrap_err().code,
            "busy"
        );
        c.shutdown().unwrap();
        assert_eq!(caller.join().unwrap().unwrap_err().code, "cancelled");
        assert!(at.elapsed() < Duration::from_millis(900));
        drop(c);
        assert!(
            matches!(Coordinator::open(&path, Store::default(), DisabledTransport), Err(e) if e.code == "busy")
        );
        release.send(()).unwrap();
        let until = std::time::Instant::now() + wait_bound();
        loop {
            match Coordinator::open(&path, Store::default(), DisabledTransport) {
                Ok(_) => break,
                Err(e) => {
                    assert_eq!(e.code, "busy");
                    assert!(std::time::Instant::now() < until);
                    thread::sleep(Duration::from_millis(10));
                }
            }
        }
    }
    #[test]
    fn native_acl_stays_main_only_and_text_transport_is_explicit() {
        let cap: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/main.json")).unwrap();
        assert!(cap.get("remote").is_none());
        assert_eq!(cap["windows"], serde_json::json!(["main"]));
        assert!(cap["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p == "chat-turn-control"));
        let manifest = include_str!("../build.rs");
        let acl = include_str!("../permissions/workspace.toml");
        let native = include_str!("../src/desktop.rs");
        for command in [
            "provider_status",
            "set_provider_config",
            "clear_provider_config",
            "credential_policy",
            "replace_provider_key",
            "delete_provider_key",
            "fetch_provider_models",
            "pending_turns",
            "start_turn",
            "stop_turn",
            "poll_turn",
            "acknowledge_turn",
        ] {
            assert!(manifest.contains(&format!("\"{command}\"")));
            assert!(acl.contains(&format!("\"{command}\"")));
            assert!(native.contains(&format!("fn {command}(")));
        }
        assert!(native.contains("DesktopCredentialStore"));
        assert!(native.contains("LiveTextTransport"));
        assert!(!native.contains("DisabledTransport"));
        for command in [
            "terminal_start",
            "terminal_list",
            "terminal_poll",
            "terminal_input",
            "terminal_resize",
            "terminal_close",
            "project_changes",
            "open_project_preview",
        ] {
            assert!(manifest.contains(&format!("\"{command}\"")));
            assert!(acl.contains(&format!("\"{command}\"")));
            assert!(native.contains(&format!("fn {command}(")));
        }
        assert!(!acl.contains("agent_execute"));
        assert!(native.contains("project-preview-"));
        assert!(!acl.contains("replace_key"));
        assert!(!acl.contains("delete_key"));
        assert!(!cap.to_string().contains("http"));
    }
}

#[test]
fn custom_provider_metadata_survives_reload_and_preset_switch_clears_custom() {
    use trulek_core::chat::provider::{CustomInput, ProviderConfig, ProviderPreset};
    let (temp, mut db) = store();
    let custom = ProviderConfig::with_custom(
        ProviderPreset::Custom,
        "gateway-model",
        Some(CustomInput {
            name: "Gateway".into(),
            base_url: "https://api.example.com/v1/".into(),
        }),
    )
    .unwrap();
    db.set_provider_config(&custom).unwrap();
    assert_eq!(
        Storage::open(&temp.path().join("chat.db"))
            .unwrap()
            .provider_config()
            .unwrap(),
        Some(custom)
    );
    let gemini = ProviderConfig::new(ProviderPreset::Gemini, "gemini-test").unwrap();
    db.set_provider_config(&gemini).unwrap();
    assert_eq!(db.provider_config().unwrap(), Some(gemini));
    db.clear_provider_config().unwrap();
    assert!(db.provider_config().unwrap().is_none());
}
