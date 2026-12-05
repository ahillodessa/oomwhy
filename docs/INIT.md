# oomwhy: OOM post-mortem explainer (learning edition)

**One sentence:** after a process, service, or container is killed for running out of memory, the tool reads the evidence the system leaves behind, says what happened and why, and suggests what to change.

It is read-only (it reads logs and cgroup files), so it is safe to build and run. Rust is the main language. C++ is used only for small test programs that cause out-of-memory kills on purpose, and bash glues the experiments together.

## 0) Design principles

1. **Post-mortem first.** The cgroup that was killed is usually gone (typical for `systemd-run --scope`). The kernel log is the primary evidence. Live cgroup files are a bonus when the cgroup still exists.
2. **Saved logs before live sources.** The tool works from a saved `dmesg` file first. Journal and `/dev/kmsg` are plug-in sources added later.
3. **Parsing and judgement are separate.** The parser produces events. Rules produce findings.
4. **Every claim has evidence.** A finding points to a log line or a file and key.
5. **Honest about uncertainty.** Derived timestamps are marked approximate. Cumulative counters are not treated as proof of a specific event.
6. **Hints, not commands.** Suggestions say "consider raising", never "set to".

## 1) Name

Check crates.io and GitHub **now**, before writing code. Renaming a crate later is annoying.

| Name | Meaning | Note |
|---|---|---|
| `oomwhy` | "why did the OOM happen" | Short and descriptive. Working name |
| `oom-coroner` | A cause-of-death report | Memorable |
| `killcause` | The cause of a kill | Clear, a bit generic |
| `oomsplain` | "OOM" plus "explain" | Playful |
| `whydied` | Why a process died | Broader than OOM, invites scope creep |

Fallback: pick the first available name from this list and record the decision in the changelog.

## 2) Scope

### Releases

**v0.1 (MVP): explains cgroup and global OOMs from a saved `dmesg` file.**

| Command | What it does |
|---|---|
| `oomwhy explain` | Explains the most recent OOM event (filter with `--since`, `--pid`, `--cgroup`) |
| `oomwhy list` | Lists OOM events found: id, time, victim, kind (global or cgroup), cgroup path |
| `oomwhy check` | Checks what this machine allows: cgroup v2, memory controller, readable log sources, relevant sysctls |

`--version` comes free from clap.

**v0.2: live sources and cgroup inspection**

- `--source journal|kmsg` (file and stdin exist from v0.1)
- `oomwhy cgroup <path>`: limits, current use, peak, event counters, memory breakdown
- `oomwhy show <id>`: full detail of one event, including the kernel task table
- `explain --list-rules` (rule ids, also a learning aid)

**v0.3 and later (optional)**

- systemd, Docker/Podman and systemd-oomd detection as extra evidence providers
- `oomwhy watch <cgroup>`: snapshots at the moment counters change
- `--redact`, PSI signals, HTML report

### Options

| Option | Meaning |
|---|---|
| `--source file\|stdin` (v0.1), `journal\|kmsg` (v0.2) | Where the kernel log comes from. Default after v0.2: try journal, then kmsg |
| `--format text\|json\|markdown` | Output format (`--json` as a shortcut) |
| `--verbose` | Shows which facts triggered which rule |
| `--no-color` | Plain output for pipes and files |
| `--exit-zero` | Return 0 even when no OOM event is found (for pipelines) |
| `--redact` (later) | Mask process names, cgroup paths and hostnames before sharing |

### Exit codes

| Code | Meaning |
|---|---|
| 0 | An OOM event was found and explained (or `--exit-zero` given) |
| 1 | No OOM event found (a normal outcome; document it, because pipelines treat 1 as failure) |
| 2 | Usage error |
| 3 | A source cannot be read (permissions); the message says what to change |
| 4 | Parse trouble that left the answer incomplete |

### Illustrative output (made up, to show the shape)

```
OOM event 2 of 2   2026-12-05 14:02:11 (approx)   victim: python3 (pid 4211)
Kind:     cgroup limit, not a system-wide shortage
Cgroup:   /user.slice/user-1000.slice/run-r3a1.scope
Limit:    256 MiB (memory.max), swap: none
At kill:  usage at limit; anon 231 MiB, shmem 19 MiB, file 3 MiB   [from kernel log]
Primary cause:
          The cgroup reached its limit with mostly anonymous memory
          (the program's own allocations). Page cache was not the cause.
Contributing:
          - No swap, so there was no escape route.
          - 19 MiB of tmpfs/shared memory also counted against the limit.
Hints:    Consider raising MemoryMax, or reducing the program's memory use.
Confidence: high (kernel log and cgroup counters agree)
```

