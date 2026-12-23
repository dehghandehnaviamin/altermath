use std::path::{Path, PathBuf};

use altermath_core::text::escape_control;
use altermath_core::{AnalysisReport, Config, DeploymentRecommendation, Finding, Severity};
use altermath_engine::AnalysisPipeline;
use altermath_report::to_sarif;

use crate::cli::Scope;
use crate::commands::scope::{select, Selection};
use crate::commands::write_file;

/// Checks every path on its own and returns whether all of them pass.
pub fn run(
    config: &Config,
    paths: &[PathBuf],
    scope: &Scope,
    sarif_path: Option<&Path>,
) -> anyhow::Result<bool> {
    let database = config.database.kind();
    let threshold: Severity = config.ci.fail_on.parse().map_err(anyhow::Error::msg)?;
    let pipeline = AnalysisPipeline::new(config.clone());

    // Analyze everything first, so an unreadable path fails before any output.
    let Selection {
        inputs,
        mut known,
        in_sequence,
    } = select(paths, scope, database)?;
    let mut reports = Vec::with_capacity(inputs.len());
    for (_, input) in &inputs {
        reports.push(if in_sequence {
            pipeline.analyze_after(&mut known, input)?
        } else {
            pipeline.analyze_after(&mut known.clone(), input)?
        });
    }
    if let Some(path) = sarif_path {
        write_file(path, &to_sarif(&reports)?)?;
    }

    if let (Some(commit), true) = (&scope.since, reports.is_empty()) {
        println!("No new migrations since {commit}");
    }
    let mut passed = true;
    for ((path, _), report) in inputs.iter().zip(&reports) {
        let ignored = match report.statistics.ignored_count {
            0 => String::new(),
            count => format!(", {count} ignored by comments"),
        };
        println!(
            "{}: {} — safety score {} — {} finding(s){ignored}",
            path.display(),
            report.deployment_recommendation.as_str(),
            report.score.overall,
            report.findings.len()
        );
        for finding in &report.findings {
            println!(
                "  {} {} — {} [{}]",
                finding.severity.as_str(),
                finding.location().unwrap_or_default(),
                escape_control(&finding.title),
                finding.rule_id
            );
            if std::env::var("GITHUB_ACTIONS").as_deref() == Ok("true") {
                println!("{}", annotation(finding, is_blocking(finding, threshold)));
            }
        }

        let reasons = failures(report, threshold, config.ci.min_safety_score);
        if !reasons.is_empty() {
            passed = false;
            eprintln!(
                "CI check failed for {}: {}",
                path.display(),
                reasons.join("; ")
            );
        }
    }

    if passed {
        println!("CI check passed");
    }
    Ok(passed)
}

fn is_blocking(finding: &Finding, threshold: Severity) -> bool {
    finding.severity.weight() >= threshold.weight()
}

fn failures(report: &AnalysisReport, threshold: Severity, min_score: Option<u32>) -> Vec<String> {
    let mut reasons = Vec::new();
    let blocking = report
        .findings
        .iter()
        .filter(|f| is_blocking(f, threshold))
        .count();
    if blocking > 0 {
        reasons.push(format!(
            "{blocking} finding(s) at or above {} severity",
            threshold.as_str().to_lowercase()
        ));
    }
    let score = report.score.overall;
    if let Some(min_score) = min_score.filter(|min| score < *min) {
        reasons.push(format!(
            "safety score {score} is below the required {min_score}"
        ));
    }
    if report.deployment_recommendation == DeploymentRecommendation::DoNotDeploy {
        reasons.push("deployment recommendation is DO NOT DEPLOY".to_string());
    }
    reasons
}

/// Workflow command that makes GitHub show the finding next to the line.
fn annotation(finding: &Finding, blocking: bool) -> String {
    // Without line breaks, only the percent sign needs the encoding of GitHub.
    let data = |text: &str| escape_control(text).replace('%', "%25");
    let property = |text: &str| data(text).replace(':', "%3A").replace(',', "%2C");
    format!(
        "::{} file={},line={},title={}::{} {}",
        if blocking { "error" } else { "warning" },
        property(finding.file.as_deref().unwrap_or_default()),
        finding.line.unwrap_or(1),
        property(&finding.title),
        data(&finding.description),
        data(&finding.recommendation)
    )
}
