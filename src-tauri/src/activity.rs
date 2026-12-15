//! Best-effort operation history, never a security audit or arbitrary renderer log.
//! Only fixed backend operations and their outcome are persisted; no arguments,
//! paths, command text, provider content, error diagnostics or credentials.
use crate::{
    error::{AppError, Result},
    storage::Storage,
};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

const KEY: &str = "activity.history";
const MAX_ENTRIES: usize = 100;
const MAX_JSON_BYTES: usize = 32768;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Operation {
    PickWorkspace,
    ActivateRecent,
    ListDirectory,
    ReadText,
    SetLocale,
    CreateSession,
    StartTurn,
    StopTurn,
    TerminalStart,
    TerminalClose,
    ProjectChanges,
    OpenProjectPreview,
    SetShellPreferences,
    MemorySave,
    GitBranch,
    GitCommit,
    GitPush,
    PrCreate,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActivityEntry {
    id: String,
    time_ms: u64,
    operation: Operation,
    ok: bool,
}
fn load(conn: &Connection) -> Result<Vec<ActivityEntry>> {
    let json: Option<String> = conn
        .query_row(include_str!("activity/sql/read.sql"), [KEY], |row| {
            row.get(0)
        })
        .optional()?;
    let Some(json) = json else {
        return Ok(Vec::new());
    };
    if json.len() > MAX_JSON_BYTES {
        return Err(AppError::new("storage"));
    }
    let entries: Vec<ActivityEntry> =
        serde_json::from_str(&json).map_err(|_| AppError::new("storage"))?;
    if entries.len() > MAX_ENTRIES
        || entries.iter().any(|entry| {
            uuid::Uuid::parse_str(&entry.id).is_err() || entry.time_ms > 8_640_000_000_000_000
        })
    {
        return Err(AppError::new("storage"));
    }
    Ok(entries)
}
impl Storage {
    pub fn activity(&self) -> Result<Vec<ActivityEntry>> {
        load(&self.conn)
    }
    pub fn record_activity(&mut self, operation: Operation, ok: bool) -> Result<()> {
        let time_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| AppError::new("io"))?
            .as_millis();
        let time_ms = u64::try_from(time_ms).map_err(|_| AppError::new("io"))?;
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let mut entries = load(&tx)?;
        entries.truncate(MAX_ENTRIES - 1);
        entries.insert(
            0,
            ActivityEntry {
                id: uuid::Uuid::new_v4().to_string(),
                time_ms,
                operation,
                ok,
            },
        );
        let json = serde_json::to_string(&entries).map_err(|_| AppError::new("storage"))?;
        if json.len() > MAX_JSON_BYTES {
            return Err(AppError::new("storage"));
        }
        tx.execute(include_str!("activity/sql/write.sql"), [KEY, &json])?;
        tx.commit()?;
        Ok(())
    }
    pub fn clear_activity(&self) -> Result<()> {
        self.conn
            .execute(include_str!("activity/sql/clear.sql"), [KEY])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_history_survives_reopen_and_clear_preserves_other_preferences() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("state.db");
        {
            let mut db = Storage::open(&path).unwrap();
            db.set_locale("en").unwrap();
            for i in 0..105 {
                db.record_activity(Operation::ReadText, i % 2 == 0).unwrap();
            }
        }
        let db = Storage::open(&path).unwrap();
        let entries = db.activity().unwrap();
        assert_eq!(entries.len(), 100);
        assert!(entries[0].ok);
        assert!(!entries[99].ok);
        let json = serde_json::to_value(&entries[0]).unwrap();
        assert_eq!(json.as_object().unwrap().len(), 4);
        assert_eq!(json["operation"], "readText");
        db.clear_activity().unwrap();
        assert!(db.activity().unwrap().is_empty());
        assert_eq!(db.snapshot().unwrap().locale, "en");
    }
    #[test]
    fn malformed_persisted_history_fails_closed_and_explicit_clear_recovers() {
        let temp = tempfile::tempdir().unwrap();
        let mut db = Storage::open(&temp.path().join("state.db")).unwrap();
        for json in [
            "not json",
            "[{}]",
            "[{\"id\":\"bad\",\"timeMs\":0,\"operation\":\"arbitrary\",\"ok\":true}]",
        ] {
            db.conn
                .execute(
                    "INSERT OR REPLACE INTO preferences(key,value) VALUES (?1,?2)",
                    [KEY, json],
                )
                .unwrap();
            assert_eq!(db.activity().err().unwrap().code, "storage");
            assert!(db.record_activity(Operation::ReadText, true).is_err());
            db.clear_activity().unwrap();
        }
    }
}
