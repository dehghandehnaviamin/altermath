use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};
use mg_core::{Config, DatabaseKind};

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

    #[arg(long, global = true, default_value = "postgresql")]
    pub dialect: String,

    #[arg(short, long, global = true)]
    pub config: Option<PathBuf>,

    #[arg(short, long, global = true)]
    pub verbose: bool,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Analyze migration files or directories
    Analyze {
        /// SQL file, directory, or connection URL (with --database)
        #[arg(required = true)]
        paths: Vec<PathBuf>,

        /// Database connection URL
        #[arg(long)]
        database: Option<String>,

        /// Output format
        #[arg(long, default_value = "terminal")]
        format: OutputFormat,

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

        #[arg(long, default_value = "terminal")]
        format: OutputFormat,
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
    Explain {
        path: PathBuf,
    },

    /// CI mode — exit non-zero on configured risk threshold
    Ci {
        paths: Vec<PathBuf>,
        #[arg(long, default_value = "high")]
        fail_on: String,
    },

    /// Check installation and configuration
    Doctor,

    /// Quick risk summary for a migration file
    Risk {
        path: PathBuf,
    },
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
        let mut config = self
            .config
            .as_ref()
            .map(|p| Config::load(p))
            .transpose()
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .or_else(Config::discover)
            .unwrap_or_default();

        config.database.dialect = self.dialect.clone();
        if self.verbose {
            config.output.verbose = true;
        }

        match self.command {
            Commands::Analyze {
                paths,
                database: db_url,
                format,
                tui,
                html,
                json,
            } => {
                commands::analyze::run(&config, paths, db_url, format, tui, html, json)?;
            }
            Commands::Compare {
                before,
                after,
                format,
            } => {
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
                let code = commands::ci::run(&config, paths, &fail_on)?;
                if code != 0 {
                    std::process::exit(code);
                }
            }
            Commands::Doctor => {
                doctor::run()?;
            }
            Commands::Risk { path } => {
                commands::risk::run(&config, &path)?;
            }
        }

        Ok(())
    }

    pub fn database_kind(&self) -> DatabaseKind {
        DatabaseKind::from_dialect(&self.dialect)
    }
}
