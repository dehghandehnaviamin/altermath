use mg_engine::AnalysisPipeline;
use mg_parser::migration::load_from_strings;
use mg_report::render_terminal;

use crate::cli::OutputFormat;

pub fn run(
    config: &mg_core::Config,
    before: &std::path::Path,
    after: &std::path::Path,
    format: OutputFormat,
) -> anyhow::Result<()> {
    let database = config.database.kind();
    let before_content = std::fs::read_to_string(before)?;
    let after_content = std::fs::read_to_string(after)?;
    let (before_input, after_input) = load_from_strings(&before_content, &after_content, database)?;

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
