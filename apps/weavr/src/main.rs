use std::process::ExitCode;

use clap::Parser;
use weavr_cli::Cli;

fn main() -> ExitCode {
    match std::env::current_exe() {
        Ok(program) => weavr_cli::commands::run(Cli::parse(), &program),
        Err(_) => ExitCode::FAILURE,
    }
}
