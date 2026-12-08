# Domain: parse

## General description

Turns normalized log lines into structured OOM events. It recognises the kernel's OOM report (trigger, memory summary, task table, constraint line, memcg stats, killed-process line) and groups the lines into one event per OOM. It is tolerant: unknown lines and missing fields never cause a crash. It produces events only. It never judges whether something is a problem.

## Technical details

**Location:** `src/parse/`

**Input and output**

- Input: `impl Iterator<Item = LogLine>`.
- Output: `ParseOutput { events: Vec<OomEvent>, warnings: Vec<ParseWarning> }`.

**Approach:** a line-based state machine.

| State | Entered by | Collects |
|---|---|---|
| Idle | start, or after an event is finished | nothing |
| Triggered | the line saying the OOM killer was invoked | trigger task, gfp mask, order, `oom_score_adj` |
| Summary | memory and cgroup summary lines | usage, limit, fail counts, memcg stats (`anon`, `file`, `shmem`, ...) |
| TaskTable | the task table header | one `TaskRow` per row (pid, uid, total_vm, rss, pgtables, swap, `oom_score_adj`, name) |
| Constraint | the `oom-kill:constraint=...` line | kind (global or cgroup), cgroup paths, victim name and pid |
| Killed | the `Killed process N (name)` line | victim memory figures |

An optional group-kill line (`memory.oom.group`) can appear after the killed line. The exact wording and field set differ between kernel versions. Treat the lines above as shapes, and confirm each against your fixtures and `docs/format-matrix.md`.

**Event boundaries:** a new trigger line starts a new event. An event ends after its killed-process line (and any group-kill lines). Unrelated kernel lines in between are ignored without closing the event.

**Tolerance rules**

- Unknown lines inside an open event are kept as raw text.
- Fields missing in some kernel versions become `None`.
- Every parsed field records an `Evidence::LogLine(index)`.
- Units are converted at this boundary: kernel logs use kB, the model uses bytes.
- An event missing its victim line is still returned, with a `ParseWarning::Incomplete`. The CLI then exits 4.
- Parsing never returns a hard error for bad content. Hard errors are for I/O only, and that is `source`'s job.

**Learning goals:** write it by hand first, then try `regex` and `winnow` for the task table, and compare. Start zero-copy with `&str`, then decide whether owned event types are worth it.

**Testing:** golden test per fixture (2 or 3 kernel versions); `proptest` (arbitrary input never panics); round trip (render a synthetic log from a struct, parse it back); `cargo-fuzz` later.

**Depends on:** `facts` (types), `source` (`LogLine`). **Used by:** `cli`.

## Sequence diagram

```mermaid
sequenceDiagram
    participant C as cli
    participant P as parse
    participant F as facts (types)

    C->>P: parse_events(lines)
    loop each line
        P->>P: classify(line)
        alt trigger line
            P->>P: open new event builder
        else summary, stats, table row, constraint, killed
            P->>P: builder.update(...) and record line evidence
        else unrelated or unknown
            P->>P: keep raw if a builder is open, else ignore
        end
    end
    P->>F: build OomEvent from each builder (missing fields None)
    F-->>P: OomEvent values
    P-->>C: ParseOutput { events, warnings }
```
