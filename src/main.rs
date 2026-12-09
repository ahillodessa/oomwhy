mod cli;
mod source;
mod facts;
mod parse;
mod cgroups;
mod providers;
mod rules;
mod render;

fn main() {
    cli::cli_main::parse();
}
