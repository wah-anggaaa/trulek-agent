use std::{collections::HashMap, fs, time::Duration};
use trulek_core::{
    chat::{provider::Control, workspace_tool::ReadTool, Session},
    workspace::Workspace,
};

fn session(project_id: Option<&str>) -> Session {
    Session {
        id: "session-a".into(),
        project_id: project_id.map(str::to_owned),
        title: "Mock provider test".into(),
        locale: "id".into(),
        backend: "text".into(),
        access_mode: "read_only".into(),
    }
}

fn fixture() -> (tempfile::TempDir, HashMap<String, Workspace>) {
    let temp = tempfile::tempdir().unwrap();
    let a = temp.path().join("a");
    let b = temp.path().join("b");
    fs::create_dir(&a).unwrap();
    fs::create_dir(&b).unwrap();
    fs::write(a.join("README.md"), "Hello from A\n").unwrap();
    fs::create_dir(a.join("src")).unwrap();
    fs::write(a.join("src/main.rs"), "fn main() {}\n").unwrap();
    fs::write(a.join("max-a.txt"), vec![b'a'; 16 * 1024]).unwrap();
    fs::write(a.join("max-b.txt"), vec![b'b'; 16 * 1024]).unwrap();
    fs::write(a.join("small.txt"), "x").unwrap();
    fs::write(b.join("README.md"), "Private to B\n").unwrap();
    fs::write(b.join("other.txt"), "Only in B\n").unwrap();
    fs::write(a.join(".env"), "SECRET=not-a-real-key\n").unwrap();
    fs::write(a.join("large.txt"), vec![b'x'; 16 * 1024 + 1]).unwrap();
    fs::write(a.join("binary"), [0, 255]).unwrap();
    let roots = HashMap::from([
        ("a".to_owned(), Workspace::open(&a).unwrap()),
        ("b".to_owned(), Workspace::open(&b).unwrap()),
    ]);
    (temp, roots)
}

const READ: &[u8] = br#"{"name":"read_file","arguments":{"paths":["README.md"]}}"#;

#[test]
fn fake_provider_call_reads_only_the_bound_session_project_and_reports_relative_path() {
    let (_temp, roots) = fixture();
    let control = Control::new(Duration::from_secs(5)).unwrap();
    let mut tool = ReadTool::new(&session(Some("a")), &roots, &control).unwrap();
    let result = tool
        .call(READ, |paths| {
            assert_eq!(paths.len(), 1);
            assert_eq!(paths[0], "README.md");
            true
        })
        .unwrap();
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].path, "README.md");
    assert_eq!(result[0].content, "Hello from A\n");
    assert_eq!(result[0].bytes, 13);
    assert_eq!(tool.call(READ, |_| true).unwrap_err().code, "tool_limit");
    let mut other_mode = session(Some("a"));
    other_mode.access_mode = "workspace".into();
    assert!(matches!(
        ReadTool::new(&other_mode, &roots, &control),
        Err(error) if error.code == "permission_denied"
    ));
    for project_id in [None, Some("not-approved")] {
        assert!(matches!(
            ReadTool::new(&session(project_id), &roots, &control),
            Err(error) if error.code == "outside_workspace"
        ));
    }
}

#[test]
fn reads_multiple_approved_files_only_after_the_complete_set_is_approved() {
    let (temp, roots) = fixture();
    let control = Control::new(Duration::from_secs(5)).unwrap();
    let mut tool = ReadTool::new(&session(Some("a")), &roots, &control).unwrap();
    let request = br#"{"name":"read_file","arguments":{"paths":["README.md","src/main.rs"]}}"#;
    let files = tool
        .call(request, |paths| {
            assert_eq!(paths.len(), 2);
            assert_eq!(paths[0], "README.md");
            assert_eq!(paths[1], "src/main.rs");
            fs::write(temp.path().join("a/src/main.rs"), "approved latest bytes\n").unwrap();
            true
        })
        .unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].content, "Hello from A\n");
    assert_eq!(files[1].content, "approved latest bytes\n");
}

#[test]
fn accepts_the_exact_aggregate_read_limit() {
    let (_temp, roots) = fixture();
    let control = Control::new(Duration::from_secs(5)).unwrap();
    let mut tool = ReadTool::new(&session(Some("a")), &roots, &control).unwrap();
    let request = br#"{"name":"read_file","arguments":{"paths":["max-a.txt","max-b.txt"]}}"#;
    let files = tool.call(request, |paths| paths.len() == 2).unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(
        files.iter().map(|file| file.bytes).sum::<usize>(),
        32 * 1024
    );
}

