//! Backend-only text-turn slice. No mock provider is registered in production.
//! Session content is local SQLite data; never treat it as authority to run tools.
pub mod credentials;
pub mod http;
pub mod native_credentials;
pub mod provider;
mod repository;
pub mod runner;

use serde::{Deserialize, Serialize};

pub const MAX_INPUT_BYTES: usize = 65_536;
pub const MAX_OUTPUT_BYTES: usize = 262_144;
pub const MAX_CONTEXT_BYTES: usize = 262_144;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessMode {
    ReadOnly,
    Workspace,
}
impl AccessMode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::Workspace => "workspace",
        }
    }
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub locale: String,
    pub backend: String,
    pub access_mode: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub id: String,
    pub session_id: String,
    pub ordinal: i64,
    pub state: String,
    pub user_text: String,
    pub assistant_text: String,
    pub error_code: Option<String>,
}
