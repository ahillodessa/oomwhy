use std::path::PathBuf;

use super::cli_data_model::{OOMWhyCli, OOMWhyCliCommands, SourceKind};
use super::errors::CliError;
use crate::{cli::cli_data_model::ExplainArgs, parse::parse_main, source::source_main};

use clap::Parser;

pub enum Outcome {
    Done,
    NothingFound,
    Incomplete,
}
pub fn run() -> Result<Outcome, CliError> {
    let args = OOMWhyCli::parse();
    match args.command {
        OOMWhyCliCommands::Explain(explain_args) => explain(explain_args),
        OOMWhyCliCommands::List => todo!("list"),
        OOMWhyCliCommands::Check => todo!("list"),
    }
}

fn explain(args: ExplainArgs) -> Result<Outcome, CliError> {
    let kind = to_source_kind(args.source, args.file)?;
    let mut open = source_main::open(&kind)?;
    let lines = open.lines()?;

    let _ = parse_main::parse_events(lines.into_iter());
    Ok(Outcome::Done)
}

fn to_source_kind(
    source: SourceKind,
    file: Option<PathBuf>,
) -> Result<source_main::SourceKind, CliError> {
    match (source, file) {
        (SourceKind::File, Some(path)) | (SourceKind::Auto, Some(path)) => {
            Ok(source_main::SourceKind::File(path))
        }
        (SourceKind::File, None) => Err(CliError::Usage("--source needs a file path".into())),
        (SourceKind::Auto, _) => Ok(source_main::SourceKind::Auto),
        (SourceKind::StdIn, _) => Ok(source_main::SourceKind::Stdin),
        (SourceKind::JournalK, _) => Ok(source_main::SourceKind::Journal),
        (SourceKind::KMsg, _) => Ok(source_main::SourceKind::Kmsg),
        (_, Some(_)) => Err(CliError::Usage(
            "file path can be combined only with --".to_string(),
        )),
    }
}
