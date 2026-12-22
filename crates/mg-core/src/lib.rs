//! Core types, configuration, and scoring for migration_guard.

pub mod config;
pub mod error;
pub mod finding;
pub mod report;
pub mod rules;
pub mod scoring;
pub mod text;
pub mod types;

pub use config::{Config, RulesConfig};
pub use error::{Error, Result};
pub use finding::Finding;
pub use report::{
    AnalysisReport, AnalysisStatistics, MigrationStep, RollbackAnalysis, ZeroDowntimeAnalysis,
};
pub use rules::{find_rule, RuleInfo, RULES};
pub use scoring::{RiskScore, ScoringEngine};
pub use types::*;
