use thiserror::Error;
use crate::source::source_main::SourceError;
use crate::cgroups::cgroups_main;


#[derive(Debug, Error)]
pub enum CliError {
    #[error("{0}")]
    Usage(String),  // exit 2
    #[error(transparent)]
    Source(#[from]SourceError),  // exit 3
    #[error("No events found")]
    NoEvents,                     // exit 1
    #[error("Parse is incomplete")]
    IncompleteParse,              // exit 4, output still printed
    #[error("{0}")]
    Cgroup(#[from]cgroups_main::CgroupError),
}

impl CliError {
    pub fn exit_code(&self) -> u8{
        match self {
            CliError::Usage(_) => 2,
            CliError::Source(_) => 3,
            CliError::NoEvents => 1,
            CliError::IncompleteParse => 4,
            CliError::Cgroup(_) => todo!("define"),
        }
    }

    pub fn hint(&self) -> Option<&str> {
        match self {
            CliError::Source(SourceError::PermissionDenied { hint, .. }) => Some(hint),
            _ => None,
        }
    }
}