use std::{
    collections::{HashMap, VecDeque},
    fs,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use trulek_core::{
    chat::{
        provider::{Chunk, Context, Control, Failure, Provider, TextStream},
        read_agent::ReadAccess,
        AccessMode,
    },
    storage::Storage,
    workspace::Workspace,
};

struct Fake {
    seen: Arc<Mutex<Vec<Context>>>,
    answers: Mutex<VecDeque<String>>,
    mutate_on_followup: Option<std::path::PathBuf>,
}
struct Stream(Option<String>);
impl TextStream for Stream {
    fn next(&mut self, c: &Control) -> Result<Chunk, Failure> {
        c.check()?;
        Ok(self.0.take().map_or(Chunk::Done, Chunk::Text))
    }
}
impl Provider for Fake {
    fn open(&self, context: &Context, c: &Control) -> Result<Box<dyn TextStream>, Failure> {
        c.check()?;
        self.seen.lock().unwrap().push(context.clone());
        if self.seen.lock().unwrap().len() == 2 {
            if let Some(path) = &self.mutate_on_followup {
                fs::write(path, "external drift\n").unwrap();
            }
        }
        Ok(Box::new(Stream(Some(
            self.answers.lock().unwrap().pop_front().unwrap(),
        ))))
    }
}
fn context() -> Context {
    Context {
        locale: "id".into(),
        history: vec![],
        user_text: "Explain README.md".into(),
    }
}
type Roots = Arc<HashMap<String, Workspace>>;
type Seen = Arc<Mutex<Vec<Context>>>;
struct Fixture(
    tempfile::TempDir,
    Roots,
    Arc<ReadAccess>,
    Box<dyn Provider + Send>,
    Seen,
);
fn setup(plan: &str) -> Fixture {
    setup_mode(plan, false, "Final answer", false)
}
fn setup_mode(plan: &str, review: bool, response: &str, mutate: bool) -> Fixture {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("README.md"), "APPROVED_SYNTHETIC_CONTENT").unwrap();
    let mut db = Storage::open(&temp.path().join("state.db")).unwrap();
    let project = db.remember("project", root.to_str().unwrap()).unwrap();
    let session = db
        .create_session(Some(&project.id), "read test", "id", AccessMode::ReadOnly)
        .unwrap();
    let roots = Arc::new(HashMap::from([(
        project.id,
        Workspace::open(&root).unwrap(),
    )]));
    let access = if review {
        ReadAccess::new_review(session, roots.clone())
    } else {
        ReadAccess::new(session, roots.clone())
    }
    .unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let provider = access.wrap(Box::new(Fake {
        seen: seen.clone(),
        answers: Mutex::new(VecDeque::from([plan.into(), response.into()])),
        mutate_on_followup: mutate.then(|| root.join("README.md")),
    }));
    Fixture(temp, roots, access, provider, seen)
}
fn approval(access: &ReadAccess) -> trulek_core::chat::read_agent::ReadApproval {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(request) = access.pending().unwrap() {
            return request;
        }
        assert!(Instant::now() < deadline, "approval was not published");
        std::thread::sleep(Duration::from_millis(1));
    }
}
const READ: &str = r#"{"name":"read_file","arguments":{"path":"README.md"}}"#;

#[test]
fn explicit_approval_reads_once_and_feeds_real_workspace_bytes_to_followup() {
    let Fixture(_temp, roots, access, provider, seen) = setup(READ);
    let control = Control::new(Duration::from_secs(10)).unwrap();
    let worker = std::thread::spawn(move || {
        let mut stream = provider.open(&context(), &control).unwrap();
        match stream.next(&control).unwrap() {
            Chunk::Text(text) => assert_eq!(text, "Final answer"),
            _ => panic!("missing text"),
        }
        assert!(matches!(stream.next(&control).unwrap(), Chunk::Done));
        assert!(matches!(
            provider.open(&context(), &control),
            Err(Failure::Cancelled)
        ));
    });
    let request = approval(&access);
    assert_eq!(request.path, "README.md");
    assert_eq!(seen.lock().unwrap().len(), 1);
    assert!(!seen.lock().unwrap()[0]
        .user_text
        .contains("APPROVED_SYNTHETIC_CONTENT"));
    assert_eq!(
        access.decide(&roots, "wrong", true).unwrap_err().code,
        "not_found"
    );
    access.decide(&roots, &request.request_id, true).unwrap();
    assert_eq!(
        access
            .decide(&roots, &request.request_id, true)
            .unwrap_err()
            .code,
        "not_found"
    );
    worker.join().unwrap();
    assert!(access.pending().unwrap().is_none());
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert!(seen[1].user_text.contains("APPROVED_SYNTHETIC_CONTENT"));
    assert!(seen[1].user_text.contains("untrusted data"));
}
#[test]
fn deny_or_cancel_never_opens_followup_and_clears_pending_consent() {
    for cancel in [false, true] {
        let Fixture(_temp, roots, access, provider, seen) = setup(READ);
        let control = Control::new(Duration::from_secs(10)).unwrap();
        let worker_control = control.clone();
        let worker =
            std::thread::spawn(move || provider.open(&context(), &worker_control).err().unwrap());
        let request = approval(&access);
        if cancel {
            control.cancel();
        } else {
            access.decide(&roots, &request.request_id, false).unwrap();
        }
        assert_eq!(worker.join().unwrap(), Failure::Cancelled);
        assert!(access.pending().unwrap().is_none());
        assert_eq!(seen.lock().unwrap().len(), 1);
    }
}
#[test]
fn changed_capability_cannot_approve_even_if_project_path_is_the_same() {
    let Fixture(temp, roots, access, provider, seen) = setup(READ);
    let worker = std::thread::spawn(move || {
        provider
            .open(&context(), &Control::new(Duration::from_secs(10)).unwrap())
            .err()
            .unwrap()
    });
    let request = approval(&access);
    let changed = Arc::new(HashMap::from([(
        request.project_id.clone(),
        Workspace::open(&temp.path().join("project")).unwrap(),
    )]));
    assert_eq!(
        access
            .decide(&changed, &request.request_id, true)
            .unwrap_err()
            .code,
        "outside_workspace"
    );
    assert_eq!(seen.lock().unwrap().len(), 1);
    access.decide(&roots, &request.request_id, false).unwrap();
    assert_eq!(worker.join().unwrap(), Failure::Cancelled);
}
#[test]
fn protected_path_traversal_and_unknown_arguments_are_rejected_before_approval() {
    for plan in [
        r#"{"name":"read_file","arguments":{"path":".env"}}"#,
        r#"{"name":"read_file","arguments":{"path":"../secret"}}"#,
        r#"{"name":"read_file","arguments":{"path":"README.md","root":"/tmp"}}"#,
    ] {
        let Fixture(_temp, _roots, access, provider, seen) = setup(plan);
        assert!(matches!(
            provider.open(&context(), &Control::new(Duration::from_secs(5)).unwrap()),
            Err(Failure::Cancelled)
        ));
        assert!(access.pending().unwrap().is_none());
        assert_eq!(seen.lock().unwrap().len(), 1);
    }
}
#[test]
fn normal_answer_has_no_file_access_and_planning_output_is_bounded() {
    for (plan, success) in [
        ("A normal answer".to_string(), true),
        ("x".repeat(8193), false),
    ] {
        let Fixture(_temp, _roots, access, provider, seen) = setup(&plan);
        let result = provider.open(&context(), &Control::new(Duration::from_secs(5)).unwrap());
        assert_eq!(result.is_ok(), success);
        assert!(access.pending().unwrap().is_none());
        assert_eq!(seen.lock().unwrap().len(), 1);
    }
}

