# Domain: providers

## General description

Optional extra evidence about an OOM event, collected behind one trait. Examples: the live cgroup, a systemd unit, a Docker or Podman container, systemd-oomd journal entries, and recorded `watch` snapshots. Each provider can fail or be absent without breaking the rest. The core never depends on systemd or Docker, only on the trait.

## Technical details

**Location:** `src/providers/`

**Trait and types**

```rust
pub trait FactProvider {
    fn name(&self) -> &'static str;
    fn collect(&self, ctx: &ProviderContext) -> ProviderResult;
}

pub enum ProviderResult {
    Facts(Vec<Fact>),
    NotApplicable(String),   // e.g. no unit name known
    Unavailable(String),     // e.g. tool missing, denied, timed out
}
```

`ProviderContext` holds a reference to the `OomEvent` and the user's options (unit, container). A function `collect_all(&[Box<dyn FactProvider>], &ProviderContext) -> Collected` returns the merged facts plus a `checked` list ("systemd: unavailable (systemctl not found)"). That list feeds the "No evidence" finding and `--verbose`.

**Providers**

| Provider | Version | Source of facts |
|---|---|---|
| `CgroupProvider` | v0.2 | `cgroups` snapshot of the event's cgroup |
| `SystemdProvider` | optional | `systemctl show -p Result,ExecMainStatus,MemoryMax,MemoryHigh,OOMPolicy <unit>` |
| `ContainerProvider` | optional | `docker inspect` or `podman inspect`: OOM flag, cgroup |
| `OomdProvider` | optional | journal entries from systemd-oomd (a kill with no kernel OOM report) |
| `WatchProvider` | optional | JSON Lines snapshots recorded by `watch` |

**Rules for implementations**

- Never panic and never return a hard error. Convert failures into `Unavailable`.
- External commands: no shell, an argument array, `LC_ALL=C`, a timeout (a few seconds), and capped output. Go through a small `CommandRunner` trait so tests can fake it.
- Anything taken from the log (unit names, cgroup paths, container ids) is untrusted. Validate it before passing it to a command.
- Providers are independent. Order must not matter.

**Testing:** `FakeProvider` that returns canned results; tests for each `ProviderResult` branch; `CommandRunner` fakes for the systemd and container parsers.

**Depends on:** `facts`, `cgroups`. **Used by:** `cli`.

## Sequence diagram

```mermaid
sequenceDiagram
    participant C as cli
    participant PR as providers
    participant P as FactProvider (each)
    participant X as external (files or command)

    C->>PR: collect_all(providers, ctx)
    loop each provider
        PR->>P: collect(ctx)
        alt not applicable
            P-->>PR: NotApplicable(reason)
        else applicable
            P->>X: read files or run tool (timeout)
            alt fails, missing, denied or timeout
                X-->>P: error
                P-->>PR: Unavailable(reason)
            else ok
                X-->>P: output
                P-->>PR: Facts(...)
            end
        end
    end
    PR-->>C: merged facts + checked notes
```
