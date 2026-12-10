use std::fs;
use trulek_core::{
    storage::Storage,
    workspace::{Workspace, MAX_TEXT_BYTES},
};

#[test]
fn reads_only_relative_utf8_text_and_bounded_directories() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir(temp.path().join("src")).unwrap();
    fs::write(temp.path().join("src/hello.txt"), "Halo, Jawa!\n").unwrap();
    let root = Workspace::open(temp.path()).unwrap();
    assert_eq!(root.list("").unwrap().entries[0].kind, "directory");
    assert_eq!(root.read("src/hello.txt").unwrap().content, "Halo, Jawa!\n");
    assert_eq!(root.read("src").unwrap_err().code, "not_file");
    assert_eq!(root.read("missing.txt").unwrap_err().code, "not_found");
    for path in [
        "../secret",
        "/etc/passwd",
        "src/../hello.txt",
        "C:/secret",
        "C:\\secret",
        "//host/share",
        "file:stream",
        "src\\hello.txt",
        "src//hello.txt",
        "./src",
        "src/.",
        "NUL.txt",
        "con",
        "COM1",
        "LPT9.log",
        "name. ",
    ] {
        assert_eq!(root.read(path).unwrap_err().code, "invalid_path", "{path}");
    }
    fs::write(temp.path().join("binary"), [0, 1, 2]).unwrap();
    fs::write(temp.path().join("invalid-utf8"), [0xff]).unwrap();
    fs::write(
        temp.path().join("large"),
        vec![b'a'; MAX_TEXT_BYTES as usize + 1],
    )
    .unwrap();
    assert_eq!(root.read("binary").unwrap_err().code, "binary_file");
    assert_eq!(root.read("invalid-utf8").unwrap_err().code, "binary_file");
    assert_eq!(root.read("large").unwrap_err().code, "too_large");
}

#[test]
fn metadata_and_language_survive_database_reopen() {
    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("state.db");
    let id;
    {
        let mut store = Storage::open(&db).unwrap();
        id = store.remember("demo", "/synthetic/demo").unwrap().id;
        assert_eq!(id, store.remember("demo", "/synthetic/demo").unwrap().id);
        store.set_locale("en").unwrap();
        assert_eq!(store.set_locale("bad").unwrap_err().code, "invalid_path");
    }
    let store = Storage::open(&db).unwrap();
    let snapshot = store.snapshot().unwrap();
    assert_eq!(snapshot.locale, "en");
    assert_eq!(snapshot.projects.len(), 1);
    assert_eq!(snapshot.last_project_id, Some(id.clone()));
    assert_eq!(store.project(&id).unwrap().path, "/synthetic/demo");
    assert_eq!(store.project("unapproved").unwrap_err().code, "not_found");
}

#[test]
fn rejects_unknown_future_schema_without_overwriting_it() {
    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("future.db");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch("PRAGMA user_version = 999; CREATE TABLE untouched (value TEXT); INSERT INTO untouched VALUES ('keep');").unwrap();
    drop(conn);
    assert!(Storage::open(&db).is_err());
    let conn = rusqlite::Connection::open(&db).unwrap();
    assert_eq!(
        conn.query_row("SELECT value FROM untouched", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "keep"
    );
}

#[cfg(unix)]
#[test]
fn blocks_symlinks_inside_and_outside_and_special_files() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret"), "private").unwrap();
    fs::write(temp.path().join("real"), "visible").unwrap();
    symlink(outside.path(), temp.path().join("escape")).unwrap();
    symlink("real", temp.path().join("link")).unwrap();
    let root = Workspace::open(temp.path()).unwrap();
    assert_eq!(
        root.read("escape/secret").unwrap_err().code,
        "outside_workspace"
    );
    assert_eq!(root.read("link").unwrap_err().code, "outside_workspace");
    assert!(root
        .list("")
        .unwrap()
        .entries
        .iter()
        .any(|e| e.name == "escape" && e.kind == "blocked"));
}

