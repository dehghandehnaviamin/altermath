use mg_core::{DeploymentRecommendation, Severity};
use mg_engine::AnalysisPipeline;

use crate::commands::load_path;

/// Checks every path and returns the process exit code: 0 when all pass, else 1.
pub fn run(config: &mg_core::Config, paths: Vec<std::path::PathBuf>) -> anyhow::Result<i32> {
    let database = config.database.kind();
    let threshold: Severity = config.ci.fail_on.parse().map_err(anyhow::Error::msg)?;
    let min_score = config.ci.max_risk_score.unwrap_or(0);
    let pipeline = AnalysisPipeline::new(config.clone());
    let mut failed = false;

    for path in paths {
        let input = load_path(&path, database)?;
        let report = pipeline.analyze(&input)?;

        println!(
            "{}: {} — score {} — {} findings",
            path.display(),
            report.deployment_recommendation.as_str(),
            report.score.overall,
            report.findings.len()
        );

        let mut reasons = Vec::new();
        let blocking = report
            .findings
            .iter()
            .filter(|f| severity_rank(f.severity) >= severity_rank(threshold))
            .count();
        if blocking > 0 {
            reasons.push(format!(
                "{blocking} finding(s) at or above {} severity",
                config.ci.fail_on.to_lowercase()
            ));
        }
        if report.score.overall < min_score {
            reasons.push(format!(
                "score {} is below the required {min_score}",
                report.score.overall
            ));
        }
        if report.deployment_recommendation == DeploymentRecommendation::DoNotDeploy {
            reasons.push("deployment recommendation is DO NOT DEPLOY".to_string());
        }

        if !reasons.is_empty() {
            failed = true;
            eprintln!(
                "CI check failed for {}: {}",
                path.display(),
                reasons.join("; ")
            );
        }
    }

    if failed {
        return Ok(1);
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
