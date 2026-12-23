use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::finding::Finding;
use crate::scoring::RiskScore;
use crate::types::{DatabaseKind, DeploymentRecommendation, RollbackDifficulty};

/// Version of the JSON report layout. Raised on incompatible changes.
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisReport {
    /// Layout version, see [`SCHEMA_VERSION`].
    #[serde(default)]
    pub schema_version: u32,
    /// altermath version that wrote the report.
    pub version: String,
    pub generated_at: Timestamp,
    pub database: DatabaseKind,
    pub source: String,
    pub migration_steps: Vec<MigrationStep>,
    pub findings: Vec<Finding>,
    pub score: RiskScore,
    pub deployment_recommendation: DeploymentRecommendation,
    pub deployment_reasoning: String,
    pub zero_downtime: ZeroDowntimeAnalysis,
    #[serde(default)]
    pub rollback: RollbackAnalysis,
    pub statistics: AnalysisStatistics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationStep {
    pub index: usize,
    pub sql: String,
    pub file: Option<String>,
    pub line: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZeroDowntimeAnalysis {
    pub blue_green_compatible: bool,
    pub rolling_deployment_compatible: bool,
    pub canary_compatible: bool,
    pub expand_contract_compatible: bool,
    pub online_schema_change_possible: bool,
    pub backward_compatible: bool,
    pub violations: Vec<String>,
    pub suggestions: Vec<String>,
}

impl Default for ZeroDowntimeAnalysis {
    fn default() -> Self {
        Self {
            blue_green_compatible: true,
            rolling_deployment_compatible: true,
            canary_compatible: true,
            expand_contract_compatible: true,
            online_schema_change_possible: true,
            backward_compatible: true,
            violations: Vec::new(),
            suggestions: Vec::new(),
        }
    }
}

/// How the migration can be undone.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RollbackAnalysis {
    /// Difficulty of the hardest statement.
    pub difficulty: RollbackDifficulty,
    /// Statements that undo the migration, in the order to run them.
    pub rollback_sql: Vec<String>,
    /// Statements that need manual work or a backup.
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AnalysisStatistics {
    pub total_statements: usize,
    pub tables_affected: usize,
    pub columns_affected: usize,
    pub indexes_affected: usize,
    pub critical_count: usize,
    pub high_count: usize,
    pub medium_count: usize,
    pub low_count: usize,
    pub info_count: usize,
    /// Findings that comments in the files ignore.
    #[serde(default)]
    pub ignored_count: usize,
}

impl AnalysisReport {
    pub fn new(database: DatabaseKind, source: impl Into<String>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            version: env!("CARGO_PKG_VERSION").to_string(),
            generated_at: Timestamp::now(),
            database,
            source: source.into(),
            migration_steps: Vec::new(),
            findings: Vec::new(),
            score: RiskScore::default(),
            deployment_recommendation: DeploymentRecommendation::Safe,
            deployment_reasoning: String::new(),
            zero_downtime: ZeroDowntimeAnalysis::default(),
            rollback: RollbackAnalysis::default(),
            statistics: AnalysisStatistics::default(),
        }
    }

    pub fn compute_statistics(&mut self) {
        use crate::types::Severity;

        self.statistics = AnalysisStatistics {
            ignored_count: self.statistics.ignored_count,
            ..AnalysisStatistics::default()
        };

        let mut tables = indexmap::IndexSet::new();
        let mut columns = indexmap::IndexSet::new();
        let mut indexes = indexmap::IndexSet::new();

        for finding in &self.findings {
            for obj in &finding.affected_objects {
                if obj.starts_with("table:") {
                    tables.insert(obj.clone());
                } else if obj.starts_with("column:") {
                    columns.insert(obj.clone());
                } else if obj.starts_with("index:") {
                    indexes.insert(obj.clone());
                }
            }
            match finding.severity {
                Severity::Critical => self.statistics.critical_count += 1,
                Severity::High => self.statistics.high_count += 1,
                Severity::Medium => self.statistics.medium_count += 1,
                Severity::Low => self.statistics.low_count += 1,
                Severity::Info => self.statistics.info_count += 1,
            }
        }

        self.statistics.total_statements = self.migration_steps.len();
        self.statistics.tables_affected = tables.len();
        self.statistics.columns_affected = columns.len();
        self.statistics.indexes_affected = indexes.len();
    }
}
