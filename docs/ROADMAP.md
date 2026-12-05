# ROADMAP

Based on INIT.md. Simple steps first. Do them in order. Tick a box only when the "Done when" line is true.

Time budget: about 10 hours a week. Phases 0 to 6 are the MVP.

---

## Phase 0: Prepare (about 2 days)

- [ ] Check name availability on crates.io and GitHub; pick the final name
- [ ] Create the GitHub repo, add license and a short README stub
- [ ] Install the toolchain (`rustup`, `clippy`, `rustfmt`, `jq`, `just`, `stress-ng`, `build-essential`)
- [ ] Check log access: `sysctl kernel.dmesg_restrict`, `journalctl -k -n 5`, `dmesg | head`
- [ ] Check cgroup v2: `cat /sys/fs/cgroup/cgroup.controllers` (must contain `memory`)

**Done when:** all commands run, and you know whether you need sudo or the `adm` group for logs.

## Phase 1: Learn by hand, no code (about 1 week)

- [ ] Read the reading list from INIT.md, in order: memory basics, OOM killer, cgroup v2 memory, kernel logs
- [ ] Look at `/proc/meminfo`, `/proc/<pid>/status`, and a cgroup's `memory.stat` on your machine
- [ ] Start `docs/predictions.md`
- [ ] Run one safe scope and trigger a kill by hand: `systemd-run --user --scope -p MemoryMax=64M -p MemorySwapMax=0 bash`, then allocate memory inside it
- [ ] Write down what you predicted versus what the kernel logged

**Done when:** you can explain why a process was killed in a 64 MiB scope that held 100 MiB of tmpfs data.

## Phase 2: Learn the log format (about 3 days)

- [ ] Save one real OOM log from your machine
- [ ] Write `docs/oom-log-anatomy.md`: annotate it line by line (trigger, summary, task table, constraint, memcg block, killed line)
- [ ] Find 1 or 2 real OOM logs from other kernel versions (bug reports, forums); check licenses and remove personal data
- [ ] Start `docs/format-matrix.md` with the differences you notice

**Done when:** you can say what every line of one report means, and you have logs from at least 2 kernel versions.

## Phase 3: Project skeleton (about 2 days)

- [ ] `cargo new` with a library crate and a thin `main.rs`
- [ ] Create empty modules: `source`, `parse`, `cgroup`, `facts`, `providers`, `rules`, `render`, `cli`
- [ ] Add `justfile` with `test` and `live` targets
- [ ] Add GitHub Actions: fmt, clippy with `-D warnings`, test

**Done when:** CI is green on the empty skeleton.

## Phase 4: Fixtures (about 1 to 1.5 weeks)

- [ ] Write `memhog` in C++ (touches every page; options for pace, children, mmap versus `malloc`)
- [ ] Write a bash script that runs it in a scope and saves the log plus `memory.events` and `memory.stat` before and after
- [ ] Make the simple cases first: (1) anonymous over limit, (2) tmpfs over limit, (3) page cache only, (7) `kill -9` and timeout
- [ ] Then: (4) swap on and off, (5) `memory.oom.group=1`, (6) `memory.high` below `memory.max`, (8) failing `malloc`
- [ ] Then the tricky cases: (9) `oom_score_adj=-1000`, (10) child victim, (12) limit hit without a kill
- [ ] Case (11) `oom_kill_allocating_task` only in a throwaway VM
- [ ] Name fixtures with the kernel version; write predictions first, results after
- [ ] Add the real logs from Phase 2 as fixtures

**Done when:** you have at least 8 fixture sets, from 2 or more kernel versions, and you can say which lines mean what.

## Phase 5: Data model and file parser (about 1.5 to 2 weeks)

- [ ] Define `OomEvent`, `MemcgStats`, `CgroupSnapshot`, `TaskRow`, `Fact` (with `source`), `Finding` (with role), `Evidence`, `Timestamp`
- [ ] Make them serialize to JSON
- [ ] Add the file and stdin source
- [ ] Parse the simplest fixture first (anonymous cgroup OOM): group lines into one event
- [ ] Add the task table, then the memcg usage and stats block, then the killed-process line
- [ ] Handle global OOM, then group kill
- [ ] Unknown lines are kept as raw text; missing fields become `None`
- [ ] Golden test per fixture
- [ ] Add a `proptest` test: arbitrary input never panics
- [ ] Try the same parser with `regex` or `winnow` for one section and compare

