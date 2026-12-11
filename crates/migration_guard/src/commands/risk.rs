use mg_engine::AnalysisPipeline;
use mg_parser::load_migration;

pub fn run(config: &mg_core::Config, path: &std::path::Path) -> anyhow::Result<()> {
    let input = load_migration(path, config.database.kind())?;
    let pipeline = AnalysisPipeline::new(config.clone());
    let report = pipeline.analyze(&input)?;

    println!(
        "Risk Score: {} / 100",
        report.score.overall
    );
    println!("Deployment: {}", report.deployment_recommendation.as_str());
    println!(
        "Findings: {} ({} critical, {} high)",
        report.findings.len(),
        report.statistics.critical_count,
        report.statistics.high_count
    );

    if report.findings.is_empty() {
        println!("Status: SAFE");
    } else {
        println!("\nTop risks:");
        for finding in report.findings.iter().take(5) {
            println!("  [{}] {}", finding.severity.as_str(), finding.title);
        }
    }

    Ok(())
}
