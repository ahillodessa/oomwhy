use std::path::PathBuf;
use std::fs;
use std::fs::File;
use std::io::{BufRead, BufReader};
use chrono::{DateTime, Local, NaiveDateTime, TimeZone};

use crate::facts::facts_main::{TimeOrigin, Timestamp};

use super::source_main::{LogSource, LogLine, SourceError};

const DMESG_T_TIMESTAMP_FORMAT: &str = "%a %b %e %H:%M:%S %Y";

pub struct FileSource {
    pub file: PathBuf,
}

enum LogLineType {
    Dmesg,
    DmesgT,
    DmesgTIso,
    DmesgR,
    // TODO: implement in v0.2
    JournalctlK,
    JournalctlKJson,
    Unknown,
}

fn line_probe(line: &str) -> LogLineType{
    let bytes = line.as_bytes();
    match bytes.first() {
        Some(b'<') => {
            if let Some((_, rest)) = line.split_once('>') {
                if rest.starts_with('[') && rest.contains(']') {
                    return LogLineType::DmesgR;
                }
            }
            LogLineType::Unknown
        }
        Some(b'[') => {
            if let Some((inside, _)) = line[1..].split_once(']') {
                let trimmed = inside.trim();
                if trimmed.parse::<f64>().is_ok() {
                    return LogLineType::Dmesg;
                } else if trimmed.len() >= 20 && trimmed.starts_with(|c: char| c.is_ascii_alphabetic()) {
                    return LogLineType::DmesgT;
                }
            }
            LogLineType::Unknown
        },
        Some(b'0'..=b'9') => {
            if bytes.get(4) == Some(&b'-') && bytes.get(10) == Some(&b'T') {
                return LogLineType::DmesgTIso;
            }
            LogLineType::Unknown
        }
        _ => LogLineType::Unknown
    }
}

fn translate_dmesg(line: &str, index: usize) -> LogLine {
    let mut log_line: LogLine = LogLine { index, text: "".to_string(), time: None };
    if let Some((timestamp, message)) = line
                                                        .split_once('[')
                                                        .and_then(|(_, after_open)| after_open.split_once(']')) {


        log_line.time = timestamp
                                .trim()
                                .parse::<f64>()
                                .ok()
                                .map(|secs| Timestamp{
                                    unix_seconds: None,
                                    since_boot: Some(secs),
                                    origin: TimeOrigin::ConvertedFromBoot,
                                });
        log_line.text = message.to_string();
        #[cfg(debug_assertions)]
        println!("{:?}", log_line);    
    }
    log_line
}

fn translate_dmesg_t(line: &str, index: usize) -> LogLine {
    let plain = || LogLine { index, text: line.to_string(), time: None };

    let Some(rest) = line.strip_prefix('[') else { return plain(); };
    let Some((stamp, message)) = rest.split_once(']') else { return plain(); };
    let Ok(naive) = NaiveDateTime::parse_from_str(stamp.trim(), DMESG_T_TIMESTAMP_FORMAT)
        else { return plain(); };

    // The log has no zone. This is an assumption; replace Local with the --assume-tz value.
    // FIX: possible need to add one more option to explain command: --assume-tz=Europe/Moscow, etc.
    let time = Local.from_local_datetime(&naive).earliest().map(|dt| Timestamp {
        unix_seconds: Some(dt.timestamp()),
        since_boot: None,
        origin: TimeOrigin::DmesgIso,
    });

    let log_line = LogLine { index, text: message.trim_start().to_string(), time };
    #[cfg(debug_assertions)]
    println!("{:?}", log_line);
    log_line
}

