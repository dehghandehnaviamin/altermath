mod cli;
mod commands;
mod doctor;

use std::process::ExitCode;

use clap::Parser;

use crate::cli::Cli;

/// Exit codes: 0 on success, 1 when a check fails, 2 on errors. Clap also uses
/// 2 for invalid arguments.
fn main() -> ExitCode {
    match Cli::parse().run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::from(2)
        }
    }
}
