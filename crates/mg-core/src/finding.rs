use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::types::{DatabaseKind, RiskCategory, RollbackDifficulty, Severity};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub id: Uuid,
    /// Rule that produced the finding, see [`crate::RULE_IDS`].
    #[serde(default)]
    pub rule_id: String,
    pub severity: Severity,
    pub category: RiskCategory,
    pub database: DatabaseKind,
    pub sql_statement: String,
    pub migration_step: usize,
    pub affected_objects: Vec<String>,
    pub title: String,
    pub description: String,
    pub technical_explanation: String,
    pub operational_impact: String,
    pub production_impact: String,
    pub estimated_lock: String,
    pub estimated_runtime: String,
    pub rollback_difficulty: RollbackDifficulty,
    pub safer_alternative: String,
    pub recommendation: String,
    pub documentation_url: String,
    pub confidence: f32,
    pub probability: f32,
}

impl Finding {
    pub fn builder() -> FindingBuilder {
        FindingBuilder::default()
    }
}

#[derive(Default)]
pub struct FindingBuilder {
    rule_id: String,
    severity: Option<Severity>,
    category: Option<RiskCategory>,
    database: DatabaseKind,
    sql_statement: String,
    migration_step: usize,
    affected_objects: Vec<String>,
    title: String,
    description: String,
    technical_explanation: String,
    operational_impact: String,
    production_impact: String,
    estimated_lock: String,
    estimated_runtime: String,
    rollback_difficulty: RollbackDifficulty,
    safer_alternative: String,
    recommendation: String,
    documentation_url: String,
    confidence: f32,
    probability: f32,
}

impl FindingBuilder {
    pub fn rule_id(mut self, rule_id: impl Into<String>) -> Self {
        self.rule_id = rule_id.into();
        self
    }

    pub fn severity(mut self, severity: Severity) -> Self {
        self.severity = Some(severity);
        self
    }

    pub fn category(mut self, category: RiskCategory) -> Self {
        self.category = Some(category);
        self
    }

    pub fn database(mut self, database: DatabaseKind) -> Self {
        self.database = database;
        self
    }

    pub fn sql_statement(mut self, sql: impl Into<String>) -> Self {
        self.sql_statement = sql.into();
        self
    }

    pub fn migration_step(mut self, step: usize) -> Self {
        self.migration_step = step;
        self
    }

    pub fn affected_objects(mut self, objects: Vec<String>) -> Self {
        self.affected_objects = objects;
        self
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn technical_explanation(mut self, explanation: impl Into<String>) -> Self {
        self.technical_explanation = explanation.into();
        self
    }

    pub fn operational_impact(mut self, impact: impl Into<String>) -> Self {
        self.operational_impact = impact.into();
        self
    }

    pub fn production_impact(mut self, impact: impl Into<String>) -> Self {
        self.production_impact = impact.into();
        self
    }

    pub fn estimated_lock(mut self, lock: impl Into<String>) -> Self {
        self.estimated_lock = lock.into();
        self
    }

    pub fn estimated_runtime(mut self, runtime: impl Into<String>) -> Self {
        self.estimated_runtime = runtime.into();
        self
    }

    pub fn rollback_difficulty(mut self, difficulty: RollbackDifficulty) -> Self {
        self.rollback_difficulty = difficulty;
        self
    }

    pub fn safer_alternative(mut self, alt: impl Into<String>) -> Self {
        self.safer_alternative = alt.into();
        self
    }

    pub fn recommendation(mut self, rec: impl Into<String>) -> Self {
        self.recommendation = rec.into();
        self
    }

    pub fn documentation_url(mut self, url: impl Into<String>) -> Self {
        self.documentation_url = url.into();
        self
    }

    pub fn confidence(mut self, confidence: f32) -> Self {
        self.confidence = confidence;
        self
    }

    pub fn probability(mut self, probability: f32) -> Self {
        self.probability = probability;
        self
    }

    pub fn build(self) -> Finding {
        Finding {
            id: Uuid::new_v4(),
            rule_id: self.rule_id,
            severity: self.severity.unwrap_or(Severity::Info),
            category: self.category.unwrap_or(RiskCategory::Information),
            database: self.database,
            sql_statement: self.sql_statement,
            migration_step: self.migration_step,
            affected_objects: self.affected_objects,
            title: self.title,
            description: self.description,
            technical_explanation: self.technical_explanation,
            operational_impact: self.operational_impact,
            production_impact: self.production_impact,
            estimated_lock: self.estimated_lock,
            estimated_runtime: self.estimated_runtime,
            rollback_difficulty: self.rollback_difficulty,
            safer_alternative: self.safer_alternative,
            recommendation: self.recommendation,
            documentation_url: self.documentation_url,
            confidence: self.confidence,
            probability: self.probability,
        }
    }
}
