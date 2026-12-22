use std::path::PathBuf;

use mg_engine::AnalysisPipeline;
use mg_html::render_html;
use mg_parser::MigrationInput;
use mg_report::{render_terminal, to_csv, to_json, to_markdown, to_sarif};
use mg_terminal::run_tui;
use mg_theme::ThemeName;

use crate::cli::OutputFormat;
use crate::commands::load_path;

pub fn run(
    config: &mg_core::Config,
    paths: Vec<PathBuf>,
    format: OutputFormat,
    tui: bool,
    html_path: Option<PathBuf>,
    json_path: Option<PathBuf>,
) -> anyhow::Result<()> {
    let input = load_inputs(&paths, config.database.kind())?;
    let pipeline = AnalysisPipeline::new(config.clone());
    let report = pipeline.analyze(&input)?;

    if tui {
        run_tui(report)?;
        return Ok(());
    }

    if let Some(ref path) = html_path {
        let html = render_html(&report, ThemeName::from_name(&config.theme.name))?;
        std::fs::write(path, html)?;
        eprintln!("HTML report written to {}", path.display());
    }

    if let Some(ref path) = json_path {
        let json = to_json(&report)?;
        std::fs::write(path, json)?;
        eprintln!("JSON report written to {}", path.display());
    }

    let write_stdout = html_path.is_none() && json_path.is_none();
    if write_stdout {
        let output = match format {
            OutputFormat::Terminal => render_terminal(&report, config.output.color),
            OutputFormat::Json => to_json(&report)?,
            OutputFormat::Markdown => to_markdown(&report)?,
            OutputFormat::Html => render_html(&report, ThemeName::from_name(&config.theme.name))?,
            OutputFormat::Sarif => to_sarif(&report)?,
            OutputFormat::Csv => to_csv(&report)?,
        };
        print!("{output}");
    }

    Ok(())
}

/// Loads every path into one input, in the order given.
fn load_inputs(
    paths: &[PathBuf],
    database: mg_core::DatabaseKind,
) -> anyhow::Result<MigrationInput> {
    let mut statements = Vec::new();
    let mut sources = Vec::new();
    for path in paths {
        let input = load_path(path, database)?;
        sources.push(input.source);
        statements.extend(input.statements);
    }
    Ok(MigrationInput {
        database,
        statements,
        source: sources.join(", "),
    })
}
