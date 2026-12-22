#![allow(dead_code)] // each test binary uses only part of this file

use std::path::PathBuf;

use oomwhy::parse::parse_main::{ParseOutput, parse_events};
use oomwhy::source::source_main::{self, SourceKind};

pub const TWO_CGROUP_OOMS: &str = "ubuntu26-7.0.0-48-two-cgroup-ooms-dmesg.log";

pub fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Runs the real pipeline: `source` reads and normalizes the file, `parse` builds the events.
pub fn parse_fixture(name: &str) -> ParseOutput {
    let path = fixture_path(name);
    let mut opened = source_main::open(&SourceKind::File(path.clone()))
        .unwrap_or_else(|e| panic!("cannot open {path:?}: {e}"));
    let lines = opened
        .lines()
        .unwrap_or_else(|e| panic!("cannot read {path:?}: {e}"));
    parse_events(lines.into_iter())
}
