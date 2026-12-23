use serde::{Deserialize, Serialize};

use crate::finding::Finding;
use crate::rules::{find_rule, RULES};
use crate::types::{DatabaseKind, Severity};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub database: DatabaseConfig,
    #[serde(default)]
    pub rules: RulesConfig,
    #[serde(default)]
    pub output: OutputConfig,
    #[serde(default)]
    pub ci: CiConfig,
    #[serde(default)]
    pub theme: ThemeConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatabaseConfig {
    #[serde(default = "default_dialect")]
    pub dialect: String,
    #[serde(default)]
    pub connection_url: Option<String>,
}

fn default_dialect() -> String {
    "postgresql".to_string()
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            dialect: default_dialect(),
            connection_url: None,
        }
    }
}

impl DatabaseConfig {
    pub fn kind(&self) -> DatabaseKind {
        DatabaseKind::from_dialect(&self.dialect)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RulesConfig {
    #[serde(default = "default_true")]
    pub disallow_drop_table: bool,
    #[serde(default = "default_true")]
    pub disallow_truncate: bool,
    #[serde(default = "default_true")]
    pub require_concurrent_index: bool,
    #[serde(default = "default_true")]
    pub require_if_exists: bool,
    #[serde(default = "default_true")]
    pub require_lock_timeout: bool,
    #[serde(default)]
    pub max_lock_seconds: Option<u64>,
    #[serde(default)]
    pub ignore_rules: Vec<String>,
    #[serde(default)]
    pub severity_overrides: std::collections::HashMap<String, String>,
}

fn default_true() -> bool {
    true
}

impl Default for RulesConfig {
    fn default() -> Self {
        Self {
            disallow_drop_table: true,
            disallow_truncate: true,
            require_concurrent_index: true,
            require_if_exists: true,
            require_lock_timeout: true,
            max_lock_seconds: None,
            ignore_rules: Vec::new(),
            severity_overrides: std::collections::HashMap::new(),
        }
    }
}

impl RulesConfig {
    /// Drops ignored findings and applies severity overrides.
    pub fn apply(&self, findings: &mut Vec<Finding>) -> crate::Result<()> {
        findings.retain(|f| !self.ignore_rules.contains(&f.rule_id));
        for finding in findings {
            if let Some(severity) = self.severity_overrides.get(&finding.rule_id) {
                finding.severity = severity.parse().map_err(crate::Error::Config)?;
            }
        }
        Ok(())
    }

    fn validate(&self) -> Result<(), String> {
        for rule in self
            .ignore_rules
            .iter()
            .chain(self.severity_overrides.keys())
        {
            if find_rule(rule).is_none() {
                let known: Vec<_> = RULES.iter().map(|r| r.id).collect();
                return Err(format!(
                    "unknown rule `{rule}` (known rules: {})",
                    known.join(", ")
                ));
            }
        }
        for severity in self.severity_overrides.values() {
            severity.parse::<Severity>()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputConfig {
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default = "default_true")]
    pub color: bool,
    #[serde(default)]
    pub verbose: bool,
}

fn default_format() -> String {
    "terminal".to_string()
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            format: "terminal".to_string(),
            color: true,
            verbose: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CiConfig {
    #[serde(default = "default_fail_on")]
    pub fail_on: String,
    /// Lowest acceptable score, where 100 is the safest. Called
    /// `max_risk_score` before 1.0.
    #[serde(default, alias = "max_risk_score")]
    pub min_safety_score: Option<u32>,
}

fn default_fail_on() -> String {
    "high".to_string()
}

impl Default for CiConfig {
    fn default() -> Self {
        Self {
            fail_on: "high".to_string(),
            min_safety_score: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeConfig {
    #[serde(default = "default_theme")]
    pub name: String,
}

fn default_theme() -> String {
    "dark".to_string()
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            name: default_theme(),
        }
    }
}

impl Config {
    pub fn load(path: &std::path::Path) -> crate::Result<Self> {
        let content =
            std::fs::read_to_string(path).map_err(|e| crate::Error::Read(path.to_path_buf(), e))?;
        let config: Self = toml::from_str(&content).map_err(|e| {
            crate::Error::Config(format!("failed to parse {}: {e}", path.display()))
        })?;
        config
            .validate()
            .map_err(|e| crate::Error::Config(format!("invalid {}: {e}", path.display())))?;
        Ok(config)
    }

    fn validate(&self) -> Result<(), String> {
        self.database.dialect.parse::<DatabaseKind>()?;
        self.ci.fail_on.parse::<Severity>()?;
        self.rules.validate()
    }

    /// Settings that are present but have no effect in this version.
    pub fn unsupported_settings(&self) -> Vec<&'static str> {
        let mut settings = Vec::new();
        if self.database.connection_url.is_some() {
            settings.push("database.connection_url");
        }
        if self.rules.max_lock_seconds.is_some() {
            settings.push("rules.max_lock_seconds");
        }
        settings
    }

    /// Loads the configuration file from the working directory, if there is one.
    /// The last two names are from before the project was renamed.
    pub fn discover() -> crate::Result<Option<Self>> {
        let candidates = [
            "altermath.toml",
            ".altermath.toml",
            "migration_guard.toml",
            ".migration_guard.toml",
        ];
        for name in candidates {
            let path = std::path::Path::new(name);
            if path.exists() {
                return Self::load(path).map(Some);
            }
        }
        Ok(None)
    }
}
