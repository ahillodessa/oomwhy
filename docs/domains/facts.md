# Domain: facts

## General description

The shared vocabulary of the project. It defines every data type that moves between domains: events, snapshots, facts, evidence, findings, reports, timestamps. It performs no I/O and no judgement. Its only logic is converting events and snapshots into plain facts.

## Technical details

**Location:** `src/facts/`

**Types**

| Type | Purpose |
|---|---|
| `OomEvent` | time, kind (global or cgroup), trigger task, victim, cgroup paths, memory summary, task table, raw lines |
| `MemcgStats` | usage, limit and `anon`/`file`/`shmem`/... **parsed from the kernel log** at the moment of the kill |
| `CgroupSnapshot` | values **read live** from cgroup files; may be absent. Kept separate from `MemcgStats` |
| `TaskRow` | pid, uid, total_vm, rss, page tables, swap, `oom_score_adj`, name |
| `Fact` | `key`, `value`, `source`, `evidence` |
| `FactSource` | `KernelLog`, `LiveCgroup`, `WatchSnapshot`, `Systemd`, `Container`, `Oomd`, `ExitCode` |
| `FactKey` / `FactValue` | enum of known keys (event kind, limit, usage, anon, file, shmem, swap max, victim score, ...) and values (`Bytes`, `Count`, `Text`, `Bool`, `Path`) |
| `FactSet` | lookup by key and source; keeps values from different sources side by side |
| `Evidence` | `LogLine { index }`, `File { path, key }`, `Command { name }`, `ExitCode` |
| `Finding` | rule id, text, role (`Primary` or `Contributing`), evidence, confidence, hints |
| `Report` | the event, findings, list of what was checked, warnings |
| `Timestamp` | value, precision (`Exact` or `Approximate`), origin (journal realtime, converted from boot time, none) |

**Functions:** `facts_from_event(&OomEvent) -> Vec<Fact>` and `facts_from_snapshot(&CgroupSnapshot) -> Vec<Fact>`. `FactSet::agree(key)` reports whether two sources give the same value, which `rules` uses for confidence.

**Conventions**

- Sizes are always `u64` bytes. Conversion from kB happens in `parse`.
- All public types derive `Debug`, `Clone`, `PartialEq`, `Serialize`. Use `#[non_exhaustive]` on enums that will grow.
- The JSON shape is a public contract. Keep a `SCHEMA_VERSION` constant and bump it when the shape changes.
- `FactSource` exists from the start so `watch` later needs no refactor.

**Dependencies:** none on other domains (leaf). Only `serde` and `time`.

**Testing:** serialization round trips; `FactSet` lookup and agreement tests.

**Used by:** every other domain.

## Sequence diagram (who creates and reads facts)

```mermaid
sequenceDiagram
    participant P as parse
    participant C as cli
    participant F as facts
    participant PR as providers
    participant R as rules
    participant RN as render

    P-->>C: construct OomEvent (types)
    C->>F: facts_from_event(event)
    F-->>C: facts (source = KernelLog)
    C->>PR: collect_all(event)
    PR->>F: construct Fact (source = LiveCgroup, Systemd, ...)
    PR-->>C: facts
    C->>F: FactSet::from(all facts)
    C->>R: evaluate(&FactSet)
    R->>F: FactSet::get / agree
    R->>F: construct Finding and Report
    R-->>C: Report
    C->>RN: render(&Report)
    RN->>F: read types and serialize
```
