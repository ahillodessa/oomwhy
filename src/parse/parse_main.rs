use std::str::FromStr;

use crate::facts::facts_main::{self, OomEvent, OomKind, Task, TaskRow, Victim};
use crate::source::source_main::LogLine;

const OOM_EVENT_START: &str = "invoked oom-killer:";
const KILL_PROCESS_LINE: &str = "Killed process";
const START_TASK_TABLE: &str = "Tasks state ";
const MEM_USAGE_LINE: &str = "memory: usage";
const SWAP_USAGE_LINE: &str = "swap: usage";
const START_MEMCG_STAT_LINE: &str = "Memory cgroup stats for";
const OOM_KILL_START: &str = "oom-kill:";
const CPU_LINE: &str = "CPU:";

#[derive(Debug)]
enum ParseState {
    Idle,
    InEvent,
    InStats,
    InTaskHeader,
    InTaskRows,
}

#[derive(Debug, PartialEq, Clone)]
pub struct ParseOutput {
    pub events: Vec<OomEvent>,
    pub warnings: Vec<ParseWarning>,
}

#[derive(Debug, PartialEq, Clone)]
pub enum ParseWarning {
    IncompleteEvent {
        event_id: usize,
        missing: &'static str,
    }, // no killed line before the next event or EOF
    FieldNotParsed {
        line: usize,
        what: &'static str,
    }, // e.g. "Killed process" found, pid unreadable
}

fn new_oom_event(id: usize, line: LogLine) -> OomEvent {
    let mut trigger: Option<Task> = None;
    if let Some(name) = line
        .text
        .split_once(" invoked oom-killer:")
        .map(|(name, _)| name.trim().to_string())
    {
        trigger = Some(Task { pid: 0, name });
    }

    OomEvent {
        id,
        time: line.time,
        kind: facts_main::OomKind::Unknown,
        trigger,
        victim: None,
        cgroup: None,
        memcg: None,
        summary: None,
        tasks: Vec::new(),
        group_kill: None,
        first_line: line.index,
        last_line: 0,
        raw_lines: Vec::new(),
    }
}

fn new_victim(pid: u32, name: &str) -> Victim {
    facts_main::Victim {
        task: facts_main::Task {
            pid,
            name: name.to_string(),
        },
        uid: None,
        oom_score_adj: None,
        total_vm_kib: None,
        anon_rss_kib: None,
        file_rss_kib: None,
        shmem_rss_kib: None,
        pgtables_kib: None,
    }
}

fn get_value_from_slice<T: FromStr>(line: &str, del: &str) -> Option<T> {
    let (_, val) = line.split_once(del)?;
    val.trim()
        .trim_end_matches(',')
        .trim_end_matches("kB")
        .parse::<T>()
        .ok()
}

fn get_col<T: FromStr>(header: &[String], tokens: &[&str], name: &str) -> Option<T> {
    header
        .iter()
        .position(|c| c == name)
        .and_then(|i| tokens.get(i))
        .and_then(|t| t.parse::<T>().ok())
}

fn incomplete_event(ev: &OomEvent, warnings: &mut Vec<ParseWarning>, events: &mut Vec<OomEvent>) {
    warnings.push(ParseWarning::IncompleteEvent {
        event_id: ev.id,
        missing: "Incompleted event found",
    });
    events.push(ev.clone());
}

fn parse_memcgroup_line(line: &LogLine, oom_event: &mut OomEvent) -> Option<ParseWarning> {
    if line.text.contains("usage ")
        && line.text.contains("limit ")
        && line.text.contains("failcnt ")
    {
        if let Some((_, after_prefix)) = line.text.split_once("memory: ") {
            let mut usage: Option<u64> = None;
            let mut limit: Option<u64> = None;
            let mut fail_count: Option<u64> = None;

            for token in after_prefix.trim_start().split(",") {
                let cleaned_token = token.trim_start();
                // convert to bytes
                if cleaned_token.starts_with("usage ") {
                    usage = get_value_from_slice(cleaned_token, " ")
                        .map(|v: u64| v.saturating_mul(1024));
                }
                if cleaned_token.starts_with("limit ") {
                    limit = get_value_from_slice(cleaned_token, " ")
                        .map(|v: u64| v.saturating_mul(1024));
                }
                if cleaned_token.starts_with("failcnt ") {
                    fail_count = get_value_from_slice(cleaned_token, " ");
                }
            }

            let val = oom_event.memcg.get_or_insert_with(Default::default);
            val.usage = usage;
            val.limit = limit;
            val.fail_count = fail_count;
            return None;
        }
    }
    Some(ParseWarning::FieldNotParsed {
        line: line.index,
        what: "Mem cgroup line is malformed",
    })
}

