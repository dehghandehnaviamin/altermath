use std::path::PathBuf;

use mg_engine::AnalysisPipeline;
use mg_html::render_html;
use mg_parser::{load_migration, load_migrations_from_dir, MigrationInput};
use mg_report::{render_terminal, to_csv, to_json, to_markdown, to_sarif};
use mg_terminal::run_tui;
use mg_theme::ThemeName;

use crate::cli::OutputFormat;

pub fn run(
    config: &mg_core::Config,
    paths: Vec<PathBuf>,
    _db_url: Option<String>,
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
        let html = render_html(&report, ThemeName::from_str(&config.theme.name))?;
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
            OutputFormat::Html => {
                render_html(&report, ThemeName::from_str(&config.theme.name))?
            }
            OutputFormat::Sarif => to_sarif(&report)?,
            OutputFormat::Csv => to_csv(&report)?,
        };
        print!("{output}");
    }

    Ok(())
}

fn load_inputs(paths: &[PathBuf], database: mg_core::DatabaseKind) -> anyhow::Result<MigrationInput> {
    if paths.len() == 1 {
        let path = &paths[0];
        if path.is_dir() {
            Ok(load_migrations_from_dir(path, database)?)
        } else {
            Ok(load_migration(path, database)?)
        }
    } else if paths.len() == 2 {
        let after = std::fs::read_to_string(&paths[1])?;
        let (_before_input, after_input) = mg_parser::migration::load_from_strings(
            &std::fs::read_to_string(&paths[0])?,
            &after,
            database,
        )?;
        Ok(after_input)
    } else {
        let mut all = Vec::new();
        let mut sources = Vec::new();
        for path in paths {
            let input = if path.is_dir() {
                load_migrations_from_dir(path, database)?
            } else {
                load_migration(path, database)?
            };
            sources.push(input.source);
            all.extend(input.statements);
        }
        Ok(MigrationInput {
            database,
            statements: all,
            source: sources.join(", "),
        })
    }
}
