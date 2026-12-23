use altermath_core::AnalysisReport;
use altermath_theme::{Theme, ThemeName};

pub fn render_html(
    report: &AnalysisReport,
    theme_name: ThemeName,
) -> altermath_core::Result<String> {
    let theme = Theme::get(theme_name);
    Ok(build_html(report, &theme))
}

fn build_html(report: &AnalysisReport, theme: &Theme) -> String {
    let decision_color = match report.deployment_recommendation {
        altermath_core::DeploymentRecommendation::Safe => &theme.success,
        altermath_core::DeploymentRecommendation::SafeWithCaution => &theme.accent,
        altermath_core::DeploymentRecommendation::ManualReviewRequired => &theme.medium,
        altermath_core::DeploymentRecommendation::HighRisk => &theme.high,
        altermath_core::DeploymentRecommendation::DoNotDeploy => &theme.critical,
    };

    let mut html = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>Altermath — Analysis Report</title>
<style>
:root {{
  --bg: {bg}; --fg: {fg}; --accent: {accent}; --critical: {theme_critical};
  --high: {theme_high}; --medium: {theme_medium}; --low: {theme_low}; --info: {info};
  --border: {border}; --card-bg: {card_bg}; --success: {success};
}}
* {{ box-sizing: border-box; margin: 0; padding: 0; }}
body {{ font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif; background: var(--bg); color: var(--fg); line-height: 1.6; }}
.header {{ position: sticky; top: 0; background: var(--card-bg); border-bottom: 1px solid var(--border); padding: 1rem 2rem; display: flex; justify-content: space-between; align-items: center; }}
.logo {{ font-size: 1.25rem; font-weight: 700; }} .logo span {{ color: var(--accent); }}
.container {{ max-width: 1200px; margin: 0 auto; padding: 2rem; }}
.decision-banner {{ background: var(--card-bg); border: 1px solid var(--border); border-radius: 12px; padding: 2rem; margin-bottom: 2rem; text-align: center; }}
.decision-label {{ font-size: 2rem; font-weight: 800; color: {decision_color}; margin-bottom: 0.5rem; }}
.decision-reason {{ color: var(--info); max-width: 600px; margin: 0 auto; }}
.grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: 1rem; margin-bottom: 2rem; }}
.card {{ background: var(--card-bg); border: 1px solid var(--border); border-radius: 12px; padding: 1.25rem; }}
.card-label {{ font-size: 0.75rem; text-transform: uppercase; letter-spacing: 0.05em; color: var(--info); }}
.card-value {{ font-size: 1.75rem; font-weight: 700; }}
.section-title {{ font-size: 1.25rem; font-weight: 600; margin-bottom: 1rem; padding-bottom: 0.5rem; border-bottom: 1px solid var(--border); }}
.finding {{ background: var(--card-bg); border: 1px solid var(--border); border-radius: 12px; padding: 1.25rem; margin-bottom: 1rem; }}
.finding:hover {{ border-color: var(--accent); }}
.badge {{ font-size: 0.7rem; font-weight: 700; padding: 0.2rem 0.5rem; border-radius: 6px; margin-right: 0.5rem; }}
.finding-title {{ font-weight: 600; }}
.finding-desc {{ color: var(--info); margin: 0.5rem 0; }}
.finding-meta {{ color: var(--info); font-family: monospace; font-size: 0.8rem; }}
.finding-rec {{ color: var(--accent); font-size: 0.9rem; }}
pre.sql {{ background: var(--bg); border: 1px solid var(--border); border-radius: 8px; padding: 0.75rem; font-family: monospace; font-size: 0.85rem; overflow-x: auto; margin-top: 0.5rem; }}
.footer {{ text-align: center; padding: 2rem; color: var(--info); font-size: 0.85rem; border-top: 1px solid var(--border); }}
</style>
</head>
<body>
<header class="header">
  <div class="logo">migration<span>_guard</span></div>
  <div style="color:var(--info);font-size:0.85rem">{db} · {source}</div>
</header>
<div class="container">
<div class="decision-banner">
  <div class="decision-label">{decision}</div>
  <p class="decision-reason">{reasoning}</p>
</div>
<div class="grid">
  <div class="card"><div class="card-label">Safety Score (100 = safest)</div><div class="card-value">{score}</div></div>
  <div class="card"><div class="card-label">Rollback</div><div class="card-value">{rollback}</div></div>
  <div class="card"><div class="card-label">Confidence</div><div class="card-value">{confidence:.0}%</div></div>
  <div class="card"><div class="card-label">Findings</div><div class="card-value">{findings_count}</div></div>
  <div class="card"><div class="card-label">Statements</div><div class="card-value">{statements}</div></div>
</div>
<div class="grid">
  <div class="card"><div class="card-label">Critical</div><div class="card-value" style="color:var(--critical)">{critical}</div></div>
  <div class="card"><div class="card-label">High</div><div class="card-value" style="color:var(--high)">{high}</div></div>
  <div class="card"><div class="card-label">Medium</div><div class="card-value" style="color:var(--medium)">{medium}</div></div>
  <div class="card"><div class="card-label">Low</div><div class="card-value" style="color:var(--low)">{low}</div></div>
