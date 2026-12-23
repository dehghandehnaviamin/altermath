use std::path::{Path, PathBuf};

use altermath_core::Config;
use altermath_engine::AnalysisPipeline;
use altermath_parser::MigrationInput;
use altermath_terminal::run_tui;

use crate::cli::{OutputFormat, Scope};
use crate::commands::scope::select;
use crate::commands::{render, write_file};

pub fn run(
    config: &Config,
    paths: &[PathBuf],
    scope: &Scope,
    format: OutputFormat,
    tui: bool,
    html_path: Option<&Path>,
    json_path: Option<&Path>,
) -> anyhow::Result<()> {
    // Findings of all paths belong to one report.
    let database = config.database.kind();
    let mut selection = select(paths, scope, database)?;
    let inputs = selection.inputs.into_iter().map(|(_, input)| input);
    let input = MigrationInput::merge(database, inputs.collect());
    let report =
        AnalysisPipeline::new(config.clone()).analyze_after(&mut selection.known, &input)?;

    if let Some(path) = html_path {
        write_file(path, &render(&report, OutputFormat::Html, config)?)?;
        eprintln!("HTML report written to {}", path.display());
    }
    if let Some(path) = json_path {
        write_file(path, &render(&report, OutputFormat::Json, config)?)?;
        eprintln!("JSON report written to {}", path.display());
    }

    if tui {
        run_tui(report)?;
    } else if html_path.is_none() && json_path.is_none() {
        print!("{}", render(&report, format, config)?);
    }
    Ok(())
}