### Core features

1. A tolerant parser for the kernel's OOM report (trigger line, memory summary, task table, constraint line, memcg usage and stats block, killed-process line).
2. A reader for cgroup v2 memory files (`memory.max`, `memory.high`, `memory.current`, `memory.peak`, `memory.events`, `memory.events.local`, `memory.stat`, `memory.swap.max`, `memory.oom.group`, `memory.pressure`).
3. A rule engine of small, testable rules that turn facts into findings, each with evidence and a confidence level, followed by a synthesis step.
4. Distinguishing a global OOM from a cgroup OOM, and a real OOM kill from similar things (plain `kill -9`, a timeout, a failed `malloc`, a systemd-oomd kill).
5. Memory breakdown: anonymous memory, file cache, shared memory and tmpfs, kernel memory, page tables, swap.
6. Victim analysis: why this process was chosen (score, `oom_score_adj`) and whether it was the biggest consumer.
7. Output as text, JSON and Markdown, with the evidence listed.
8. A fixture library of real kernel logs from several kernel versions, and tests built on it.
9. A format compatibility matrix document (see section 5).

Out of scope: preventing OOMs (earlyoom and systemd-oomd do that), Kubernetes, any network or upload feature.

## 3) Architecture

### Modules

`source` (where logs come from), `parse` (kernel log), `cgroup`, `facts`, `providers`, `rules`, `render`, `cli`. The library crate holds the logic. `main.rs` is thin.

### Data model

- `OomEvent`: time, kind (global or cgroup), trigger task, victim, cgroup paths, memory summary, task table.
- `MemcgStats`: usage, limit and the `anon`/`file`/`shmem`/... figures **parsed from the kernel log** at the moment of the kill.
- `CgroupSnapshot`: values **read live** from cgroup files. It may be absent. Keep it a separate type from `MemcgStats`.
- `TaskRow`: pid, uid, total_vm, rss, page tables, swap, `oom_score_adj`, name.
- `Fact`: a value plus a `source` field (`KernelLog`, `LiveCgroup`, `WatchSnapshot`, `Systemd`, `Container`, `ExitCode`). Add `source` from the start so `watch` later needs no refactor.
- `Evidence`: log line number, or file and key.
- `Finding`: id, text, role (`Primary` or `Contributing`), evidence references, confidence.
- `Timestamp`: a value plus a flag `exact` or `approximate` and the origin (journal realtime, kmsg converted from boot time, none).

### Evidence providers

Extra evidence (live cgroup, systemd, Docker/Podman, watch snapshots, systemd-oomd journal entries) sits behind a trait, for example `trait FactProvider { fn facts(&self, ctx: &Context) -> Result<Vec<Fact>>; }`. The core depends on the trait, never on systemd or Docker. Test with fake providers.

### Rule engine

- Rules are pure functions from facts to an optional finding. They are independent. They do not depend on each other's findings.
- A final **synthesis** step picks one `Primary` cause and marks the rest `Contributing`. Keep it a small, readable function.
- Confidence: high when the kernel log and cgroup counters agree, medium with one source, low with only an exit code.

| Rule | Idea |
|---|---|
| Cgroup limit hit | Event kind is cgroup and usage is near the limit |
| Global shortage | Event kind is global; show the largest tasks from the table |
| Shared memory dominates | `shmem` is large: tmpfs and shared memory count and cannot be reclaimed without swap |
| Not the page cache | Cache is reclaimable; say so when `file` is large but `anon` drives usage |
| No swap | `memory.swap.max` is 0 or no swap exists |
| Victim versus biggest | Explain the choice (score, `oom_score_adj`) when the victim was not the largest |
| Group kill | `memory.oom.group` made several processes die together |
| Throttled first | `memory.high` was reached before `memory.max` |
| `memory.high` misconfigured | `memory.high` equal to or above `memory.max` makes it meaningless |
| Many small processes | Page tables and kernel stacks are a large share |
| Exit 137 is ambiguous | Without a kernel line or counters, 137 alone is not proof |
| systemd-oomd kill | The journal shows oomd killed it and there is no kernel OOM report (provider-based) |
| Not every limit hit is a kill | `memory.events` `max` rose but `oom_kill` did not (needs deltas) |
| No evidence | Nothing found; list what was checked |

