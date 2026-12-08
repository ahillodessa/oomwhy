# Domain: source

## General description

Provides raw kernel log lines from wherever they live and hides the differences between those places. It is the only domain that touches log inputs. It does not understand OOM reports; it only delivers clean lines with timestamps attached.

The log it reads is the kernel log (where the OOM killer writes its report), not general system logs.

| Source | Version |
|---|---|
| file (saved `dmesg` output) | v0.1 |
| stdin (`dmesg \| oomwhy ...`) | v0.1 |
| journal (`journalctl -k -o json`) | v0.2 |
| kmsg (`/dev/kmsg`) | v0.2 |

## Technical details

**Location:** `src/source/`

**Main types**

- `LogLine { text, index, timestamp: Option<Timestamp> }`. `text` has any `[ 123.456]` prefix already removed. `Timestamp` is defined in `facts`, so `source` may import that one type, or define its own small raw-timestamp enum that `cli` converts. Pick one and keep it consistent.
- `trait LogSource { fn lines(&mut self) -> Result<Box<dyn Iterator<Item = Result<LogLine, SourceError>>>, SourceError>; }`
- Implementations: `FileSource`, `StdinSource`, `JournalSource`, `KmsgSource`.
- `SourceError`: `NotFound`, `PermissionDenied { hint }`, `Io`, `InvalidFormat`.

**Per-source notes**

- file and stdin: accept plain `dmesg` (`[ 123.456] msg`) and `dmesg --time-format iso`. Record which timestamp style was detected.
- journal: run `journalctl -k -o json --no-pager` as a subprocess (no shell). Use the wall-clock field for the exact time and keep the monotonic field as a fallback.
- kmsg: open `/dev/kmsg` non-blocking. Record format is `priority,sequence,timestamp_us,flags;message`. Continuation lines start with a space and carry key=value data. Monotonic time must be converted using the boot time, which is approximate (drift after suspend).

**Timestamps:** realtime from the journal is exact. Anything converted from time since boot is marked approximate. The mark travels with the value.

**Limits:** cap line length (for example 64 KiB, truncate and flag) and the total number of lines, so a huge input cannot exhaust memory.

**Default selection (v0.2):** try journal, then `/dev/kmsg`. If both are denied, return `PermissionDenied` with a hint ("run with sudo, add your user to the `adm` group, or use `--source file`").

**Testing:** fixture files; a fake source for the permission-denied path; unit tests for each timestamp format.

**Depends on:** nothing (or `facts` for `Timestamp`). **Used by:** `cli`, and `parse` for the `LogLine` type only.

## Sequence diagram (`--source auto`)

```mermaid
sequenceDiagram
    participant C as cli
    participant S as source
    participant J as journalctl
    participant K as /dev/kmsg

    C->>S: open(Auto)
    S->>J: spawn journalctl -k -o json
    alt journalctl fails or is denied
        J-->>S: error or non-zero exit
        S->>K: open O_NONBLOCK
        alt permission denied
            K-->>S: EACCES
            S-->>C: Error::PermissionDenied(hint)
        else readable
            K-->>S: records
        end
    else ok
        J-->>S: JSON lines
    end
    S->>S: normalize (strip prefix, attach timestamp, cap length)
    S-->>C: iterator of LogLine
```