fn parse_swapcgroup_line(line: &LogLine, oom_event: &mut OomEvent) -> Option<ParseWarning> {
    if line.text.contains("usage ")
        && line.text.contains("limit ")
        && line.text.contains("failcnt ")
    {
        if let Some((_, after_prefix)) = line.text.split_once("swap: ") {
            let mut usage: Option<u64> = None;
            let mut limit: Option<u64> = None;

            for token in after_prefix.trim_start().split(",") {
                let cleaned_token = token.trim_start();
                if cleaned_token.starts_with("usage ") {
                    usage = get_value_from_slice(cleaned_token, " ")
                        .map(|v: u64| v.saturating_mul(1024));
                }
                if cleaned_token.starts_with("limit ") {
                    limit = get_value_from_slice(cleaned_token, " ")
                        .map(|v: u64| v.saturating_mul(1024));
                }
            }
            let val = oom_event.memcg.get_or_insert_with(Default::default);
            val.swap_usage = usage;
            val.swap_limit = limit;
            return None;
        }
    }
    Some(ParseWarning::FieldNotParsed {
        line: line.index,
        what: "Swap group line is malformed",
    })
}

fn parse_task_header(line: &LogLine, header: &mut Vec<String>) -> Option<ParseWarning> {
    let Some(rest) = line.text.strip_prefix("[  pid  ]") else {
        return Some(ParseWarning::FieldNotParsed {
            line: line.index,
            what: "Tasks header line is malformed",
        });
    };
    header.extend(rest.split_ascii_whitespace().map(str::to_string));
    None
}

fn parse_task_row(line: &str, header: &[String]) -> Option<TaskRow> {
    let after_open = line.trim_start().strip_prefix('[')?;
    let (pid_str, rest) = after_open.split_once(']')?;
    let pid = pid_str.trim().parse::<u32>().ok()?;

    let tokens: Vec<&str> = rest.split_ascii_whitespace().collect();
    let name = header
        .iter()
        .position(|c| c == "name")
        .and_then(|i| tokens.get(i..))
        .map(|slice| slice.join(" "));

    Some(TaskRow {
        pid,
        uid: get_col(header, &tokens, "uid"),
        total_vm: get_col(header, &tokens, "total_vm"),
        page_tables: get_col(header, &tokens, "pgtables_bytes"),
        swap: get_col(header, &tokens, "swapents"),
        rss: get_col(header, &tokens, "rss"),
        rss_anon_pages: get_col(header, &tokens, "rss_anon"),
        rss_file_pages: get_col(header, &tokens, "rss_file"),
        rss_shmem_pages: get_col(header, &tokens, "rss_shmem"),
        oom_score_adj: get_col(header, &tokens, "oom_score_adj"),
        name: name.unwrap_or_default(),
    })
}

fn parse_stat_line(line: &str) -> Option<(&str, u64)> {
    let mut it = line.split_ascii_whitespace();
    let key = it.next()?;
    let val = it.next()?.parse().ok()?;
    it.next().is_none().then_some((key, val))
}

fn parse_memcgroup_stats(line: &LogLine, oom_event: &mut OomEvent) -> Option<ParseWarning> {
    let memcg_val = oom_event.memcg.get_or_insert_default();
    if let Some((first, second)) = parse_stat_line(&line.text.to_string()) {
        match first {
            "anon" => memcg_val.anon = Some(second),
            "file" => memcg_val.file = Some(second),
            "shmem" => memcg_val.shmem = Some(second),
            "kernel" => memcg_val.kernel = Some(second),
            "pagetables" => memcg_val.page_tables = Some(second),
            _ => {}
        }
    } else {
        return Some(ParseWarning::FieldNotParsed {
            line: line.index,
            what: "Mem cgroup stats line is malformed",
        });
    }
    None
}

fn kind_from_constraint(v: &str) -> OomKind {
    match v {
        "CONSTRAINT_MEMCG" => OomKind::Cgroup,
        "CONSTRAINT_NONE" => OomKind::Global,
        _ => OomKind::Unknown,
    }
}

