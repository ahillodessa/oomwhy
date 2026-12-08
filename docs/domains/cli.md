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

**Orchestration steps for `explain`**

1. Open the source and get the line iterator (`source`).
2. Pass the lines to `parse` and receive events. `source` and `parse` never call each other.
3. Select one event with the filters.
4. Convert the event into log facts with `facts::facts_from_event` (facts tagged `KernelLog`).
5. Ask the providers for extra facts (`providers`).
6. Merge all facts into one `FactSet` (`facts`).
7. Call `rules::evaluate(&FactSet)` and receive a `Report`.
8. Render the report (`render`) and print it.

**Orchestration steps for `check`**

`cli` has no `probes` module. Each domain checks its own area, and `cli` assembles the result:

| Call | Answers |
|---|---|
| `source::check_access()` | Is the kernel log readable (`journalctl -k`, `/dev/kmsg`, `kernel.dmesg_restrict`)? |
| `cgroups::check_support()` | Is cgroup v2 mounted, is `memory` in `cgroup.controllers`, does `memory.peak` exist? |
| `providers::check_available()` | Which optional tools exist (`systemctl`, `docker`, `podman`)? |

`cli` combines the three answers into a `CheckReport` (the type is defined in `facts`) and passes it to `render`.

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
- `cli` owns all conversions between domains (event to facts, facts to fact set), so no other domain needs to know about its neighbours.

**Testing:** `assert_cmd` integration tests against fixture files (never live logs), covering every exit code.

**Depends on:** all other domains. **Used by:** `main.rs` only.

## Sequence diagram (`explain`)

```mermaid
sequenceDiagram
    actor U as user
    participant C as cli
    participant S as source
    participant P as parse
    participant F as facts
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
        C->>F: facts_from_event(event)
        F-->>C: log facts
        C->>PR: collect_all(event)
        PR-->>C: provider facts + checked notes
        C->>F: FactSet::from(all facts)
        F-->>C: FactSet
        C->>R: evaluate(FactSet)
        R-->>C: Report
        C->>RN: render(report, format)
        RN-->>C: String
        C-->>U: stdout, exit 0 (4 if incomplete)
    end
```

## Sequence diagram (`check`)

```mermaid
sequenceDiagram
    actor U as user
    participant C as cli
    participant S as source
    participant G as cgroups
    participant PR as providers
    participant RN as render

    U->>C: oomwhy check
    C->>S: check_access()
    S-->>C: log access items
    C->>G: check_support()
    G-->>C: cgroup support items
    C->>PR: check_available()
    PR-->>C: tool availability items
    C->>C: build CheckReport (type from facts)
    C->>RN: render_check(report, format)
    RN-->>C: String
    C-->>U: stdout, exit 0 (3 if no log source is readable)
```