**Done when:** every fixture parses into the expected events, and garbage input is handled without a panic.

## Phase 6: Rules, rendering, MVP CLI (about 2 weeks)

- [ ] Rules, simplest first: cgroup limit hit, global shortage, no swap, no evidence
- [ ] Then: shared memory dominates, not the page cache, victim versus biggest
- [ ] Then: group kill, throttled first, `memory.high` misconfigured, many small processes, exit 137 ambiguous, not every limit hit is a kill
- [ ] Synthesis step: one primary cause, the rest contributing
- [ ] Confidence levels (high, medium, low)
- [ ] Text renderer, then JSON (with a version field), then Markdown
- [ ] `insta` snapshots for every fixture and format
- [ ] CLI with `clap`: `explain`, `list`, `check`, with `--format`, `--verbose`, `--no-color`, `--exit-zero`, and the exit codes 0 to 4
- [ ] Mark approximate timestamps in the output
- [ ] Integration tests with `assert_cmd` against fixtures
- [ ] Document exit code 1 in the README

**Done when (MVP):** `oomwhy explain` and `oomwhy list` correctly explain cgroup and global OOMs from saved `dmesg` files, negative controls give "no evidence", and CI is green.

---

## Phase 7: Live sources (about 1 week)

- [ ] `journalctl -k -o json` source (realtime and monotonic timestamps)
- [ ] `/dev/kmsg` source (non-blocking, record format, continuation lines)
- [ ] Clear permission errors with a hint (exit code 3), tested with a fake unreadable source
- [ ] `--source journal|kmsg`, default: journal, then kmsg

**Done when:** all sources feed the same line stream.

## Phase 8: cgroup reader and `check` (about 1 week)

- [ ] Parse flat-keyed files and single-value files; `max` means unlimited
- [ ] Map the cgroup path from the log to a directory under `/sys/fs/cgroup`; treat "gone" as normal
- [ ] Handle missing files and permission errors without failing
- [ ] Make the live cgroup a `FactProvider`
- [ ] `oomwhy cgroup <path>`, `oomwhy show <id>`, `explain --list-rules`
- [ ] Make `check` report all environment findings

**Done when:** `oomwhy cgroup <path>` shows a live scope correctly, and `explain` merges live facts with log facts.

## Phase 9: Live integration script (about 2 days)

- [ ] Bash script: run `memhog` in a scope, wait for the kill, run `oomwhy explain --json`, check with `jq`
- [ ] Hook it to `just live`; keep it out of CI

**Done when:** the script passes for the anonymous-memory and tmpfs cases.

## Phase 10: Hardening and release 0.1 (about 1 week)

- [ ] Cap line lengths and event sizes
- [ ] Fuzz the parser with `cargo-fuzz`
- [ ] Finish `docs/format-matrix.md` and `docs/privacy.md`
- [ ] README with a demo and "how it works", changelog
- [ ] Static `musl` build, man page (`clap_mangen`), shell completions (`clap_complete`)
- [ ] Tag a release with prebuilt binaries

**Done when:** a stranger can install and run it on Ubuntu 24.04 in a minute.

---

## Optional phases (pick what interests you)

### O1: Extra evidence providers (about 1 week)
- [ ] systemd provider: `systemctl show -p Result,ExecMainStatus,MemoryMax,MemoryHigh,OOMPolicy <unit>`
- [ ] `--unit` filter
- [ ] systemd-oomd detection from the journal
- [ ] Docker/Podman provider: `inspect` for the OOM flag and cgroup

### O2: `watch` recorder (about 1 week)
- [ ] `inotify` on `memory.events`, snapshots to JSON Lines, polling fallback
- [ ] `explain` merges snapshots and reports higher confidence
- [ ] Delta-based counter rules

### O3: Extras
- [ ] `--redact`
- [ ] PSI (`memory.pressure`) signal
- [ ] Growth heuristic
- [ ] eBPF probe with `aya`
- [ ] Raspberry Pi and zram test
- [ ] HTML report

---

## Weekly rhythm

1. Write predictions before every experiment.
2. Finish one box at a time; commit after each.
3. If a phase takes twice as long (Phases 4 and 5 often do), move the date, not the scope.
