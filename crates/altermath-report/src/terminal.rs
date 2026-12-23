use altermath_core::text::{escape_control, one_line};
use altermath_core::{AnalysisReport, DeploymentRecommendation, Severity};

const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const RED: &str = "\x1b[31m";
const ORANGE: &str = "\x1b[38;5;208m";
const YELLOW: &str = "\x1b[33m";
const GREEN: &str = "\x1b[32m";
const CYAN: &str = "\x1b[36m";

#[derive(Debug, Clone, Copy, Default)]
pub struct TerminalStyle {
    pub color: bool,
    /// Adds locks, rollback difficulty and safer alternatives.
    pub verbose: bool,
}

impl TerminalStyle {
    fn paint(self, codes: &str, text: &str) -> String {
        if self.color {
            format!("{codes}{text}\x1b[0m")
        } else {
            text.to_string()
        }
    }
}

pub fn render_terminal(report: &AnalysisReport, style: TerminalStyle) -> String {
    let dim = |text: &str| style.paint(DIM, text);
    let bold = |text: &str| style.paint(BOLD, text);
    let mut lines = vec![
        format!(
            "{}  {}",
            style.paint(&format!("{BOLD}{CYAN}"), "altermath"),
            dim(report.database.as_str())
        ),
        dim(&"─".repeat(60)),
        String::new(),
        format!(
            "{} {}",
            bold("Deployment:"),
            style.paint(
                decision_color(report.deployment_recommendation),
                report.deployment_recommendation.as_str()
            )
        ),
        dim(&report.deployment_reasoning),
        String::new(),
        format!(
            "{} {} / 100  {}",
            bold("Safety Score:"),
            style.paint(
                score_color(report.score.overall),
                &report.score.overall.to_string()
            ),
            dim(&format!(
                "(100 = safest, confidence: {:.0}%)",
                report.score.confidence * 100.0
            ))
        ),
        String::new(),
    ];

    if report.findings.is_empty() {
        lines.push(style.paint(GREEN, "✔ No risks detected."));
        lines.push(String::new());
        return lines.join("\n");
    }

    let ignored = match report.statistics.ignored_count {
        0 => String::new(),
        count => format!(", {count} ignored by comments"),
    };
    let count = report.findings.len();
    lines.push(bold(&format!("Findings ({count}{ignored})")));
    lines.push(String::new());
    for finding in &report.findings {
        let severity = format!("▲ {}", finding.severity.as_str());
        lines.push(format!(
            "  {} {}",
            style.paint(severity_color(finding.severity), &severity),
            bold(&escape_control(&finding.title))
        ));
        let location = match finding.location() {
            Some(location) => format!("{location} · {}", finding.rule_id),
            None => finding.rule_id.clone(),
        };
        lines.push(format!("    {}", dim(&location)));
        lines.push(format!("    {}", escape_control(&finding.description)));
        if style.verbose {
            for (label, text) in [
                ("Why", &finding.technical_explanation),
                ("Lock", &finding.estimated_lock),
                ("Impact", &finding.production_impact),
                ("Safer", &finding.safer_alternative),
            ] {
                if !text.is_empty() {
                    let text = text
                        .split('\n')
                        .map(escape_control)
                        .collect::<Vec<_>>()
                        .join("\n           ");
                    lines.push(format!("    {} {text}", dim(&format!("{label}:"))));
                }
            }
        }
        if !finding.recommendation.is_empty() {
            let text = format!("→ {}", escape_control(&finding.recommendation));
            lines.push(format!("    {}", style.paint(CYAN, &text)));
        }
        if !finding.sql_statement.is_empty() {
            let text = format!(
                "SQL: {}",
                escape_control(&one_line(&finding.sql_statement, 100))
            );
            lines.push(format!("    {}", dim(&text)));
        }
        lines.push(String::new());
    }

    let statistics = &report.statistics;
    lines.push(dim(&format!(
        "─── {} critical · {} high · {} medium · {} low · {} info ───",
        statistics.critical_count,
        statistics.high_count,
        statistics.medium_count,
        statistics.low_count,
        statistics.info_count
    )));
    lines.push(String::new());
    lines.join("\n")
}

fn decision_color(recommendation: DeploymentRecommendation) -> &'static str {
    match recommendation {
        DeploymentRecommendation::Safe => GREEN,
        DeploymentRecommendation::SafeWithCaution => CYAN,
        DeploymentRecommendation::ManualReviewRequired => YELLOW,
        DeploymentRecommendation::HighRisk => ORANGE,
        DeploymentRecommendation::DoNotDeploy => RED,
    }
}

fn score_color(score: u32) -> &'static str {
    match score {
        90.. => GREEN,
        70..=89 => YELLOW,
        _ => RED,
    }
}

fn severity_color(severity: Severity) -> &'static str {
    match severity {
        Severity::Critical => RED,
        Severity::High => ORANGE,
        Severity::Medium => YELLOW,
        Severity::Low => CYAN,
        Severity::Info => DIM,
    }
}
