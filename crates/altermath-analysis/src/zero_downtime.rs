use altermath_core::{Finding, RiskCategory, Severity, ZeroDowntimeAnalysis};

/// Judges from the findings whether the migration can run while old and new
/// application versions are both serving traffic.
pub fn analyze_zero_downtime(findings: &[Finding]) -> ZeroDowntimeAnalysis {
    let mut analysis = ZeroDowntimeAnalysis::default();

    for finding in findings {
        if finding.severity.weight() < Severity::Medium.weight() {
            continue;
        }
        match finding.category {
            // The previous application version stops working.
            RiskCategory::DataLoss | RiskCategory::Breaking => {
                analysis.expand_contract_compatible = false;
                incompatible(&mut analysis);
            }
            RiskCategory::Integrity | RiskCategory::Compatibility => incompatible(&mut analysis),
            RiskCategory::Locking | RiskCategory::Downtime => {
                analysis.online_schema_change_possible = false;
            }
            _ => continue,
        }
        analysis
            .violations
            .push(if finding.sql_statement.is_empty() {
                // Schema differences do not belong to a statement.
                finding.title.clone()
            } else {
                format!("Step {}: {}", finding.migration_step + 1, finding.title)
            });
        if !finding.recommendation.is_empty()
            && !analysis.suggestions.contains(&finding.recommendation)
        {
            analysis.suggestions.push(finding.recommendation.clone());
        }
    }
    analysis
}

fn incompatible(analysis: &mut ZeroDowntimeAnalysis) {
    analysis.backward_compatible = false;
    analysis.rolling_deployment_compatible = false;
    analysis.blue_green_compatible = false;
    analysis.canary_compatible = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn analyze(category: RiskCategory, severity: Severity) -> ZeroDowntimeAnalysis {
        analyze_zero_downtime(&[Finding::builder()
            .category(category)
            .severity(severity)
            .title("t")
            .sql_statement("s")
            .recommendation("r")
            .build()])
    }

    #[test]
    fn breaking_changes_rule_out_a_rolling_deployment() {
        let analysis = analyze(RiskCategory::Breaking, Severity::High);
        assert!(!analysis.rolling_deployment_compatible);
        assert!(!analysis.expand_contract_compatible);
        assert!(analysis.online_schema_change_possible);
        assert_eq!(analysis.violations, ["Step 1: t"]);
        assert_eq!(analysis.suggestions, ["r"]);
    }

    #[test]
    fn locks_only_rule_out_an_online_change() {
        let analysis = analyze(RiskCategory::Locking, Severity::Medium);
        assert!(analysis.rolling_deployment_compatible);
        assert!(!analysis.online_schema_change_possible);
    }

    #[test]
    fn minor_findings_are_no_violation() {
        let analysis = analyze(RiskCategory::Locking, Severity::Low);
        assert!(analysis.online_schema_change_possible);
        assert!(analysis.violations.is_empty());
    }
}