### What the counters can and cannot prove

- `memory.events` is **hierarchical**. `memory.events.local` counts only this cgroup.
- `max` counts times the limit was hit, not only kills. Reclaim often succeeds.
- Without `watch`, the tool sees **cumulative** values. A rule that compares counters should use deltas when two snapshots exist, and otherwise state that it only sees totals.
- Treat "the cgroup is gone" as the normal case. The kernel log's memcg block supplies usage and `anon`/`file`/`shmem` figures in that case.

### Timestamps

- Journal gives realtime and monotonic timestamps. Use realtime.
- `dmesg` and `/dev/kmsg` give seconds since boot. Converting to wall-clock is unreliable after suspend. Report the source's time, mark converted times as approximate, and print that mark in the output.

## 4) Testing strategy

| Where | What |
|---|---|
| CI (no root, no kernel access) | Unit tests, golden parser tests, `insta` snapshots, `assert_cmd` integration tests on fixtures, `proptest`, fake-source tests (including an unreadable source) |
| Local only | Live scripts that run `memhog` in a scope and check `oomwhy explain --json` with `jq` |

Provide `just` (or `make`) targets: `just test` (CI-safe) and `just live` (local only).

Property tests: render a synthetic OOM log from a struct, parse it back, compare (round trip). Another property: arbitrary input never panics.

## 5) Documentation deliverables

- `docs/oom-log-anatomy.md`: one real OOM report annotated line by line.
- `docs/format-matrix.md`: which log lines and fields exist in which kernel version (constraint line, `Memory cgroup out of memory` versus `Out of memory`, task table columns, memcg stat dump, group-kill line).
- `docs/privacy.md` (or a README section): kernel logs contain process names, cgroup paths and sometimes hostnames. Warn before pasting into tickets. `--redact` comes later.
- README with a short demo and a "how it works" section, a license, a changelog.

## 6) Learning plan

### Linux topics (be able to explain them)

| Topic | What to be able to explain |
|---|---|
| Linux memory basics | Virtual versus resident, anonymous versus file-backed, page cache, shared memory and tmpfs, swap, overcommit. Read `/proc/meminfo`, `/proc/<pid>/status`, `/proc/<pid>/smaps` |
| The OOM killer | Global versus cgroup OOM, the badness score, `oom_score_adj`, `vm.oom_kill_allocating_task`, `vm.panic_on_oom`, `memory.oom.group` |
| cgroup v2 memory | `memory.max` versus `memory.high` (killing versus throttling), `memory.events` versus `memory.events.local`, `memory.stat` keys, `memory.peak` (kernel 5.19+), pressure files |
| Kernel logs | `dmesg`, `/dev/kmsg` record format, `journalctl -k`, timestamps since boot, `kernel.dmesg_restrict` (Ubuntu sets it to 1) |
| systemd | `MemoryMax`, `MemoryHigh`, `OOMPolicy`, a unit's "oom-kill" result, what systemd-oomd does |
| Exit codes | Why 137 means SIGKILL, and why that alone does not prove an OOM |

Reading list (by name): the kernel's `cgroup-v2` and `sysctl/vm` documents, man pages `cgroups(7)`, `proc(5)`, `dmesg(1)`, `journalctl(1)`, `systemd.resource-control(5)`.

### Rust goals

- Parse with a hand-written line-based state machine, then try `regex`, and compare. Try `winnow` or `nom` for the task table.
- Start with zero-copy parsing (`&str`, lifetimes) for log lines, then decide whether owned event types are worth it.
- Error handling: `thiserror` in the library, `anyhow` (or `miette`) only in `main`.
- Traits and `Box<dyn Trait>` for evidence providers, with fakes in tests.
- Snapshot tests (`insta`), property tests (`proptest`), fuzzing (`cargo-fuzz`).
- `clap` derive, `serde`, `inotify` (later).

### Habit: learn by predicting

Before each experiment, write down what you expect the kernel to log and which counters will move. Run it. Compare. Keep the notes in `docs/predictions.md`.

## 7) Experiments (fixtures)

