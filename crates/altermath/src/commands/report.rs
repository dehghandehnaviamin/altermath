use std::path::Path;

use altermath_core::Config;
use altermath_report::from_json;
use anyhow::Context;

use crate::cli::OutputFormat;
use crate::commands::{render, write_file};

pub fn run(
    config: &Config,
    input: &Path,
    format: OutputFormat,
    output: Option<&Path>,
) -> anyhow::Result<()> {
    let context = || format!("cannot read {}", input.display());
    let content = std::fs::read_to_string(input).with_context(context)?;
    let report = from_json(&content).with_context(context)?;
    let rendered = render(&report, format, config)?;

    match output {
        Some(path) => {
            write_file(path, &rendered)?;
            eprintln!("Report written to {}", path.display());
        }
        None => print!("{rendered}"),
    }
    Ok(())
}