fn set_kind_if_unknown(ev: &mut OomEvent, k: OomKind) {
    if ev.kind == OomKind::Unknown {
        ev.kind = k;
    }
}

fn parse_oom_kill_line(line: &LogLine, oom_event: &mut OomEvent) -> Option<ParseWarning> {
    if let Some((_, rest)) = line.text.split_once(":") {
        for token in rest.split(",") {
            if let Some((key, val)) = token.split_once("=") {
                match key {
                    "constraint" => oom_event.kind = kind_from_constraint(val),
                    "oom_memcg" => {
                        let cgroup = oom_event.cgroup.get_or_insert_default();
                        cgroup.oom_memcg = val.to_string();
                    }
                    "task_memcg" => {
                        let cgroup = oom_event.cgroup.get_or_insert_default();
                        cgroup.task_memcg = Some(val.to_string());
                    }
                    _ => {}
                }
            } else {
                continue;
            }
        }
        return None;
    }
    Some(ParseWarning::FieldNotParsed {
        line: line.index,
        what: "OOM kill process line is malformed",
    })
}

fn parse_cpu_line(line: &LogLine, ev: &mut OomEvent) -> Option<ParseWarning> {
    let warn = || {
        Some(ParseWarning::FieldNotParsed {
            line: line.index,
            what: "CPU line: PID not found",
        })
    };
    let Some(trigger) = ev.trigger.as_mut() else {
        return warn();
    };
    if trigger.pid != 0 {
        return None;
    } // keep the first match
    let Some((_, rest)) = line.text.split_once(" PID: ") else {
        return warn();
    };
    match rest
        .split_ascii_whitespace()
        .next()
        .and_then(|t| t.parse().ok())
    {
        Some(pid) => {
            trigger.pid = pid;
            None
        }
        None => warn(),
    }
}

fn parse_killed_line(line: &LogLine, oom_event: &mut OomEvent) -> Option<ParseWarning> {
    if let Some((_, after_prefix)) = line.text.split_once(KILL_PROCESS_LINE) {
        if let Some((pid, rest)) = after_prefix.trim_start().split_once(' ') {
            let Ok(pid) = pid.parse::<u32>() else {
                return Some(ParseWarning::FieldNotParsed {
                    line: line.index,
                    what: "Kill process line is malformed",
                });
            };

            if let Some((_, after_open_paren)) = rest.split_once('(') {
                if let Some((raw_name, metrics_str)) = after_open_paren.rsplit_once(')') {
                    let mut victim = new_victim(pid, raw_name);

                    for token in metrics_str.split_ascii_whitespace() {
                        if token.starts_with("total-vm:") {
                            victim.total_vm_kib = get_value_from_slice(token, ":");
                        } else if token.starts_with("anon-rss:") {
                            victim.anon_rss_kib = get_value_from_slice(token, ":");
                        } else if token.starts_with("file-rss:") {
                            victim.file_rss_kib = get_value_from_slice(token, ":");
                        } else if token.starts_with("shmem-rss:") {
                            victim.shmem_rss_kib = get_value_from_slice(token, ":");
                        } else if token.starts_with("oom_score_adj:") {
                            victim.oom_score_adj = get_value_from_slice(token, ":");
                        } else if token.starts_with("UID:") {
                            victim.uid = get_value_from_slice(token, ":");
                        } else if token.starts_with("pgtables:") {
                            victim.pgtables_kib = get_value_from_slice(token, ":");
                        }
                    }
                    oom_event.victim = Some(victim);
                    // fallback for `kind`
                    if line.text.starts_with("Memory cgroup out of memory") {
                        set_kind_if_unknown(oom_event, OomKind::Cgroup)
                    } else if line.text.starts_with("Out of memory:") {
                        set_kind_if_unknown(oom_event, OomKind::Global)
                    }
                    return None;
                }
            }
        }
    }
    Some(ParseWarning::FieldNotParsed {
        line: line.index,
        what: "Kill process line is malformed",
    })
}

