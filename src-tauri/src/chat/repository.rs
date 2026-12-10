use super::{provider::Failure, AccessMode, Session, Turn, MAX_CONTEXT_BYTES, MAX_INPUT_BYTES};
use crate::{
    error::{AppError, Result},
    storage::Storage,
};
use rusqlite::{params, OptionalExtension};

fn invalid() -> AppError {
    AppError::new("invalid_request")
}
fn session_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Session> {
    Ok(Session {
        id: row.get(0)?,
        project_id: row.get(1)?,
        title: row.get(2)?,
        locale: row.get(3)?,
        backend: row.get(4)?,
        access_mode: row.get(5)?,
    })
}
fn turn_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Turn> {
    Ok(Turn {
        id: row.get(0)?,
        session_id: row.get(1)?,
        ordinal: row.get(2)?,
        state: row.get(3)?,
        user_text: row.get(4)?,
        assistant_text: row.get(5)?,
        error_code: row.get(6)?,
    })
}
impl Storage {
    pub fn create_session(
        &mut self,
        project_id: Option<&str>,
        title: &str,
        locale: &str,
        mode: AccessMode,
    ) -> Result<Session> {
        let title = title.trim();
        if title.is_empty()
            || title.chars().count() > 120
            || title.chars().any(char::is_control)
            || !matches!(locale, "id" | "en")
        {
            return Err(invalid());
        }
        if let Some(id) = project_id {
            self.project(id)?;
        }
        let id = uuid::Uuid::new_v4().to_string();
        self.conn.execute(
            include_str!("sql/create_session.sql"),
            params![id, project_id, title, locale, mode.as_str()],
        )?;
        self.session(&id)
    }
    pub fn session(&self, id: &str) -> Result<Session> {
        self.conn
            .query_row(
                "SELECT id,project_id,title,locale,backend,access_mode FROM sessions WHERE id=?1",
                [id],
                session_row,
            )
            .optional()?
            .ok_or_else(|| AppError::new("not_found"))
    }
    /// Bounded pages; a None project means genuinely projectless sessions, not all projects.
    pub fn list_sessions(&self, project_id: Option<&str>, offset: u32) -> Result<Vec<Session>> {
        if let Some(id) = project_id {
            self.project(id)?;
        }
        let mut q = self.conn.prepare("SELECT id,project_id,title,locale,backend,access_mode FROM sessions WHERE project_id IS ?1 ORDER BY created_order DESC LIMIT 50 OFFSET ?2")?;
        let rows = q
            .query_map(params![project_id, offset], session_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
    /// At most 20 turns and 1 MiB of text per page; continue after the last returned ordinal.
    pub fn list_turns(&self, session_id: &str, after_ordinal: u32) -> Result<Vec<Turn>> {
        self.session(session_id)?;
        let mut q = self.conn.prepare("SELECT id,session_id,ordinal,state,user_text,assistant_text,error_code FROM turns WHERE session_id=?1 AND ordinal>?2 ORDER BY ordinal LIMIT 20")?;
        let mut rows = q.query(params![session_id, after_ordinal])?;
        let mut result = Vec::new();
        let mut bytes = 0;
        while let Some(row) = rows.next()? {
            let turn = turn_row(row)?;
            bytes += turn.user_text.len() + turn.assistant_text.len();
            if bytes > 1_048_576 {
                break;
            }
            result.push(turn);
        }
        Ok(result)
    }
    pub fn turn(&self, id: &str) -> Result<Turn> {
        self.conn.query_row("SELECT id,session_id,ordinal,state,user_text,assistant_text,error_code FROM turns WHERE id=?1", [id], turn_row)
            .optional()?.ok_or_else(|| AppError::new("not_found"))
    }
    pub(crate) fn begin_turn(&mut self, session_id: &str, text: &str) -> Result<Turn> {
        if text.trim().is_empty() || text.len() > MAX_INPUT_BYTES || text.contains('\0') {
            return Err(invalid());
        }
        self.session(session_id)?;
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let running: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM turns WHERE session_id=?1 AND state='running')",
            [session_id],
            |r| r.get(0),
        )?;
        if running {
            return Err(AppError::new("busy"));
        }
        let id = uuid::Uuid::new_v4().to_string();
        tx.execute(
            include_str!("sql/begin_turn.sql"),
            params![id, session_id, text],
        )?;
        tx.commit()?;
        self.turn(&id)
    }
    pub(crate) fn append_delta(&self, id: &str, text: &str) -> Result<()> {
        if text.contains('\0') {
            return Err(invalid());
        }
        if self
            .conn
            .execute(include_str!("sql/append_delta.sql"), params![text, id])?
            != 1
        {
            return Err(AppError::new("invalid_state"));
        }
        Ok(())
    }
    pub(crate) fn finish_turn(&self, id: &str, failure: Option<Failure>) -> Result<Turn> {
        let state = match failure {
            None => "completed",
            Some(Failure::Cancelled) => "cancelled",
            Some(_) => "failed",
        };
        if self.conn.execute(
            include_str!("sql/finish_turn.sql"),
            params![state, failure.map(Failure::code), id],
        )? != 1
        {
            return Err(AppError::new("invalid_state"));
        }
        self.turn(id)
    }
    /// Worker-owned cleanup only; never interrupt a different/live turn by session ID.
    pub(crate) fn interrupt_turn(&self, id: &str) -> Result<()> {
        self.conn.execute(
            include_str!("sql/finish_turn.sql"),
            params!["interrupted", "interrupted", id],
        )?;
        Ok(())
    }
    /// Explicit recovery only after the caller has acquired exclusive application ownership.
    /// Never call on every DB connection open: it would interrupt another live worker.
    pub(crate) fn interrupt_orphaned_turns(&self) -> Result<usize> {
        Ok(self.conn.execute(
            "UPDATE turns SET state='interrupted',error_code='interrupted' WHERE state='running'",
            [],
        )?)
    }
    pub(crate) fn completed_context(
        &self,
        session_id: &str,
        current_bytes: usize,
    ) -> Result<Vec<(String, String)>> {
        let mut q = self.conn.prepare(include_str!("sql/context.sql"))?;
        let mut rows = q.query([session_id])?;
        let mut remaining = MAX_CONTEXT_BYTES.saturating_sub(current_bytes);
        let mut context = Vec::new();
        // Keep a contiguous recent suffix; don't skip a large recent turn to include older text.
        while let Some(row) = rows.next()? {
            let user: String = row.get(0)?;
            let assistant: String = row.get(1)?;
            let size = user.len() + assistant.len();
            if size > remaining {
                break;
            }
            remaining -= size;
            context.push((user, assistant));
        }
        context.reverse();
        Ok(context)
    }
}

