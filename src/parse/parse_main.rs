use std::str::FromStr;

use crate::facts::facts_main::{self, OomEvent, TaskRow};
use crate::source::source_main;

const OOOM_EVENT_START: &str = "invoked oom-killer:";
const KILL_PROCESS_LINE: &str = "Killed process";
const START_TASK_TABLE: &str = "Tasks state (memory values in pages):";
const MEM_USAGE_LINE: &str = "memory: ";
const SWAP_USAGE_LINE: &str = "swap: ";
const START_MEMCG_STAT_LINE: &str = "Memory cgroup stats for";
const END_MEMCG_STAT_LINE: &str = "Memory cgroup min protection";

pub struct ParseOutput {
    pub events: Vec<OomEvent>,
    pub warnings: Vec<ParseWarning>,
}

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

fn new_oom_event() -> OomEvent {
    OomEvent {
        id: 0,
        time: None,
        kind: facts_main::OomKind::Cgroup,
        trigger: None,
        victim: None,
        cgroup: None,
        memcg: None,
        summary: None,
        tasks: Vec::new(),
        group_kill: None,
        first_line: 0,
        last_line: 0,
        raw_lines: Vec::new(),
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

fn parse_memcgroup_line(line: &str, oom_event: &mut OomEvent) {
    if line.contains(MEM_USAGE_LINE)
        && line.contains("usage ")
        && line.contains("limit ")
        && line.contains("failcnt ")
    {
        if let Some((_, after_prefix)) = line.split_once(MEM_USAGE_LINE) {
            let mut usage: Option<u64> = None;
            let mut limit: Option<u64> = None;
            let mut fail_count: Option<u64> = None;

            for token in after_prefix.trim_start().split(",") {
                let cleaned_token = token.trim_start();
                if cleaned_token.starts_with("usage ") {
                    usage = get_value_from_slice(cleaned_token, " ");
                }
                if cleaned_token.starts_with("limit ") {
                    limit = get_value_from_slice(cleaned_token, " ");
                }
                if cleaned_token.starts_with("failcnt ") {
                    fail_count = get_value_from_slice(cleaned_token, " ");
                }
            }

            let val = oom_event.memcg.get_or_insert_with(Default::default);
            val.usage = usage;
            val.limit = limit;
            val.fail_count = fail_count;
        }
    }
}

fn parse_swapcgroup_line(line: &str, oom_event: &mut OomEvent) {
    if line.contains(SWAP_USAGE_LINE)
        && line.contains("usage ")
        && line.contains("limit ")
        && line.contains("failcnt ")
    {
        if let Some((_, after_prefix)) = line.split_once(SWAP_USAGE_LINE) {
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
        }
    }
}

fn parse_task_header(line: &str, header: &mut Vec<String>) {
    // header: ["pid","uid","tgid","total_vm","rss","rss_anon", ... ,"oom_score_adj","name"]
    if let Some((first, rest)) = line.split_once("]") {
        let pid = first.trim_start_matches("[").trim();
        header.push(pid.to_string());
        for token in rest.split_ascii_whitespace() {
            header.push(token.to_string());
        }
    }
    // println!("tasks table parse header");
    // for h in header {
    //     println!("{}", h);
    // }
}

fn parse_task_row(line: &str, header: &Vec<String>, oom_event: &mut OomEvent) -> bool {
    println!("parse task row: {}", line);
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
    // have to add this in beginning of the list to get correct indexes for get_col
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
    println!("add task: {:?}", task);
    oom_event.tasks.push(task);
    true
}

fn parse_memcgroup_stats(line: &str, oom_event: &mut OomEvent) -> bool {
    if line.contains(END_MEMCG_STAT_LINE) {
        return false;
    }
    let memcg_val = oom_event.memcg.get_or_insert_default();
    if let Some((first, second)) = line.split_once(" ") {
        match first {
            "anon" => memcg_val.anon = second.parse::<u64>().ok(),
            "file" => memcg_val.file = second.parse::<u64>().ok(),
            "shmem" => memcg_val.shmem = second.parse::<u64>().ok(),
            "kernel" => memcg_val.kernel = second.parse::<u64>().ok(),
            "pagetables" => memcg_val.page_tables = second.parse::<u64>().ok(),
            _ => {}
        }
    }
    true
}

fn parse_killed_line(line: &str, oom_event: &mut OomEvent) -> bool {
    if line.contains(KILL_PROCESS_LINE) {
        if let Some((_, after_prefix)) = line.split_once(KILL_PROCESS_LINE) {
            if let Some((pid, rest)) = after_prefix.trim_start().split_once(' ') {
                let pid = pid.parse::<u32>().ok().unwrap();
                if let Some((_, after_open_paren)) = rest.split_once('(') {
                    if let Some((raw_name, metrics_str)) = after_open_paren.rsplit_once(')') {
                        let mut victim = facts_main::Victim {
                            task: facts_main::Task {
                                pid,
                                name: raw_name.to_string(),
                            },
                            oom_score_adj: None,
                            total_vm_kib: None,
                            anon_rss_kib: None,
                            file_rss_kib: None,
                            shmem_rss_kib: None,
                        };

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
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub fn parse_events(lines: impl Iterator<Item = source_main::LogLine>) -> ParseOutput {
    let mut current: Option<OomEvent> = None;
    let mut events: Vec<OomEvent> = Vec::new();
    let mut warnings: Vec<ParseWarning> = Vec::new();

    let mut in_task_table = false;
    let mut in_stats = false;
    let mut start_oom_line_idx = 0;

    let mut task_header: Vec<String> = Vec::new();

    for line in lines {
        if line.text.contains(OOOM_EVENT_START) {
            if let Some(prev) = current.take() {
                warnings.push(ParseWarning::IncompleteEvent {
                    event_id: start_oom_line_idx,
                    missing: "Killed process line",
                });
                events.push(prev);
            }
            start_oom_line_idx = line.index;
            current = Some(new_oom_event());
            in_task_table = false;
        } else if let Some(ev) = current.as_mut() {
            if in_task_table {
                // first parse task header
                if task_header.is_empty() {
                    parse_task_header(&line.text, &mut task_header);
                    continue;
                }
                // for next line parse task row - nex iteration in cycle
                if !parse_task_row(&line.text, &task_header, ev) {
                    // assume that if task row parsing is failed, task table ends.
                    in_task_table = false;
                }
            } else if in_stats {
                in_stats = parse_memcgroup_stats(&line.text, ev);
            } else {
                parse_memcgroup_line(&line.text, ev);
                parse_swapcgroup_line(&line.text, ev);
                if line.text == START_TASK_TABLE {
                    in_task_table = true;
                } else if line.text.starts_with(START_MEMCG_STAT_LINE) {
                    in_stats = true;
                    // TODO: need to prevent continuos header parse
                    task_header.clear();
                } else if parse_killed_line(&line.text, ev) {
                    if let Some(finis_ev) = current.take() {
                        println!("{:?}", finis_ev);
                        events.push(finis_ev);
                    }
                }
            }
        }
    }

    ParseOutput { events, warnings }
}
