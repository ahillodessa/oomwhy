# Domain: cgroups

## General description

Reads cgroup v2 memory files from the live system and returns a snapshot of one cgroup. It is read-only. The cgroup that was killed is usually already gone, so "the cgroup no longer exists" is a normal result, not an error. The snapshot is optional extra evidence. The kernel log remains the primary evidence.

## Technical details

**Location:** `src/cgroups/`

**Main API**

- `CgroupFs::new(root)`: the root is injectable (default `/sys/fs/cgroup`), so tests use a temp directory instead of a real cgroup.
- `CgroupFs::snapshot(path) -> Result<CgroupSnapshot, CgroupError>`.
- `CgroupError::{Gone, NotCgroup2, Denied}`.
- `CgroupSnapshot` type lives in `facts`.

**Files read**

`memory.max`, `memory.high`, `memory.current`, `memory.peak` (kernel 5.19+), `memory.events`, `memory.events.local`, `memory.stat`, `memory.swap.max`, `memory.oom.group`, `memory.pressure` (optional).

**Parsing**

- Single-value files: a number, or `max` which means unlimited.
- Flat-keyed files (`memory.events`, `memory.stat`): `key value` per line.
- Each field is `Option<T>` plus a read status (`Ok`, `Missing`, `Denied`). A missing file (older kernel) or a permission error never fails the whole snapshot.

**Path safety:** the cgroup path comes from log text, so treat it as untrusted. Join it under the root, reject `..` components, and check the resolved path stays inside the root.

**Counter semantics to document in code**

- `memory.events` is hierarchical. `memory.events.local` counts only this cgroup.
- `max` counts times the limit was hit, not only kills.
- All counters are cumulative. This domain reports values and ratios only (usage against limit, peak against limit, anonymous against file against shared). It never says whether something is a problem. That is for `rules`.

**Races:** the cgroup can vanish between two reads. Treat `ENOENT` mid-read as a partial snapshot, not a crash.

**Testing:** fake cgroup trees built with `tempfile`; missing files; `max` values; path traversal attempts.

**Depends on:** `facts`. **Used by:** `cli` (the `cgroup` command), `providers` (the cgroup provider).

## Sequence diagram (`oomwhy cgroup <path>`)

```mermaid
sequenceDiagram
    participant C as cli
    participant G as cgroups
    participant FS as /sys/fs/cgroup

    C->>G: snapshot(path)
    G->>G: resolve path under root (reject ..)
    G->>FS: stat directory
    alt directory missing
        FS-->>G: ENOENT
        G-->>C: Err(Gone)
    else exists
        loop each memory.* file
            G->>FS: read file
            alt missing or denied
                FS-->>G: error
                G->>G: field = None, record status
            else readable
                FS-->>G: text
                G->>G: parse (max = unlimited, or key/value)
            end
        end
        G-->>C: CgroupSnapshot
    end
```
