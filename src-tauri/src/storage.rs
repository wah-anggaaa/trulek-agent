use crate::error::{AppError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::path::Path;

#[derive(Clone, Debug, Serialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub locale: String,
    pub projects: Vec<Project>,
    pub last_project_id: Option<String>,
}

pub struct Storage {
    pub(crate) conn: Connection,
}
impl Storage {
    pub fn open(path: &Path) -> Result<Self> {
        let mut conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(3))?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > 4 {
            return Err(AppError::new("storage"));
        }
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        if version < 4 {
            let tx = conn.transaction()?;
            if version < 3 {
                if version == 0 {
                    tx.execute_batch(include_str!("../migrations/0001_initial.sql"))?;
                }
                if version < 2 {
                    tx.execute_batch(include_str!("../migrations/0002_chat.sql"))?;
                }
                tx.execute_batch(include_str!("../migrations/0003_turn_state_integrity.sql"))?;
            }
            tx.execute_batch(include_str!("../migrations/0004_audit.sql"))?;
            tx.commit()?;
        }
        Ok(Self { conn })
    }
    pub fn snapshot(&self) -> Result<Snapshot> {
        let mut query = self
            .conn
            .prepare("SELECT id, name, path FROM projects ORDER BY opened_order DESC LIMIT 20")?;
        let projects = query
            .query_map([], project_row)?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let locale = self.preference("locale")?.unwrap_or_else(|| "id".into());
        if locale != "id" && locale != "en" {
            return Err(AppError::new("storage"));
        }
        Ok(Snapshot {
            locale,
            projects,
            last_project_id: self.preference("last_project")?,
        })
    }
    fn preference(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM preferences WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }
    pub fn project(&self, id: &str) -> Result<Project> {
        self.conn
            .query_row(
                "SELECT id, name, path FROM projects WHERE id = ?1",
                [id],
                project_row,
            )
            .optional()?
            .ok_or_else(|| AppError::new("not_found"))
    }
    pub fn remember(&mut self, name: &str, path: &str) -> Result<Project> {
        let tx = self.conn.transaction()?;
        let id = tx
            .query_row("SELECT id FROM projects WHERE path = ?1", [path], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        tx.execute("INSERT INTO projects(id,name,path,opened_order) VALUES (?1,?2,?3,(SELECT COALESCE(MAX(opened_order),0)+1 FROM projects)) ON CONFLICT(path) DO UPDATE SET name=excluded.name, opened_order=excluded.opened_order", params![id, name, path])?;
        tx.execute("INSERT INTO preferences(key,value) VALUES ('last_project',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [&id])?;
        tx.execute(include_str!("chat/sql/retain_recent_projects.sql"), [])?;
        tx.commit()?;
        Ok(Project {
            id,
            name: name.into(),
            path: path.into(),
        })
    }
    pub fn set_locale(&self, locale: &str) -> Result<()> {
        if locale != "id" && locale != "en" {
            return Err(AppError::new("invalid_path"));
        }
        self.conn.execute("INSERT INTO preferences(key,value) VALUES ('locale',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [locale])?;
        Ok(())
    }
    /// Command rules for the global scope (`None`) or a project (`Some(id)`).
    /// Stored as validated JSON in preferences; empty when never saved.
    pub fn command_rules(&self, scope: Option<&str>) -> Result<crate::permissions::RuleSet> {
        let Some(json) = self.preference(&rule_key(scope))? else {
            return Ok(crate::permissions::RuleSet::default());
        };
        crate::permissions::RuleSet::parse(json.as_bytes()).map_err(|_| AppError::new("storage"))
    }
    pub fn save_command_rules(
        &self,
        scope: Option<&str>,
        rules: &crate::permissions::RuleSet,
    ) -> Result<()> {
        self.conn.execute("INSERT INTO preferences(key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![rule_key(scope), rules.to_json()])?;
        Ok(())
    }
}

fn rule_key(scope: Option<&str>) -> String {
    match scope {
        None => "command_rules".into(),
        Some(id) => format!("command_rules:{id}"),
    }
}
fn project_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: row.get(0)?,
        name: row.get(1)?,
        path: row.get(2)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_rules_round_trip_per_scope() {
        let dir = tempfile::tempdir().unwrap();
        let storage = Storage::open(&dir.path().join("state.db")).unwrap();
        assert!(storage.command_rules(None).unwrap().rules.is_empty());
        let set = crate::permissions::RuleSet {
            rules: vec![crate::permissions::Rule {
                id: "r0".into(),
                action: crate::permissions::ActionKind::Command,
                pattern: "rm *".into(),
                decision: crate::permissions::Decision::Deny,
            }],
        };
        storage.save_command_rules(None, &set).unwrap();
        storage.save_command_rules(Some("p1"), &set).unwrap();
        assert_eq!(storage.command_rules(None).unwrap().rules.len(), 1);
        assert_eq!(storage.command_rules(Some("p1")).unwrap().rules.len(), 1);
        assert!(storage.command_rules(Some("p2")).unwrap().rules.is_empty());
    }
}
