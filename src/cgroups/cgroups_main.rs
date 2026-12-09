use std::path::PathBuf;
use crate::facts::facts_main;

#[derive(Default, Debug)]
pub struct CgroupFs { root: PathBuf }        // default /sys/fs/cgroup, injectable in tests

impl CgroupFs {
    pub fn new(root: PathBuf) -> Self {
        Self::default()
    }
    pub fn snapshot(&self, path: &str) -> Result<facts_main::CgroupSnapshot, CgroupError> {
        Err(CgroupError::Denied)
    }
    pub fn check_support(&self) -> Vec<facts_main::CheckItem> {
        let ret_fact = Vec::new();
        ret_fact
    }   // v2 mounted, memory controller, memory.peak
}

pub enum CgroupError {
    Gone,               // directory does not exist
    NotCgroup2,
    Denied,
    InvalidPath,        // contains `..` or escapes the root
}