fn translate_dmesg_t_iso(line: &str, index: usize) -> LogLine {
    let plain = || LogLine { index, text: line.to_string(), time: None };

    let Some((stamp, message)) = line.split_once(' ') else { return plain(); };
    let Ok(dt) = DateTime::parse_from_str(
        &stamp.replacen(',', ".", 1),
        "%Y-%m-%dT%H:%M:%S%.f%z",
    ) else { return plain(); };

    let log_line = LogLine {
        index,
        text: message.trim_start().to_string(),
        time: Some(Timestamp {
            unix_seconds: Some(dt.timestamp()),
            since_boot: None,
            origin: TimeOrigin::DmesgIso,
        }),
    };
    #[cfg(debug_assertions)]
    println!("{:?}", log_line);
    log_line
}

impl LogSource for FileSource {

    fn lines(&mut self) -> Result<Vec<LogLine>, SourceError> {
        let mut result_lines = Vec::new();

        if fs::metadata(self.file.clone())?.len() <=0 {
            return Err(SourceError::InvalidFormat("File is empty".to_string()));
        }

        let file = File::open(&self.file)?;
        let reader = BufReader::new(file);
        let mut lines = reader.lines();

        let mut index = 1;
        while let Some(line_res) = lines.next() {
            let line = line_res?;
            println!("Line: {}", line);
            match line_probe(&line) {
                LogLineType::DmesgR | LogLineType::Dmesg => {
                    let translated_line = translate_dmesg(&line, index);
                    result_lines.push(translated_line);
                },
                LogLineType::DmesgT => {
                    let translated_line = translate_dmesg_t(&line, index);
                    result_lines.push(translated_line);
                }
                LogLineType::DmesgTIso => {
                    let translated_line = translate_dmesg_t_iso(&line, index);
                    result_lines.push(translated_line);
                }
                LogLineType::JournalctlK => {
                    // TODO:
                    // let translated_line = translate_journalctl_k(&line, index);
                    // result_lines.push(translated_line);
                }
                LogLineType::JournalctlKJson => {
                    // TODO:
                    // let translated_line = translate_journalctl_k_json(&line, index);
                    // result_lines.push(translated_line);
                }
                LogLineType::Unknown => {
                    // TODO:
                    // Handle unknown line types
                    result_lines.push(LogLine { index, text: line, time: None });
                }
            }
            // }
            index += 1;
        }
        // self.dmesg_probe(&file_content);
        Ok(result_lines)

    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Helper to create a unique temporary file for `FileSource` tests
    fn create_temp_log(name: &str, contents: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("oomwhy_{}_{}.log", name, nanos));
        let mut file = File::create(&path).expect("failed to create temp file");
        file.write_all(contents.as_bytes())
            .expect("failed to write temp file");
        path
    }

    // --- 1. `line_probe` tests ---

    #[test]
    fn probe_detects_supported_formats() {
        assert!(matches!(
            line_probe("<6>[    0.000000] ACPI: FACS 0x00000000FFFF0000 000040"),
            LogLineType::DmesgR
        ));
        assert!(matches!(
            line_probe("[14240.898770] NUMA: Faking a node at [mem 0x0000000040000000-0x000000013fffffff]"),
            LogLineType::Dmesg
        ));
        assert!(matches!(
            line_probe("[Tue Dec  8 12:26:56 2026] Linux version 6.8.0"),
            LogLineType::DmesgT
        ));
        assert!(matches!(
            line_probe("2026-12-08T12:26:56,327435+02:00 ACPI: FACS 0x00000000FFFF0000 000040"),
            LogLineType::DmesgTIso
        ));
    }

    #[test]
    fn probe_returns_unknown_for_unrecognized_or_blank_lines() {
        assert!(matches!(line_probe(""), LogLineType::Unknown));
        assert!(matches!(line_probe("   "), LogLineType::Unknown));
        assert!(matches!(line_probe("<6>no brackets here"), LogLineType::Unknown));
        assert!(matches!(line_probe("[short] not a float or date"), LogLineType::Unknown));
        assert!(matches!(line_probe("12345 not an iso date"), LogLineType::Unknown));
    }

    // --- 2. `translate_*` parser tests ---