#[test]
fn read_set_limits_and_duplicates_fail_closed_before_consent() {
    let (_temp, roots) = fixture();
    let control = Control::new(Duration::from_secs(5)).unwrap();
    let state = session(Some("a"));
    for request in [
        &br#"{"name":"read_file","arguments":{"paths":[]}}"#[..],
        &br#"{"name":"read_file","arguments":{"paths":["README.md","README.md"]}}"#[..],
        &br#"{"name":"read_file","arguments":{"paths":["a","b","c","d","e"]}}"#[..],
    ] {
        let mut tool = ReadTool::new(&state, &roots, &control).unwrap();
        assert!(tool
            .call(request, |_| panic!("invalid read set must not prompt"))
            .is_err());
    }

    // Aggregate content size cannot be known without opening files. Present the
    // exact path set for approval first, then enforce the byte cap on read.
    let mut tool = ReadTool::new(&state, &roots, &control).unwrap();
    let prompted = std::cell::Cell::new(false);
    assert!(tool
        .call(
            br#"{"name":"read_file","arguments":{"paths":["max-a.txt","max-b.txt","small.txt"]}}"#,
            |_| {
                prompted.set(true);
                true
            },
        )
        .is_err());
    assert!(
        prompted.get(),
        "valid path set requires consent before reading"
    );
}

#[test]
fn rejects_scope_injection_escape_secrets_oversize_and_binary() {
    let (_temp, roots) = fixture();
    let control = Control::new(Duration::from_secs(5)).unwrap();
    let state = session(Some("a"));
    let excessive_request = vec![b' '; 8193];
    for (request, expected) in [
        (
            &br#"{"name":"shell","arguments":{"paths":["README.md"]}}"#[..],
            "invalid_request",
        ),
        (
            &br#"{"name":"read_file","arguments":{"paths":["README.md"],"project_id":"b"}}"#[..],
            "invalid_request",
        ),
        (
            &br#"{"name":"read_file","arguments":{"paths":["../b/README.md"]}}"#[..],
            "invalid_path",
        ),
        (
            &br#"{"name":"read_file","arguments":{"paths":["/README.md"]}}"#[..],
            "invalid_path",
        ),
        (
            &br#"{"name":"read_file","arguments":{"paths":["other.txt"]}}"#[..],
            "not_found",
        ),
        (
            &br#"{"name":"read_file","arguments":{"paths":[".env"]}}"#[..],
            "permission_denied",
        ),
        (
            &br#"{"name":"read_file","arguments":{"paths":["large.txt"]}}"#[..],
            "too_large",
        ),
        (
            &br#"{"name":"read_file","arguments":{"paths":["binary"]}}"#[..],
            "binary_file",
        ),
        (&excessive_request[..], "invalid_request"),
    ] {
        let mut tool = ReadTool::new(&state, &roots, &control).unwrap();
        assert_eq!(tool.call(request, |_| true).unwrap_err().code, expected);
        assert_eq!(tool.call(READ, |_| true).unwrap_err().code, "tool_limit");
    }
}

#[test]
fn cancelled_turn_does_not_return_file_content() {
    let (_temp, roots) = fixture();
    let control = Control::new(Duration::from_secs(5)).unwrap();
    let mut tool = ReadTool::new(&session(Some("a")), &roots, &control).unwrap();
    control.cancel();
    assert_eq!(tool.call(READ, |_| true).unwrap_err().code, "cancelled");
}

#[cfg(unix)]
#[test]
fn refuses_symlink_into_another_project() {
    let (temp, roots) = fixture();
    std::os::unix::fs::symlink(temp.path().join("b"), temp.path().join("a/linked")).unwrap();
    let control = Control::new(Duration::from_secs(5)).unwrap();
    let mut tool = ReadTool::new(&session(Some("a")), &roots, &control).unwrap();
    let request = br#"{"name":"read_file","arguments":{"paths":["linked/README.md"]}}"#;
    assert_eq!(
        tool.call(request, |_| true).unwrap_err().code,
        "outside_workspace"
    );
}

