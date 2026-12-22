use std::path::PathBuf;
use thiserror::Error;

use crate::facts::data_model;

#[derive(Default, Debug)]
pub struct CgroupFs {
    root: PathBuf,
} // default /sys/fs/cgroup, injectable in tests

impl CgroupFs {
    pub fn new(root: PathBuf) -> Self {
        Self::default()
    }
    pub fn snapshot(&self, path: &str) -> Result<data_model::CgroupSnapshot, CgroupError> {
        Err(CgroupError::Denied)
    }
    pub fn check_support(&self) -> Vec<data_model::CheckItem> {
        let ret_fact = Vec::new();
        ret_fact
    } // v2 mounted, memory controller, memory.peak
}

#[derive(Debug, Error)]
pub enum CgroupError {
    #[error("todo: define")]
    Gone, // directory does not exist
    #[error("todo: define")]
    NotCgroup2,
    #[error("todo: define")]
    Denied,
    #[error("todo: define")]
    InvalidPath, // contains `..` or escapes the root
}
