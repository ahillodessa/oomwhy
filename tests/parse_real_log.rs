mod common;

use common::{TWO_CGROUP_OOMS, parse_fixture};
use oomwhy::facts::data_model::OomKind;
use oomwhy::parse::parse_main::ParseOutput;

fn out() -> ParseOutput {
    parse_fixture(TWO_CGROUP_OOMS)
}

#[test]
fn two_complete_events_and_no_warnings() {
    let out = out();
    assert!(
        out.warnings.is_empty(),
        "unexpected warnings: {:?}",
        out.warnings
    );
    assert_eq!(out.events.len(), 2);
    assert_eq!((out.events[0].id, out.events[1].id), (1, 2));
}

#[test]
fn event_boundaries() {
    let ev = out().events;
    assert_eq!(ev[0].last_line - ev[0].first_line, 104);
    assert_eq!(ev[1].last_line - ev[1].first_line, 104);
    assert_eq!(ev[1].first_line, ev[0].last_line + 1);
}

#[test]
fn event_1() {
    let e = &out().events[0];
    assert_eq!(e.kind, OomKind::Cgroup);
    assert_eq!(
        e.trigger.as_ref().map(|t| (t.name.as_str(), t.pid)),
        Some(("test-oom", 83447))
    );
    assert!(
        e.cgroup
            .as_ref()
            .and_then(|c| c.oom_memcg.as_deref())
            .is_some_and(|p| p.ends_with("run-p83447-i86203.scope"))
    );
    let m = e.memcg.as_ref().unwrap();
    assert_eq!(
        (m.usage, m.limit, m.fail_count),
        (Some(1_048_576), Some(1_048_576), Some(18))
    );
    assert_eq!((m.swap_usage, m.swap_limit), (Some(102_400), Some(0)));
    assert_eq!(
        (m.anon, m.file, m.shmem, m.kernel, m.page_tables),
        (Some(962_560), Some(0), Some(0), Some(86_016), Some(73_728))
    );
    assert_eq!(e.tasks.len(), 1);
    assert_eq!(
        (
            e.tasks[0].rss,
            e.tasks[0].rss_anon_pages,
            e.tasks[0].rss_file_pages
        ),
        (Some(918), Some(235), Some(683))
    );
    let v = e.victim.as_ref().unwrap();
    assert_eq!(v.task.pid, 83447);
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
fn event_2() {
    let e = &out().events[1];
    assert_eq!(e.kind, OomKind::Cgroup);
    assert_eq!(
        e.trigger.as_ref().map(|t| (t.name.as_str(), t.pid)),
        Some(("test-oom", 88133))
    );
    assert!(
        e.cgroup
            .as_ref()
            .and_then(|c| c.oom_memcg.as_deref())
            .is_some_and(|p| p.ends_with("run-p88133-i88550.scope"))
    );
    let m = e.memcg.as_ref().unwrap();
    assert_eq!(
        (m.usage, m.limit, m.fail_count),
        (Some(16_777_216), Some(16_777_216), Some(18))
    );
    assert_eq!((m.swap_usage, m.swap_limit), (Some(102_400), Some(0)));
    assert_eq!(
        (m.anon, m.kernel, m.page_tables),
        (Some(16_670_720), Some(106_496), Some(94_208))
    );
    assert_eq!(
        (
            e.tasks[0].rss,
            e.tasks[0].rss_anon_pages,
            e.tasks[0].rss_file_pages
        ),
        (Some(4785), Some(4070), Some(715))
    );
    let v = e.victim.as_ref().unwrap();
    assert_eq!(v.task.pid, 88133);
    assert_eq!(
        (v.total_vm_kib, v.anon_rss_kib, v.file_rss_kib),
        (Some(23_044), Some(16_280), Some(2_860))
    );
    assert_eq!(v.pgtables_kib, Some(88));
}

#[test]
fn event_times_come_from_the_source_decoder() {
    let ev = out().events;
    let since_boot = |i: usize| ev[i].time.as_ref().and_then(|t| t.since_boot);
    assert!((since_boot(0).unwrap() - 14240.898277).abs() < 1e-6);
    assert!((since_boot(1).unwrap() - 15606.169657).abs() < 1e-6);
}

#[test]
fn raw_lines() {
    for e in &out().events {
        // Hardware name, Call trace:, 21 stack frames, and the "min protection" line
        assert_eq!(e.raw_lines.len(), 24);
        assert!(e.raw_lines.iter().any(|l| l == "Call trace:"));
        assert!(
            e.raw_lines
                .last()
                .unwrap()
                .starts_with("Memory cgroup min protection")
        );
    }
}

#[test]
fn events_are_internally_consistent() {
    for e in &out().events {
        let m = e.memcg.as_ref().unwrap();
        assert_eq!(m.anon.unwrap() + m.kernel.unwrap(), m.usage.unwrap());
        let (t, v) = (&e.tasks[0], e.victim.as_ref().unwrap());
        assert_eq!(
            t.rss.unwrap(),
            t.rss_anon_pages.unwrap() + t.rss_file_pages.unwrap() + t.rss_shmem_pages.unwrap()
        );
        assert_eq!(v.total_vm_kib, t.total_vm.map(|pages| pages * 4));
        assert_eq!(v.pgtables_kib.map(|k| k * 1024), t.page_tables);
        assert_eq!(e.trigger.as_ref().map(|t| t.pid), Some(v.task.pid)); // here trigger == victim
    }
}