#[test]
fn denied_read_never_opens_the_requested_path_and_cannot_be_retried() {
    let (_temp, roots) = fixture();
    let control = Control::new(Duration::from_secs(5)).unwrap();
    let mut tool = ReadTool::new(&session(Some("a")), &roots, &control).unwrap();
    let missing = br#"{"name":"read_file","arguments":{"paths":["missing.txt"]}}"#;
    let error = tool
        .call(missing, |paths| {
            assert_eq!(paths.len(), 1);
            assert_eq!(paths[0], "missing.txt");
            false
        })
        .unwrap_err();
    // If the reader had opened the file first, this would be `not_found`.
    assert_eq!(error.code, "permission_denied");
    assert_eq!(tool.call(READ, |_| true).unwrap_err().code, "tool_limit");
}

#[test]
fn cancellation_while_waiting_for_approval_wins_even_if_approved() {
    let (_temp, roots) = fixture();
    let control = Control::new(Duration::from_secs(5)).unwrap();
    let mut tool = ReadTool::new(&session(Some("a")), &roots, &control).unwrap();
    let error = tool
        .call(READ, |_| {
            control.cancel();
            true
        })
        .unwrap_err();
    assert_eq!(error.code, "cancelled");
}

#[test]
fn invalid_or_protected_paths_do_not_reach_the_approval_prompt() {
    let (_temp, roots) = fixture();
    let control = Control::new(Duration::from_secs(5)).unwrap();
    for request in [
        &br#"{"name":"read_file","arguments":{"paths":["../README.md"]}}"#[..],
        &br#"{"name":"read_file","arguments":{"paths":[".env"]}}"#[..],
    ] {
        let mut tool = ReadTool::new(&session(Some("a")), &roots, &control).unwrap();
        assert!(tool
            .call(request, |_| panic!("must not ask for approval"))
            .is_err());
    }
}

#[test]
fn reviewed_prompt_uses_the_stored_project_and_refuses_a_changed_snapshot() {
    use trulek_core::{
        chat::{
            workspace_tool::{prepare_reviewed_prompt, ReviewedProjectFile},
            AccessMode,
        },
        storage::Storage,
    };
    let (temp, mut roots) = fixture();
    let mut store = Storage::open(&temp.path().join("state.db")).unwrap();
    let saved = store.remember("Project A", "/synthetic/project-a").unwrap();
    let root = roots.remove("a").unwrap();
    roots.insert(saved.id.clone(), root);
    let session = store
        .create_session(Some(&saved.id), "Reviewed file", "id", AccessMode::ReadOnly)
        .unwrap();
    let session = store.session(&session.id).unwrap();
    let mut review = ReviewedProjectFile {
        project_id: saved.id,
        path: "README.md".into(),
        content: "Hello from A\n".into(),
    };
    let prompt = prepare_reviewed_prompt(&session, &roots, "Explain", &review).unwrap();
    assert!(prompt.starts_with("Explain\n\n"));
    let data: serde_json::Value = serde_json::from_str(prompt.lines().last().unwrap()).unwrap();
    assert_eq!(data["name"], "README.md");
    assert_eq!(data["content"], "Hello from A\n");
    review.project_id = "b".into();
    assert_eq!(
        prepare_reviewed_prompt(&session, &roots, "Explain", &review)
            .unwrap_err()
            .code,
        "outside_workspace"
    );
    review.project_id = session.project_id.clone().unwrap();
    fs::write(temp.path().join("a/README.md"), "Changed\n").unwrap();
    assert_eq!(
        prepare_reviewed_prompt(&session, &roots, "Explain", &review)
            .unwrap_err()
            .code,
        "file_changed"
    );
}

#[test]
fn host_decision_gates_read_and_stop_wins_over_late_approval() {
    let (temp, roots) = fixture();
    let control = Control::new(Duration::from_secs(5)).unwrap();
    let host_control = control.clone();
    let mut tool = ReadTool::new(&session(Some("a")), &roots, &control).unwrap();
    let result = tool
        .call_with_host_approval(READ, move |paths, reply| {
            assert_eq!(paths.len(), 1);
            assert_eq!(paths[0], "README.md");
            fs::write(
                temp.path().join("a").join(&paths[0]),
                "Updated before approval\n",
            )
            .unwrap();
            host_control.cancel();
            reply.send(true).unwrap();
            Ok(())
        })
        .unwrap_err();
    assert_eq!(result.code, "cancelled");
}

