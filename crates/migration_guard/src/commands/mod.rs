pub mod analyze;
pub mod ci;
pub mod compare;
pub mod explain;
pub mod report;
pub mod risk;

use std::io::IsTerminal;
use std::path::Path;

use anyhow::Context;
use mg_core::{AnalysisReport, Config, DatabaseKind};
use mg_html::render_html;
use mg_parser::{load_migration, load_migrations_from_dir, MigrationInput};
use mg_report::{render_terminal, to_csv, to_json, to_markdown, to_sarif, TerminalStyle};
use mg_theme::ThemeName;

use crate::cli::OutputFormat;

/// Loads a migration file, or every `.sql` file under a directory.
fn load_path(path: &Path, database: DatabaseKind) -> anyhow::Result<MigrationInput> {
    let input = if path.is_dir() {
        load_migrations_from_dir(path, database)
    } else {
        load_migration(path, database)
    };
    input.with_context(|| format!("cannot analyze {}", path.display()))
}

fn render(
    report: &AnalysisReport,
    format: OutputFormat,
    config: &Config,
) -> anyhow::Result<String> {
    Ok(match format {
        OutputFormat::Terminal => render_terminal(report, terminal_style(config)),
        OutputFormat::Json => to_json(report)? + "\n",
        OutputFormat::Markdown => to_markdown(report)?,
        OutputFormat::Html => render_html(report, theme(config)?)?,
        OutputFormat::Sarif => to_sarif(std::slice::from_ref(report))? + "\n",
        OutputFormat::Csv => to_csv(report)?,
    })
}

/// Colors are only used on a terminal, and never when NO_COLOR is set.
fn terminal_style(config: &Config) -> TerminalStyle {
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
    TerminalStyle {
        color: config.output.color && !no_color && std::io::stdout().is_terminal(),
        verbose: config.output.verbose,
    }
}

fn theme(config: &Config) -> anyhow::Result<ThemeName> {
    let name = &config.theme.name;
    name.parse()
        .map_err(|e: String| anyhow::anyhow!("{e} in the configuration file"))
}

fn write_file(path: &Path, content: &str) -> anyhow::Result<()> {
    std::fs::write(path, content).with_context(|| format!("cannot write {}", path.display()))
}
