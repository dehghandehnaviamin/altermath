use mg_html::render_html;
use mg_report::{render_terminal, to_json, to_markdown};
use mg_theme::ThemeName;

use crate::cli::ReportFormat;

pub fn run(
    input: &std::path::Path,
    format: ReportFormat,
    output: Option<std::path::PathBuf>,
) -> anyhow::Result<()> {
    let content = std::fs::read_to_string(input)?;
    let report: mg_core::AnalysisReport = serde_json::from_str(&content)?;

    let rendered = match format {
        ReportFormat::Html => render_html(&report, ThemeName::Dark)?,
        ReportFormat::Json => to_json(&report)?,
        ReportFormat::Markdown => to_markdown(&report)?,
        ReportFormat::Terminal => render_terminal(&report, true),
    };

    if let Some(path) = output {
        std::fs::write(&path, &rendered)?;
        eprintln!("Report written to {}", path.display());
    } else {
        print!("{rendered}");
    }

    Ok(())
}
