# Domain: render

## General description

Turns reports, event lists, and environment checks into text, JSON, or Markdown strings. It is pure: no I/O, no environment lookups, no parsing, and no judgement. It returns a `String` and `cli` prints it.

## Technical details

**Location:** `src/render/`

**Main API**

```rust
pub enum Format { Text, Json, Markdown }
pub struct RenderOptions { color: bool, verbose: bool }

pub fn render_report(report: &Report, format: Format, opts: &RenderOptions) -> Result<String, RenderError>;
pub fn render_events(events: &[OomEvent], format: Format, opts: &RenderOptions) -> Result<String, RenderError>;
pub fn render_check(check: &CheckReport, format: Format, opts: &RenderOptions) -> Result<String, RenderError>;
```

**Formats**

- Text: sections (summary, evidence, primary cause, contributing factors, hints, confidence). Color only when `opts.color` is true. `--verbose` adds rule ids and the evidence lines behind each finding.
- JSON: `serde_json` over the `facts` types, with `schema_version`, stable key order, raw byte values, and never any ANSI codes.
- Markdown: for pasting into tickets. Evidence goes in fenced blocks.

**Conventions**

- Human formats show sizes in MiB (one decimal). JSON keeps bytes.
- Approximate timestamps always print with an "(approx)" mark.
- Confidence and evidence source (for example "from kernel log") are shown next to figures.
- No dependency on terminal width. Wrap at a fixed width or do not wrap.
- Redaction (later, `--redact`) happens **before** rendering, on the `Report`. Renderers stay unaware of it.
- Only serialization can fail. Everything else is infallible.

**Testing:** `insta` snapshots for every fixture and every format; a test that JSON output parses back; a test that no ANSI codes appear when color is off.

**Depends on:** `facts`. **Used by:** `cli`.

## Sequence diagram

```mermaid
sequenceDiagram
    participant C as cli
    participant RN as render
    participant F as facts (types)
    actor U as user

    C->>RN: render_report(report, format, options)
    alt json
        RN->>F: serialize types (serde, schema_version)
    else markdown
        RN->>RN: build sections, fenced evidence
    else text
        RN->>RN: build sections, apply color if enabled
    end
    RN-->>C: String
    C->>U: print to stdout
```
