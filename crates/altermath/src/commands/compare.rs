use std::path::Path;

use altermath_core::Config;
use altermath_engine::AnalysisPipeline;

use crate::cli::OutputFormat;
use crate::commands::{load_path, render};

pub fn run(
    config: &Config,
    before: &Path,
    after: &Path,
    format: OutputFormat,
) -> anyhow::Result<()> {
    let database = config.database.kind();
    let before = load_path(before, database)?;
    let after = load_path(after, database)?;
    let report = AnalysisPipeline::new(config.clone()).compare(&before, &after)?;
    print!("{}", render(&report, format, config)?);
    Ok(())
}
