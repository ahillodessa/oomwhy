# Domains overview: input, output, types

## 1) Summary table

| Domain | Input | Output | Does I/O |
|---|---|---|---|
| `cli` | command-line arguments | printed text, exit code | yes (stdout, stderr) |
| `source` | a `SourceKind` (file path, stdin, journal, kmsg) | `Vec<LogLine>` | yes (reads the kernel log) |
| `parse` | `LogLine`s | `ParseOutput` (`OomEvent`s plus warnings) | no |
| `cgroups` | a cgroup path | `CgroupSnapshot` | yes (reads `/sys/fs/cgroup`) |
| `facts` | (types and conversions only) | `Fact`, `FactSet`, `Finding`, `Report`, and all shared types | no |
| `providers` | an `OomEvent` plus options | `Vec<Fact>` (or "unavailable") | yes (files, commands) |
| `rules` | a `FactSet` | `Vec<Finding>` | no |
| `render` | `Report`, events, `CheckReport`, rule list, `CgroupSnapshot` | `String` | no |

### Data flow of `explain`

```
args --> cli
cli --SourceKind--> source --Vec<LogLine>--> cli
cli --Vec<LogLine>--> parse --ParseOutput--> cli
cli: select one OomEvent
cli --OomEvent--> facts::facts_from_event --Vec<Fact>--> cli
cli --OomEvent--> providers --Vec<Fact>--> cli   (providers may call cgroups)
cli --all facts--> facts::FactSet::from --FactSet--> cli
cli --FactSet--> rules --Vec<Finding>--> cli
cli: build Report { event, findings, checked, warnings }
cli --Report--> render --String--> cli --> stdout
```

### Dependency rules

| Domain | May depend on |
|---|---|
| `facts` | nothing (leaf) |
| `source` | `facts` (for `Timestamp` and `CheckItem` only) |
| `parse` | `facts`, `source` (for `LogLine` only) |
| `cgroups` | `facts` |
| `providers` | `facts`, `cgroups` |
| `rules` | `facts` |
| `render` | `facts` |
| `cli` | all of them |

---

## 2) `facts` (shared types)

**Role:** the shared vocabulary. No I/O, no judgement. Everything that crosses a domain boundary is defined here.

**Input:** none (it is a library of types). **Output:** types, plus two conversions and a lookup container.

### Event types (produced by `parse`)

```rust
pub struct OomEvent {
    pub id: usize,                       // 1..N in log order
    pub time: Option<Timestamp>,
    pub kind: OomKind,
    pub trigger: Option<Task>,           // the process that hit the OOM
    pub victim: Option<Victim>,
    pub cgroup: Option<CgroupPaths>,
    pub memcg: Option<MemcgStats>,       // figures from the kernel log
    pub summary: Option<MemSummary>,     // global memory summary lines
    pub tasks: Vec<TaskRow>,             // the kernel's task table
    pub group_kill: Option<GroupKill>,
    pub first_line: usize,               // line indexes of the whole report
    pub last_line: usize,
    pub raw_lines: Vec<String>,          // unknown lines kept as text
}

pub enum OomKind { Global, Cgroup }

pub struct Task { pub pid: u32, pub name: String }

pub struct Victim {
    pub task: Task,
    pub oom_score_adj: Option<i32>,
    pub total_vm_kib: Option<u64>,
    pub anon_rss_kib: Option<u64>,
    pub file_rss_kib: Option<u64>,
    pub shmem_rss_kib: Option<u64>,
}

pub struct CgroupPaths {
    pub oom_memcg: String,               // the cgroup that hit its limit
    pub task_memcg: Option<String>,      // the victim's own cgroup
}

pub struct MemcgStats {                  // all in bytes; None = not in this kernel's log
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

pub struct TaskRow {
    pub pid: u32,
    pub uid: Option<u32>,
    pub total_vm: Option<u64>,
    pub rss: Option<u64>,
    pub page_tables: Option<u64>,
    pub swap: Option<u64>,
    pub oom_score_adj: Option<i32>,
    pub name: String,
}

pub struct GroupKill { pub cgroup: String, pub killed: Vec<Task> }
```

### Time

```rust
pub struct Timestamp {
    pub unix_seconds: Option<i64>,       // None if only "seconds since boot" is known
    pub since_boot: Option<f64>,
    pub precision: Precision,
    pub origin: TimeOrigin,
}
pub enum Precision { Exact, Approximate }
pub enum TimeOrigin { JournalRealtime, DmesgIso, ConvertedFromBoot, Unknown }
```

