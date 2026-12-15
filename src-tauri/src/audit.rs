//! Security audit log: every gated action (commands with their text, file
//! reads/writes with their paths, permission decisions) is appended in order
//! and can be exported as JSONL. Deliberately richer than the activity history;
//! never stores credentials or file contents. Targets are bounded; retention
//! keeps the newest entries.

use crate::{
    error::{AppError, Result},
    permissions::Decision,
    storage::Storage,
};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_ENTRIES: usize = 50_000;
const MAX_TARGET_CHARS: usize = 4_096;
const MAX_TIME_MS: u64 = 8_640_000_000_000_000;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Actor {
    User,
    Agent,
}

impl Actor {
    fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Agent => "agent",
        }
    }
    fn from_stored(value: &str) -> Option<Self> {
        match value {
            "user" => Some(Self::User),
            "agent" => Some(Self::Agent),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Command,
    Write,
    Read,
    Approval,
}

impl Action {
    fn as_str(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Write => "write",
            Self::Read => "read",
            Self::Approval => "approval",
        }
    }
    fn from_stored(value: &str) -> Option<Self> {
        match value {
            "command" => Some(Self::Command),
            "write" => Some(Self::Write),
            "read" => Some(Self::Read),
            "approval" => Some(Self::Approval),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AuditEntry {
    seq: i64,
    time_ms: u64,
    actor: Actor,
    action: Action,
    target: String,
    decision: Decision,
    rule_id: Option<String>,
    ok: bool,
}

struct RawEntry {
    seq: i64,
    time_ms: i64,
    actor: String,
    action: String,
    target: String,
    decision: String,
    rule_id: Option<String>,
    ok: bool,
}

fn truncate_target(target: &str) -> String {
    if target.chars().count() <= MAX_TARGET_CHARS {
        target.into()
    } else {
        target.chars().take(MAX_TARGET_CHARS).collect()
    }
}

fn validated(raw: RawEntry) -> Result<AuditEntry> {
    let time_ms = u64::try_from(raw.time_ms).map_err(|_| AppError::new("storage"))?;
    let entry = AuditEntry {
        seq: raw.seq,
        time_ms,
        actor: Actor::from_stored(&raw.actor).ok_or_else(|| AppError::new("storage"))?,
        action: Action::from_stored(&raw.action).ok_or_else(|| AppError::new("storage"))?,
        target: raw.target,
        decision: Decision::from_stored(&raw.decision).ok_or_else(|| AppError::new("storage"))?,
        rule_id: raw.rule_id,
        ok: raw.ok,
    };
    if entry.seq < 1
        || entry.time_ms > MAX_TIME_MS
        || entry.target.chars().count() > MAX_TARGET_CHARS
    {
        return Err(AppError::new("storage"));
    }
    Ok(entry)
}

fn raw_rows(
    conn: &rusqlite::Connection,
    sql: &str,
    params: &[&dyn rusqlite::types::ToSql],
) -> Result<Vec<RawEntry>> {
    let mut query = conn.prepare(sql)?;
    let rows = query
        .query_map(params, |row| {
            Ok(RawEntry {
                seq: row.get(0)?,
                time_ms: row.get(1)?,
                actor: row.get(2)?,
                action: row.get(3)?,
                target: row.get(4)?,
                decision: row.get(5)?,
                rule_id: row.get(6)?,
                ok: row.get(7)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn trim(conn: &rusqlite::Connection, keep: usize) -> Result<()> {
    conn.execute(include_str!("audit/sql/trim.sql"), [keep as i64])?;
    Ok(())
}

impl Storage {
    /// Appends one ordered audit entry; retention keeps the newest MAX_ENTRIES.
    pub fn record_audit(
        &mut self,
        actor: Actor,
        action: Action,
        target: &str,
        decision: Decision,
        rule_id: Option<&str>,
        ok: bool,
    ) -> Result<()> {
        let time_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| AppError::new("io"))?
            .as_millis();
        let time_ms = u64::try_from(time_ms).map_err(|_| AppError::new("io"))?;
        let time_ms = i64::try_from(time_ms).map_err(|_| AppError::new("io"))?;
        let target = truncate_target(target);
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute(
            include_str!("audit/sql/append.sql"),
            rusqlite::params![
                time_ms,
                actor.as_str(),
                action.as_str(),
                target,
                decision.as_str(),
                rule_id,
                ok
            ],
        )?;
        trim(&tx, MAX_ENTRIES)?;
        tx.commit()?;
        Ok(())
    }
    /// Newest entries first, bounded by limit (UI panel).
    pub fn audit_entries(&self, limit: usize) -> Result<Vec<AuditEntry>> {
        let limit = limit.clamp(1, MAX_ENTRIES);
        raw_rows(
            &self.conn,
            include_str!("audit/sql/recent.sql"),
            &[&(limit as i64)],
        )?
        .into_iter()
        .map(validated)
        .collect()
    }
    /// Full ordered history as JSONL: one entry per line, seq ascending.
    pub fn export_audit_jsonl(&self) -> Result<String> {
        let mut out = String::new();
        for raw in raw_rows(&self.conn, include_str!("audit/sql/export.sql"), &[])? {
            let entry = validated(raw)?;
            out.push_str(&serde_json::to_string(&entry).map_err(|_| AppError::new("storage"))?);
            out.push('\n');
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> (tempfile::TempDir, Storage) {
        let temp = tempfile::tempdir().unwrap();
        let db = Storage::open(&temp.path().join("audit.db")).unwrap();
        (temp, db)
    }

    #[test]
    fn records_and_exports_all_actions_in_order_across_reopen() {
        let (temp, mut db) = open();
        db.record_audit(
            Actor::User,
            Action::Command,
            "rm -rf build",
            Decision::Ask,
            None,
            false,
        )
        .unwrap();
        db.record_audit(
            Actor::User,
            Action::Approval,
            "rm -rf build",
            Decision::Deny,
            Some("rule-1"),
            true,
        )
        .unwrap();
        db.record_audit(
            Actor::User,
            Action::Write,
            "/work/src/main.rs",
            Decision::Allow,
            None,
            true,
        )
        .unwrap();
        drop(db);
        let db = Storage::open(&temp.path().join("audit.db")).unwrap();
        let jsonl = db.export_audit_jsonl().unwrap();
        let entries: Vec<AuditEntry> = jsonl
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].seq, 1);
        assert_eq!(entries[0].target, "rm -rf build");
        assert_eq!(entries[0].decision, Decision::Ask);
        assert!(!entries[0].ok);
        assert_eq!(entries[1].seq, 2);
        assert_eq!(entries[1].rule_id.as_deref(), Some("rule-1"));
        assert_eq!(entries[1].decision, Decision::Deny);
        assert_eq!(entries[2].seq, 3);
        assert_eq!(entries[2].target, "/work/src/main.rs");
        assert!(jsonl.ends_with('\n'));
    }

    #[test]
    fn history_is_newest_first_and_bounded() {
        let (_temp, mut db) = open();
        for index in 0..5 {
            db.record_audit(
                Actor::User,
                Action::Command,
                &format!("cmd {index}"),
                Decision::Allow,
                None,
                true,
            )
            .unwrap();
        }
        let recent = db.audit_entries(3).unwrap();
        assert_eq!(recent.len(), 3);
        assert_eq!(recent[0].seq, 5);
        assert_eq!(recent[1].seq, 4);
        assert_eq!(recent[2].seq, 3);
    }

    #[test]
    fn retention_keeps_only_newest_entries() {
        let (_temp, mut db) = open();
        for index in 0..5 {
            db.record_audit(
                Actor::Agent,
                Action::Read,
                &format!("file {index}"),
                Decision::Allow,
                None,
                true,
            )
            .unwrap();
        }
        trim(&db.conn, 2).unwrap();
        let jsonl = db.export_audit_jsonl().unwrap();
        let entries: Vec<AuditEntry> = jsonl
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].seq, 4);
        assert_eq!(entries[1].seq, 5);
    }

    #[test]
    fn targets_are_truncated_and_rows_validated() {
        let (_temp, mut db) = open();
        let long = "x".repeat(MAX_TARGET_CHARS + 100);
        db.record_audit(
            Actor::User,
            Action::Write,
            &long,
            Decision::Allow,
            None,
            true,
        )
        .unwrap();
        let jsonl = db.export_audit_jsonl().unwrap();
        let entry: AuditEntry = serde_json::from_str(jsonl.lines().next().unwrap()).unwrap();
        assert_eq!(entry.target.chars().count(), MAX_TARGET_CHARS);
        let raw = RawEntry {
            seq: 0,
            time_ms: 1,
            actor: "user".into(),
            action: "command".into(),
            target: "x".into(),
            decision: "allow".into(),
            rule_id: None,
            ok: true,
        };
        assert!(validated(raw).is_err());
        let raw = RawEntry {
            seq: 1,
            time_ms: 1,
            actor: "user".into(),
            action: "command".into(),
            target: "x".into(),
            decision: "nope".into(),
            rule_id: None,
            ok: true,
        };
        assert!(validated(raw).is_err());
    }
}