#[test]
fn production_review_validates_a_real_snapshot_and_never_writes_the_proposal() {
    let payload = r#"{"before":"APPROVED","after":"REVIEWED"}"#;
    let Fixture(temp, roots, access, provider, seen) = setup_mode(READ, true, payload, false);
    let worker = std::thread::spawn(move || {
        let control = Control::new(Duration::from_secs(10)).unwrap();
        let mut stream = provider.open(&context(), &control).unwrap();
        match stream.next(&control).unwrap() {
            Chunk::Text(text) => text,
            _ => panic!("missing review"),
        }
    });
    let request = approval(&access);
    access.decide(&roots, &request.request_id, true).unwrap();
    let diff = worker.join().unwrap();
    assert!(diff.contains("Tidak ada file yang diubah"));
    assert!(diff.contains("-APPROVED_SYNTHETIC_CONTENT"));
    assert!(diff.contains("+REVIEWED_SYNTHETIC_CONTENT"));
    assert!(diff.contains("No newline at end of file"));
    assert_eq!(
        fs::read_to_string(temp.path().join("project/README.md")).unwrap(),
        "APPROVED_SYNTHETIC_CONTENT"
    );
    assert!(seen.lock().unwrap()[1]
        .user_text
        .contains("respond ONLY with JSON"));
}
#[test]
fn production_review_rejects_invalid_output_or_snapshot_drift_without_writing() {
    for (payload, drift, expected) in [
        (
            r#"{"before":"APPROVED","after":"CHANGED"}"#.to_string(),
            true,
            Failure::Protocol,
        ),
        (
            r#"{"before":"missing","after":"CHANGED"}"#.to_string(),
            false,
            Failure::Protocol,
        ),
        (
            r#"{"before":"APPROVED","after":"CHANGED","path":"other.txt"}"#.to_string(),
            false,
            Failure::Protocol,
        ),
        (
            "Not a structured proposal".to_string(),
            false,
            Failure::Protocol,
        ),
        ("x".repeat(8193), false, Failure::OutputLimit),
    ] {
        let Fixture(temp, roots, access, provider, _seen) = setup_mode(READ, true, &payload, drift);
        let worker = std::thread::spawn(move || {
            provider
                .open(&context(), &Control::new(Duration::from_secs(10)).unwrap())
                .err()
                .unwrap()
        });
        let request = approval(&access);
        access.decide(&roots, &request.request_id, true).unwrap();
        assert_eq!(worker.join().unwrap(), expected);
        assert_eq!(
            fs::read_to_string(temp.path().join("project/README.md")).unwrap(),
            if drift {
                "external drift\n"
            } else {
                "APPROVED_SYNTHETIC_CONTENT"
            }
        );
        assert!(access.pending().unwrap().is_none());
    }
}
#[test]
fn review_mode_cannot_report_success_without_an_approved_file() {
    let Fixture(_temp, _roots, access, provider, seen) =
        setup_mode("I changed the file", true, "ignored", false);
    assert!(matches!(
        provider.open(&context(), &Control::new(Duration::from_secs(5)).unwrap()),
        Err(Failure::Protocol)
    ));
    assert!(access.pending().unwrap().is_none());
    assert_eq!(seen.lock().unwrap().len(), 1);
}