### Live snapshot (produced by `cgroups`)

```rust
pub struct CgroupSnapshot {
    pub path: String,
    pub max: Field<Limit>,
    pub high: Field<Limit>,
    pub current: Field<u64>,
    pub peak: Field<u64>,
    pub swap_max: Field<Limit>,
    pub oom_group: Field<bool>,
    pub events: Field<CgroupEvents>,          // hierarchical
    pub events_local: Field<CgroupEvents>,    // this cgroup only
    pub stat: Field<BTreeMap<String, u64>>,
    pub pressure: Field<String>,              // raw text; parse later if needed
}
pub enum Limit { Unlimited, Bytes(u64) }
pub enum Field<T> { Value(T), Missing, Denied }
pub struct CgroupEvents { pub low: u64, pub high: u64, pub max: u64, pub oom: u64, pub oom_kill: u64 }
```

### Facts (input to rules)

```rust
pub struct Fact {
    pub key: FactKey,
    pub value: FactValue,
    pub source: FactSource,
    pub evidence: Evidence,
}

#[non_exhaustive]
pub enum FactKey {
    EventKind, Limit, Usage, Anon, File, Shmem, KernelMem, PageTables,
    SwapMax, SwapUsage, HighLimit, OomGroup,
    VictimPid, VictimScore, VictimRss, LargestTaskRss,
    EventsMax, EventsOomKill,
    UnitResult, ExitStatus, ContainerOomFlag, OomdKill,
}

pub enum FactValue { Bytes(u64), Count(u64), Int(i64), Bool(bool), Text(String), Path(String) }

pub enum FactSource {
    KernelLog, LiveCgroup, WatchSnapshot, Systemd, Container, Oomd, ExitCode,
}

pub enum Evidence {
    LogLine { index: usize },
    File { path: String, key: Option<String> },
    Command { name: String },
    ExitCode,
}

pub struct FactSet { /* Vec<Fact> inside */ }
impl FactSet {
    pub fn from(facts: Vec<Fact>) -> Self;
    pub fn all(&self, key: FactKey) -> Vec<&Fact>;          // every source's answer
    pub fn bytes(&self, key: FactKey) -> Option<u64>;       // best source first
    pub fn text(&self, key: FactKey) -> Option<&str>;
    pub fn has_source(&self, source: FactSource) -> bool;
    pub fn agree(&self, key: FactKey) -> Option<bool>;      // None if fewer than two sources
}

pub fn facts_from_event(event: &OomEvent) -> Vec<Fact>;        // source = KernelLog
pub fn facts_from_snapshot(s: &CgroupSnapshot) -> Vec<Fact>;   // source = LiveCgroup
```

### Output of rules and the final report

```rust
pub struct Finding {
    pub rule: RuleId,
    pub text: String,
    pub role: Role,
    pub confidence: Confidence,
    pub evidence: Vec<Evidence>,         // never empty
    pub hints: Vec<String>,              // "consider ...", never commands
}
pub enum Role { Primary, Contributing }
pub enum Confidence { High, Medium, Low }

pub struct Report {
    pub schema_version: u32,
    pub event: OomEvent,
    pub findings: Vec<Finding>,
    pub checked: Vec<String>,            // what was looked at, including failures
    pub warnings: Vec<String>,
}
```

### Environment check types

```rust
pub struct CheckReport { pub items: Vec<CheckItem> }
pub struct CheckItem { pub name: String, pub status: CheckStatus, pub detail: String, pub hint: Option<String> }
pub enum CheckStatus { Ok, Warn, Fail }
```

---

## 3) `source`

**Role:** open the chosen kernel-log source and deliver its lines. It does not understand OOM reports.

**Input:** `SourceKind`. **Output:** `Vec<LogLine>` (or an iterator of them), or a `SourceError`.

