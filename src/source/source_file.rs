use std::path::PathBuf;
use std::fs;
use std::fs::File;
use std::io::{BufRead, BufReader};

use super::source_main::{LogSource, LogLine, SourceError};

const OOM_KILLER_MSG: &str = "invoked oom-killer";
const OOM_LINES_AMOUNT: usize = 30;

pub struct FileSource {
    pub file: PathBuf,
}

impl FileSource {
    fn get_oom(&self) {

    }
    fn dmesg_probe(&self, file_content: &String) -> bool {
        
        for (line_num, line) in file_content.lines().enumerate() {

        }
        false
    }
}

fn translate_line(line: &str, index: usize) -> LogLine {
    let mut log_line: LogLine = LogLine { index, text: "".to_string(), time: None };
    let (timestamp, message) = if let Some(after_open) = line.strip_prefix('[') {
        if let Some((ts_str, after_close)) = after_open.split_once(']') {
            let timestamp = ts_str.trim().parse::<f64>().ok();
            (timestamp, after_close.trim_start())
        } else {
            (None, line)
        }
    } else {
        (None, line)
    };
    log_line.text = message.to_string();
    println!("{:?}, timestamp: {:?}", log_line, timestamp);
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
            if line.contains(OOM_KILLER_MSG) {
                // Collect the next 30 lines directly from the remaining iterator
                println!("Found OOM line at position {}", index);
                let translated_line = translate_line(&line, index);
                result_lines.push(translated_line);
            }
            index += 1;
        }
        // self.dmesg_probe(&file_content);
        Ok(result_lines)

    }
}
