use std::path::PathBuf;
use thiserror::Error;

use crate::facts::facts_main;

pub enum SourceKind {
    Auto,                    // v0.2: journal, then kmsg
    File(PathBuf),
    Stdin,
    Journal,                 // v0.2
    Kmsg,                    // v0.2
}

pub struct LogLine {
    pub index: usize,        // 0-based line number, used as evidence
    pub text: String,        // timestamp prefix already removed
    pub time: Option<facts_main::Timestamp>,

}

pub trait LogSource {
    fn lines(&mut self) -> Result<Vec<LogLine>, SourceError>;
}

#[derive(Debug, Error)]
pub enum SourceError {
    #[error("File not found: {0}")]
    NotFound(PathBuf),
    #[error("Permission denied for: {what}, hint: {hint}")]
    PermissionDenied { what: String, hint: String },   // cli maps to exit 3
    #[error("Failed to open log file: {0}")]
    Io(#[from]std::io::Error),
    #[error("Invalid format: {0}")]
    InvalidFormat(String),
}

pub fn open(kind: &SourceKind) -> Result<Box<dyn LogSource>, SourceError> {
    Err(SourceError::InvalidFormat("".to_string()))
}

pub fn check_access() -> Vec<facts_main::CheckItem> {
    let ret_fact = Vec::new();
    ret_fact
}     // used by `oomwhy check`
