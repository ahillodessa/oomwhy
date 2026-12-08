# oomwhy: CLI commands

## 1) Command list

| Command | Version | Short description |
|---|---|---|
| `oomwhy explain` | v0.1 | Explains why an OOM kill happened (latest event by default) |
| `oomwhy list` | v0.1 | Lists all OOM events found in the kernel log |
| `oomwhy check` | v0.1 | Checks what this machine allows (log access, cgroup v2, sysctls) |
| `oomwhy show <id>` | v0.2 | Shows full detail of one event, including the task table |
| `oomwhy cgroup <path>` | v0.2 | Inspects a live cgroup: limits, usage, counters, breakdown |
| `oomwhy explain --list-rules` | v0.2 | Lists the diagnosis rules and their ids |
| `oomwhy watch <cgroup>` | optional | Records memory snapshots when a cgroup's counters change |
| `oomwhy --version`, `--help` | v0.1 | Version and help (provided by `clap`) |

### Global options

| Option | Meaning |
|---|---|
| `--source auto\|file\|stdin\|journal\|kmsg` | Where the kernel log comes from. `file` and `stdin` in v0.1, `journal` and `kmsg` from v0.2. Default in v0.1: `stdin` if input is piped, otherwise an error asking for a file. Default from v0.2: `auto` (journal, then kmsg) |
| `--format text\|json\|markdown` | Output format. `--json` is a shortcut for `--format json` |
| `--verbose` | Show which facts triggered which rule |
| `--no-color` | Plain output (also automatic when stdout is not a terminal or `NO_COLOR` is set) |
| `--exit-zero` | Return 0 even when no OOM event is found (for pipelines) |

### Input convention

Commands that read the kernel log take an optional `[FILE]` argument. A path means `--source file`. A dash (`-`) means `--source stdin`. If a path is given, `--source` can be omitted.

### Exit codes

| Code | Meaning |
|---|---|
| 0 | Success (an OOM event was found and explained, or `--exit-zero` was given) |
| 1 | Nothing found: no OOM event, or the requested cgroup is gone. A normal outcome, but pipelines treat 1 as failure, so use `--exit-zero` there |
| 2 | Usage error (bad argument, unknown event id) |
| 3 | A source cannot be read (permissions); the message says what to change |
| 4 | Parse trouble left the answer incomplete (output is still printed) |

### Which log is read

Only the kernel log is read, because that is where the OOM killer writes its report. The tool never reads `/var/log/syslog` or application logs. On Ubuntu, `kernel.dmesg_restrict=1` means reading the kernel log needs `sudo` or membership in the `adm` group.

---

## 2) Command descriptions

### `oomwhy explain`

**Synopsis**

```
oomwhy explain [FILE] [--since <time>] [--pid <pid>] [--cgroup <path>]
               [--source <kind>] [--format <fmt>] [--verbose] [--exit-zero]
```

**Extended description**

Finds one OOM event in the kernel log and explains it: what was killed, whether it was a cgroup limit or a system-wide shortage, what the memory consisted of, why this process was chosen, and what could be changed. By default it explains the most recent event. Filters select another one. The output has a primary cause, contributing factors, hints, and a confidence level (high, medium, low) based on how many independent sources agree.

The tool is read-only and exits after printing.

**Technical details**

- Flow: `cli` opens the source, `parse` builds events, `cli` selects one using the filters, providers add optional live facts (v0.2: the cgroup, if it still exists), `rules` produce findings and pick one primary cause, and `render` prints the result.
- Filters: `--since` accepts a duration (`30m`, `2h`) or a date and time. It compares against event timestamps, which may be approximate when derived from time since boot. `--pid` matches the victim or the trigger process. `--cgroup` matches the event's cgroup path.
- If several events match, the latest one is explained and a note says how many others matched (use `list` and `show` to see them).
- If the cgroup is gone, the explanation uses the memory figures from the kernel log and says so. Confidence stays medium rather than high.
- `--verbose` adds rule ids and the log lines behind each finding.
- Exit codes: 0 explained, 1 no event found, 2 bad arguments, 3 source unreadable, 4 incomplete parse (still printed).

**Examples**

