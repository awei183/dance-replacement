//! Reusable RunningHub client, application import, and local registry library.

/// RunningHub HTTP client and task-result helpers.
pub mod api;
/// Parsing and synchronization of RunningHub AI application definitions.
pub mod app_import;
pub mod app_run;
/// Shared RunningHub command-line entry point.
pub mod cli;
/// Shared configuration for the CLI and application integrations.
pub mod config;
/// Local SQLite application registry, parameters, concurrency, and history.
pub mod registry;

use serde_json::Value;
use std::io;

/// Convenient result alias using the CLI's structured [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

/// Structured CLI or library failure with a stable machine-readable code.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct Error {
    /// Stable error code used by scripts.
    pub code: &'static str,
    /// Human-readable, secret-redacted message.
    pub message: String,
    /// Optional structured context.
    pub detail: Value,
}

impl Error {
    /// Construct an error with no structured detail.
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            detail: Value::Null,
        }
    }
}

impl From<io::Error> for Error {
    fn from(err: io::Error) -> Self {
        Self::new("IO_ERROR", err.to_string())
    }
}
