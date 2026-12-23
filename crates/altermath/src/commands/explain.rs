use std::path::Path;

use altermath_advisor::Advisor;
use altermath_core::Config;
use altermath_engine::AnalysisPipeline;
use altermath_report::render_terminal;

use crate::commands::{load_path, terminal_style};

pub fn run(config: &Config, path: &Path) -> anyhow::Result<()> {
    let input = load_path(path, config.database.kind())?;
    let report = AnalysisPipeline::new(config.clone()).analyze(&input)?;

    println!("{}", render_terminal(&report, terminal_style(config)));
    if report.findings.is_empty() {
        return Ok(());
    }

    println!("--- Detailed Explanations ---\n");
    for finding in &report.findings {
        println!("## {}\n", finding.title);
        println!("{}\n", finding.technical_explanation);
        if !finding.safer_alternative.is_empty() {
            println!("Safer alternative:\n{}\n", finding.safer_alternative);
        }
        if !finding.documentation_url.is_empty() {
            println!("Documentation: {}\n", finding.documentation_url);
        }
    }

    println!("--- Rollback ---\n");
    for sql in &report.rollback.rollback_sql {
        println!("  {sql}");
    }
    for warning in &report.rollback.warnings {
        println!("  ! {warning}");
    }

    println!("\n--- Deployment Plan ---\n");
    for step in Advisor::generate_plan(&report.findings).steps {
        println!("  {step}");
    }
    Ok(())
}
