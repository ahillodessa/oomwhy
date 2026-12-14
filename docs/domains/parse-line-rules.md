# Parse mapping: log lines to OomEvent fields

Reference for the `parse` domain. It maps every field of the output table to a line of the OOM report, with the match rule and the extraction rule. Source: a real `dmesg` from Ubuntu with kernel `7.0.0-48-generic` (arm64), containing two complete cgroup OOM events.

## 1) How to read line positions

The file has about 1,000 lines, so absolute line numbers would be fragile. Each event is a fixed block of 105 lines, with offsets 0 to 104 counted from the trigger line (offset 0). Both events in this file have the same layout. The absolute line is the trigger's line plus the offset.

```
grep -n 'invoked oom-killer' log.log      # 1-based; `source` indexes are 0-based, so subtract 1
T=$(grep -n 'invoked oom-killer' log.log | head -1 | cut -d: -f1)
sed -n "${T},$((T+104))p" log.log         # print event 1
```

**Use offsets only in docs and tests.** In code, always match on the line markers, because other kernels shift the offsets (a different number of stack frames or stats keys).

"Text" below means the line after `source` removed the `[timestamp]` prefix.

## 2) The two events

| | Event 1 | Event 2 |
|---|---|---|
| Uptime at trigger | 14240.898 s | 15606.170 s |
| Approx. wall clock (UTC, 2026-12-08) | ~13:51:27 | ~14:14:12 |
| Cgroup scope | `run-p83447-i86203.scope` | `run-p88133-i88550.scope` |
| Limit / usage | 1024 kB / 1024 kB | 16384 kB / 16384 kB |
| Victim | `test-oom` (83447) | `test-oom` (88133) |
| Kind | `CONSTRAINT_MEMCG` | `CONSTRAINT_MEMCG` |

## 3) Output table: fields, offsets, parse rules

