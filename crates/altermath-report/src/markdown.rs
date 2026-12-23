use std::fmt::Write;

use altermath_core::{AnalysisReport, Error, Result};

pub fn to_markdown(report: &AnalysisReport) -> Result<String> {
    let mut md = String::new();
    write_markdown(&mut md, report).map_err(|e| Error::Report(e.to_string()))?;
    Ok(md)
}

fn write_markdown(md: &mut String, report: &AnalysisReport) -> std::fmt::Result {
    let score = &report.score;
    writeln!(md, "# Altermath Analysis Report\n")?;
    writeln!(
        md,
        "**Generated:** {}  \n**Source:** {}  \n**Database:** {}\n",
        report.generated_at.strftime("%Y-%m-%d %H:%M:%S UTC"),
        report.source,
        report.database.as_str()
    )?;

    writeln!(
        md,
        "## Deployment Decision\n\n### {}\n\n{}\n",
        report.deployment_recommendation.as_str(),
        report.deployment_reasoning
    )?;

    writeln!(
        md,
        "## Safety Score\n\n\
         Scores run from 0 to 100, where 100 is the safest.\n\n\
         | Metric | Value |\n|--------|-------|\n\
         | Overall | {} |\n| Deployment | {} |\n| Rollback | {} |\n| Confidence | {:.0}% |\n",
        score.overall,
        score.deployment,
        score.rollback,
        score.confidence * 100.0
    )?;

    writeln!(md, "## Findings\n")?;
    if report.findings.is_empty() {
        writeln!(md, "No risks detected.\n")?;
    }
    for finding in &report.findings {
        writeln!(
            md,
            "### {} — {}\n",
            finding.severity.as_str(),
            finding.title
        )?;
        write!(
            md,
            "**Rule:** `{}`  \n**Category:** {}",
            finding.rule_id,
            finding.category.as_str()
        )?;
        if let Some(location) = finding.location() {
            write!(md, "  \n**Location:** `{location}`")?;
        }
        writeln!(md, "\n\n{}\n", finding.description)?;
        if !finding.recommendation.is_empty() {
            writeln!(md, "**Recommendation:** {}\n", finding.recommendation)?;
        }
        if !finding.sql_statement.is_empty() {
            write_sql(md, &finding.sql_statement)?;
        }
    }

    let rollback = &report.rollback;
    if !rollback.rollback_sql.is_empty() || !rollback.warnings.is_empty() {
        writeln!(md, "## Rollback\n")?;
        for warning in &rollback.warnings {
            writeln!(md, "- {warning}")?;
        }
        if !rollback.warnings.is_empty() {
            writeln!(md)?;
        }
        if !rollback.rollback_sql.is_empty() {
            write_sql(md, &rollback.rollback_sql.join("\n"))?;
        }
    }

    let statistics = &report.statistics;
    writeln!(
        md,
        "## Statistics\n\n- Total statements: {}\n- Critical: {}\n- High: {}\n- Medium: {}\n\
         - Low: {}\n- Info: {}",
        statistics.total_statements,
        statistics.critical_count,
        statistics.high_count,
        statistics.medium_count,
        statistics.low_count,
        statistics.info_count
    )
}

fn write_sql(md: &mut String, sql: &str) -> std::fmt::Result {
    // A fence has to be longer than any run of backticks inside it.
    let mut fence = "```".to_string();
    while sql.contains(&fence) {
        fence.push('`');
    }
    writeln!(md, "{fence}sql\n{sql}\n{fence}\n")
}
