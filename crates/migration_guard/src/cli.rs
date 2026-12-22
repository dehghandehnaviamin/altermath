use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand, ValueEnum};
use mg_core::{Config, DatabaseKind, Severity};

use crate::commands;
use crate::doctor;

#[derive(Parser)]
#[command(
    name = "migration_guard",
    version,
    about = "Professional database migration risk analyzer",
    long_about = "Analyze database migrations for risks before they reach production. \
                  Detects data loss, locking issues, rollback problems, and more."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,

    /// SQL dialect: postgresql, mysql, mariadb, sqlite or generic
    /// [default: from the configuration file, else postgresql]
    #[arg(long, global = true)]
    pub dialect: Option<DatabaseKind>,

    #[arg(short, long, global = true)]
    pub config: Option<PathBuf>,

    #[arg(short, long, global = true)]
    pub verbose: bool,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Analyze migration files or directories
    Analyze {
        /// SQL files or directories, analyzed together
        #[arg(required = true)]
        paths: Vec<PathBuf>,

        /// Output format [default: from the configuration file, else terminal]
        #[arg(long)]
        format: Option<OutputFormat>,

        /// Open interactive TUI
        #[arg(long)]
        tui: bool,

        /// Write HTML report to file
        #[arg(long)]
        html: Option<PathBuf>,

        /// Write JSON report to file
        #[arg(long)]
        json: Option<PathBuf>,
    },

    /// Compare two SQL schema files
    Compare {
        before: PathBuf,
        after: PathBuf,

        /// Output format [default: from the configuration file, else terminal]
        #[arg(long)]
        format: Option<OutputFormat>,
    },

    /// Generate report from JSON analysis file
    Report {
        input: PathBuf,
        #[arg(long, default_value = "html")]
        format: ReportFormat,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },

    /// Explain risks in a single migration file
    Explain { path: PathBuf },

    /// CI mode — exit non-zero on configured risk threshold
    Ci {
        /// SQL files or directories, each checked on its own
        #[arg(required = true)]
        paths: Vec<PathBuf>,

        /// Lowest severity that fails the check: critical, high, medium, low or info
        /// [default: from the configuration file, else high]
        #[arg(long)]
        fail_on: Option<Severity>,
    },

    /// Check installation and configuration
    Doctor,

    /// Quick risk summary for a migration file
    Risk { path: PathBuf },
}

#[derive(Clone, ValueEnum)]
pub enum OutputFormat {
    Terminal,
    Json,
    Markdown,
    Html,
    Sarif,
    Csv,
}

#[derive(Clone, ValueEnum)]
pub enum ReportFormat {
    Html,
    Json,
    Markdown,
    Terminal,
}

impl Cli {
    pub fn run(self) -> anyhow::Result<()> {
        // Doctor reports configuration problems itself.
        if matches!(self.command, Commands::Doctor) {
            return doctor::run(self.config.as_deref());
        }

        let mut config = load_config(self.config.as_deref())?.unwrap_or_default();
        for setting in config.unsupported_settings() {
            eprintln!("warning: `{setting}` is not supported yet and has no effect");
        }

        if let Some(dialect) = self.dialect {
            config.database.dialect = dialect.as_str().to_string();
        }
        if self.verbose {
            config.output.verbose = true;
        }

        match self.command {
            Commands::Analyze {
                paths,
                format,
                tui,
                html,
                json,
            } => {
                let format = resolve_format(format, &config)?;
                commands::analyze::run(&config, paths, format, tui, html, json)?;
            }
            Commands::Compare {
                before,
                after,
                format,
            } => {
                let format = resolve_format(format, &config)?;
                commands::compare::run(&config, &before, &after, format)?;
            }
            Commands::Report {
                input,
                format,
                output,
            } => {
                commands::report::run(&input, format, output)?;
            }
            Commands::Explain { path } => {
                commands::explain::run(&config, &path)?;
            }
            Commands::Ci { paths, fail_on } => {
                if let Some(severity) = fail_on {
                    config.ci.fail_on = severity.as_str().to_lowercase();
                }
                let code = commands::ci::run(&config, paths)?;
                if code != 0 {
                    std::process::exit(code);
                }
            }
            Commands::Doctor => unreachable!("handled before the configuration is loaded"),
            Commands::Risk { path } => {
                commands::risk::run(&config, &path)?;
            }
        }

        Ok(())
    }
}

/// Loads the given configuration file, or the one in the working directory.
pub fn load_config(path: Option<&Path>) -> mg_core::Result<Option<Config>> {
    match path {
        Some(path) => Config::load(path).map(Some),
        None => Config::discover(),
    }
}

fn resolve_format(format: Option<OutputFormat>, config: &Config) -> anyhow::Result<OutputFormat> {
    match format {
        Some(format) => Ok(format),
        None => OutputFormat::from_str(&config.output.format, true).map_err(|_| {
            anyhow::anyhow!(
                "unknown output.format `{}` in the configuration file",
                config.output.format
            )
        }),
    }
}
