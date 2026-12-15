mod cgroups;
mod cli;
mod facts;
mod parse;
mod providers;
mod render;
mod rules;
mod source;

use std::process::ExitCode;

// fn main() -> ExitCode {
//     match cli::cli_main::run() {
//         Ok(Outcome::Done) => ExitCode::SUCCESS,
//         Ok(Outcome::NothingFound) => ExitCode::from(1),
//         Ok(Outcome::Incomplete) => ExitCode::from(4),
//         Err(e) => {
//             eprint!("oomwhy error {e}");
//             if let Some(hint) = e.hint() {
//                 eprint!("Hint: {hint}");
//             }
//             ExitCode::from(e.exit_code())
//         }
//     }
// }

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
