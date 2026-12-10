//! Explicit user-owned native terminals. No AI tool can call these methods.
//! cwd is a project identifier resolved by desktop, NOT a shell sandbox.
use crate::{
    error::{AppError, Result},
    shell::ShellSelection,
    storage::Storage,
};
use serde::Serialize;
use std::{
    collections::{HashMap, VecDeque},
    io::{Read, Write},
    path::Path,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;
#[cfg(unix)]
use unix::Pty;
#[cfg(windows)]
use windows::Pty;
const CAP: usize = 1_048_576;
struct Output {
    start: u64,
    data: VecDeque<u8>,
    done: bool,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalInfo {
    pub id: String,
    pub project_id: String,
    pub cwd: String,
    pub shell: String,
    pub exit_code: Option<i32>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalPoll {
    pub bytes: Vec<u8>,
    pub cursor: u64,
    pub truncated: bool,
    pub exit_code: Option<i32>,
    pub done: bool,
}
struct Entry {
    info: TerminalInfo,
    pty: Pty,
    writer: std::fs::File,
    output: Arc<Mutex<Output>>,
    #[cfg(unix)]
    stop: Arc<std::sync::atomic::AtomicBool>,
}
impl Drop for Entry {
    fn drop(&mut self) {
        #[cfg(unix)]
        self.stop.store(true, std::sync::atomic::Ordering::Release);
        let _ = self.pty.kill();
    }
}
#[derive(Default)]
pub struct Terminals {
    entries: HashMap<String, Entry>,
}
impl Terminals {
    pub fn start(
        &mut self,
        db: &Storage,
        project_id: &str,
        cwd: &Path,
        selection: Option<ShellSelection>,
        cols: u16,
        rows: u16,
    ) -> Result<TerminalInfo> {
        if self.entries.len() >= 4 {
            return Err(AppError::new("busy"));
        }
        size(cols, rows)?;
        let selection = selection.unwrap_or(db.shell_preferences()?.terminal);
        let (path, dialect) = crate::shell::resolve_selection(&selection)?;
        let (pty, mut reader, writer) = Pty::spawn(&path, dialect, cwd, cols, rows)?;
        let id = uuid::Uuid::new_v4().to_string();
        let output = Arc::new(Mutex::new(Output {
            start: 0,
            data: VecDeque::new(),
            done: false,
        }));
        let buffer = output.clone();
        #[cfg(unix)]
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        #[cfg(unix)]
        let stopping = stop.clone();
        thread::Builder::new()
            .name("trulek-pty-output".into())
            .spawn(move || {
                let mut bytes = [0u8; 8192];
                loop {
                    // Escaped Unix descendants may retain a slave fd; Close must
                    // still release OUR nonblocking reader without leaking a worker.
                    #[cfg(unix)]
                    if stopping.load(std::sync::atomic::Ordering::Acquire) {
                        break;
                    }
                    match reader.read(&mut bytes) {
                        Ok(0) => break,
                        Ok(n) => {
                            let Ok(mut out) = buffer.lock() else {
                                break;
                            };
                            for byte in &bytes[..n] {
                                if out.data.len() == CAP {
                                    out.data.pop_front();
                                    out.start += 1;
                                }
                                out.data.push_back(*byte);
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(10))
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => (),
                        Err(_) => break,
                    }
                }
                if let Ok(mut out) = buffer.lock() {
                    out.done = true;
                }
            })?;
        let info = TerminalInfo {
            id: id.clone(),
            project_id: project_id.into(),
            cwd: cwd.to_string_lossy().into_owned(),
            shell: Path::new(&path)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            exit_code: None,
        };
        self.entries.insert(
            id,
            Entry {
                info: info.clone(),
                pty,
                writer,
                output,
                #[cfg(unix)]
                stop,
            },
        );
        Ok(info)
    }
    pub fn list(&mut self) -> Result<Vec<TerminalInfo>> {
        let mut result = Vec::new();
        for e in self.entries.values_mut() {
            e.info.exit_code = e.pty.status()?;
            result.push(e.info.clone());
        }
        result.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(result)
    }
    pub fn poll(&mut self, id: &str, cursor: u64) -> Result<TerminalPoll> {
        let e = self
            .entries
            .get_mut(id)
            .ok_or_else(|| AppError::new("not_found"))?;
        e.info.exit_code = e.pty.status()?;
        let out = e.output.lock().map_err(|_| AppError::new("io"))?;
        let end = out.start + out.data.len() as u64;
        if cursor > end {
            return Err(AppError::new("invalid_request"));
        }
        let from = cursor.max(out.start);
        let bytes: Vec<_> = out
            .data
            .iter()
            .skip((from - out.start) as usize)
            .take(32768)
            .copied()
            .collect();
        Ok(TerminalPoll {
            cursor: from + bytes.len() as u64,
            bytes,
            truncated: cursor < out.start,
            exit_code: e.info.exit_code,
            done: out.done && end <= from + 32768,
        })
    }
    pub fn input(&mut self, id: &str, data: &str) -> Result<()> {
        if data.len() > 4096 {
            return Err(AppError::new("too_large"));
        }
        let e = self
            .entries
            .get_mut(id)
            .ok_or_else(|| AppError::new("not_found"))?;
        if e.pty.status()?.is_some() {
            return Err(AppError::new("invalid_state"));
        }
        // One attempt; never retry/replay keystrokes after an uncertain native error.
        let written = e.writer.write(data.as_bytes())?;
        if written != data.len() {
            return Err(AppError::new("io"));
        }
        Ok(())
    }
    pub fn resize(&mut self, id: &str, cols: u16, rows: u16) -> Result<()> {
        size(cols, rows)?;
        self.entries
            .get_mut(id)
            .ok_or_else(|| AppError::new("not_found"))?
            .pty
            .resize(cols, rows)
    }
    pub fn close(&mut self, id: &str) -> Result<()> {
        if let Some(mut e) = self.entries.remove(id) {
            e.pty.kill()?;
        }
        Ok(())
    }
    pub fn shutdown(&mut self) {
        self.entries.clear();
    }
}
fn size(cols: u16, rows: u16) -> Result<()> {
    if !(2..=500).contains(&cols) || !(2..=200).contains(&rows) {
        Err(AppError::new("invalid_request"))
    } else {
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_sizes_and_unknown_handles_do_not_spawn() {
        let mut t = Terminals::default();
        assert!(size(0, 24).is_err());
        assert!(size(80, 501).is_err());
        assert!(t.input("missing", "echo unsafe").is_err());
        assert!(t.poll("missing", 0).is_err());
        assert!(t.close("missing").is_ok());
    }
    #[cfg(unix)]
    #[test]
    fn real_pty_preserves_state_and_closes_process_group() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Storage::open(&tmp.path().join("data.db")).unwrap();
        let mut t = Terminals::default();
        let info = t
            .start(
                &db,
                "project",
                tmp.path(),
                Some(ShellSelection {
                    shell: crate::shell::ShellChoice::Sh,
                    path: None,
                    dialect: None,
                }),
                80,
                24,
            )
            .unwrap();
        t.input(&info.id, "export TRULEK_PTY_TEST=stateful\n")
            .unwrap();
        t.input(&info.id, "printf 'proof-%s\\n' \"$TRULEK_PTY_TEST\"\n")
            .unwrap();
        let started = std::time::Instant::now();
        let mut result = Vec::new();
        let mut cursor = 0;
        while started.elapsed() < Duration::from_secs(5) {
            let p = t.poll(&info.id, cursor).unwrap();
            cursor = p.cursor;
            result.extend(p.bytes);
            if String::from_utf8_lossy(&result).contains("proof-stateful") {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(String::from_utf8_lossy(&result).contains("proof-stateful"));
        t.resize(&info.id, 100, 30).unwrap();
        let output = t.entries[&info.id].output.clone();
        t.close(&info.id).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while !output.lock().unwrap().done && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(output.lock().unwrap().done);
        assert!(t.list().unwrap().is_empty());
    }
    #[cfg(windows)]
    #[test]
    fn real_conpty_preserves_environment_and_closes_job() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Storage::open(&tmp.path().join("data.db")).unwrap();
        let mut t = Terminals::default();
        let info = t
            .start(
                &db,
                "project",
                tmp.path(),
                Some(ShellSelection {
                    shell: crate::shell::ShellChoice::Cmd,
                    path: None,
                    dialect: None,
                }),
                80,
                24,
            )
            .unwrap();
        t.input(&info.id, "set TRULEK_PTY_TEST=stateful\r").unwrap();
        t.input(&info.id, "echo proof-%TRULEK_PTY_TEST%\r").unwrap();
        let started = std::time::Instant::now();
        let mut result = Vec::new();
        let mut cursor = 0;
        while started.elapsed() < Duration::from_secs(10) {
            let p = t.poll(&info.id, cursor).unwrap();
            cursor = p.cursor;
            result.extend(p.bytes);
            if String::from_utf8_lossy(&result).contains("proof-stateful") {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(
            String::from_utf8_lossy(&result).contains("proof-stateful"),
            "synthetic ConPTY output: {}",
            String::from_utf8_lossy(&result).escape_debug()
        );
        t.resize(&info.id, 100, 30).unwrap();
        let output = t.entries[&info.id].output.clone();
        t.close(&info.id).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while !output.lock().unwrap().done && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(output.lock().unwrap().done);
        assert!(t.list().unwrap().is_empty());
    }
}