```
# v0.1: from a saved file
sudo dmesg > log.txt
oomwhy explain log.txt

# v0.1: from a pipe
sudo dmesg | oomwhy explain

# v0.2: read the live kernel log
oomwhy explain
oomwhy explain --since 1h
oomwhy explain --pid 4211 --verbose

# machine-readable, for scripts
oomwhy explain log.txt --json | jq '.findings[] | select(.role == "primary")'
```

Illustrative output (made up, to show the shape):

```
OOM event 2 of 2   2026-12-05 14:02:11 (approx)   victim: python3 (pid 4211)
Kind:     cgroup limit, not a system-wide shortage
Cgroup:   /user.slice/user-1000.slice/run-r3a1.scope
Limit:    256 MiB (memory.max), swap: none
At kill:  usage at limit; anon 231 MiB, shmem 19 MiB, file 3 MiB   [from kernel log]
Primary cause:
          The cgroup reached its limit with mostly anonymous memory.
Contributing:
          - No swap, so there was no escape route.
          - 19 MiB of tmpfs/shared memory also counted against the limit.
Hints:    Consider raising MemoryMax, or reducing the program's memory use.
Confidence: high (kernel log and cgroup counters agree)
```

---

### `oomwhy list`

**Synopsis**

```
oomwhy list [FILE] [--since <time>] [--source <kind>] [--format <fmt>] [--exit-zero]
```

**Extended description**

Shows every OOM event found in the log as a table, so you can see how many happened and pick one to inspect. It does not run rules or give explanations. It is the quick overview.

**Technical details**

- Flow: `cli`, `source`, `parse`, `render`. No providers and no rules.
- Columns: id, time (marked `~` when approximate), victim name and pid, kind (global or cgroup), cgroup path.
- Ids are numbered 1..N in log order (oldest first). They are valid only for the same log. A new log or a longer log can change them.
- Exit codes: 0 if at least one event was found, 1 if none, 3 if the source is unreadable, 4 if parsing was incomplete.

**Examples**

```
oomwhy list log.txt
oomwhy list --since 24h
oomwhy list log.txt --json
```

Illustrative output:

```
ID  TIME                 VICTIM          KIND    CGROUP
1   ~2026-12-04 09:13    java (812)      global  -
2   ~2026-12-05 14:02    python3 (4211)  cgroup  /user.slice/user-1000.slice/run-r3a1.scope
```

---

### `oomwhy check`

**Synopsis**

```
oomwhy check [--format <fmt>]
```

**Extended description**

Reports what this machine allows the tool to do. Run it first when `explain` fails or when you wonder why some information is missing. Each line is ok, warn, or fail, with a hint for anything that is not ok. It does not read the kernel log content and does not look for OOM events.

**Technical details**

- Flow: `cli` runs the probes (system checks) and `render` prints the result. No `source`, `parse`, or `rules`.
- Checks:
  - cgroup v2 is mounted and `memory` appears in `cgroup.controllers`
  - `kernel.dmesg_restrict` value
  - whether `journalctl -k` is readable
  - whether `/dev/kmsg` is readable
  - whether `memory.peak` exists (needs kernel 5.19 or newer)
  - which optional tools exist (`systemctl`, `docker`, `podman`)
- It never modifies anything.
- Exit codes: 0 if at least one log source is usable, 3 if none is.

**Examples**

```
oomwhy check
oomwhy check --json
```

Illustrative output:

```
cgroup v2             ok
memory controller     ok
kernel.dmesg_restrict warn   = 1: reading the kernel log needs sudo or the adm group
journalctl -k         fail   permission denied: add your user to the adm group
/dev/kmsg             fail   permission denied
memory.peak           ok
systemctl             ok
docker                warn   not found (container evidence will be skipped)
```

---

### `oomwhy show <id>`

**Synopsis**

```
oomwhy show <id> [FILE] [--source <kind>] [--format <fmt>] [--verbose]
```

**Extended description**

Prints the complete detail of one event: the trigger, the memory summary, the memcg stats from the log, the victim with its score, and the full task table from the kernel (every process with its memory use at the time). Use it after `list` when you want the raw facts behind an explanation, for example to see which other processes were large.

**Technical details**

- Flow: same as `explain` up to selecting the event, but the event is selected by id. Then `render` prints it. With `--verbose` the rules also run and the findings are appended.
- The id is the number from `oomwhy list` for the same log. Run both commands on the same file, or on the same source with no new events in between.
- The task table is sorted by resident memory (largest first) in text output. JSON keeps the original order.
- Exit codes: 0 shown, 2 if the id does not exist, 3 source unreadable, 4 incomplete parse.

