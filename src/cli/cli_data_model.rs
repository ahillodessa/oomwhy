use clap::{Args, Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(version, about)]
pub struct OOMWhyCli {
    #[command(subcommand)]
    pub command: OOMWhyCliCommands,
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
    pub file_name: Option<PathBuf> ,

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