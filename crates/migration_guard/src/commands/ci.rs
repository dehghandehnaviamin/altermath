use mg_engine::AnalysisPipeline;
use mg_parser::{load_migration, load_migrations_from_dir};
use mg_core::Severity;

pub fn run(
    config: &mg_core::Config,
    paths: Vec<std::path::PathBuf>,
    fail_on: &str,
) -> anyhow::Result<i32> {
    let database = config.database.kind();
    let pipeline = AnalysisPipeline::new(config.clone());

    for path in paths {
        let input = if path.is_dir() {
            load_migrations_from_dir(&path, database)?
        } else {
            load_migration(&path, database)?
        };

        let report = pipeline.analyze(&input)?;

        println!(
            "{}: {} — score {} — {} findings",
            path.display(),
            report.deployment_recommendation.as_str(),
            report.score.overall,
            report.findings.len()
        );

        let threshold = match fail_on.to_lowercase().as_str() {
            "critical" => Severity::Critical,
            "high" => Severity::High,
            "medium" => Severity::Medium,
            "low" => Severity::Low,
            _ => Severity::High,
        };

        let failed = report.findings.iter().any(|f| {
            severity_rank(f.severity) >= severity_rank(threshold)
        });

        if failed || report.score.overall < config.ci.max_risk_score.unwrap_or(0) {
            eprintln!(
                "CI check failed: migration exceeds {} threshold",
                fail_on
            );
            return Ok(1);
        }

        if matches!(
            report.deployment_recommendation,
            mg_core::DeploymentRecommendation::DoNotDeploy
        ) {
            eprintln!("CI check failed: deployment recommendation is DO NOT DEPLOY");
            return Ok(1);
        }
    }

    println!("CI check passed");
    Ok(0)
}

fn severity_rank(s: Severity) -> u8 {
    match s {
        Severity::Critical => 5,
        Severity::High => 4,
        Severity::Medium => 3,
        Severity::Low => 2,
        Severity::Info => 1,
    }
}