**Examples**

```
oomwhy list log.txt
oomwhy show 2 log.txt
oomwhy show 2 log.txt --format markdown > event-2.md
```

---

### `oomwhy cgroup <path>`

**Synopsis**

```
oomwhy cgroup <path> [--format <fmt>]
```

**Extended description**

Inspects a cgroup that exists right now: its limits, current use, peak use, event counters, and a breakdown of what the memory consists of (anonymous, file cache, shared and tmpfs, kernel, page tables). It is useful to look at a running service before it is killed, or to learn how cgroup memory accounting works. It reads no logs.

**Technical details**

- Flow: `cli`, `cgroups`, `render`. No `source`, `parse`, providers, or rules.
- `<path>` is relative to the cgroup root (default `/sys/fs/cgroup`). Paths containing `..` are rejected.
- Files read: `memory.max`, `memory.high`, `memory.current`, `memory.peak`, `memory.events`, `memory.events.local`, `memory.stat`, `memory.swap.max`, `memory.oom.group`, and `memory.pressure`.
- `max` is shown as "unlimited". A missing file (older kernel) or a permission error shows as "n/a" for that field and does not fail the command.
- Counters are cumulative and `memory.events` is hierarchical (`memory.events.local` is not). The command prints values and ratios only. It does not say whether anything is a problem.
- Exit codes: 0 shown, 1 if the cgroup does not exist (printed as "gone"), 2 if the path is not a cgroup v2 directory or contains `..`.

**Examples**

```
oomwhy cgroup user.slice/user-1000.slice/run-r3a1.scope
oomwhy cgroup system.slice/myservice.service --json
```

Illustrative output:

```
Cgroup:   /user.slice/user-1000.slice/run-r3a1.scope
Limit:    256 MiB (memory.max)   high: unlimited   swap max: 0
Usage:    212.4 MiB (83% of limit)   peak: 240.1 MiB (94%)
Breakdown: anon 190.0 MiB, file 3.1 MiB, shmem 19.0 MiB, kernel 0.3 MiB
Events:   low 0, high 0, max 3, oom 1, oom_kill 1
```

---

### `oomwhy explain --list-rules`

**Synopsis**

```
oomwhy explain --list-rules [--format <fmt>]
```

**Extended description**

Prints every diagnosis rule with its id and a one-line description. It helps you understand what the tool can conclude, and it is a learning aid: each rule maps to a Linux memory concept. It reads no log.

**Technical details**

- Flow: `cli` asks the rules registry, `render` prints. No `source`, `parse`, or providers.
- Output per rule: id, kind (cause or contributing factor), one-line description, and the facts it needs.
- Exit code: 0.

**Examples**

```
oomwhy explain --list-rules
oomwhy explain --list-rules --json
```

---

### `oomwhy watch <cgroup>` (optional)

**Synopsis**

```
oomwhy watch <cgroup> [--state-dir <dir>]
```

**Extended description**

Runs until stopped and records memory snapshots whenever the cgroup's `oom_kill` or `max` counters change. Without it, a post-mortem has to rely on the kernel log and on cumulative counters, and a killed cgroup is usually gone. With recorded snapshots, a later `explain` can show the memory breakdown at the moment of the kill and report higher confidence. This is the only command that keeps running. All the others exit after printing.

**Technical details**

- Flow: `cli` starts the watcher. The watcher uses `inotify` on `memory.events`, falling back to polling if watching fails. On a change it reads `memory.stat`, `memory.current`, and `memory.peak` through `cgroups` and appends one JSON line to a file in the state directory.
- Later, `explain` finds these files through the watch provider and merges the snapshots (facts tagged `WatchSnapshot`). With two snapshots, counter rules can use deltas instead of totals.
- Default state directory: `$XDG_STATE_HOME/oomwhy` (usually `~/.local/state/oomwhy`).
- The command exits on Ctrl+C or when the cgroup disappears, after flushing the last snapshot.
- It only reads cgroup files and writes its own state files. It never changes limits or kills anything.
- Exit codes: 0 on a clean stop, 1 if the cgroup does not exist at start, 2 for a bad path.

**Examples**

```
# terminal 1: record snapshots for a service
oomwhy watch system.slice/myservice.service

# later, after a kill
oomwhy explain
```