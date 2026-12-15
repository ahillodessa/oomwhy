use crate::rules::rules_main;
use serde::Serialize;

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct OomEvent {
    pub id: usize, // 1..N in log order
    pub time: Option<Timestamp>,
    pub kind: OomKind,
    pub trigger: Option<Task>, // the process that hit the OOM
    pub victim: Option<Victim>,
    pub cgroup: Option<CgroupPaths>,
    pub memcg: Option<MemcgStats>,   // figures from the kernel log
    pub summary: Option<MemSummary>, // global memory summary lines
    pub tasks: Vec<TaskRow>,         // the kernel's task table
    pub group_kill: Option<GroupKill>,
    pub first_line: usize, // line indexes of the whole report
    pub last_line: usize,
    pub raw_lines: Vec<String>, // unknown lines kept as text
}

#[derive(Debug, Clone, PartialEq)]
pub enum OomKind {
    Global,
    Cgroup,
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub pid: u32,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Victim {
    pub task: Task,
    pub uid: Option<u32>,
    pub oom_score_adj: Option<i32>,
    pub total_vm_kib: Option<u64>,
    pub anon_rss_kib: Option<u64>,
    pub file_rss_kib: Option<u64>,
    pub shmem_rss_kib: Option<u64>,
    pub pgtables_kib: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CgroupPaths {
    pub oom_memcg: String,          // the cgroup that hit its limit
    pub task_memcg: Option<String>, // the victim's own cgroup
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MemcgStats {
    // all in bytes; None = not in this kernel's log
    pub usage: Option<u64>,
    pub limit: Option<u64>,
    pub swap_usage: Option<u64>,
    pub swap_limit: Option<u64>,
    pub fail_count: Option<u64>,
    pub anon: Option<u64>,
    pub file: Option<u64>,
    pub shmem: Option<u64>,
    pub kernel: Option<u64>,
    pub page_tables: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct MemSummary {
    pub total_ram: Option<u64>,
    pub free: Option<u64>,
    pub active_anon: Option<u64>,
    pub inactive_anon: Option<u64>,
    pub active_file: Option<u64>,
    pub inactive_file: Option<u64>,
    pub unevictable: Option<u64>,
    pub shmem: Option<u64>,
    pub slab_reclaimable: Option<u64>,
    pub slab_unreclaimable: Option<u64>,
    pub page_tables: Option<u64>,
    pub swap_total: Option<u64>,
    pub swap_free: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaskRow {
    pub pid: u32,
    pub uid: Option<u32>,
    pub total_vm: Option<u64>,
    pub page_tables: Option<u64>,
    pub swap: Option<u64>,
    pub rss: Option<u64>,
    pub rss_anon_pages: Option<u64>,
    pub rss_file_pages: Option<u64>,
    pub rss_shmem_pages: Option<u64>,
    pub oom_score_adj: Option<i32>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupKill {
    pub cgroup: String,
    pub killed: Vec<Task>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Timestamp {
    pub unix_seconds: Option<i64>, // None if only "seconds since boot" is known
    pub since_boot: Option<f64>,
    pub origin: TimeOrigin,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TimeOrigin {
    JournalRealtime,
    DmesgIso,
    ConvertedFromBoot,
    Unknown,
}

#[derive(Debug)]
pub struct CgroupSnapshot {
    pub path: String,
    pub max: Field<Limit>,
    pub high: Field<Limit>,
    pub current: Field<u64>,
    pub peak: Field<u64>,
    pub swap_max: Field<Limit>,
    pub oom_group: Field<bool>,
    pub events: Field<CgroupEvents>,       // hierarchical
    pub events_local: Field<CgroupEvents>, // this cgroup only
    pub stat: Field<BTreeMap<String, u64>>,
    pub pressure: Field<String>, // raw text; parse later if needed
}

#[derive(Debug)]
pub enum Limit {
    Unlimited,
    Bytes(u64),
}
#[derive(Debug)]
pub enum Field<T> {
    Value(T),
    Missing,
    Denied,
}
#[derive(Debug)]
pub struct CgroupEvents {
    pub low: u64,
    pub high: u64,
    pub max: u64,
    pub oom: u64,
    pub oom_kill: u64,
}
#[derive(Debug)]
pub struct Fact {
    pub key: FactKey,
    pub value: FactValue,
    pub source: FactSource,
    pub evidence: Evidence,
}

#[derive(Debug)]
#[non_exhaustive]
pub enum FactKey {
    EventKind,
    Limit,
    Usage,
    Anon,
    File,
    Shmem,
    KernelMem,
    PageTables,
    SwapMax,
    SwapUsage,
    HighLimit,
    OomGroup,
    VictimPid,
    VictimScore,
    VictimRss,
    LargestTaskRss,
    EventsMax,
    EventsOomKill,
    UnitResult,
    ExitStatus,
    ContainerOomFlag,
    OomdKill,
}

#[derive(Debug)]
pub enum FactValue {
    Bytes(u64),
    Count(u64),
    Int(i64),
    Bool(bool),
    Text(String),
    Path(String),
}

#[derive(Debug)]
pub enum FactSource {
    KernelLog,
    LiveCgroup,
    WatchSnapshot,
    Systemd,
    Container,
    Oomd,
    ExitCode,
}
#[derive(Debug)]
pub enum Evidence {
    LogLine { index: usize },
    File { path: String, key: Option<String> },
    Command { name: String },
    ExitCode,
}

#[derive(Default, Debug)]
pub struct FactSet {/* Vec<Fact> inside */}
impl FactSet {
    pub fn from(facts: Vec<Fact>) -> Self {
        Self::default()
    }
    pub fn all(&self, key: FactKey) -> Vec<&Fact> {
        let ret_fact = Vec::new();
        ret_fact
    } // every source's answer
    pub fn bytes(&self, key: FactKey) -> Option<u64> {
        None
    } // best source first
    pub fn text(&self, key: FactKey) -> Option<&str> {
        None
    }
    pub fn has_source(&self, source: FactSource) -> bool {
        true
    }
    pub fn agree(&self, key: FactKey) -> Option<bool> {
        None
    } // None if fewer than two sources
}

pub fn facts_from_event(event: &OomEvent) -> Vec<Fact> {
    let ret_fact = Vec::new();
    ret_fact
} // source = KernelLog
pub fn facts_from_snapshot(s: &CgroupSnapshot) -> Vec<Fact> {
    let ret_fact = Vec::new();
    ret_fact
} // source = LiveCgroup

#[derive(Debug)]
pub struct Finding {
    pub rule: rules_main::RuleId,
    pub text: String,
    pub role: Role,
    pub confidence: Confidence,
    pub evidence: Vec<Evidence>, // never empty
    pub hints: Vec<String>,      // "consider ...", never commands
}

#[derive(Debug)]
pub enum Role {
    Primary,
    Contributing,
}

#[derive(Debug)]
pub enum Confidence {
    High,
    Medium,
    Low,
}

#[derive(Debug)]
pub struct Report {
    pub schema_version: u32,
    pub event: OomEvent,
    pub findings: Vec<Finding>,
    pub checked: Vec<String>, // what was looked at, including failures
    pub warnings: Vec<String>,
}

#[derive(Debug)]
pub struct CheckReport {
    pub items: Vec<CheckItem>,
}
#[derive(Debug)]
pub struct CheckItem {
    pub name: String,
    pub status: CheckStatus,
    pub detail: String,
    pub hint: Option<String>,
}
#[derive(Debug)]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail,
}