```rust
pub enum SourceKind {
    Auto,                    // v0.2: journal, then kmsg
    File(PathBuf),
    Stdin,
    Journal,                 // v0.2
    Kmsg,                    // v0.2
}

pub struct LogLine {
    pub index: usize,        // 0-based line number, used as evidence
    pub text: String,        // timestamp prefix already removed
    pub time: Option<Timestamp>,
}

pub trait LogSource {
    fn lines(&mut self) -> Result<Vec<LogLine>, SourceError>;
}

pub fn open(kind: &SourceKind) -> Result<Box<dyn LogSource>, SourceError>;
pub fn check_access() -> Vec<CheckItem>;     // used by `oomwhy check`

pub enum SourceError {
    NotFound(PathBuf),
    PermissionDenied { what: String, hint: String },   // cli maps to exit 3
    Io(std::io::Error),
    InvalidFormat(String),
}
```

Notes: accepts plain `dmesg` and `dmesg --time-format iso`; line length and line count are capped; derived timestamps are marked `Approximate`.

---

## 4) `parse`

**Role:** group lines into OOM events. It never decides whether something is a problem and never fails on bad content.

**Input:** `LogLine`s. **Output:** `ParseOutput`.

```rust
pub fn parse_events(lines: impl Iterator<Item = LogLine>) -> ParseOutput;

pub struct ParseOutput {
    pub events: Vec<OomEvent>,
    pub warnings: Vec<ParseWarning>,
}

pub enum ParseWarning {
    IncompleteEvent { event_id: usize, missing: &'static str },  // cli then exits 4
    TruncatedLine { line: usize },
    UnrecognizedFormat { line: usize },
}

enum State { Idle, Triggered, Summary, TaskTable, Constraint, Killed }   // internal
```

---

## 5) `cgroups`

**Role:** read cgroup v2 memory files from the live system. "The cgroup is gone" is a normal result.

**Input:** a cgroup path (untrusted, may come from the log). **Output:** `CgroupSnapshot`.

```rust
pub struct CgroupFs { root: PathBuf }        // default /sys/fs/cgroup, injectable in tests

impl CgroupFs {
    pub fn new(root: PathBuf) -> Self;
    pub fn snapshot(&self, path: &str) -> Result<CgroupSnapshot, CgroupError>;
    pub fn check_support(&self) -> Vec<CheckItem>;   // v2 mounted, memory controller, memory.peak
}

pub enum CgroupError {
    Gone,               // directory does not exist
    NotCgroup2,
    Denied,
    InvalidPath,        // contains `..` or escapes the root
}
```

---

## 6) `providers`

**Role:** collect optional extra evidence behind one trait. A failing provider is skipped, never fatal.

**Input:** `ProviderContext` (the selected event plus options). **Output:** `Collected` (facts plus notes).

```rust
pub trait FactProvider {
    fn name(&self) -> &'static str;
    fn collect(&self, ctx: &ProviderContext) -> ProviderResult;
}

pub struct ProviderContext<'a> {
    pub event: &'a OomEvent,
    pub unit: Option<String>,
    pub container: Option<String>,
}

pub enum ProviderResult {
    Facts(Vec<Fact>),
    NotApplicable(String),       // e.g. no unit name known
    Unavailable(String),         // e.g. tool missing, denied, timeout
}

pub struct Collected {
    pub facts: Vec<Fact>,
    pub checked: Vec<String>,    // "systemd: unavailable (systemctl not found)"
}

pub fn collect_all(providers: &[Box<dyn FactProvider>], ctx: &ProviderContext) -> Collected;
pub fn check_available() -> Vec<CheckItem>;     // systemctl, docker, podman present?
```

Implementations: `CgroupProvider` (v0.2, uses `cgroups`), then `SystemdProvider`, `ContainerProvider`, `OomdProvider`, `WatchProvider` (optional). External commands go through a `CommandRunner` trait with no shell, a timeout, and capped output, so tests can fake them.

---

## 7) `rules`

**Role:** the judgement layer. Pure functions from facts to findings, plus a synthesis step. No I/O, no clock.

**Input:** `&FactSet` and the list of what was checked. **Output:** `Vec<Finding>`, with at most one `Primary`.

```rust
pub trait Rule {
    fn id(&self) -> RuleId;
    fn kind(&self) -> RuleKind;                        // Cause or Factor
    fn evaluate(&self, facts: &FactSet) -> Option<Finding>;
}

pub enum RuleKind { Cause, Factor }

pub enum RuleId {
    CgroupLimitHit, GlobalShortage, SharedMemoryDominates, NotThePageCache,
    NoSwap, VictimVsBiggest, GroupKill, ThrottledFirst, HighMisconfigured,
    ManySmallProcesses, Exit137Ambiguous, OomdKill, LimitHitWithoutKill, NoEvidence,
}

pub fn all_rules() -> Vec<Box<dyn Rule>>;
pub fn evaluate(facts: &FactSet, checked: &[String]) -> Vec<Finding>;
pub fn describe_all() -> Vec<RuleInfo>;                // for `explain --list-rules`

pub struct RuleInfo { pub id: RuleId, pub kind: RuleKind, pub description: &'static str, pub needs: Vec<FactKey> }
```

