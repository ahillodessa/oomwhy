use std::path::PathBuf;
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

pub enum SourceError {
    NotFound(PathBuf),
    PermissionDenied { what: String, hint: String },   // cli maps to exit 3
    Io(std::io::Error),
    InvalidFormat(String),
}

pub fn open(kind: &SourceKind) -> Result<Box<dyn LogSource>, SourceError> {
    Err(SourceError::InvalidFormat("".to_string()))
}

pub fn check_access() -> Vec<facts_main::CheckItem> {
    let ret_fact = Vec::new();
    ret_fact
}     // used by `oomwhy check`