| # | Output field | Event 1 | Event 2 | Offset | Match rule | Extraction rule | Unit |
|---|---|---|---|---|---|---|---|
| 1 | event start, `first_line` | trigger index | trigger index | 0 | text contains ` invoked oom-killer:` | `first_line = line.index`. Start a new event, closing any open one as incomplete | none |
| 2 | trigger name | `test-oom` | `test-oom` | 0 | same line | text before ` invoked oom-killer:`, trimmed | none |
| 3 | trigger pid | 83447 | 88133 | 1 | open event, trigger pid still unset, text starts with `CPU:` and contains ` PID: ` | digits after `PID: ` up to the next space | none |
| 4 | usage | 1024 | 16384 | 25 | text starts with `memory: usage ` | regex `^memory: usage (\d+)kB, limit (\d+)kB, failcnt (\d+)$`, group 1 | kB = KiB, as is |
| 5 | limit | 1024 | 16384 | 25 | same line | group 2 | KiB |
| 6 | failcnt | 18 | 18 | 25 | same line | group 3 | count |
| 7 | swap usage / limit | 0 / 0 | 0 / 0 | 26 | text starts with `swap: usage ` | same regex shape as `memory:`, with the `swap:` prefix | KiB |
| 8 | stats cgroup path | `.../run-p83447-i86203.scope` | `.../run-p88133-i88550.scope` | 27 | text matches `^Memory cgroup stats for (.+):$` | group 1. Set `in_stats = true` | none |
| 9 | `anon` | 962560 | 16670720 | 28 | `in_stats` and the line has exactly two whitespace-separated tokens | key = first token, value = second token parsed as `u64`. Look up by **exact** key | **bytes** |
| 10 | `file` | 0 | 0 | 29 | same | same | bytes |
| 11 | `kernel` | 86016 | 106496 | 30 | same | same | bytes |
| 12 | `shmem` | 0 | 0 | 37 | same | same | bytes |
| 13 | other stats (keys at offsets 28 to 98, 71 in total) | map | map | 28 to 98 | same | store all in a `BTreeMap<String, u64>` | bytes |
| 14 | end of stats | none | none | 99 | `in_stats` and the line has more than two tokens (`Memory cgroup min protection 0kB -- low protection 0kB`) | set `in_stats = false` and keep the line as raw. Do not store it as a stat | none |
| 15 | task table start, unit | pages | pages | 100 | text starts with `Tasks state` | set `in_table = true`, `header_seen = false`. Unit is in the parentheses: `memory values in pages` | none |
| 16 | task table columns | see section 4 | see section 4 | 101 | `in_table`, `!header_seen`, text starts with `[  pid  ]` | `header_seen = true`. Column names: `pid` plus `split_whitespace` of the rest | none |
| 17 | task row: pid | 83447 | 88133 | 102 | `in_table`, `header_seen`, text matches `^\[\s*(\d+)\]` | group 1 | none |
| 18 | task row: total_vm | 1866 | 5761 | 102 | same line | token after the `]`, selected by the header column `total_vm` | pages |
| 19 | task row: rss | 918 | 4785 | 102 | same | column `rss` | pages |
| 20 | task row: rss_anon / rss_file / rss_shmem | 235 / 683 / 0 | 4070 / 715 / 0 | 102 | same | columns by name | pages |
| 21 | task row: pgtables_bytes | 57344 | 90112 | 102 | same | column by name | bytes |
| 22 | task row: oom_score_adj | 200 | 200 | 102 | same | column by name | none |
| 23 | task row: name | `test-oom` | `test-oom` | 102 | same | the last column: **everything remaining** on the line (names can have spaces) | none |
| 24 | end of table | none | none | 103 | `in_table` and the row regex fails | set `in_table = false`, then **classify the same line again** | none |
| 25 | kind | Cgroup | Cgroup | 103 | text starts with `oom-kill:` | strip the prefix, split on `,`, then each piece with `split_once('=')`. `constraint=CONSTRAINT_MEMCG` gives Cgroup. Pieces with no `=` are ignored | none |
| 26 | cgroup path (`oom_memcg`) | `.../run-p83447-i86203.scope` | `.../run-p88133-i88550.scope` | 103 | same line | the value for key `oom_memcg` | none |
| 27 | victim cgroup (`task_memcg`) | same as above | same as above | 103 | same | the value for key `task_memcg` | none |
| 28 | victim name / pid / uid | `test-oom` / 83447 / 1000 | `test-oom` / 88133 / 1000 | 103 | same | keys `task`, `pid`, `uid` | none |
| 29 | victim (kill line): pid | 83447 | 88133 | 104 | text contains `Killed process ` | digits after the marker, up to the next space | none |
| 30 | victim (kill line): name | `test-oom` | `test-oom` | 104 | same | text between the first `(` and the next `)` after the pid | none |
| 31 | victim: total-vm | 7464 | 23044 | 104 | same | the rest after `)`: split on `,` and whitespace, `split_once(':')`, key `total-vm`, strip the `kB` suffix | KiB |
| 32 | victim: anon-rss | 940 | 16280 | 104 | same | key `anon-rss` | KiB |
| 33 | victim: file-rss | 2732 | 2860 | 104 | same | key `file-rss` | KiB |
| 34 | victim: shmem-rss | 0 | 0 | 104 | same | key `shmem-rss` | KiB |
| 35 | victim: pgtables | 56 | 88 | 104 | same | key `pgtables`, strip `kB` | KiB |
| 36 | victim: oom_score_adj | 200 | 200 | 104 | same | key `oom_score_adj` | none |
| 37 | event end | `last_line` | `last_line` | 104 | same | push the event and set `current = None`. Kind fallback: if no `oom-kill:` line was seen, a text starting with `Memory cgroup out of memory` means Cgroup, otherwise Global | none |
| 38 | warnings | none | none | whole event | both pids agree (items 28 and 29: 83447 and 88133) | a mismatch or a missing kill line adds a warning | none |

Offsets 2 to 24 (`Hardware name`, `Call trace:`, and 21 stack frames) match no classifier and go to `raw_lines`. Those frames are named `oom_kill_process`, `out_of_memory`, and `mem_cgroup_out_of_memory`, so match only the **full markers** from rules 1, 25, and 29.

## 4) Column mapping for the task row (rule 16)

Header tokens (`[  pid  ]` is the first column, `pid`): `uid`, `tgid`, `total_vm`, `rss`, `rss_anon`, `rss_file`, `rss_shmem`, `pgtables_bytes`, `swapents`, `oom_score_adj`, `name`.

Event 1 row tokens after the `]`: `1000 83447 1866 918 235 683 0 57344 0 200 test-oom`. Zip them by position **using the header names**. Don't hard-code the positions, because older kernels have fewer columns.

## 5) Order in which to try the classifiers on each line

1. Trigger (rule 1). It can start a new event at any time.
2. If no event is open, ignore the line.
3. If `in_table`, try the header and the row. If the row regex fails, leave the table (rule 24) and continue with the same line.
4. If `in_stats`, try a stat line (two tokens). If that fails, leave the stats block (rule 14) and continue.
5. `oom-kill:` line (25 to 28).
6. `Killed process` line (29 to 37), which ends the event.
7. `memory:` and `swap:` lines (4 to 7).
8. `Memory cgroup stats for` (8) and `Tasks state` (15).
9. `CPU:` line (3).
10. Everything else goes to `raw_lines`.

