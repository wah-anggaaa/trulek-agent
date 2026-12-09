use serde::Serialize;

/// Only stable codes cross IPC. OS paths/errors and file contents never enter diagnostics.
#[derive(Debug, Serialize)]
pub struct AppError {
    pub code: &'static str,
}
impl AppError {
    pub fn new(code: &'static str) -> Self {
        Self { code }
    }
}
impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        use std::io::ErrorKind;
        Self::new(match error.kind() {
            ErrorKind::NotFound => "not_found",
            ErrorKind::PermissionDenied => "permission_denied",
            ErrorKind::NotADirectory => "not_directory",
            _ => "io",
        })
    }
}
impl From<rusqlite::Error> for AppError {
    fn from(_: rusqlite::Error) -> Self {
        Self::new("storage")
    }
}
impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code)
    }
}
impl std::error::Error for AppError {}
pub type Result<T> = std::result::Result<T, AppError>;
