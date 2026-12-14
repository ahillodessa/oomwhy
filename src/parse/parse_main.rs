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
    if let Some(kind_name) = line.text.split_once(" ").map(|(name, _)| name.to_string()) {
        trigger = Some(Task {
            pid: 0,
            name: kind_name,
        });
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
        oom_score_adj: None,
        total_vm_kib: None,
        anon_rss_kib: None,
        file_rss_kib: None,
        shmem_rss_kib: None,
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
            what: "Mem cgroup line is malformed",
        });
    }
    None
}

fn handle_kind(str_val: &str, oom_event: &mut OomEvent) -> OomKind {
    if oom_event.kind == OomKind::Unknown {
        match str_val {
            "CONSTRAINT_MEMCG" => OomKind::Cgroup,
            "CONSTRAINT_NONE" => OomKind::Global,
            _ => OomKind::Unknown,
        };
        if str_val.starts_with("Memory cgroup out of memory")
            || str_val.starts_with("Memory cgroup stats for")
        {
            return OomKind::Cgroup;
        } else if str_val.starts_with("Out of memory:") {
            return OomKind::Global;
        }
    }
    OomKind::Unknown
}

fn parse_oom_kill_line(line: &LogLine, oom_event: &mut OomEvent) -> Option<ParseWarning> {
    if let Some((_, rest)) = line.text.split_once(":") {
        for token in rest.split(",") {
            if let Some((key, val)) = token.split_once("=") {
                match key {
                    "constraint" => oom_event.kind = handle_kind(val, oom_event),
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
        what: "Kill process line is malformed",
    })
}

fn parse_cpu_line(line: &LogLine, oom_event: &mut OomEvent) -> Option<ParseWarning> {
    if let Some((_, rest)) = line.text.split_once("PID:") {
        if let Some((pid_str, _)) = rest.trim_start().split_once(" ") {
            if let Some(trigger) = oom_event.trigger.as_mut() {
                trigger.pid = pid_str.parse::<u32>().ok()?;
                return None;
            }
        }
    }
    Some(ParseWarning::FieldNotParsed {
        line: line.index,
        what: "CPU line is malformed",
    })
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
                        }
                    }
                    oom_event.victim = Some(victim);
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
    let mut last_line: usize = 0;

    // TODO: refactor with `match`, use states
    for line in lines {
        if line.text.contains(OOM_EVENT_START) {
            if let Some(prev) = current.take().as_mut() {
                prev.last_line = last_line;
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
                    Some(warn) => {
                        in_stats = false;
                        warnings.push(warn);
                        continue;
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
        last_line = last_line + 1;
    }
    // if `current` is not None, that means that we have broken event
    if let Some(ev) = current.take().as_mut() {
        ev.last_line = last_line;
        incomplete_event(ev, &mut warnings, &mut events);
    }

    ParseOutput { events, warnings }
}
