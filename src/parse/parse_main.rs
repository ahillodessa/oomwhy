use crate::facts::facts_main;
use crate::source::source_main;

pub fn parse_events(lines: impl Iterator<Item = source_main::LogLine>) -> ParseOutput {
    ParseOutput {
        events: Vec::new(),
        warnings: Vec::new(),
    }
}

pub struct ParseOutput {
    pub events: Vec<facts_main::OomEvent>,
    pub warnings: Vec<ParseWarning>,
}

pub enum ParseWarning {
    IncompleteEvent { event_id: usize, missing: &'static str },  // cli then exits 4
    TruncatedLine { line: usize },
    UnrecognizedFormat { line: usize },
}

enum State { Idle, Triggered, Summary, TaskTable, Constraint, Killed }   // internal