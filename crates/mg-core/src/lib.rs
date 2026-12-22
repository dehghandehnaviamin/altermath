//! Core types, configuration, and scoring for migration_guard.

pub mod config;
pub mod error;
pub mod finding;
pub mod report;
pub mod rule_ids;
pub mod scoring;
pub mod text;
pub mod types;

pub use config::{Config, RulesConfig};
pub use error::{Error, Result};
pub use finding::Finding;
pub use report::{AnalysisReport, AnalysisStatistics, MigrationStep, ZeroDowntimeAnalysis};
pub use rule_ids::RULE_IDS;
pub use scoring::{RiskScore, ScoringEngine};
pub use types::*;