#[test]
fn repeated_open_limits_recent_projects_without_losing_active_id() {
    let temp = tempfile::tempdir().unwrap();
    let mut store = Storage::open(&temp.path().join("state.db")).unwrap();
    let mut last = String::new();
    for i in 0..25 {
        last = store
            .remember(&format!("project-{i}"), &format!("/fixture/{i}"))
            .unwrap()
            .id;
    }
    let snapshot = store.snapshot().unwrap();
    assert_eq!(snapshot.projects.len(), 20);
    assert_eq!(snapshot.last_project_id, Some(last));
}

#[test]
fn limits_directory_entries_and_accepts_empty_text() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("empty.txt"), "").unwrap();
    let root = Workspace::open(temp.path()).unwrap();
    assert_eq!(root.read("empty.txt").unwrap().bytes, 0);
    for index in 0..2001 {
        fs::write(temp.path().join(format!("file-{index}")), "").unwrap();
    }
    root.probe().unwrap();
    let listing = root.list("").unwrap();
    assert!(listing.truncated);
    assert_eq!(listing.entries.len(), 2000);
}

#[cfg(unix)]
#[test]
fn rejects_unreadable_files_and_fifo_without_blocking() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let private = temp.path().join("private.txt");
    fs::write(&private, "secret").unwrap();
    fs::set_permissions(&private, fs::Permissions::from_mode(0o000)).unwrap();
    let root = Workspace::open(temp.path()).unwrap();
    // Root can read mode-000 files; this assertion is meaningful on normal user accounts.
    if unsafe { libc::geteuid() } != 0 {
        assert_eq!(
            root.read("private.txt").unwrap_err().code,
            "permission_denied"
        );
    }
    fs::set_permissions(&private, fs::Permissions::from_mode(0o600)).unwrap();
    let fifo = std::ffi::CString::new(temp.path().join("pipe").to_str().unwrap()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    assert_eq!(root.read("pipe").unwrap_err().code, "not_file");
}

#[cfg(windows)]
#[test]
fn blocks_windows_junctions_outside_the_workspace() {
    let temp = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret.txt"), "private").unwrap();
    let junction = temp.path().join("escape");
    // Junction creation does not require symbolic-link privileges on NTFS.
    let status = std::process::Command::new("cmd.exe")
        .args(["/C", "mklink", "/J"])
        .arg(&junction)
        .arg(outside.path())
        .status()
        .unwrap();
    assert!(status.success(), "junction fixture could not be created");
    let root = Workspace::open(temp.path()).unwrap();
    assert_eq!(
        root.read("escape/secret.txt").unwrap_err().code,
        "outside_workspace"
    );
    // Remove only the junction fixture, not its target.
    fs::remove_dir(junction).unwrap();
}

#[cfg(unix)]
#[test]
fn unsupported_names_are_reported_without_losing_valid_siblings() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join(OsString::from_vec(vec![0xff])), "hidden").unwrap();
    fs::write(temp.path().join("CON.txt"), "unsupported portable name").unwrap();
    fs::write(temp.path().join("visible.txt"), "visible").unwrap();
    let root = Workspace::open(temp.path()).unwrap();
    root.probe().unwrap();
    let listing = root.list("").unwrap();
    assert!(!listing.truncated);
    assert_eq!(listing.skipped_entries, 2);
    assert_eq!(listing.entries.len(), 1);
    assert_eq!(listing.entries[0].name, "visible.txt");
    assert_eq!(root.read("visible.txt").unwrap().content, "visible");
}

#[test]
fn exact_directory_limit_is_not_reported_as_truncated() {
    let temp = tempfile::tempdir().unwrap();
    for index in 0..2000 {
        fs::write(temp.path().join(format!("file-{index}")), "").unwrap();
    }
    let listing = Workspace::open(temp.path()).unwrap().list("").unwrap();
    assert!(!listing.truncated);
    assert_eq!(listing.entries.len(), 2000);
    assert_eq!(listing.skipped_entries, 0);
}