</div>
<h2 class="section-title">Findings</h2>
"#,
        bg = theme.bg,
        fg = theme.fg,
        accent = theme.accent,
        theme_critical = theme.critical,
        theme_high = theme.high,
        theme_medium = theme.medium,
        theme_low = theme.low,
        info = theme.info,
        border = theme.border,
        card_bg = theme.card_bg,
        success = theme.success,
        decision_color = decision_color,
        db = html_escape(report.database.as_str()),
        source = html_escape(&report.source),
        decision = html_escape(report.deployment_recommendation.as_str()),
        reasoning = html_escape(&report.deployment_reasoning),
        score = report.score.overall,
        rollback = report.score.rollback,
        confidence = report.score.confidence * 100.0,
        findings_count = report.findings.len(),
        statements = report.statistics.total_statements,
        critical = report.statistics.critical_count,
        high = report.statistics.high_count,
        medium = report.statistics.medium_count,
        low = report.statistics.low_count,
    );

    if report.findings.is_empty() {
        html.push_str(
            r#"<div class="finding" style="text-align:center;color:var(--success)">✔ No risks detected</div>"#,
        );
    } else {
        for finding in &report.findings {
            let badge_color = severity_color(finding.severity, theme);
            html.push_str(&format!(
                r#"<div class="finding">
<span class="badge" style="background:{badge_color}33;color:{badge_color}">{sev}</span>
<span class="finding-title">{title}</span>
<p class="finding-meta">{location} · {rule}</p>
<p class="finding-desc">{desc}</p>
"#,
                badge_color = badge_color,
                sev = finding.severity.as_str(),
                title = html_escape(&finding.title),
                location = html_escape(&finding.location().unwrap_or_default()),
                rule = html_escape(&finding.rule_id),
                desc = html_escape(&finding.description),
            ));
            if !finding.recommendation.is_empty() {
                html.push_str(&format!(
                    r#"<p class="finding-rec">→ {}</p>"#,
                    html_escape(&finding.recommendation)
                ));
            }
            if !finding.sql_statement.is_empty() {
                html.push_str(&format!(
                    r#"<pre class="sql">{}</pre>"#,
                    html_escape(&finding.sql_statement)
                ));
            }
            html.push_str("</div>");
        }
    }

    let rollback = &report.rollback;
    if !rollback.rollback_sql.is_empty() || !rollback.warnings.is_empty() {
        html.push_str(r#"<h2 class="section-title">Rollback</h2><div class="finding">"#);
        for warning in &rollback.warnings {
            html.push_str(&format!(
                r#"<p class="finding-desc">⚠ {}</p>"#,
                html_escape(warning)
            ));
        }
        if !rollback.rollback_sql.is_empty() {
            html.push_str(&format!(
                r#"<pre class="sql">{}</pre>"#,
                html_escape(&rollback.rollback_sql.join("\n"))
            ));
        }
        html.push_str("</div>");
    }

    if !report.zero_downtime.violations.is_empty() {
        html.push_str(r#"<h2 class="section-title">Zero-Downtime Analysis</h2>"#);
        for v in &report.zero_downtime.violations {
            html.push_str(&format!(
                r#"<div class="finding"><p class="finding-desc">⚠ {}</p></div>"#,
                html_escape(v)
            ));
        }
    }

    html.push_str(&format!(
        r#"</div>
<footer class="footer">Generated by Altermath v{version} · {time}</footer>
</body></html>"#,
        version = html_escape(&report.version),
        time = report.generated_at.strftime("%Y-%m-%d %H:%M:%S UTC"),
    ));

    html
}

fn severity_color(severity: altermath_core::Severity, theme: &Theme) -> &str {
    match severity {
        altermath_core::Severity::Critical => &theme.critical,
        altermath_core::Severity::High => &theme.high,
        altermath_core::Severity::Medium => &theme.medium,
        altermath_core::Severity::Low => &theme.low,
        altermath_core::Severity::Info => &theme.info,
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use altermath_core::{DatabaseKind, Finding};

    #[test]
    fn escapes_everything_that_comes_from_the_migration() {
        let markup = "<script>alert('1')</script>";
        let mut report = AnalysisReport::new(DatabaseKind::PostgreSQL, markup);
        let mut finding = Finding::builder()
            .title(markup)
            .description(markup)
            .recommendation(markup)
            .sql_statement(markup)
            .rule_id(markup)
            .build();
        finding.file = Some(markup.into());
        report.findings = vec![finding];
        report.rollback.rollback_sql = vec![markup.into()];
        report.rollback.warnings = vec![markup.into()];
        report.zero_downtime.violations = vec![markup.into()];
        report.version = markup.into();

        let html = render_html(&report, ThemeName::Dark).unwrap();
        assert!(!html.contains("<script"));
        assert!(html.contains("&lt;script&gt;"));
    }
}
