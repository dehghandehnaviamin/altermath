use mg_core::{AnalysisReport, Result};

pub fn to_markdown(report: &AnalysisReport) -> Result<String> {
    let mut md = String::new();

    md.push_str("# migration_guard Analysis Report\n\n");
    md.push_str(&format!(
        "**Generated:** {}  \n**Source:** {}  \n**Database:** {}  \n\n",
        report.generated_at.format("%Y-%m-%d %H:%M:%S UTC"),
        report.source,
        report.database.as_str()
    ));

    md.push_str("## Deployment Decision\n\n");
    md.push_str(&format!(
        "### {}\n\n",
        report.deployment_recommendation.as_str()
    ));
    md.push_str(&format!("{}\n\n", report.deployment_reasoning));

    md.push_str("## Risk Score\n\n");
    md.push_str(&format!(
        "| Metric | Value |\n|--------|-------|\n| Overall | {} |\n| Safety | {} |\n| Deployment | {} |\n| Rollback | {} |\n| Confidence | {:.0}% |\n\n",
        report.score.overall,
        report.score.safety,
        report.score.deployment,
        report.score.rollback,
        report.score.confidence * 100.0
    ));

    md.push_str("## Findings\n\n");
    for finding in &report.findings {
        md.push_str(&format!(
            "### {} — {}\n\n",
            finding.severity.as_str(),
            finding.title
        ));
        md.push_str(&format!("**Category:** {}  \n", finding.category.as_str()));
        md.push_str(&format!("{}\n\n", finding.description));
        if !finding.recommendation.is_empty() {
            md.push_str(&format!(
                "**Recommendation:** {}\n\n",
                finding.recommendation
            ));
        }
        if !finding.sql_statement.is_empty() {
            md.push_str(&format!("```sql\n{}\n```\n\n", finding.sql_statement));
        }
    }

    md.push_str("## Statistics\n\n");
    md.push_str(&format!(
        "- Total statements: {}\n- Critical: {}\n- High: {}\n- Medium: {}\n- Low: {}\n",
        report.statistics.total_statements,
        report.statistics.critical_count,
        report.statistics.high_count,
        report.statistics.medium_count,
        report.statistics.low_count
    ));

    Ok(md)
}
