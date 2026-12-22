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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OomKind {
    Global,
    Cgroup,
    Unknown,
}

impl OomKind {
    pub fn as_str(&self) -> Option<&'static str> {
        match self {
            OomKind::Global => Some("global"),
            OomKind::Cgroup => Some("cgroup"),
            OomKind::Unknown => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub pid: u32,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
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

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CgroupPaths {
    pub oom_memcg: Option<String>,  // the cgroup that hit its limit
    pub task_memcg: Option<String>, // the victim's own cgroup
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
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

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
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

#[derive(Debug, Clone, PartialEq, Eq)]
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

#[derive(Debug, Clone, PartialEq, Eq)]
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeOrigin {
    JournalRealtime,
    DmesgIso,
    ConvertedFromBoot,
    Unknown,
}

#[derive(Debug, PartialEq)]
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

#[derive(Debug, PartialEq)]
pub enum Limit {
    Unlimited,
    Bytes(u64),
}
#[derive(Debug, PartialEq)]
pub enum Field<T> {
    Value(T),
    Missing,
    Denied,
}
#[derive(Debug, PartialEq)]
pub struct CgroupEvents {
    pub low: u64,
    pub high: u64,
    pub max: u64,
    pub oom: u64,
    pub oom_kill: u64,
}
#[derive(Debug, PartialEq)]
pub struct Fact {
    pub key: FactKey,
    pub value: FactValue,
    pub source: FactSource,
    pub evidence: Evidence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    VictimOomScoreAdj,
    VictimRss,
    LargestTaskRss,
    EventsMax,
    EventsOomKill,
    UnitResult,
    ExitStatus,
    ContainerOomFlag,
    OomdKill,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FactValue {
    Bytes(u64),
    Count(u64),
    Int(i64),
    Bool(bool),
    Text(String),
    Path(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactSource {
    KernelLog,
    LiveCgroup,
    WatchSnapshot,
    Systemd,
    Container,
    Oomd,
    ExitCode,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Evidence {
    LogLine { index: usize },
    File { path: String, key: Option<String> },
    Command { name: String },
    ExitCode,
}

#[derive(Default, Debug)]
pub struct FactSet {
    facts: Vec<Fact>,
}

impl From<Vec<Fact>> for FactSet {
    fn from(facts: Vec<Fact>) -> Self {
        FactSet { facts }
    }
}

/// Lower number = more trusted. See the priority list in the docs.
fn priority(source: &FactSource) -> u8 {
    match source {
        FactSource::KernelLog => 0,
        FactSource::WatchSnapshot => 1,
        FactSource::LiveCgroup => 2,
        FactSource::Systemd => 3,
        FactSource::Container => 4,
        FactSource::Oomd => 5,
        FactSource::ExitCode => 6,
    }
}

impl FactSet {
    pub fn all(&self, key: FactKey) -> Vec<&Fact> {
        self.facts.iter().filter(|f| f.key == key).collect()
    } // every source's answer

    pub fn fact(&self, key: FactKey) -> Option<&Fact> {
        self.facts
            .iter()
            .filter(|f| f.key == key)
            .min_by_key(|f| priority(&f.source))
    }
    pub fn bytes(&self, key: FactKey) -> Option<u64> {
        match &self.fact(key)?.value {
            FactValue::Bytes(b) => Some(*b),
            _ => None,
        }
    } // best source first
    pub fn text(&self, key: FactKey) -> Option<&str> {
        match &self.fact(key)?.value {
            FactValue::Text(b) => Some(b.as_str()),
            _ => None,
        }
    }
    pub fn has_source(&self, source: FactSource) -> bool {
        self.facts.iter().any(|f| f.source == source)
    }

    /// None: fewer than two sources, so there is nothing to compare.
    /// Some(true): every source gives the same value. Some(false): two disagree.
    pub fn agree(&self, key: FactKey) -> Option<bool> {
        let facts = self.all(key);
        let mut sources: Vec<&FactSource> = Vec::new();
        for f in &facts {
            if !sources.contains(&&f.source) {
                sources.push(&f.source);
            }
        }
        if sources.len() < 2 {
            return None;
        }
        let first = &facts[0].value;
        Some(facts.iter().all(|f| &f.value == first))
    } // None if fewer than two sources
}

#[derive(Debug, PartialEq, Clone, Serialize)]
pub struct Finding {
    pub rule: RuleId,
    pub text: String,
    pub role: Role,
    pub confidence: Confidence,
    pub evidence: Vec<Evidence>, // never empty
    pub hints: Vec<String>,      // "consider ...", never commands
}

#[derive(Debug, PartialEq, Eq, Clone, Serialize)]
pub enum Role {
    Primary,
    Contributing,
}

#[derive(Debug, PartialEq, Eq, Clone, Serialize)]
pub enum Confidence {
    High,
    Medium,
    Low,
}

#[derive(Debug, PartialEq, Clone)]
pub struct Report {
    pub schema_version: u32,
    pub event: OomEvent,
    pub findings: Vec<Finding>,
    pub checked: Vec<String>, // what was looked at, including failures
    pub warnings: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CheckReport {
    pub items: Vec<CheckItem>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct CheckItem {
    pub name: String,
    pub status: CheckStatus,
    pub detail: String,
    pub hint: Option<String>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, PartialEq, Clone, Serialize)]
pub enum RuleId {
    CgroupLimitHit,
    GlobalShortage,
    SharedMemoryDominates,
    NotThePageCache,
    NoSwap,
    VictimVsBiggest,
    GroupKill,
    ThrottledFirst,
    HighMisconfigured,
    ManySmallProcesses,
    Exit137Ambiguous,
    OomdKill,
    LimitHitWithoutKill,
    NoEvidence,
}
