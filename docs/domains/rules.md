# Domain: rules

## General description

The judgement layer. Small, independent rules turn facts into findings, and a synthesis step picks one primary cause and marks the rest as contributing. Rules are pure functions: no I/O, no clock, and the same facts always give the same result. Every finding points to evidence and carries a confidence level.

## Technical details

**Location:** `src/rules/`

**Main API**

```rust
pub trait Rule {
    fn id(&self) -> RuleId;
    fn evaluate(&self, facts: &FactSet) -> Option<Finding>;
}
pub fn all_rules() -> Vec<Box<dyn Rule>>;
pub fn evaluate(facts: &FactSet) -> Report;   // runs rules, then synthesis
```

**Rule list**

| Rule | Idea |
|---|---|
| Cgroup limit hit | Event kind is cgroup and usage is near the limit |
| Global shortage | Event kind is global; show the largest tasks |
| Shared memory dominates | `shmem` is large; tmpfs and shared memory count and cannot be reclaimed without swap |
| Not the page cache | `file` is large but `anon` drives usage |
| No swap | swap max is 0 or no swap exists |
| Victim versus biggest | explain the choice (score, `oom_score_adj`) when the victim was not the largest |
| Group kill | `memory.oom.group` killed several processes together |
| Throttled first | `memory.high` was reached before `memory.max` |
| `memory.high` misconfigured | `memory.high` is equal to or above `memory.max` |
| Many small processes | page tables and kernel stacks are a large share |
| Exit 137 is ambiguous | without a kernel line or counters, 137 is not proof |
| systemd-oomd kill | oomd killed it and there is no kernel OOM report |
| Not every limit hit is a kill | `max` rose but `oom_kill` did not (needs two snapshots) |
| No evidence | nothing found; list what was checked |

**Design decisions**

- Rules are independent and never read each other's findings.
- Synthesis: each rule declares a kind (cause or contributing factor) and a priority. The primary is the highest-priority cause. Ties go to the higher confidence. If no cause exists, add the "No evidence" finding.
- Confidence is set in synthesis from the sources behind the evidence: **high** when the kernel log and live cgroup counters agree, **medium** with one source, **low** with only an exit code.
- Counter rules compare deltas only when two snapshots exist. Otherwise the finding says it only sees totals.
- Every finding needs at least one evidence item. Hints are phrased as "consider ...", never as commands.
- Deterministic ordering (stable sort), so snapshot tests do not flicker.

**Testing:** a unit test per rule with a hand-built `FactSet`; table-driven edge cases; golden tests per fixture, including negative controls that must yield "No evidence"; a property test that synthesis returns at most one `Primary`.

**Depends on:** `facts`. **Used by:** `cli`.

## Sequence diagram

```mermaid
sequenceDiagram
    participant C as cli
    participant R as rules
    participant RU as Rule (each)
    participant F as facts (FactSet)

    C->>R: evaluate(&FactSet)
    loop each rule
        R->>RU: evaluate(facts)
        RU->>F: get / agree (lookups)
        F-->>RU: values with sources
        alt rule matches
            RU-->>R: Some(Finding)
        else no match
            RU-->>R: None
        end
    end
    R->>R: synthesize (pick Primary, others Contributing)
    alt no findings
        R->>R: add "No evidence" finding with checked list
    end
    R->>R: set confidence from evidence sources
    R-->>C: Report
```