#[test]
fn host_disconnect_denies_and_approval_reads_the_current_snapshot() {
    let (temp, roots) = fixture();
    let control = Control::new(Duration::from_secs(5)).unwrap();
    let state = session(Some("a"));
    let mut disconnected = ReadTool::new(&state, &roots, &control).unwrap();
    assert_eq!(
        disconnected
            .call_with_host_approval(READ, |_, _| Ok(()))
            .unwrap_err()
            .code,
        "permission_denied"
    );
    let mut approved = ReadTool::new(&state, &roots, &control).unwrap();
    let files = approved
        .call_with_host_approval(READ, |paths, reply| {
            fs::write(
                temp.path().join("a").join(&paths[0]),
                "Updated before approval\n",
            )
            .unwrap();
            reply.send(true).unwrap();
            Ok(())
        })
        .unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].content, "Updated before approval\n");
}

#[test]
fn proposal_is_preview_only_and_rejects_drift_and_target_injection() {
    use trulek_core::chat::workspace_tool::ReviewProposal;
    let (temp, roots) = fixture();
    let control = Control::new(Duration::from_secs(5)).unwrap();
    let mut tool = ReadTool::new(&session(Some("a")), &roots, &control).unwrap();
    let mut files = tool.call(READ, |_| true).unwrap();
    let file = files.pop().unwrap();
    let proposal = ReviewProposal::from_approved_read(
        file,
        br#"{"before":"Hello from A","after":"Hello from Trulek"}"#,
    )
    .unwrap();
    let current = roots["a"].read("README.md").unwrap();
    assert_eq!(current.content, "Hello from A\n");
    assert_eq!(
        proposal.proposed_content(&current).unwrap(),
        "Hello from Trulek\n"
    );
    let serialized = serde_json::to_value(&proposal).unwrap();
    assert!(serialized.get("base").is_none());
    assert!(serialized.get("updated").is_none());
    let injected = br#"{"paths":["other.txt"],"before":"Hello","after":"Bye"}"#;
    assert_eq!(
        ReviewProposal::from_approved_read(current, injected)
            .unwrap_err()
            .code,
        "invalid_request"
    );
    fs::write(temp.path().join("a/README.md"), "External edit\n").unwrap();
    let changed = roots["a"].read("README.md").unwrap();
    assert_eq!(
        proposal.proposed_content(&changed).unwrap_err().code,
        "file_changed"
    );
}

#[test]
fn backend_proposal_can_stage_and_discard_without_replacing_the_original() {
    use trulek_core::chat::workspace_tool::ReviewProposal;
    let (temp, roots) = fixture();
    let file = roots["a"].read("README.md").unwrap();
    let proposal = ReviewProposal::from_approved_read(
        file,
        br#"{"before":"Hello from A","after":"Candidate only"}"#,
    )
    .unwrap();
    let before = fs::read_dir(temp.path().join("a")).unwrap().count();
    let staged = proposal.stage_candidate(&roots["a"]).unwrap();
    assert_eq!(
        fs::read_dir(temp.path().join("a")).unwrap().count(),
        before + 1
    );
    assert_eq!(
        roots["a"].read("README.md").unwrap().content,
        "Hello from A\n"
    );
    staged.discard().unwrap();
    assert_eq!(fs::read_dir(temp.path().join("a")).unwrap().count(), before);
    fs::write(temp.path().join("a/README.md"), "External edit\n").unwrap();
    assert_eq!(
        proposal.stage_candidate(&roots["a"]).err().unwrap().code,
        "file_changed"
    );
    assert_eq!(fs::read_dir(temp.path().join("a")).unwrap().count(), before);
    assert_eq!(
        roots["a"].read("README.md").unwrap().content,
        "External edit\n"
    );
}

#[test]
fn staging_rechecks_protected_names_even_for_a_backend_constructed_proposal() {
    use trulek_core::{chat::workspace_tool::ReviewProposal, workspace::TextFile};
    let (temp, roots) = fixture();
    fs::write(temp.path().join("a/.env"), "old").unwrap();
    let proposal = ReviewProposal::from_approved_read(
        TextFile {
            path: ".env".into(),
            content: "old".into(),
            bytes: 3,
        },
        br#"{"before":"old","after":"new"}"#,
    )
    .unwrap();
    let before = fs::read_dir(temp.path().join("a")).unwrap().count();
    assert_eq!(
        proposal.stage_candidate(&roots["a"]).err().unwrap().code,
        "permission_denied"
    );
    assert_eq!(fs::read_dir(temp.path().join("a")).unwrap().count(), before);
    assert_eq!(
        fs::read_to_string(temp.path().join("a/.env")).unwrap(),
        "old"
    );
}