pub fn parse_events(lines: impl Iterator<Item = LogLine>) -> ParseOutput {
    let mut current: Option<OomEvent> = None;
    let mut events: Vec<OomEvent> = Vec::new();
    let mut warnings: Vec<ParseWarning> = Vec::new();

    let mut in_task_table = false;
    let mut in_stats = false;

    let mut task_header: Vec<String> = Vec::new();
    let mut last_seen: usize = 0;

    // TODO: refactor with `match`, use states
    for line in lines {
        let prev_seen = last_seen;
        last_seen = line.index;
        if line.text.contains(OOM_EVENT_START) {
            if let Some(prev) = current.take().as_mut() {
                prev.last_line = prev_seen;
                incomplete_event(prev, &mut warnings, &mut events);
            }
            current = Some(new_oom_event(events.len() + 1, line));
            in_task_table = false;
            in_stats = false;
            task_header.clear();
        } else if let Some(ev) = current.as_mut() {
            if in_task_table {
                // first parse task header
                if task_header.is_empty() {
                    // if task header is malformed, suppose that no task table is in log file
                    if let Some(warn) = parse_task_header(&line, &mut task_header) {
                        warnings.push(warn);
                        in_task_table = false;
                    }
                    continue;
                }
                if let Some(row) = parse_task_row(&line.text, &task_header) {
                    ev.tasks.push(row);
                    continue;
                }
                // assume that if task row parsing is failed, task table ends.
                in_task_table = false;
                task_header.clear();
            }
            if in_stats {
                match parse_memcgroup_stats(&line, ev) {
                    // assume that if parse is failing, `stats` block is over
                    Some(_) => {
                        in_stats = false;
                    }
                    None => continue,
                }
            }
            if line.text.starts_with(CPU_LINE) {
                if let Some(warn) = parse_cpu_line(&line, ev) {
                    warnings.push(warn);
                }
            } else if line.text.starts_with(MEM_USAGE_LINE) {
                if let Some(warn) = parse_memcgroup_line(&line, ev) {
                    warnings.push(warn);
                }
            } else if line.text.starts_with(SWAP_USAGE_LINE) {
                if let Some(warn) = parse_swapcgroup_line(&line, ev) {
                    warnings.push(warn);
                }
            } else if line.text.starts_with(OOM_KILL_START) {
                if let Some(warn) = parse_oom_kill_line(&line, ev) {
                    warnings.push(warn);
                }
            } else if line.text.starts_with(START_TASK_TABLE) {
                in_task_table = true;
            } else if line.text.starts_with(START_MEMCG_STAT_LINE) {
                in_stats = true;
                set_kind_if_unknown(ev, OomKind::Cgroup);
            } else if line.text.contains(KILL_PROCESS_LINE) {
                if let Some(warn) = parse_killed_line(&line, ev) {
                    warnings.push(warn);
                }
                if let Some(mut finish_ev) = current.take() {
                    // event is generated
                    finish_ev.last_line = line.index;
                    println!("{:#?}", finish_ev);
                    events.push(finish_ev);
                }
            } else {
                ev.raw_lines.push(line.text);
            }
        }
    }
    // if `current` is not None, that means that we have broken event
    if let Some(ev) = current.take().as_mut() {
        ev.last_line = last_seen;
        incomplete_event(ev, &mut warnings, &mut events);
    }

    ParseOutput { events, warnings }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---------- real lines from the Ubuntu 26.04 / kernel 7.0.0-48 log (timestamp prefix removed) ----------

    const TRIGGER: &str =
        "test-oom invoked oom-killer: gfp_mask=0xcc0(GFP_KERNEL), order=0, oom_score_adj=200";
    const CPU: &str = "CPU: 0 UID: 1000 PID: 83447 Comm: test-oom Not tainted 7.0.0-48-generic #48-Ubuntu PREEMPT(lazy) ";
    const MEMORY: &str = "memory: usage 1024kB, limit 1024kB, failcnt 18";
    const SWAP: &str = "swap: usage 0kB, limit 0kB, failcnt 0";
    const CGROUP: &str =
        "/user.slice/user-1000.slice/user@1000.service/app.slice/run-p83447-i86203.scope";
    const STATS_START: &str = "Memory cgroup stats for /user.slice/user-1000.slice/user@1000.service/app.slice/run-p83447-i86203.scope:";
    const STATS: [&str; 5] = [
        "anon 962560",
        "file 0",
        "kernel 86016",
        "shmem 0",
        "pagetables 73728",
    ];
    const MIN_PROTECTION: &str = "Memory cgroup min protection 0kB -- low protection 0kB";
    const TASKS_START: &str = "Tasks state (memory values in pages):";
    const TASKS_HEADER: &str = "[  pid  ]   uid  tgid total_vm      rss rss_anon rss_file rss_shmem pgtables_bytes swapents oom_score_adj name";
    const TASK_ROW: &str = "[  83447]  1000 83447     1866      918      235      683         0    57344        0           200 test-oom";
    const OOM_KILL: &str = "oom-kill:constraint=CONSTRAINT_MEMCG,nodemask=(null),cpuset=/,mems_allowed=0,oom_memcg=/user.slice/user-1000.slice/user@1000.service/app.slice/run-p83447-i86203.scope,task_memcg=/user.slice/user-1000.slice/user@1000.service/app.slice/run-p83447-i86203.scope,task=test-oom,pid=83447,uid=1000";
    const KILLED: &str = "Memory cgroup out of memory: Killed process 83447 (test-oom) total-vm:7464kB, anon-rss:940kB, file-rss:2732kB, shmem-rss:0kB, UID:1000 pgtables:56kB oom_score_adj:200";

    // ---------- helpers ----------

    fn ll(index: usize, text: &str) -> LogLine {
        LogLine {
            index,
            text: text.to_string(),
            time: None,
        }
    }

    fn to_lines<S: AsRef<str>>(texts: &[S]) -> Vec<LogLine> {
        texts
            .iter()
            .enumerate()
            .map(|(i, t)| ll(i, t.as_ref()))
            .collect()
    }

    fn parse(texts: &[&str]) -> ParseOutput {
        parse_events(to_lines(texts).into_iter())
    }

    fn fresh_event() -> OomEvent {
        new_oom_event(1, ll(0, TRIGGER))
    }

    /// A complete cgroup OOM report, 16 lines, taken from the real log.
    fn minimal_event() -> Vec<&'static str> {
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

    fn no_warnings() -> Vec<ParseWarning> {
        Vec::new()
    }

    fn incomplete_ids(out: &ParseOutput) -> Vec<usize> {
        out.warnings
            .iter()
            .filter_map(|w| match w {
                ParseWarning::IncompleteEvent { event_id, .. } => Some(*event_id),
                _ => None,
            })
            .collect()
    }

    // ======================================================================
    // 1. Single-line classifiers
    // ======================================================================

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
        assert_eq!(m.swap_usage, Some(0));
        assert_eq!(m.swap_limit, Some(0));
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
        for (i, l) in [
            "anon 10",
            "anon_thp 99",
            "active_anon 98",
            "file 20",
            "file_mapped 97",
            "kernel 30",
            "kernel_stack 96",
            "shmem 40",
            "pagetables 50",
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(parse_memcgroup_stats(&ll(i, l), &mut ev), None);
        }
        let m = ev.memcg.unwrap();
        assert_eq!(
            (m.anon, m.file, m.kernel, m.shmem, m.page_tables),
            (Some(10), Some(20), Some(30), Some(40), Some(50))
        );
    }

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

    fn real_header() -> Vec<String> {
        let mut h = Vec::new();
        parse_task_header(&ll(0, TASKS_HEADER), &mut h);
        h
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
        let header: Vec<String> =
            "uid tgid total_vm rss pgtables_bytes swapents oom_score_adj name"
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

    #[test]
    fn oom_kill_line_gives_kind_and_cgroup_paths() {
        let mut ev = fresh_event();
        assert_eq!(parse_oom_kill_line(&ll(1, OOM_KILL), &mut ev), None);
        assert_eq!(ev.kind, OomKind::Cgroup);
        let cg = ev.cgroup.unwrap();
        assert_eq!(cg.oom_memcg, CGROUP);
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
    fn constraint_values() {
        assert_eq!(kind_from_constraint("CONSTRAINT_MEMCG"), OomKind::Cgroup);
        assert_eq!(kind_from_constraint("CONSTRAINT_NONE"), OomKind::Global);
        assert_eq!(kind_from_constraint("CONSTRAINT_CPUSET"), OomKind::Unknown);
    }

    // ======================================================================
    // 2. Whole events (small synthetic input built from the real lines)
    // ======================================================================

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
            e.cgroup.as_ref().map(|c| c.oom_memcg.as_str()),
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
            out.events[0].cgroup.as_ref().map(|c| c.oom_memcg.as_str()),
            Some(CGROUP)
        );
    }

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

    // ---- `kind` priorities ----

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

    // ---- consistency checks that need no hand-written expected numbers ----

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
        assert_eq!(v.total_vm_kib, t.total_vm.map(|pages| pages * 4)); // 4 KiB pages on this machine
        assert_eq!(v.pgtables_kib.map(|k| k * 1024), t.page_tables);
    }

    // ======================================================================
    // 3. The real two-event log
    // ======================================================================

    const REAL_LOG: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/ubuntu26-7.0.0-48-two-cgroup-ooms.log"
    ));

    /// "[14240.898277] text" -> "text"; lines without a timestamp prefix are kept unchanged.
    fn strip_dmesg_prefix(raw: &str) -> &str {
        raw.strip_prefix('[')
            .and_then(|r| r.split_once("] "))
            .map(|(_, text)| text)
            .unwrap_or(raw)
    }

    fn real_out() -> ParseOutput {
        let lines = REAL_LOG
            .lines()
            .enumerate()
            .map(|(i, l)| ll(i, strip_dmesg_prefix(l)));
        parse_events(lines)
    }

    #[test]
    fn real_log_has_two_complete_events_and_no_warnings() {
        let out = real_out();
        assert_eq!(out.warnings, no_warnings());
        assert_eq!(out.events.len(), 2);
        assert_eq!((out.events[0].id, out.events[1].id), (1, 2));
    }

    #[test]
    fn real_log_event_boundaries() {
        let ev = real_out().events;
        assert_eq!(ev[0].last_line - ev[0].first_line, 104);
        assert_eq!(ev[1].last_line - ev[1].first_line, 104);
        assert_eq!(ev[1].first_line, ev[0].last_line + 1);
    }

    #[test]
    fn real_log_event_1() {
        let e = &real_out().events[0];
        assert_eq!(e.kind, OomKind::Cgroup);
        assert_eq!(
            e.trigger.as_ref().map(|t| (t.name.as_str(), t.pid)),
            Some(("test-oom", 83447))
        );
        assert!(
            e.cgroup
                .as_ref()
                .unwrap()
                .oom_memcg
                .ends_with("run-p83447-i86203.scope")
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
    fn real_log_event_2() {
        let e = &real_out().events[1];
        assert_eq!(e.kind, OomKind::Cgroup);
        assert_eq!(
            e.trigger.as_ref().map(|t| (t.name.as_str(), t.pid)),
            Some(("test-oom", 88133))
        );
        assert!(
            e.cgroup
                .as_ref()
                .unwrap()
                .oom_memcg
                .ends_with("run-p88133-i88550.scope")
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
    fn real_log_raw_lines() {
        for e in &real_out().events {
            // Hardware name, Call trace:, 21 stack frames, and the "min protection" line
            assert_eq!(e.raw_lines.len(), 24);
            assert!(e.raw_lines.iter().any(|l| l == "Call trace:"));
            assert_eq!(e.raw_lines.last().map(String::as_str), Some(MIN_PROTECTION));
        }
    }

    #[test]
    fn real_log_events_are_internally_consistent() {
        for e in &real_out().events {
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

    // ======================================================================
    // 4. Known gaps: these fail today. Run with `cargo test -- --ignored`.
    // ======================================================================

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

    // ======================================================================
    // 5. Property tests: arbitrary input never panics, basic invariants hold
    // ======================================================================

    mod props {
        use super::*;
        use proptest::prelude::*;

        fn line_strategy() -> impl Strategy<Value = String> {
            let markers: Vec<String> = [
                TRIGGER,
                CPU,
                MEMORY,
                SWAP,
                STATS_START,
                "anon 1",
                MIN_PROTECTION,
                TASKS_START,
                TASKS_HEADER,
                TASK_ROW,
                OOM_KILL,
                KILLED,
            ]
            .iter()
            .map(|s| s.to_string())
            .collect();
            prop_oneof![
                3 => proptest::sample::select(markers),
                1 => "\\PC{0,80}",
            ]
        }

        fn check(out: &ParseOutput) -> Result<(), TestCaseError> {
            for (i, e) in out.events.iter().enumerate() {
                prop_assert_eq!(e.id, i + 1);
                prop_assert!(e.first_line <= e.last_line);
            }
            Ok(())
        }

        proptest! {
            #[test]
            fn arbitrary_text_never_panics(raw in proptest::collection::vec("\\PC{0,100}", 0..60)) {
                let out = parse_events(to_lines(&raw).into_iter());
                check(&out)?;
            }

            #[test]
            fn shuffled_real_lines_never_panic(raw in proptest::collection::vec(line_strategy(), 0..120)) {
                let out = parse_events(to_lines(&raw).into_iter());
                check(&out)?;
            }
        }
    }
}