A tiny C++ program `memhog` allocates a requested amount and **touches every page** (`memset`), because untouched memory does not count. Options: pace, number of child processes, mmap versus `malloc`.

Bash scripts run it in scopes with different settings and save `journalctl -k` output into fixtures. Cases:

1. anonymous memory over the limit
2. a tmpfs file (`dd` into `/dev/shm` or a tmpfs mount) over the limit
3. page cache only (reading a big file; no OOM, a negative control)
4. swap disabled versus swap allowed
5. several processes, `memory.oom.group=1`
6. `memory.high` below `memory.max` (throttling before the kill)
7. a plain `kill -9` and a timeout (not OOM)
8. `malloc` failing because of overcommit settings (not an OOM kill)

Tricky cases:

9. A process with `oom_score_adj=-1000` in a cgroup that hits its limit (the kernel kills something else, or nothing)
10. A kill where the victim is a **child** of the process that triggered the OOM
11. `vm.oom_kill_allocating_task=1` (throwaway VM only)
12. A cgroup where the limit is hit but reclaim succeeds (`max` increments, no `oom_kill`)

For each run, save `memory.events` and `memory.stat` before and after.

Fixture rules:

- Collect fixtures from **at least 2 to 3 kernel versions**, not only your own. Real logs from bug reports, mailing list posts and distro forums are good sources (check licenses and strip personal data before committing).
- Name fixtures with the kernel version (`6.8.0-...`).
- Keep a note of the exact message lines you see. Formats differ between versions. These notes feed `docs/format-matrix.md`.

## 8) Safety

- Never exhaust the host's memory on your development machine. A global OOM can hang or kill your session. Cause only cgroup OOMs there.
- For global OOM logs, use a throwaway VM or Raspberry Pi, or synthesized fixtures.
- Safe place for cgroup OOMs: `systemd-run --user --scope -p MemoryMax=64M -p MemorySwapMax=0 bash`. Check that `memory` appears in the cgroup's `cgroup.controllers`. If not, delegate it with a systemd drop-in.
- Check log access first: `sysctl kernel.dmesg_restrict`, `journalctl -k -n 5`, `dmesg | head`.
- `/dev/kmsg`: reading does not consume messages for other readers, but it needs permissions and `dmesg_restrict` applies. Test this with a fake unreadable source.

## 9) Setup

- Ubuntu 24.04, `rustup` (stable), `clippy`, `rustfmt`, `jq`, `just`, `stress-ng`, `build-essential`, optionally `bpftrace`.
- Crates: `clap` (derive), `serde`, `serde_json`, `regex`, `thiserror`, `anyhow`, `time`, `inotify` (later). Dev-only: `insta`, `assert_cmd`, `tempfile`, `proptest`.
- CI: GitHub Actions on `ubuntu-24.04`: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`.

## 10) Timeline

About 80 to 100 hours at 10 hours a week. Fixture collection and the parser will probably take **about twice** their naive estimates because of kernel version differences. Treat everything after the MVP as truly optional and keep a buffer.

## 11) Done-when milestones

- **Setup:** you can explain, without notes, why the kernel killed a process in a 64 MiB scope that held 100 MiB of tmpfs data.
- **MVP:** `oomwhy explain` and `oomwhy list` correctly explain cgroup and global OOMs from saved `dmesg` files across at least 2 kernel versions, with the right exit codes.
- **v0.2:** the live integration script passes for the anonymous-memory and tmpfs cases.
- **Release:** a stranger can install and run it on Ubuntu 24.04 in a minute.

## 12) Stretch ideas

- `memory.pressure` (PSI) to flag "stalling before the kill"
- Growth heuristic from `watch` snapshots (a steady rise suggests a leak)
- Rule for "limit set below the workload's normal peak" once `watch` data exists
- eBPF probe on the kernel's OOM tracepoints (`aya`)
- Test on a Raspberry Pi with little RAM and zram
- HTML report

## 13) What you will have learned

- How Linux accounts for memory and how the OOM killer decides.
- How cgroup v2 memory control works in practice, including corner cases (tmpfs, swap, page cache, hierarchical counters).
- Reading kernel interfaces safely from Rust.
- Writing a tolerant parser and a rule engine, and testing them with golden files, snapshots, property tests and fuzzing.
- Designing with traits, and packaging and publishing a small Rust tool.
