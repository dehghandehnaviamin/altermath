use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Severity {
    Critical,
    High,
    Medium,
    Low,
    Info,
}

impl Severity {
    pub fn weight(&self) -> u32 {
        match self {
            Self::Critical => 40,
            Self::High => 25,
            Self::Medium => 15,
            Self::Low => 5,
            Self::Info => 1,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Critical => "CRITICAL",
            Self::High => "HIGH",
            Self::Medium => "MEDIUM",
            Self::Low => "LOW",
            Self::Info => "INFO",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RiskCategory {
    Breaking,
    DataLoss,
    Downtime,
    Performance,
    Compatibility,
    Integrity,
    Locking,
    Replication,
    Rollback,
    Security,
    Information,
}

impl RiskCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Breaking => "BREAKING",
            Self::DataLoss => "DATA_LOSS",
            Self::Downtime => "DOWNTIME",
            Self::Performance => "PERFORMANCE",
            Self::Compatibility => "COMPATIBILITY",
            Self::Integrity => "INTEGRITY",
            Self::Locking => "LOCKING",
            Self::Replication => "REPLICATION",
            Self::Rollback => "ROLLBACK",
            Self::Security => "SECURITY",
            Self::Information => "INFORMATION",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DatabaseKind {
    #[default]
    PostgreSQL,
    MySQL,
    MariaDB,
    SQLite,
    Generic,
}

impl DatabaseKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::PostgreSQL => "postgresql",
            Self::MySQL => "mysql",
            Self::MariaDB => "mariadb",
            Self::SQLite => "sqlite",
            Self::Generic => "generic",
        }
    }

    pub fn from_dialect(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "postgres" | "postgresql" | "pg" => Self::PostgreSQL,
            "mysql" => Self::MySQL,
            "mariadb" => Self::MariaDB,
            "sqlite" => Self::SQLite,
            _ => Self::Generic,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DeploymentRecommendation {
    Safe,
    SafeWithCaution,
    ManualReviewRequired,
    HighRisk,
    DoNotDeploy,
}

impl DeploymentRecommendation {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Safe => "SAFE",
            Self::SafeWithCaution => "SAFE WITH CAUTION",
            Self::ManualReviewRequired => "MANUAL REVIEW REQUIRED",
            Self::HighRisk => "HIGH RISK",
            Self::DoNotDeploy => "DO NOT DEPLOY",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RollbackDifficulty {
    #[default]
    Automatic,
    Manual,
    Partial,
    Impossible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LockLevel {
    #[default]
    NoLock,
    LightLock,
    ModerateLock,
    HeavyLock,
    ExclusiveLock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RiskLevel {
    #[default]
    Low,
    Moderate,
    High,
    Critical,
}
