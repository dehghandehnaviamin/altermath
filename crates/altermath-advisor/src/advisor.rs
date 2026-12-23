use altermath_core::{Finding, RiskCategory, Severity};

#[derive(Debug, Clone)]
pub struct DeploymentPlan {
    pub steps: Vec<String>,
    pub prerequisites: Vec<String>,
}

pub struct Advisor;

impl Advisor {
    pub fn generate_plan(findings: &[Finding]) -> DeploymentPlan {
        let mut steps = vec![
            "1. Review all findings and confirm rollback procedure".into(),
            "2. Take a database backup or verify PITR is available".into(),
            "3. Run migration on staging with production-like data volume".into(),
        ];

        if findings.iter().any(|f| f.category == RiskCategory::Locking) {
            steps.push("4. Schedule migration during low-traffic window".into());
            steps.push("5. Monitor lock waits and replication lag during execution".into());
        } else {
            steps.push("4. Deploy migration during normal maintenance window".into());
        }

        if findings.iter().any(|f| f.severity == Severity::Critical) {
            steps.push(
                "⚠ Critical risks detected — obtain explicit approval before proceeding".into(),
            );
        }

        let prerequisites = vec![
            "Verified backup within recovery window".into(),
            "Rollback script tested on staging".into(),
            "Application deployment coordinated if breaking changes exist".into(),
        ];

        DeploymentPlan {
            steps,
            prerequisites,
        }
    }

    pub fn top_recommendations(findings: &[Finding], limit: usize) -> Vec<String> {
        findings
            .iter()
            .filter(|f| !f.recommendation.is_empty())
            .take(limit)
            .map(|f| format!("[{}] {}", f.severity.as_str(), f.recommendation))
            .collect()
    }
}
