//! Known gaps. These fail today. Run them with `cargo test -- --ignored`.
//! When a gap is fixed, delete its `#[ignore]` line; the test then guards the fix.

use super::super::*;
use super::helpers::*;

#[test]
#[ignore = "orphan kill line should produce a warning"]
fn orphan_kill_line_should_warn() {
    let out = parse(&[KILLED]);
    assert!(!out.warnings.is_empty());
}

#[test]
#[ignore = "an unmapped constraint overwrites a known kind with Unknown"]
fn unmapped_constraint_keeps_the_known_kind() {
    let out = parse(&[
        TRIGGER,
        STATS_START,
        "oom-kill:constraint=SOMETHING_NEW,task=x,pid=1,uid=0",
        KILLED,
    ]);
    assert_eq!(out.events[0].kind, OomKind::Cgroup);
}

#[test]
#[ignore = "a malformed task header swallows the line after it"]
fn malformed_task_header_does_not_lose_the_next_line() {
    let out = parse(&[TRIGGER, TASKS_START, OOM_KILL, KILLED]);
    assert!(out.events[0].cgroup.is_some());
}
