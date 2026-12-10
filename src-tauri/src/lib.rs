pub mod chat;
pub mod error;
pub mod shell;
pub mod storage;
pub mod workspace;

#[cfg(feature = "desktop")]
mod desktop;
#[cfg(feature = "desktop")]
pub use desktop::run;