impl Storage {
    /// Read both fields in one statement/snapshot: never pair a new origin with
    /// an old model during a concurrent update. Persisted data is revalidated.
    pub fn provider_config(&self) -> Result<Option<super::provider::ProviderConfig>> {
        use super::provider::{ProviderConfig, ProviderPreset};
        let (preset, model, custom): (Option<String>, Option<String>, Option<String>) =
            self.conn.query_row(
                "SELECT (SELECT value FROM preferences WHERE key='chat.provider_preset'),
                    (SELECT value FROM preferences WHERE key='chat.provider_model'),
                    (SELECT value FROM preferences WHERE key='chat.provider_custom')",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
        match (preset, model, custom) {
            (None, None, None) => Ok(None),
            (Some(preset), Some(model), custom) => {
                let preset =
                    ProviderPreset::from_stored(&preset).ok_or_else(|| AppError::new("storage"))?;
                let custom = custom
                    .map(|json| {
                        serde_json::from_str::<super::provider::CustomInput>(&json)
                            .map_err(|_| AppError::new("storage"))
                    })
                    .transpose()?;
                ProviderConfig::with_custom(preset, &model, custom)
                    .map(Some)
                    .map_err(|_| AppError::new("storage"))
            }
            _ => Err(AppError::new("storage")),
        }
    }
    /// Metadata only: no key/header/secret column, environment or file fallback.
    /// A validated config does not change UnavailableProvider or grant network I/O.
    pub fn set_provider_config(&mut self, config: &super::provider::ProviderConfig) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO preferences(key,value) VALUES ('chat.provider_preset',?1)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [config.preset().as_str()],
        )?;
        tx.execute(
            "INSERT INTO preferences(key,value) VALUES ('chat.provider_model',?1)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [config.model()],
        )?;
        if let Some(custom) = config.custom() {
            let json = serde_json::to_string(custom).map_err(|_| AppError::new("storage"))?;
            tx.execute("INSERT INTO preferences(key,value) VALUES ('chat.provider_custom',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[json])?;
        } else {
            tx.execute(
                "DELETE FROM preferences WHERE key='chat.provider_custom'",
                [],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
    /// Idempotently remove only provider metadata keys. This does not delete
    /// credentials (handled separately by the credential boundary) or chat/history.
    pub fn clear_provider_config(&mut self) -> Result<()> {
        self.conn.execute(
            "DELETE FROM preferences WHERE key IN ('chat.provider_preset','chat.provider_model','chat.provider_custom')",
            [],
        )?;
        Ok(())
    }
}
