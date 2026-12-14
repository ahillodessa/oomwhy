use std::str::FromStr;

use crate::facts::facts_main::{self, OomEvent, OomKind, TaskRow, Timestamp, Victim};
use crate::source::source_main::LogLine;

const OOM_EVENT_START: &str = "invoked oom-killer:";
const KILL_PROCESS_LINE: &str = "Killed process";
const START_TASK_TABLE: &str = "Tasks state ";
const MEM_USAGE_LINE: &str = "memory: usage ";
const SWAP_USAGE_LINE: &str = "swap: usage ";
const START_MEMCG_STAT_LINE: &str = "Memory cgroup stats for";
const END_MEMCG_STAT_LINE: &str = "Memory cgroup min protection";
const OOM_KILL_START: &str = "oom-kill:";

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

fn new_oom_event(id: usize, time: Option<Timestamp>, first_line: usize) -> OomEvent {
    OomEvent {
        id,
        time: time,
        kind: facts_main::OomKind::Unknown,
        trigger: None,
        victim: None,
        cgroup: None,
        memcg: None,
        summary: None,
        tasks: Vec::new(),
        group_kill: None,
        first_line,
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
        if let Some((_, after_prefix)) = line.text.split_once(MEM_USAGE_LINE) {
            let mut usage: Option<u64> = None;
            let mut limit: Option<u64> = None;
            let mut fail_count: Option<u64> = None;

            for token in after_prefix.trim_start().split(",") {
                let cleaned_token = token.trim_start();
                // convert to bytes
                if cleaned_token.starts_with("usage ") {
                    usage = get_value_from_slice(cleaned_token, " ").map(|v: u64| v * 1024);
                }
                if cleaned_token.starts_with("limit ") {
                    limit = get_value_from_slice(cleaned_token, " ").map(|v: u64| v * 1024);
                }
                if cleaned_token.starts_with("failcnt ") {
                    fail_count = get_value_from_slice(cleaned_token, " ").map(|v: u64| v * 1024);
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
        if let Some((_, after_prefix)) = line.text.split_once(SWAP_USAGE_LINE) {
            let mut usage: Option<u64> = None;
            let mut limit: Option<u64> = None;

            for token in after_prefix.trim_start().split(",") {
                let cleaned_token = token.trim_start();
                if cleaned_token.starts_with("usage ") {
                    usage = get_value_from_slice(cleaned_token, " ");
                }
                if cleaned_token.starts_with("limit ") {
                    limit = get_value_from_slice(cleaned_token, " ");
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
    if !line.text.starts_with("[  pid  ]") {
        return Some(ParseWarning::FieldNotParsed {
            line: line.index,
            what: "Tasks header line is malformed",
        });
    }
    // header: ["pid","uid","tgid","total_vm","rss","rss_anon", ... ,"oom_score_adj","name"]
    if let Some((first, rest)) = line.text.split_once("]") {
        let pid = first.trim_start_matches("[").trim();
        header.push(pid.to_string());
        for token in rest.split_ascii_whitespace() {
            header.push(token.to_string());
        }
    }
    None
}

fn parse_task_row(line: &str, header: &Vec<String>, oom_event: &mut OomEvent) -> bool {
    let Some(after_open) = line.trim_start().strip_prefix('[') else {
        return false;
    };
    let Some((pid_str, rest)) = after_open.split_once(']') else {
        return false;
    };
    let Ok(pid) = pid_str.trim().parse::<u32>() else {
        return false;
    };

    let mut tokens: Vec<&str> = rest.split_ascii_whitespace().collect();
    // need to add this at the beginning of the list to get correct indexes for get_col
    // TODO: find a way to use a more pretty code
    tokens.insert(0, pid_str);
    let name = header
        .iter()
        .position(|c| c == "name")
        .and_then(|i| tokens.get(i..))
        .map(|slice| slice.join(" "));

    let task: TaskRow = TaskRow {
        pid,
        uid: get_col(header, &tokens, "uid"),
        total_vm: get_col(header, &tokens, "total_vm"),
        rss: get_col(header, &tokens, "rss"),
        page_tables: get_col(header, &tokens, "pgtables_bytes"),
        swap: get_col(header, &tokens, "swapents"),
        oom_score_adj: get_col(header, &tokens, "oom_score_adj"),
        name: name.unwrap_or_default(),
    };
    oom_event.tasks.push(task);
    true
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

fn parse_oom_kill_line(line: &LogLine, oom_event: &mut OomEvent) -> Option<ParseWarning> {
    let error = || {
        Some(ParseWarning::FieldNotParsed {
            line: line.index,
            what: "Kill process line is malformed",
        })
    };
    let kind = |val| match val {
        "CONSTRAINT_MEMCG" => OomKind::Cgroup,
        "CONSTRAINT_NONE" => OomKind::Global,
        _ => OomKind::Unknown,
    };
    if let Some((_, rest)) = line.text.split_once(":") {
        for token in rest.split(",") {
            if let Some((key, val)) = token.split_once("=") {
                match key {
                    "constraint" => oom_event.kind = kind(val),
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
                return error();
            }
        }
        return None;
    }
    return error();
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

    for line in lines {
        if line.text.contains(OOM_EVENT_START) {
            if let Some(prev) = current.take() {
                incomplete_event(&prev, &mut warnings, &mut events);
            }
            current = Some(new_oom_event(events.len() + 1, line.time, line.index));
            in_task_table = false;
            in_stats = false;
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
                if parse_task_row(&line.text, &task_header, ev) {
                    continue;
                }
                // assume that if task row parsing is failed, task table ends.
                in_task_table = false;
                task_header.clear();
            }
            if in_stats {
                if line.text.starts_with(END_MEMCG_STAT_LINE) {
                    in_stats = false;
                }
                if let Some(warn) = parse_memcgroup_stats(&line, ev) {
                    warnings.push(warn);
                }
                continue;
            }
            if line.text.starts_with(MEM_USAGE_LINE) {
                if let Some(warn) = parse_memcgroup_line(&line, ev) {
                    warnings.push(warn);
                }
            } else if line.text.starts_with(SWAP_USAGE_LINE) {
                if let Some(warn) = parse_swapcgroup_line(&line, ev) {
                    warnings.push(warn);
                }
            } else if line.text.contains(OOM_KILL_START) {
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
    }
    // if `current` is not None, that means that we have broken event
    if let Some(ev) = current.take() {
        incomplete_event(&ev, &mut warnings, &mut events);
    }

    ParseOutput { events, warnings }
}
