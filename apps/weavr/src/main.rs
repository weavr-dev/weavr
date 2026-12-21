use std::process::ExitCode;

use clap::Parser;
use weavr_cli::Cli;

fn main() -> ExitCode {
    weavr_cli::commands::run(Cli::parse())
}
