use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser, Debug)]
#[command(version, about, long-about)]
pub struct OOMWhyCli {
    #[command(subcommand)]
    command: OOMWhyCliCommands,
}

pub enum OOMWhyCliCommands {
    Explain {
        #[arg(short, long)]
        source: Source
    }
}

pub enum Source {
    Auto,
    File,
    StdIn,
    JournalK,
    KMsg,
}