pub mod activity;
pub mod audit;
pub mod changes;
pub mod chat;
pub mod error;
pub mod gate;
pub mod permissions;
pub mod shell;
pub mod storage;
pub mod terminal;
pub mod workspace;
pub mod workspace_jobs;

#[cfg(feature = "desktop")]
mod desktop;
#[cfg(feature = "desktop")]
pub use desktop::run;
