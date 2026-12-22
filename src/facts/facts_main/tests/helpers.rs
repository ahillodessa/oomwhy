use super::super::*;

pub(super) fn cgroup_event() -> OomEvent {
    OomEvent {
        id: 1,
        time: None,
        kind: OomKind::Cgroup,
        trigger: None,
        victim: Some(victim(83447, Some(200))),
        cgroup: None,
        memcg: Some(MemcgStats {
            usage: Some(1_048_576),
            limit: Some(1_048_576),
            fail_count: Some(18),
            swap_usage: Some(102_400),
            swap_limit: Some(0),
            anon: Some(962_560),
            file: Some(0),
            shmem: Some(0),
            kernel: Some(86_016),
            page_tables: Some(73_728),
            ..Default::default() // keeps the helper compiling if MemcgStats gets more fields
        }),
        summary: None,
        tasks: Vec::new(),
        group_kill: None,
        first_line: 10,
        last_line: 114,
        raw_lines: Vec::new(),
    }
}

pub(super) fn victim(pid: u32, oom_score_adj: Option<i32>) -> Victim {
    Victim {
        task: Task {
            pid,
            name: "x".to_string(),
        },
        uid: None,
        oom_score_adj,
        total_vm_kib: None,
        anon_rss_kib: None,
        file_rss_kib: None,
        shmem_rss_kib: None,
        pgtables_kib: None,
    }
}

pub(super) fn fact(key: FactKey, v: u64, source: FactSource) -> Fact {
    Fact {
        key,
        value: FactValue::Bytes(v),
        source,
        evidence: Evidence::LogLine { index: 0 },
    }
}
