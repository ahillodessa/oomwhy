//! One function or one line shape per test.

use super::super::*;
use super::helpers::*;

// ---------- trigger line and CPU line ----------

#[test]
fn trigger_name_and_first_line() {
    let ev = new_oom_event(7, ll(42, TRIGGER));
    assert_eq!(ev.id, 7);
    assert_eq!(ev.first_line, 42);
    assert_eq!(ev.kind, OomKind::Unknown);
    let t = ev.trigger.unwrap();
    assert_eq!((t.name.as_str(), t.pid), ("test-oom", 0)); // pid comes from the CPU line
}

#[test]
fn trigger_name_with_spaces() {
    let ev = new_oom_event(
        1,
        ll(
            0,
            "tmux: server invoked oom-killer: gfp_mask=0x0, order=0, oom_score_adj=0",
        ),
    );
    assert_eq!(ev.trigger.unwrap().name, "tmux: server");
}

#[test]
fn cpu_line_sets_trigger_pid() {
    let mut ev = fresh_event();
    assert_eq!(parse_cpu_line(&ll(1, CPU), &mut ev), None);
    assert_eq!(ev.trigger.unwrap().pid, 83447);
}

#[test]
fn cpu_line_keeps_the_first_pid() {
    let mut ev = fresh_event();
    parse_cpu_line(&ll(1, CPU), &mut ev);
    parse_cpu_line(&ll(2, "CPU: 1 UID: 0 PID: 999 Comm: other"), &mut ev);
    assert_eq!(ev.trigger.unwrap().pid, 83447);
}

#[test]
fn cpu_line_without_pid_or_with_bad_pid_warns() {
    let mut ev = fresh_event();
    let w = parse_cpu_line(&ll(3, "CPU: 0 Comm: test-oom"), &mut ev);
    assert!(matches!(
        w,
        Some(ParseWarning::FieldNotParsed { line: 3, .. })
    ));
    let w = parse_cpu_line(&ll(4, "CPU: 0 UID: 1000 PID: abc Comm: x"), &mut ev);
    assert!(matches!(
        w,
        Some(ParseWarning::FieldNotParsed { line: 4, .. })
    ));
    assert_eq!(ev.trigger.unwrap().pid, 0);
}

// ---------- memory: and swap: lines ----------

#[test]
fn memory_line_is_converted_to_bytes() {
    let mut ev = fresh_event();
    assert_eq!(parse_memcgroup_line(&ll(1, MEMORY), &mut ev), None);
    let m = ev.memcg.unwrap();
    assert_eq!(m.usage, Some(1024 * 1024));
    assert_eq!(m.limit, Some(1024 * 1024));
    assert_eq!(m.fail_count, Some(18)); // a count, not kB
}

#[test]
fn malformed_memory_line_warns() {
    let mut ev = fresh_event();
    let w = parse_memcgroup_line(&ll(7, "memory: usage lots"), &mut ev);
    assert!(matches!(
        w,
        Some(ParseWarning::FieldNotParsed { line: 7, .. })
    ));
}

#[test]
fn swap_line_is_converted_to_bytes() {
    let mut ev = fresh_event();
    assert_eq!(parse_swapcgroup_line(&ll(1, SWAP), &mut ev), None);
    let m = ev.memcg.unwrap();
    assert_eq!((m.swap_usage, m.swap_limit), (Some(0), Some(0)));

    let mut ev = fresh_event();
    parse_swapcgroup_line(
        &ll(1, "swap: usage 100kB, limit 2048kB, failcnt 0"),
        &mut ev,
    );
    let m = ev.memcg.unwrap();
    assert_eq!(
        (m.swap_usage, m.swap_limit),
        (Some(102_400), Some(2_097_152))
    );
}

// ---------- stats block ----------

#[test]
fn stat_line_needs_exactly_two_tokens_and_a_number() {
    assert_eq!(parse_stat_line("anon 962560"), Some(("anon", 962_560)));
    assert_eq!(parse_stat_line(MIN_PROTECTION), None);
    assert_eq!(parse_stat_line("anon"), None);
    assert_eq!(parse_stat_line("anon 1 2"), None);
    assert_eq!(parse_stat_line("anon -5"), None);
}

#[test]
fn stats_use_exact_keys() {
    let mut ev = fresh_event();
    let lines = [
        "anon 10",
        "anon_thp 99",
        "active_anon 98",
        "file 20",
        "file_mapped 97",
        "kernel 30",
        "kernel_stack 96",
        "shmem 40",
        "pagetables 50",
    ];
    for (i, l) in lines.iter().enumerate() {
        assert_eq!(parse_memcgroup_stats(&ll(i, l), &mut ev), None);
    }
    let m = ev.memcg.unwrap();
    assert_eq!(
        (m.anon, m.file, m.kernel, m.shmem, m.page_tables),
        (Some(10), Some(20), Some(30), Some(40), Some(50))
    );
}

// ---------- task table ----------

#[test]
fn task_header_drops_the_pid_column() {
    let mut header = Vec::new();
    assert_eq!(parse_task_header(&ll(1, TASKS_HEADER), &mut header), None);
    assert_eq!(header.len(), 11);
    assert_eq!(header.first().map(String::as_str), Some("uid"));
    assert_eq!(header.last().map(String::as_str), Some("name"));
}

#[test]
fn malformed_task_header_warns_and_stays_empty() {
    let mut header = Vec::new();
    let w = parse_task_header(&ll(5, "oom-kill:constraint=CONSTRAINT_MEMCG"), &mut header);
    assert!(matches!(
        w,
        Some(ParseWarning::FieldNotParsed { line: 5, .. })
    ));
    assert!(header.is_empty());
}

