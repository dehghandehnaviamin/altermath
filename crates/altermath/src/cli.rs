use std::path::{Path, PathBuf};

use altermath_core::{Config, DatabaseKind, Severity};
use clap::{Args, Parser, Subcommand, ValueEnum};

use crate::commands;
use crate::doctor;

#[derive(Parser)]
#[command(
    name = "altermath",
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

    /// Configuration file [default: altermath.toml, if present]
    #[arg(short, long, global = true)]
    pub config: Option<PathBuf>,

    /// Show locks, impact and safer alternatives in the terminal output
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

        #[command(flatten)]
        scope: Scope,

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
        format: OutputFormat,
        /// File to write instead of standard output
        #[arg(short, long)]
        output: Option<PathBuf>,
    },

    /// Explain the risks of a migration file or directory in detail
    Explain { path: PathBuf },

    /// CI mode: exit with 1 when a path is riskier than allowed
    Ci {
        /// SQL files or directories, each checked on its own
        #[arg(required = true)]
        paths: Vec<PathBuf>,

        #[command(flatten)]
        scope: Scope,

        /// Lowest severity that fails the check: critical, high, medium, low or info
        /// [default: from the configuration file, else high]
        #[arg(long)]
        fail_on: Option<Severity>,

        /// Also write the findings of all paths to a SARIF file
        #[arg(long)]
        sarif: Option<PathBuf>,
    },

    /// Check installation and configuration
    Doctor,

    /// Quick risk summary for a migration file or directory
    Risk { path: PathBuf },
}

/// Which migrations are judged, and what is known about the tables before.
#[derive(Args)]
pub struct Scope {
    /// Only check files that are not in this git commit or branch yet. The older
    /// ones under the paths tell what the tables look like
    #[arg(long, value_name = "COMMIT")]
    pub since: Option<String>,

    /// Directory with earlier migrations, which tell what the tables look like
    #[arg(long, value_name = "DIRECTORY")]
    pub history: Option<PathBuf>,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum OutputFormat {
    Terminal,
    Json,
    Markdown,
    Html,
    Sarif,
    Csv,
}

impl Cli {
    /// Runs the command. `false` means that a check did not pass.
    pub fn run(self) -> anyhow::Result<bool> {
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
                scope,
                format,
                tui,
                html,
                json,
            } => {
                let format = resolve_format(format, &config)?;
                commands::analyze::run(
                    &config,
                    &paths,
                    &scope,
                    format,
                    tui,
                    html.as_deref(),
                    json.as_deref(),
                )?;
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
                commands::report::run(&config, &input, format, output.as_deref())?;
            }
            Commands::Explain { path } => {
                commands::explain::run(&config, &path)?;
            }
            Commands::Ci {
                paths,
                scope,
                fail_on,
                sarif,
            } => {
                if let Some(severity) = fail_on {
                    config.ci.fail_on = severity.as_str().to_lowercase();
                }
                return commands::ci::run(&config, &paths, &scope, sarif.as_deref());
            }
            Commands::Doctor => unreachable!("handled before the configuration is loaded"),
            Commands::Risk { path } => {
                commands::risk::run(&config, &path)?;
            }
        }

        Ok(true)
    }
}

/// Loads the given configuration file, or the one in the working directory.
pub fn load_config(path: Option<&Path>) -> altermath_core::Result<Option<Config>> {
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
