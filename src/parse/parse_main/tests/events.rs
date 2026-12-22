//! Short synthetic reports built from real lines: boundaries, warnings, `kind` priority.

use super::super::*;
use super::helpers::*;

// ---------- a complete event ----------

#[test]
fn minimal_event_is_parsed_completely() {
    let out = parse(&minimal_event());
    assert_eq!(out.warnings, no_warnings());
    assert_eq!(out.events.len(), 1);
    let e = &out.events[0];
    assert_eq!((e.id, e.first_line, e.last_line), (1, 0, 15));
    assert_eq!(e.kind, OomKind::Cgroup);
    assert_eq!(e.trigger.as_ref().map(|t| t.pid), Some(83447));
    assert_eq!(
        e.cgroup.as_ref().and_then(|c| c.oom_memcg.as_deref()),
        Some(CGROUP)
    );
    assert_eq!(e.tasks.len(), 1);
    assert_eq!(e.victim.as_ref().map(|v| v.task.pid), Some(83447));
    let m = e.memcg.as_ref().unwrap();
    assert_eq!(
        (m.usage, m.anon, m.kernel),
        (Some(1_048_576), Some(962_560), Some(86_016))
    );
    // the stats block ends at MIN_PROTECTION, which is kept as a raw line
    assert_eq!(e.raw_lines, vec![MIN_PROTECTION.to_string()]);
}

#[test]
fn minimal_event_is_internally_consistent() {
    let e = &parse(&minimal_event()).events[0];
    let m = e.memcg.as_ref().unwrap();
    assert_eq!(m.anon.unwrap() + m.kernel.unwrap(), m.usage.unwrap());
    let (t, v) = (&e.tasks[0], e.victim.as_ref().unwrap());
    assert_eq!(
        t.rss.unwrap(),
        t.rss_anon_pages.unwrap() + t.rss_file_pages.unwrap() + t.rss_shmem_pages.unwrap()
    );
    assert_eq!(v.total_vm_kib, t.total_vm.map(|pages| pages * 4)); // 4 KiB pages
    assert_eq!(v.pgtables_kib.map(|k| k * 1024), t.page_tables);
}

// ---------- raw lines and noise ----------

#[test]
fn unclaimed_lines_inside_an_event_go_to_raw_lines() {
    let out = parse(&[TRIGGER, "Hardware name: x", "Call trace:", KILLED]);
    assert_eq!(
        out.events[0].raw_lines,
        vec!["Hardware name: x", "Call trace:"]
    );
}

#[test]
fn lines_outside_events_are_ignored() {
    let mut input = vec!["noise before", "Call trace:"];
    input.extend(minimal_event());
    input.extend(["noise after", "oom_kill_process+0x2a4/0x350"]);
    let out = parse(&input);
    assert_eq!(out.events.len(), 1);
    assert_eq!(out.warnings, no_warnings());
    assert!(!out.events[0].raw_lines.iter().any(|l| l.contains("noise")));
    assert_eq!(out.events[0].first_line, 2);
}

#[test]
fn systemd_oomd_and_call_trace_lines_create_no_event() {
    let out = parse(&[
        "systemd[1]: Stopping systemd-oomd.service - Userspace Out-Of-Memory (OOM) Killer...",
        "systemd[1]: Started systemd-oomd.service - Userspace Out-Of-Memory (OOM) Killer.",
        "systemd[1]: Listening on systemd-oomd.socket - Userspace Out-Of-Memory (OOM) Killer Socket.",
        "oom_kill_process+0x2a4/0x350",
        "out_of_memory+0xe8/0x3a0",
        "Memory: 1765796K/4194304K available (27904K kernel code, 6306K rwdata)",
    ]);
    assert!(out.events.is_empty());
    assert_eq!(out.warnings, no_warnings());
}

#[test]
fn boot_memory_line_inside_an_event_does_not_touch_the_fields() {
    let out = parse(&[
        TRIGGER,
        "Memory: 1765796K/4194304K available (27904K kernel code)",
        KILLED,
    ]);
    let e = &out.events[0];
    assert!(e.memcg.is_none());
    assert_eq!(e.raw_lines.len(), 1);
}

#[test]
fn empty_and_unrelated_input() {
    assert_eq!(
        parse(&[]),
        ParseOutput {
            events: Vec::new(),
            warnings: Vec::new()
        }
    );
    let out = parse(&["[    0.000000] Booting Linux", "usb 1-1: new device", ""]);
    assert!(out.events.is_empty() && out.warnings.is_empty());
}

// ---------- block boundaries ----------

