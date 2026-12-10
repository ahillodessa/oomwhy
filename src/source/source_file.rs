use std::path::PathBuf;
use std::fs;
use std::fs::File;
use std::io::{BufRead, BufReader};
use chrono::{DateTime, Local, NaiveDateTime, TimeZone};

use crate::facts::facts_main::{TimeOrigin, Timestamp};

use super::source_main::{LogSource, LogLine, SourceError};

const OOM_KILLER_MSG: &str = "invoked oom-killer";
const DMESG_T_TIMESTAMP_FORMAT: &str = "%a %b %e %H:%M:%S %Y";

pub struct FileSource {
    pub file: PathBuf,
}

enum LogLineType {
    Dmesg,
    DmesgT,
    DmesgTIso,
    DmesgR,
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
        _ => todo!("implement next cases")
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
            // Search for OOM killer message in the line
            if line.contains(OOM_KILLER_MSG) {
                #[cfg(debug_assertions)]
                println!("Found OOM line at position {}", index);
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
                    _ => todo!("implement all other cases")
                }
            }
            index += 1;
        }
        // self.dmesg_probe(&file_content);
        Ok(result_lines)

    }
}