    #[test]
    fn translates_dmesg_and_dmesg_r_lines() {
        let line = "<6>[14240.898770] Out of memory: Killed process 83447 (test-oom)";
        let parsed = translate_dmesg(line, 42);

        assert_eq!(parsed.index, 42);
        assert_eq!(
            parsed.text,
            " Out of memory: Killed process 83447 (test-oom)"
        );

        let ts = parsed.time.expect("expected timestamp");
        assert_eq!(ts.unix_seconds, None);
        assert_eq!(ts.since_boot, Some(14240.898770));
        assert!(matches!(ts.origin, TimeOrigin::ConvertedFromBoot));
    }

    #[test]
    fn translates_dmesg_t_line_with_single_digit_day() {
        let line = "[Tue Dec  8 12:26:56 2026] ACPI: FACS 0x00000000FFFF0000 000040";
        let parsed = translate_dmesg_t(line, 10);

        assert_eq!(parsed.index, 10);
        assert_eq!(parsed.text, "ACPI: FACS 0x00000000FFFF0000 000040");

        let expected_naive =
            NaiveDateTime::parse_from_str("Tue Dec  8 12:26:56 2026", DMESG_T_TIMESTAMP_FORMAT)
                .unwrap();
        let expected_unix = Local
            .from_local_datetime(&expected_naive)
            .earliest()
            .unwrap()
            .timestamp();

        let ts = parsed.time.expect("expected timestamp");
        assert_eq!(ts.unix_seconds, Some(expected_unix));
        assert_eq!(ts.since_boot, None);
    }

    #[test]
    fn translates_dmesg_iso_line_with_comma_and_dot() {
        let line_comma = "2026-12-08T12:26:56,327435+02:00 ACPI: FACS 0x00000000FFFF0000 000040";
        let line_dot = "2026-12-08T12:26:56.327435+02:00 ACPI: FACS 0x00000000FFFF0000 000040";

        let parsed_comma = translate_dmesg_t_iso(line_comma, 1);
        let parsed_dot = translate_dmesg_t_iso(line_dot, 2);

        assert_eq!(parsed_comma.text, "ACPI: FACS 0x00000000FFFF0000 000040");
        assert_eq!(
            parsed_comma.time.as_ref().unwrap().unix_seconds,
            Some(1796725616)
        );
        assert_eq!(
            parsed_dot.time.as_ref().unwrap().unix_seconds,
            Some(1796725616)
        );
    }

    #[test]
    fn translate_falls_back_gracefully_on_bad_timestamps() {
        let bad_t = "[Invalid Date] some kernel message";
        let parsed_t = translate_dmesg_t(bad_t, 7);
        assert_eq!(parsed_t.index, 7);
        assert_eq!(parsed_t.text, bad_t);
        assert!(parsed_t.time.is_none());

        let bad_iso = "9999-99-99T99:99:99,000+02:00 some kernel message";
        let parsed_iso = translate_dmesg_t_iso(bad_iso, 8);
        assert_eq!(parsed_iso.index, 8);
        assert_eq!(parsed_iso.text, bad_iso);
        assert!(parsed_iso.time.is_none());
    }

    // --- 3. `FileSource::lines` full-file normalization tests ---

    #[test]
    fn file_source_normalizes_all_lines_in_order() {
        let content = "\
[    0.000000] Linux version 6.8.0
[   12.345678] test-oom invoked oom-killer: gfp_mask=0xcc0(GFP_KERNEL), order=0
[   12.345900] Out of memory: Killed process 83447 (test-oom)
<3>[   99.111222] Memory cgroup out of memory: Killed process 9001 (worker)
";
        let path = create_temp_log("normalize_all_dmesg", content);
        let mut source = FileSource { file: path.clone() };

        let lines = source.lines().expect("should normalize all lines");
        let _ = fs::remove_file(&path);

        // Every line in the file must be returned with 1-based line numbers
        assert_eq!(lines.len(), 4);

        assert_eq!(lines[0].index, 1);
        assert_eq!(lines[0].time.as_ref().unwrap().since_boot, Some(0.0));

        assert_eq!(lines[1].index, 2);
        assert_eq!(lines[1].time.as_ref().unwrap().since_boot, Some(12.345678));

        assert_eq!(lines[2].index, 3);
        assert_eq!(lines[2].time.as_ref().unwrap().since_boot, Some(12.345900));

        assert_eq!(lines[3].index, 4);
        assert_eq!(lines[3].time.as_ref().unwrap().since_boot, Some(99.111222));
    }

