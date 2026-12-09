use super::cli_data_model::{OOMWhyCli, OOMWhyCliCommands, SourceKind};
use clap::Parser;
use crate::source::source_main;

pub fn parse() {
    let args = OOMWhyCli::parse();
    println!("{:#?}", args);

    match args.command {
        OOMWhyCliCommands::Explain(explain_args ) => {
            match(explain_args.source, explain_args.file_name) {
                (SourceKind::File, Some(path)) => {
                    println!("Reading from file {:?}", path);
                    source_main::open(&source_main::SourceKind::File(path)); 
                },
                (SourceKind::Auto, _) => println!("Auto-detecting OOM source..."),
                (SourceKind::StdIn, _) => println!("Reading from stdin..."),
                (SourceKind::JournalK, _) => println!("Reading from journalctl -k..."),
                (SourceKind::KMsg, _) => println!("Reading from /dev/kmsg..."),
                (SourceKind::File, None) => unreachable!("clap enforces required_if_eq"),
            }
        },
        OOMWhyCliCommands::List => println!("List of all OOM events found"),
        OOMWhyCliCommands::Check => println!("Checks what this machine allows (log access, cgroup v2, sysctls)"),
    }
}