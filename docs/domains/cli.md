# Domain: cli

## General description

The entry point of the tool. It parses arguments, builds the run configuration, and orchestrates the pipeline for each command. It is the only domain that knows the whole flow and talks to all other domains. It contains no parsing logic and no judgement logic.

Commands: `explain`, `list`, `check` (v0.1); `show`, `cgroup`, `explain --list-rules` (v0.2); `watch` (optional).

## Technical details

**Location:** `src/cli/` (library), `src/main.rs` (thin wrapper that calls `cli::run()` and exits).

**Main types**

- `Cli` and `Command`: `clap` derive structs and enum.
- `Context`: resolved settings (source kind, filters, format, color on/off, verbose, exit-zero).
- `EventFilter { since, pid, cgroup }` and `select_event(&[OomEvent], &EventFilter) -> Option<&OomEvent>`.
- `CliError`: maps every failure to an exit code.

**Exit codes**

| Code | Meaning |
|---|---|
| 0 | OOM event found and explained (or `--exit-zero`) |
| 1 | No OOM event found |
| 2 | Usage error (bad argument, unknown event id) |
| 3 | A source cannot be read (message includes a hint) |
| 4 | Parse trouble left the answer incomplete (output is still printed) |

**Rules**

- Output goes to stdout. Errors and warnings go to stderr.
- Color is off when stdout is not a terminal, when `NO_COLOR` is set, or with `--no-color`.
- `anyhow` is used only in `main.rs`. The library returns typed errors (`thiserror`).
- `cli` builds the provider list from options and what is available.
- `cli` hands the line iterator from `source` to `parse`, so `source` and `parse` never call each other.

**Testing:** `assert_cmd` integration tests against fixture files (never live logs), covering every exit code.

**Depends on:** all other domains. **Used by:** `main.rs` only.

## Sequence diagram (`explain`)

```mermaid
sequenceDiagram
    actor U as user
    participant C as cli
    participant S as source
    participant P as parse
    participant PR as providers
    participant R as rules
    participant RN as render

    U->>C: oomwhy explain [filters]
    C->>C: parse args, build Context
    C->>S: open(source kind)
    alt source unreadable
        S-->>C: Error::PermissionDenied(hint)
        C-->>U: message on stderr, exit 3
    else readable
        S-->>C: line iterator
    end
    C->>P: parse_events(lines)
    P-->>C: events + warnings
    C->>C: select event by filter
    alt no event
        C-->>U: "no OOM event found", exit 1 (0 with --exit-zero)
    else event found
        C->>PR: collect_all(event)
        PR-->>C: facts + checked notes
        C->>R: evaluate(fact set)
        R-->>C: Report
        C->>RN: render(report, format)
        RN-->>C: String
        C-->>U: stdout, exit 0 (4 if incomplete)
    end
```