#[test]
fn stats_block_without_min_protection_line_keeps_the_task_table() {
    let input: Vec<&str> = minimal_event()
        .into_iter()
        .filter(|l| *l != MIN_PROTECTION)
        .collect();
    let out = parse(&input);
    assert_eq!(out.warnings, no_warnings());
    assert_eq!(out.events[0].tasks.len(), 1);
    assert!(out.events[0].victim.is_some());
}

#[test]
fn task_table_followed_directly_by_the_kill_line() {
    let out = parse(&[TRIGGER, TASKS_START, TASKS_HEADER, TASK_ROW, KILLED]);
    assert_eq!(out.warnings, no_warnings());
    assert_eq!(out.events.len(), 1);
    assert_eq!(out.events[0].tasks.len(), 1);
    assert!(out.events[0].victim.is_some());
}

#[test]
fn line_after_the_task_table_is_still_classified() {
    // the oom-kill: line ends the table and must still be parsed
    let out = parse(&[
        TRIGGER,
        TASKS_START,
        TASKS_HEADER,
        TASK_ROW,
        OOM_KILL,
        KILLED,
    ]);
    assert_eq!(
        out.events[0]
            .cgroup
            .as_ref()
            .and_then(|c| c.oom_memcg.as_deref()),
        Some(CGROUP)
    );
}

// ---------- incomplete and odd input ----------

#[test]
fn two_triggers_in_a_row_mark_the_first_event_incomplete() {
    let out = parse(&[TRIGGER, "Hardware name: x", TRIGGER, KILLED]);
    assert_eq!(out.events.len(), 2);
    assert_eq!(incomplete_ids(&out), vec![1]);
    let (a, b) = (&out.events[0], &out.events[1]);
    assert_eq!((a.id, a.first_line, a.last_line), (1, 0, 1));
    assert!(a.victim.is_none());
    assert_eq!((b.id, b.first_line, b.last_line), (2, 2, 3));
    assert!(b.victim.is_some());
}

#[test]
fn end_of_input_inside_an_event_is_reported_incomplete() {
    let out = parse(&[TRIGGER, MEMORY]);
    assert_eq!(out.events.len(), 1);
    assert_eq!(incomplete_ids(&out), vec![1]);
    assert_eq!(out.events[0].last_line, 1);
    assert!(out.events[0].victim.is_none());
}

#[test]
fn bad_pid_in_the_kill_line_still_finishes_the_event() {
    let out = parse(&[
        TRIGGER,
        "Memory cgroup out of memory: Killed process abc (x) total-vm:1kB",
    ]);
    assert_eq!(out.events.len(), 1);
    assert!(out.events[0].victim.is_none());
    assert!(incomplete_ids(&out).is_empty());
    assert_eq!(out.warnings.len(), 1);
}

#[test]
fn orphan_kill_line_creates_no_event() {
    let out = parse(&[KILLED]);
    assert!(out.events.is_empty());
}

// ---------- `kind` priorities ----------

#[test]
fn kind_falls_back_to_the_kill_line_prefix() {
    assert_eq!(parse(&[TRIGGER, KILLED]).events[0].kind, OomKind::Cgroup);
    let global = "Out of memory: Killed process 5 (foo) total-vm:1kB, anon-rss:1kB, file-rss:0kB, shmem-rss:0kB, UID:0 pgtables:4kB oom_score_adj:0";
    let out = parse(&[TRIGGER, global]);
    assert_eq!(out.events[0].kind, OomKind::Global);
    assert_eq!(out.events[0].victim.as_ref().map(|v| v.task.pid), Some(5));
}

#[test]
fn kind_falls_back_to_the_stats_line() {
    let out = parse(&[TRIGGER, STATS_START, "anon 1"]);
    assert_eq!(out.events[0].kind, OomKind::Cgroup);
}

#[test]
fn constraint_beats_the_stats_fallback() {
    let out = parse(&[
        TRIGGER,
        STATS_START,
        "oom-kill:constraint=CONSTRAINT_NONE,task=x,pid=1,uid=0",
        KILLED,
    ]);
    assert_eq!(out.events[0].kind, OomKind::Global);
}

const OOM_KILL_PID_12: &str =
    "oom-kill:constraint=CONSTRAINT_MEMCG,oom_memcg=/a,task_memcg=/a,task=worker,pid=12,uid=0";
const KILLED_PID_34: &str = "Memory cgroup out of memory: Killed process 34 (worker) total-vm:1kB, anon-rss:1kB, file-rss:0kB, shmem-rss:0kB, UID:0 pgtables:4kB oom_score_adj:0";

#[test]
fn pid_mismatch_between_oom_kill_and_kill_line_warns() {
    let out = parse(&[TRIGGER, OOM_KILL_PID_12, KILLED_PID_34]);
    assert_eq!(out.events.len(), 1);
    assert_eq!(out.events[0].victim.as_ref().map(|v| v.task.pid), Some(34));
    assert_eq!(
        out.warnings,
        vec![ParseWarning::InconsistentVictim {
            line: 2,
            announced_pid: 12,
            killed_pid: 34
        }]
    );
}