## 6) Checks to turn into assertions

- Event 1: `anon + kernel = 962560 + 86016 = 1048576` bytes, which is `usage` 1024 KiB × 1024. Event 2: `16670720 + 106496 = 16777216` = 16384 KiB × 1024.
- Event 1: `total-vm` 7464 KiB equals `total_vm` 1866 pages × 4 KiB. Event 2: 5761 × 4 = 23044. This is how to derive the page size instead of assuming it.
- Item 21 against 35: 57344 / 1024 = 56 and 90112 / 1024 = 88.

## 7) Expected parse output (golden test)

| Field | Event 1 | Event 2 |
|---|---|---|
| kind | cgroup | cgroup |
| trigger | `test-oom`, pid 83447 | `test-oom`, pid 88133 |
| usage / limit (KiB) | 1024 / 1024 | 16384 / 16384 |
| failcnt | 18 | 18 |
| swap usage / limit (KiB) | 0 / 0 | 0 / 0 |
| stats `anon` / `kernel` / `file` / `shmem` (bytes) | 962560 / 86016 / 0 / 0 | 16670720 / 106496 / 0 / 0 |
| task table rows | 1 | 1 |
| victim sizes: total-vm / anon-rss / file-rss (kB) | 7464 / 940 / 2732 | 23044 / 16280 / 2860 |
| victim `oom_score_adj` | 200 | 200 |
| warnings | none | none |

## 8) Traps in this file worth turning into tests

- `systemd-oomd` start and stop lines contain "Out-Of-Memory (OOM) Killer" and must not create events.
- Call-trace frames are named `oom_kill_process`, `out_of_memory`, and `mem_cgroup_out_of_memory`. Match only the full markers: ` invoked oom-killer:`, `oom-kill:constraint=`, and `Killed process `.
- Nine `audit: type=1107` records have a continuation line with no `[time]` prefix (it starts with spaces and contains `exe="/usr/bin/dbus-daemon" ...`). `source` must pass it through unchanged with `time: None`.
- Two systemd lines contain a UTF-8 arrow (`→`). Decode bytes lossily so one bad byte doesn't fail the whole file.
- Timestamp padding varies (`[    0.000000]` against `[97360.326178]`), so trim inside the brackets.
- After the prefix is removed, task rows start with `[` again (`[  83447]`). Strip the prefix only once.
- The boot line `Memory: 1765796K/4194304K available` looks similar to `memory: usage ...` but has a capital M and a different shape.
- Similar stat keys exist (`anon_thp`, `active_anon`, `file_mapped`, `kernel_stack`), so a `contains` check would return wrong values. Look up by exact key.

## 9) Notes and limits

- **No `Mem-Info:` block in a cgroup OOM.** This kernel doesn't print it for cgroup events, so `summary` stays `None` here. Expect it only for global OOMs.
- **Stats block as a map.** There are 71 keys and some depend on the kernel version, so store them in a `BTreeMap<String, u64>` and look up by exact key.
- **Page size.** Derive it from `total-vm` (kB) divided by `total_vm` (pages): 7464 / 1866 = 4, and 23044 / 5761 = 4. Don't assume 4 KiB.
- **Swap rule.** The `swap:` line gives the cgroup's swap limit, which is 0 here even though the machine has swap (`Adding 3985404k swap on /swap.img` at boot). The "No swap" rule must read the cgroup's limit, not the machine-wide swap.
- **Wall-clock time.** The line `rtc-efi ...: setting system clock to 2026-12-08T09:54:06 UTC (1796723646)` near the start, plus the uptime of the event, gives an approximate wall-clock time. It exists only if the RTC driver logged it and the ring buffer hasn't wrapped, so treat it as an optional approximation for after v0.1.
- **The trigger line** also has `gfp_mask=0xcc0(GFP_KERNEL)`, `order=0`, and `oom_score_adj=200`. They are the trigger's values, not the victim's (the victim's value is rule 36). Parse them only if you need them.

## 10) Not covered by this file

These are from memory and unverified. Get fixtures from a throwaway VM and a second kernel before relying on them:

- the global OOM layout (`Mem-Info:`, a large task table, and a `global_oom` token in the `oom-kill:` line without an `=`)
- the group-kill line
- `oom_reaper` messages after a kill
- the older `Out of memory: Killed process` wording