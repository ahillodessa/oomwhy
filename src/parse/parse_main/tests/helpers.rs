//! Shared lines and builders for the unit tests of `parse_main`.
//! All constants are real lines from the Ubuntu 26.04 / kernel 7.0.0-48 log,
//! with the `[timestamp]` prefix already removed (that is what `source` delivers).

use super::super::*;

pub(super) const TRIGGER: &str =
    "test-oom invoked oom-killer: gfp_mask=0xcc0(GFP_KERNEL), order=0, oom_score_adj=200";
pub(super) const CPU: &str = "CPU: 0 UID: 1000 PID: 83447 Comm: test-oom Not tainted 7.0.0-48-generic #48-Ubuntu PREEMPT(lazy) ";
pub(super) const MEMORY: &str = "memory: usage 1024kB, limit 1024kB, failcnt 18";
pub(super) const SWAP: &str = "swap: usage 0kB, limit 0kB, failcnt 0";
pub(super) const CGROUP: &str =
    "/user.slice/user-1000.slice/user@1000.service/app.slice/run-p83447-i86203.scope";
pub(super) const STATS_START: &str = "Memory cgroup stats for /user.slice/user-1000.slice/user@1000.service/app.slice/run-p83447-i86203.scope:";
pub(super) const STATS: [&str; 5] = [
    "anon 962560",
    "file 0",
    "kernel 86016",
    "shmem 0",
    "pagetables 73728",
];
pub(super) const MIN_PROTECTION: &str = "Memory cgroup min protection 0kB -- low protection 0kB";
pub(super) const TASKS_START: &str = "Tasks state (memory values in pages):";
pub(super) const TASKS_HEADER: &str = "[  pid  ]   uid  tgid total_vm      rss rss_anon rss_file rss_shmem pgtables_bytes swapents oom_score_adj name";
pub(super) const TASK_ROW: &str = "[  83447]  1000 83447     1866      918      235      683         0    57344        0           200 test-oom";
pub(super) const OOM_KILL: &str = "oom-kill:constraint=CONSTRAINT_MEMCG,nodemask=(null),cpuset=/,mems_allowed=0,oom_memcg=/user.slice/user-1000.slice/user@1000.service/app.slice/run-p83447-i86203.scope,task_memcg=/user.slice/user-1000.slice/user@1000.service/app.slice/run-p83447-i86203.scope,task=test-oom,pid=83447,uid=1000";
pub(super) const KILLED: &str = "Memory cgroup out of memory: Killed process 83447 (test-oom) total-vm:7464kB, anon-rss:940kB, file-rss:2732kB, shmem-rss:0kB, UID:1000 pgtables:56kB oom_score_adj:200";

pub(super) fn ll(index: usize, text: &str) -> LogLine {
    LogLine {
        index,
        text: text.to_string(),
        time: None,
    }
}

pub(super) fn to_lines<S: AsRef<str>>(texts: &[S]) -> Vec<LogLine> {
    texts
        .iter()
        .enumerate()
        .map(|(i, t)| ll(i, t.as_ref()))
        .collect()
}

pub(super) fn parse(texts: &[&str]) -> ParseOutput {
    parse_events(to_lines(texts).into_iter())
}

pub(super) fn fresh_event() -> OomEvent {
    new_oom_event(1, ll(0, TRIGGER))
}

/// A complete cgroup OOM report (16 lines) built from the real lines above.
pub(super) fn minimal_event() -> Vec<&'static str> {
    let mut v = vec![TRIGGER, CPU, MEMORY, SWAP, STATS_START];
    v.extend(STATS);
    v.extend([
        MIN_PROTECTION,
        TASKS_START,
        TASKS_HEADER,
        TASK_ROW,
        OOM_KILL,
        KILLED,
    ]);
    v
}

pub(super) fn no_warnings() -> Vec<ParseWarning> {
    Vec::new()
}

pub(super) fn incomplete_ids(out: &ParseOutput) -> Vec<usize> {
    out.warnings
        .iter()
        .filter_map(|w| match w {
            ParseWarning::IncompleteEvent { event_id, .. } => Some(*event_id),
            _ => None,
        })
        .collect()
}

pub(super) fn real_header() -> Vec<String> {
    let mut h = Vec::new();
    parse_task_header(&ll(0, TASKS_HEADER), &mut h);
    h
}