    #[test]
    fn file_source_normalizes_iso_and_dmesg_t_files() {
        let iso_content = "\
2026-12-08T12:26:56,327435+02:00 ACPI: FACS 0x00000000FFFF0000 000040
2026-12-08T12:26:57,000000+02:00 Kernel command line: BOOT_IMAGE=/vmlinuz
";
        let iso_path = create_temp_log("normalize_iso", iso_content);
        let mut iso_source = FileSource { file: iso_path.clone() };
        let iso_lines = iso_source.lines().expect("should normalize ISO lines");
        let _ = fs::remove_file(&iso_path);

        assert_eq!(iso_lines.len(), 2);
        assert_eq!(iso_lines[0].index, 1);
        assert_eq!(iso_lines[0].text, "ACPI: FACS 0x00000000FFFF0000 000040");
        assert_eq!(iso_lines[0].time.as_ref().unwrap().unix_seconds, Some(1796725616));
        assert_eq!(iso_lines[1].index, 2);
        assert_eq!(iso_lines[1].time.as_ref().unwrap().unix_seconds, Some(1796725617));

        let human_content = "\
[Tue Dec  8 12:26:56 2026] ACPI: FACS 0x00000000FFFF0000 000040
[Tue Dec  8 12:26:57 2026] Kernel command line: BOOT_IMAGE=/vmlinuz
";
        let human_path = create_temp_log("normalize_dmesg_t", human_content);
        let mut human_source = FileSource { file: human_path.clone() };
        let human_lines = human_source.lines().expect("should normalize dmesg -T lines");
        let _ = fs::remove_file(&human_path);

        assert_eq!(human_lines.len(), 2);
        assert_eq!(human_lines[0].index, 1);
        assert_eq!(human_lines[0].text, "ACPI: FACS 0x00000000FFFF0000 000040");
        assert!(human_lines[0].time.as_ref().unwrap().unix_seconds.is_some());
    }

    #[test]
    fn file_source_preserves_unrecognized_lines_without_timestamp() {
        let content = "\
2026-12-08T12:26:56,327435+02:00 Call Trace:
 <TASK>
 dump_stack_lvl+0x48/0x70
";
        let path = create_temp_log("unrecognized_lines", content);
        let mut source = FileSource { file: path.clone() };

        let lines = source.lines().expect("should preserve unknown lines");
        let _ = fs::remove_file(&path);

        assert_eq!(lines.len(), 3);
        assert!(lines[0].time.is_some());

        assert_eq!(lines[1].index, 2);
        assert_eq!(lines[1].text, " <TASK>");
        assert!(lines[1].time.is_none());

        assert_eq!(lines[2].index, 3);
        assert_eq!(lines[2].text, " dump_stack_lvl+0x48/0x70");
        assert!(lines[2].time.is_none());
    }

    #[test]
    fn file_source_errors_on_empty_file() {
        let path = create_temp_log("empty", "");
        let mut source = FileSource { file: path.clone() };

        let res = source.lines();
        let _ = fs::remove_file(&path);

        assert!(matches!(res, Err(SourceError::InvalidFormat(_))));
    }

    #[test]
    fn file_source_errors_on_missing_file() {
        let mut source = FileSource {
            file: PathBuf::from("/tmp/oomwhy_definitely_does_not_exist_12345.log"),
        };

        assert!(source.lines().is_err());
    }
}

