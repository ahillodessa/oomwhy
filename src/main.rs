use std::process::ExitCode;

use oomwhy::cli::cli_main::{self, Outcome};

fn main() -> ExitCode {
    match cli_main::run() {
        Ok(Outcome::Done) => ExitCode::SUCCESS,
        Ok(Outcome::NothingFound) => ExitCode::from(1),
        Ok(Outcome::Incomplete) => ExitCode::from(4),
        Err(e) => {
            eprint!("oomwhy error {e}");
            if let Some(hint) = e.hint() {
                eprint!("Hint: {hint}");
            }
            ExitCode::from(e.exit_code())
        }
    }
}
