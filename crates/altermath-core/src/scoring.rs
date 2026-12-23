use serde::{Deserialize, Serialize};

use crate::finding::Finding;
use crate::types::{
    DeploymentRecommendation, RiskCategory, RiskLevel, RollbackDifficulty, Severity,
};

/// Scores from 0 to 100. Higher is always safer.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RiskScore {
    /// 100 minus the weight of every finding.
    pub overall: u32,
    /// `overall`, lowered further by findings that lock tables.
    pub deployment: u32,
    /// How easily the migration can be undone.
    pub rollback: u32,
    pub performance: u32,
    pub complexity: u32,
    /// Average confidence of the findings, from 0 to 1.
    pub confidence: f32,
    pub risk_level: RiskLevel,
    pub explanation: String,
}

pub struct ScoringEngine;

impl ScoringEngine {
    pub fn calculate(findings: &[Finding], rollback: RollbackDifficulty) -> RiskScore {
        let count = findings.len() as u32;
        let in_categories = |categories: &[RiskCategory]| {
            findings
                .iter()
                .filter(|f| categories.contains(&f.category))
                .count() as u32
        };
        let deducted: u32 = findings.iter().map(|f| f.severity.weight()).sum();
        let overall = 100u32.saturating_sub(deducted);
        let locking = in_categories(&[RiskCategory::Locking, RiskCategory::Downtime]);
        let slow = in_categories(&[RiskCategory::Performance]);

        RiskScore {
            overall,
            deployment: overall.saturating_sub(10 * locking),
            rollback: match rollback {
                RollbackDifficulty::Automatic => 100,
                RollbackDifficulty::Manual => 70,
                RollbackDifficulty::Partial => 40,
                RollbackDifficulty::Impossible => 0,
            },
            performance: 100u32.saturating_sub(10 * slow),
            complexity: 100u32.saturating_sub(3 * count),
            confidence: if findings.is_empty() {
                1.0
            } else {
                findings.iter().map(|f| f.confidence).sum::<f32>() / count as f32
            },
            risk_level: match overall {
                90.. => RiskLevel::Low,
                70..=89 => RiskLevel::Moderate,
                40..=69 => RiskLevel::High,
                _ => RiskLevel::Critical,
            },
            explanation: format!(
                "Starts at 100 and loses {} for each critical finding, {} for high, {} for \
                 medium, {} for low and {} for info. {count} finding(s) deduct {deducted}.",
                Severity::Critical.weight(),
                Severity::High.weight(),
                Severity::Medium.weight(),
                Severity::Low.weight(),
                Severity::Info.weight(),
            ),
        }
    }

    pub fn deployment_recommendation(
        score: &RiskScore,
        findings: &[Finding],
    ) -> DeploymentRecommendation {
        let has_critical = findings.iter().any(|f| f.severity == Severity::Critical);
        let has_high = findings.iter().any(|f| f.severity == Severity::High);

        if has_critical || score.overall < 40 {
            DeploymentRecommendation::DoNotDeploy
        } else if score.overall < 60 || has_high {
            DeploymentRecommendation::HighRisk
        } else if score.overall < 75 {
            DeploymentRecommendation::ManualReviewRequired
        } else if score.overall < 90 {
            DeploymentRecommendation::SafeWithCaution
        } else {
            DeploymentRecommendation::Safe
        }
    }

    pub fn deployment_reasoning(
        recommendation: DeploymentRecommendation,
        score: &RiskScore,
        findings: &[Finding],
    ) -> String {
        let critical = findings
            .iter()
            .filter(|f| f.severity == Severity::Critical)
            .count();
        let high = findings
            .iter()
            .filter(|f| f.severity == Severity::High)
            .count();

        let score = score.overall;
        let total = findings.len();
        match recommendation {
            DeploymentRecommendation::Safe => {
                format!("Safety score {score}. No blocking issues were found.")
            }
            DeploymentRecommendation::SafeWithCaution => format!(
                "Safety score {score}. Watch the {total} minor finding(s) during deployment."
            ),
            DeploymentRecommendation::ManualReviewRequired => {
                format!("Safety score {score}. {total} finding(s) need a review before deployment.")
            }
            DeploymentRecommendation::HighRisk => format!(
                "Safety score {score} with {high} high finding(s). Deploy only with explicit \
                 approval and a rollback plan."
            ),
            DeploymentRecommendation::DoNotDeploy => format!(
                "Safety score {score} with {critical} critical and {high} high finding(s). \
                 Redesign the migration before it reaches production."
            ),
        }
    }
}
