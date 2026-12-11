use serde::{Deserialize, Serialize};

use crate::finding::Finding;
use crate::types::{DeploymentRecommendation, RiskLevel, Severity};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RiskScore {
    pub overall: u32,
    pub safety: u32,
    pub deployment: u32,
    pub rollback: u32,
    pub performance: u32,
    pub complexity: u32,
    pub confidence: f32,
    pub risk_level: RiskLevel,
    pub explanation: String,
}

pub struct ScoringEngine;

impl ScoringEngine {
    pub fn calculate(findings: &[Finding]) -> RiskScore {
        let mut score = 100u32;
        let mut rollback_penalty = 0u32;
        let mut performance_penalty = 0u32;
        let mut lock_penalty = 0u32;

        for finding in findings {
            score = score.saturating_sub(finding.severity.weight());

            match finding.severity {
                Severity::Critical => {
                    rollback_penalty = rollback_penalty.saturating_add(30);
                    lock_penalty = lock_penalty.saturating_add(20);
                }
                Severity::High => {
                    rollback_penalty = rollback_penalty.saturating_add(15);
                    lock_penalty = lock_penalty.saturating_add(10);
                }
                _ => {}
            }

            if finding.category == crate::types::RiskCategory::Performance {
                performance_penalty = performance_penalty.saturating_add(10);
            }
            if finding.category == crate::types::RiskCategory::Locking {
                lock_penalty = lock_penalty.saturating_add(15);
            }
        }

        let safety = score;
        let deployment = score.saturating_sub(lock_penalty / 2);
        let rollback = 100u32.saturating_sub(rollback_penalty);
        let performance = 100u32.saturating_sub(performance_penalty);
        let complexity = 100u32.saturating_sub((findings.len() as u32).saturating_mul(3));

        let avg_confidence = if findings.is_empty() {
            1.0
        } else {
            findings.iter().map(|f| f.confidence).sum::<f32>() / findings.len() as f32
        };

        let risk_level = match score {
            90..=100 => RiskLevel::Low,
            70..=89 => RiskLevel::Moderate,
            40..=69 => RiskLevel::High,
            _ => RiskLevel::Critical,
        };

        let explanation = format!(
            "Score starts at 100. Deducted {} points from {} findings. \
             Rollback penalty: {}, lock penalty: {}, performance penalty: {}.",
            100 - score,
            findings.len(),
            rollback_penalty,
            lock_penalty,
            performance_penalty
        );

        RiskScore {
            overall: score,
            safety,
            deployment,
            rollback,
            performance,
            complexity,
            confidence: avg_confidence,
            risk_level,
            explanation,
        }
    }

    pub fn deployment_recommendation(score: &RiskScore, findings: &[Finding]) -> DeploymentRecommendation {
        let has_critical = findings
            .iter()
            .any(|f| f.severity == Severity::Critical);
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

        match recommendation {
            DeploymentRecommendation::Safe => format!(
                "Overall risk score is {} with no blocking issues. Migration appears safe for production deployment.",
                score.overall
            ),
            DeploymentRecommendation::SafeWithCaution => format!(
                "Risk score is {}. {} medium/low findings warrant monitoring during deployment.",
                score.overall,
                findings.len()
            ),
            DeploymentRecommendation::ManualReviewRequired => format!(
                "Risk score is {}. {} high-severity and {} total findings require DBA review before deployment.",
                score.overall, high, findings.len()
            ),
            DeploymentRecommendation::HighRisk => format!(
                "Risk score is {} with {} critical and {} high findings. Deploy only with explicit approval and rollback plan.",
                score.overall, critical, high
            ),
            DeploymentRecommendation::DoNotDeploy => format!(
                "Risk score is {} with {} critical findings. This migration should not reach production without redesign.",
                score.overall, critical
            ),
        }
    }
}
