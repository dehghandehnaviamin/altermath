use serde::{Deserialize, Serialize};

use crate::types::DatabaseKind;

#[derive(Debug, Clone, Serialize, Deserialize)]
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

impl Default for Config {
    fn default() -> Self {
        Self {
            database: DatabaseConfig::default(),
            rules: RulesConfig::default(),
            output: OutputConfig::default(),
            ci: CiConfig::default(),
            theme: ThemeConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
pub struct RulesConfig {
    #[serde(default = "default_true")]
    pub disallow_drop_table: bool,
    #[serde(default = "default_true")]
    pub disallow_truncate: bool,
    #[serde(default)]
    pub require_concurrent_index: bool,
    #[serde(default = "default_true")]
    pub require_if_exists: bool,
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
            require_concurrent_index: false,
            require_if_exists: true,
            max_lock_seconds: None,
            ignore_rules: Vec::new(),
            severity_overrides: std::collections::HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputConfig {
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default)]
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
pub struct CiConfig {
    #[serde(default = "default_fail_on")]
    pub fail_on: String,
    #[serde(default)]
    pub max_risk_score: Option<u32>,
}

fn default_fail_on() -> String {
    "high".to_string()
}

impl Default for CiConfig {
    fn default() -> Self {
        Self {
            fail_on: "high".to_string(),
            max_risk_score: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
        let content = std::fs::read_to_string(path).map_err(crate::Error::Io)?;
        toml::from_str(&content)
            .map_err(|e| crate::Error::Config(format!("failed to parse {}: {e}", path.display())))
    }

    pub fn discover() -> Option<Self> {
        let candidates = ["migration_guard.toml", ".migration_guard.toml"];
        for name in candidates {
            let path = std::path::Path::new(name);
            if path.exists() {
                return Self::load(path).ok();
            }
        }
        None
    }
}
