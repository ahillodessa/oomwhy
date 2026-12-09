use std::path::PathBuf;
use std::fs;
use std::fs::File;
use std::io::{BufRead, BufReader};

use super::source_main::{LogSource, LogLine, SourceError};

const OOM_KILLER_MSG: &str = "invoked oom-killer";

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

impl LogSource for FileSource {
    fn lines(&mut self) -> Result<Vec<LogLine>, SourceError> {

        if fs::metadata(self.file.clone())?.len() <=0 {
            return Err(SourceError::InvalidFormat("File is empty".to_string()));
        }

        let file = File::open(&self.file)?;
        let reader = BufReader::new(file);
        let mut lines = reader.lines();

        let mut pos = 1;
        while let Some(line_res) = lines.next() {
            let line = line_res?;
            if line.contains(OOM_KILLER_MSG) {
                // Collect the next 30 lines directly from the remaining iterator
                println!("Found OOM line at position {}", pos)
            }
            pos += 1;
        }
        // self.dmesg_probe(&file_content);
        Ok(Vec::new())
    }
}