A rule returns `None` when a fact it needs is missing. It never guesses.

---

## 8) `render`

**Role:** turn data into strings. Pure: no I/O, no environment lookups, no judgement.

**Input:** a typed value plus `Format` and `RenderOptions`. **Output:** `String`.

```rust
pub enum Format { Text, Json, Markdown }
pub struct RenderOptions { pub color: bool, pub verbose: bool }

pub fn render_report(r: &Report, f: Format, o: &RenderOptions) -> Result<String, RenderError>;
pub fn render_events(e: &[OomEvent], f: Format, o: &RenderOptions) -> Result<String, RenderError>;
pub fn render_event_detail(e: &OomEvent, findings: Option<&[Finding]>, f: Format, o: &RenderOptions) -> Result<String, RenderError>;
pub fn render_check(c: &CheckReport, f: Format, o: &RenderOptions) -> Result<String, RenderError>;
pub fn render_cgroup(s: &CgroupSnapshot, f: Format, o: &RenderOptions) -> Result<String, RenderError>;
pub fn render_rules(r: &[RuleInfo], f: Format, o: &RenderOptions) -> Result<String, RenderError>;

pub enum RenderError { Serialize(String) }     // the only fallible part
```

---

## 9) `cli`

**Role:** parse arguments, orchestrate the pipeline per command, map errors to exit codes. The only domain that knows the whole flow. All conversions between domains happen here.

**Input:** command-line arguments. **Output:** text on stdout, messages on stderr, and an exit code.

```rust
#[derive(clap::Parser)]
pub struct Cli {
    #[command(subcommand)] pub command: Command,
    #[arg(long, global = true)] pub format: Option<Format>,
    #[arg(long, global = true)] pub json: bool,
    #[arg(long, global = true)] pub verbose: bool,
    #[arg(long, global = true)] pub no_color: bool,
    #[arg(long, global = true)] pub exit_zero: bool,
}

#[derive(clap::Subcommand)]
pub enum Command {
    Explain { file: Option<PathBuf>, since: Option<String>, pid: Option<u32>,
              cgroup: Option<String>, source: Option<SourceArg>, list_rules: bool },
    List    { file: Option<PathBuf>, since: Option<String>, source: Option<SourceArg> },
    Check,
    Show    { id: usize, file: Option<PathBuf>, source: Option<SourceArg> },   // v0.2
    Cgroup  { path: String },                                                   // v0.2
    Watch   { cgroup: String, state_dir: Option<PathBuf> },                     // optional
}

pub struct EventFilter { pub since: Option<Duration>, pub pid: Option<u32>, pub cgroup: Option<String> }
pub fn select_event<'a>(events: &'a [OomEvent], f: &EventFilter) -> Option<&'a OomEvent>;

pub enum CliError {
    Usage(String),                // exit 2
    Source(SourceError),          // exit 3
    NoEvents,                     // exit 1
    IncompleteParse,              // exit 4, output still printed
    Cgroup(CgroupError),
}
impl CliError { pub fn exit_code(&self) -> i32; }
```

| Exit code | Meaning |
|---|---|
| 0 | success (or `--exit-zero`) |
| 1 | nothing found (no event, or cgroup gone) |
| 2 | usage error |
| 3 | source unreadable |
| 4 | incomplete parse |

---

## 10) Which domains each command uses

| Command | cli | source | parse | facts | providers | cgroups | rules | render |
|---|---|---|---|---|---|---|---|---|
| `explain` | x | x | x | x | x | via provider | x | x |
| `list` | x | x | x | types | | | | x |
| `check` | x | check_access | | CheckReport | check_available | check_support | | x |
| `show <id>` | x | x | x | types | | | only with `--verbose` | x |
| `cgroup <path>` | x | | | types | | x | | x |
| `explain --list-rules` | x | | | types | | | describe_all | x |
| `watch <cgroup>` | x | | | types | | x | | |