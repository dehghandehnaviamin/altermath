use std::path::Path;

use altermath_core::text::escape_control;
use altermath_core::Config;
use altermath_engine::AnalysisPipeline;

use crate::commands::load_path;

pub fn run(config: &Config, path: &Path) -> anyhow::Result<()> {
    let input = load_path(path, config.database.kind())?;
    let report = AnalysisPipeline::new(config.clone()).analyze(&input)?;

    println!(
        "Safety Score: {} / 100 (100 = safest)",
        report.score.overall
    );
    println!("Deployment: {}", report.deployment_recommendation.as_str());
    println!(
        "Findings: {} ({} critical, {} high)",
        report.findings.len(),
        report.statistics.critical_count,
        report.statistics.high_count
    );

    let mut findings: Vec<_> = report.findings.iter().collect();
    findings.sort_by_key(|f| std::cmp::Reverse(f.severity.weight()));
    if !findings.is_empty() {
        println!("\nTop risks:");
    }
    for finding in findings.iter().take(5) {
        println!(
            "  [{}] {}",
            finding.severity.as_str(),
            escape_control(&finding.title)
        );
    }
    Ok(())
}