#[test]
fn task_row_is_mapped_by_column_name() {
    let t = parse_task_row(TASK_ROW, &real_header()).unwrap();
    assert_eq!(t.pid, 83447);
    assert_eq!(t.uid, Some(1000));
    assert_eq!(t.total_vm, Some(1866));
    assert_eq!(t.rss, Some(918));
    assert_eq!(
        (t.rss_anon_pages, t.rss_file_pages, t.rss_shmem_pages),
        (Some(235), Some(683), Some(0))
    );
    assert_eq!(t.page_tables, Some(57_344));
    assert_eq!(t.swap, Some(0));
    assert_eq!(t.oom_score_adj, Some(200));
    assert_eq!(t.name, "test-oom");
}

#[test]
fn task_name_with_spaces_is_kept_whole() {
    let row = "[  4242]  1000  4242      100       50       10       40         0     4096        0             0 Web Content";
    let t = parse_task_row(row, &real_header()).unwrap();
    assert_eq!(t.name, "Web Content");
}

#[test]
fn older_kernel_columns_give_none_for_missing_ones() {
    let header: Vec<String> = "uid tgid total_vm rss pgtables_bytes swapents oom_score_adj name"
        .split(' ')
        .map(String::from)
        .collect();
    let t = parse_task_row(
        "[  83447]  1000 83447 1866 918 57344 0 200 test-oom",
        &header,
    )
    .unwrap();
    assert_eq!(t.rss, Some(918));
    assert_eq!(t.page_tables, Some(57_344));
    assert_eq!(t.rss_anon_pages, None);
    assert_eq!(t.name, "test-oom");
}

#[test]
fn non_rows_are_rejected() {
    let h = real_header();
    assert!(parse_task_row(TASKS_HEADER, &h).is_none()); // "[  pid  ]" is not a number
    assert!(parse_task_row(OOM_KILL, &h).is_none());
    assert!(parse_task_row(KILLED, &h).is_none());
    assert!(parse_task_row("", &h).is_none());
}

// ---------- oom-kill: line and kill line ----------

#[test]
fn oom_kill_line_gives_kind_and_cgroup_paths() {
    let mut ev = fresh_event();
    assert_eq!(parse_oom_kill_line(&ll(1, OOM_KILL), &mut ev), None);
    assert_eq!(ev.kind, OomKind::Cgroup);
    let cg = ev.cgroup.unwrap();
    assert_eq!(cg.oom_memcg.as_deref(), Some(CGROUP));
    assert_eq!(cg.task_memcg.as_deref(), Some(CGROUP));
}

#[test]
fn oom_kill_line_ignores_pieces_without_equals() {
    let mut ev = fresh_event();
    let line = "oom-kill:constraint=CONSTRAINT_NONE,global_oom,task=x,pid=1,uid=0";
    assert_eq!(parse_oom_kill_line(&ll(1, line), &mut ev), None);
    assert_eq!(ev.kind, OomKind::Global);
    assert!(ev.cgroup.is_none());
}

#[test]
fn constraint_values() {
    assert_eq!(kind_from_constraint("CONSTRAINT_MEMCG"), OomKind::Cgroup);
    assert_eq!(kind_from_constraint("CONSTRAINT_NONE"), OomKind::Global);
    assert_eq!(kind_from_constraint("CONSTRAINT_CPUSET"), OomKind::Unknown);
}

#[test]
fn killed_line_gives_victim_sizes_in_kib() {
    let mut ev = fresh_event();
    assert_eq!(parse_killed_line(&ll(1, KILLED), &mut ev), None);
    let v = ev.victim.unwrap();
    assert_eq!((v.task.pid, v.task.name.as_str()), (83447, "test-oom"));
    assert_eq!(
        (
            v.total_vm_kib,
            v.anon_rss_kib,
            v.file_rss_kib,
            v.shmem_rss_kib
        ),
        (Some(7464), Some(940), Some(2732), Some(0))
    );
    assert_eq!(
        (v.uid, v.pgtables_kib, v.oom_score_adj),
        (Some(1000), Some(56), Some(200))
    );
}

#[test]
fn killed_line_with_parentheses_in_the_name() {
    let mut ev = fresh_event();
    let line = "Memory cgroup out of memory: Killed process 77 ((sd-pam)) total-vm:100kB, anon-rss:10kB, file-rss:0kB, shmem-rss:0kB, UID:0 pgtables:4kB oom_score_adj:0";
    assert_eq!(parse_killed_line(&ll(1, line), &mut ev), None);
    assert_eq!(ev.victim.unwrap().task.name, "(sd-pam)");
}

#[test]
fn killed_line_with_bad_pid_warns_and_sets_no_victim() {
    let mut ev = fresh_event();
    let w = parse_killed_line(
        &ll(
            9,
            "Memory cgroup out of memory: Killed process abc (x) total-vm:1kB",
        ),
        &mut ev,
    );
    assert!(matches!(
        w,
        Some(ParseWarning::FieldNotParsed { line: 9, .. })
    ));
    assert!(ev.victim.is_none());
}

#[test]
fn oom_kill_pid_reads_the_exact_pid_key() {
    assert_eq!(oom_kill_pid(OOM_KILL), Some(83447));
    assert_eq!(
        oom_kill_pid("oom-kill:constraint=CONSTRAINT_NONE,global_oom,task=x,pid=12,uid=0"),
        Some(12)
    );
    assert_eq!(
        oom_kill_pid("oom-kill:constraint=CONSTRAINT_NONE,task_pid=5"),
        None
    );
    assert_eq!(oom_kill_pid("oom-kill:pid=abc"), None);
    assert_eq!(oom_kill_pid("oom-kill:constraint=CONSTRAINT_MEMCG"), None);
}
