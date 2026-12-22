use mg_engine::AnalysisPipeline;
use mg_report::render_terminal;

use crate::cli::OutputFormat;
use crate::commands::load_path;

pub fn run(
    config: &mg_core::Config,
    before: &std::path::Path,
    after: &std::path::Path,
    format: OutputFormat,
) -> anyhow::Result<()> {
    let database = config.database.kind();
    let before_input = load_path(before, database)?;
    let after_input = load_path(after, database)?;

    let pipeline = AnalysisPipeline::new(config.clone());
    let report = pipeline.compare(&before_input, &after_input)?;

    let output = match format {
        OutputFormat::Terminal => render_terminal(&report, config.output.color),
        OutputFormat::Json => mg_report::to_json(&report)?,
        OutputFormat::Markdown => mg_report::to_markdown(&report)?,
        OutputFormat::Html => {
            mg_html::render_html(&report, mg_theme::ThemeName::from_name(&config.theme.name))?
        }
        OutputFormat::Sarif => mg_report::to_sarif(&report)?,
        OutputFormat::Csv => mg_report::to_csv(&report)?,
    };

    print!("{output}");
    Ok(())
}
