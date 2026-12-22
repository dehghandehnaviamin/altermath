use mg_core::AnalysisReport;

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const RED: &str = "\x1b[31m";
const YELLOW: &str = "\x1b[33m";
const GREEN: &str = "\x1b[32m";
const CYAN: &str = "\x1b[36m";
const MAGENTA: &str = "\x1b[35m";

pub fn render_terminal(report: &AnalysisReport, color: bool) -> String {
    if color {
        render_colored(report)
    } else {
        render_plain(report)
    }
}

fn render_colored(report: &AnalysisReport) -> String {
    let mut out = String::new();

    out.push_str(&format!(
        "\n{BOLD}{CYAN}migration_guard{RESET}  {DIM}{}{RESET}\n",
        report.database.as_str()
    ));
    out.push_str(&format!(
        "{DIM}{}─{}─{RESET}\n",
        "─".repeat(20),
        "─".repeat(40)
    ));

    let decision_color = match report.deployment_recommendation {
        mg_core::DeploymentRecommendation::Safe => GREEN,
        mg_core::DeploymentRecommendation::SafeWithCaution => CYAN,
        mg_core::DeploymentRecommendation::ManualReviewRequired => YELLOW,
        mg_core::DeploymentRecommendation::HighRisk => YELLOW,
        mg_core::DeploymentRecommendation::DoNotDeploy => RED,
    };

    out.push_str(&format!(
        "\n{BOLD}Deployment:{RESET} {decision_color}{}{RESET}\n",
        report.deployment_recommendation.as_str()
    ));
    out.push_str(&format!("{DIM}{}{RESET}\n\n", report.deployment_reasoning));

    let score_color = if report.score.overall >= 90 {
        GREEN
    } else if report.score.overall >= 70 {
        YELLOW
    } else {
        RED
    };

    out.push_str(&format!(
        "{BOLD}Risk Score:{RESET} {score_color}{}{RESET} / 100  {DIM}(confidence: {:.0}%){RESET}\n\n",
        report.score.overall,
        report.score.confidence * 100.0
    ));

    if report.findings.is_empty() {
        out.push_str(&format!("{GREEN}✔ No risks detected.{RESET}\n"));
        return out;
    }

    out.push_str(&format!(
        "{BOLD}Findings ({}){RESET}\n\n",
        report.findings.len()
    ));

    for finding in &report.findings {
        let sev_color = severity_color(finding.severity);
        out.push_str(&format!(
            "  {sev_color}▲ {}{RESET} {BOLD}{}{RESET}\n",
            finding.severity.as_str(),
            finding.title
        ));
        out.push_str(&format!("    {DIM}{}{RESET}\n", finding.description));
        if !finding.recommendation.is_empty() {
            out.push_str(&format!("    {CYAN}→ {}{RESET}\n", finding.recommendation));
        }
        if !finding.sql_statement.is_empty() {
            out.push_str(&format!(
                "    {DIM}SQL: {}{RESET}\n",
                truncate(&finding.sql_statement, 100)
            ));
        }
        out.push('\n');
    }

    out.push_str(&format!(
        "{DIM}─── {} critical · {} high · {} medium · {} low ───{RESET}\n",
        report.statistics.critical_count,
        report.statistics.high_count,
        report.statistics.medium_count,
        report.statistics.low_count
    ));

    out
}

fn render_plain(report: &AnalysisReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "migration_guard — {}\n\nDeployment: {}\n{}\n\nRisk Score: {} / 100\n\n",
        report.database.as_str(),
        report.deployment_recommendation.as_str(),
        report.deployment_reasoning,
        report.score.overall
    ));
    for f in &report.findings {
        out.push_str(&format!(
            "[{}] {}\n  {}\n\n",
            f.severity.as_str(),
            f.title,
            f.description
        ));
    }
    out
}

fn severity_color(severity: mg_core::Severity) -> &'static str {
    match severity {
        mg_core::Severity::Critical => RED,
        mg_core::Severity::High => "\x1b[38;5;208m",
        mg_core::Severity::Medium => YELLOW,
        mg_core::Severity::Low => CYAN,
        mg_core::Severity::Info => DIM,
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!("{}...", &s[..max])
    }
}