// ---------- matching between `oom-kill` and `killed line` pid's ----------

#[test]
fn matching_pids_give_no_warning() {
    let out = parse(&[TRIGGER, OOM_KILL, KILLED]); // both say 83447
    assert_eq!(out.warnings, no_warnings());
}

#[test]
fn no_oom_kill_line_means_no_pid_comparison() {
    let out = parse(&[TRIGGER, KILLED_PID_34]);
    assert_eq!(out.warnings, no_warnings());
}

#[test]
fn unparsable_kill_line_gives_one_warning_not_a_mismatch() {
    let out = parse(&[
        TRIGGER,
        OOM_KILL_PID_12,
        "Memory cgroup out of memory: Killed process abc (x) total-vm:1kB",
    ]);
    assert_eq!(out.warnings.len(), 1);
    assert!(matches!(
        out.warnings[0],
        ParseWarning::FieldNotParsed { .. }
    ));
}

#[test]
fn announced_pid_does_not_leak_into_the_next_event() {
    // event 1 is cut off after its oom-kill: line; event 2 has no oom-kill: line at all
    let out = parse(&[TRIGGER, OOM_KILL_PID_12, TRIGGER, KILLED_PID_34]);
    assert_eq!(out.events.len(), 2);
    assert_eq!(incomplete_ids(&out), vec![1]);
    assert!(
        !out.warnings
            .iter()
            .any(|w| matches!(w, ParseWarning::InconsistentVictim { .. }))
    );
}

#[test]
fn missing_task_header_warns_but_the_next_line_is_still_classified() {
    // kill line directly after "Tasks state": the event must still close with its victim
    let out = parse(&[TRIGGER, TASKS_START, KILLED]);
    assert_eq!(out.events.len(), 1);
    assert!(incomplete_ids(&out).is_empty());
    assert_eq!(
        out.events[0].victim.as_ref().map(|v| v.task.pid),
        Some(83447)
    );
    assert_eq!(out.warnings.len(), 1);
    assert!(matches!(
        out.warnings[0],
        ParseWarning::FieldNotParsed { line: 2, .. }
    ));
}

#[test]
fn missing_task_header_does_not_lose_the_oom_kill_line() {
    let out = parse(&[TRIGGER, TASKS_START, OOM_KILL, KILLED]);
    assert!(out.events[0].cgroup.is_some());
    assert_eq!(out.warnings.len(), 1); // only the header warning
}

#[test]
fn valid_task_row_followed_by_the_kill_line_gives_no_warning() {
    let out = parse(&[TRIGGER, TASKS_START, TASKS_HEADER, TASK_ROW, KILLED]);
    assert_eq!(out.warnings, no_warnings());
    assert_eq!(out.events[0].tasks.len(), 1);
}

#[test]
fn orphan_kill_line_warns() {
    let out = parse(&[KILLED]);
    assert!(out.events.is_empty());
    assert_eq!(out.warnings, vec![ParseWarning::OrphanKillLine { line: 0 }]);
}

#[test]
fn kill_line_after_a_closed_event_is_an_orphan() {
    let mut input = minimal_event();
    input.push(KILLED); // a second kill line, no new trigger
    let out = parse(&input);
    assert_eq!(out.events.len(), 1);
    assert_eq!(
        out.warnings,
        vec![ParseWarning::OrphanKillLine { line: 16 }]
    );
}

#[test]
fn text_mentioning_killed_process_outside_an_event_is_not_an_orphan() {
    let out = parse(&["audit: something about Killed process 5 in a message"]);
    assert_eq!(out.warnings, no_warnings());
}

#[test]
fn unrecognized_constraint_still_reads_the_cgroup_paths() {
    let out = parse(&[
        TRIGGER,
        "oom-kill:constraint=SOMETHING_NEW,oom_memcg=/a,task_memcg=/b,task=x,pid=1,uid=0",
    ]);
    let cg = out.events[0].cgroup.as_ref().unwrap();
    assert_eq!(
        (cg.oom_memcg.as_deref(), cg.task_memcg.as_deref()),
        (Some("/a"), Some("/b"))
    );
    assert!(
        out.warnings
            .iter()
            .any(|w| matches!(w, ParseWarning::FieldNotParsed { .. }))
    );
}

#[test]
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
fn malformed_task_header_does_not_lose_the_next_line() {
    let out = parse(&[TRIGGER, TASKS_START, OOM_KILL, KILLED]);
    assert!(out.events[0].cgroup.is_some());
}
