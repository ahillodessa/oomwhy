use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

use crate::source::source_main;
use crate::cgroups::cgroups_main;
use crate::render::render_main;

#[derive(Parser, Debug)]
#[command(version, about)]
pub struct OOMWhyCli {
    #[command(subcommand)]
    pub command: OOMWhyCliCommands,
    #[arg(long, global = true)]
    pub format: Option<render_main::Format>,
    #[arg(long, global = true)]
    pub json: bool,
    #[arg(long, global = true)]
    pub verbose: bool,
    #[arg(long, global = true)]
    pub no_color: bool,
    #[arg(long, global = true)]
    pub exit_zero: bool,
}

#[derive(Subcommand, Debug)]
pub enum OOMWhyCliCommands {
    /// Explains why an OOM kill happened (latest event by default)
    Explain(ExplainArgs),
    /// Lists all OOM events found in the kernel log
    List,
    /// Checks what this machine allows (log access, cgroup v2, sysctls)
    Check,
}

#[derive(Args, Debug)]
pub struct ExplainArgs {
    /// Where the kernel log comes from.
    #[arg(short, long, value_enum, default_value_t = SourceKind::File)]
    pub source: SourceKind,

    /// Path to the log file (required when --source is 'file')
    #[arg(
            required_if_eq("source", "file"),
            required_unless_present("source")
        )
    ]
    pub file: Option<PathBuf> ,

}

#[derive(ValueEnum, Copy, Clone, Debug, PartialEq, Eq)]
pub enum SourceKind {
    /// Automatically detect the best available log source
    Auto,
    /// Read logs from a specific file path
    File,
    /// Read logs from standard input (stdin)
    StdIn,
    /// Read kernel ring buffer logs via journalctl -k
    JournalK,
    /// Read directly from /dev/kmsg
    KMsg,
}
