use mg_core::Finding;

#[derive(Debug, Clone, Default)]
pub struct CompatibilityAnalysis {
    pub backward_compatible: bool,
    pub forward_compatible: bool,
    pub breaking_changes: Vec<String>,
}

pub fn analyze_compatibility(findings: &[Finding]) -> CompatibilityAnalysis {
    let breaking: Vec<String> = findings
        .iter()
        .filter(|f| f.category == mg_core::RiskCategory::Breaking)
        .map(|f| f.title.clone())
        .collect();

    CompatibilityAnalysis {
        backward_compatible: breaking.is_empty(),
        forward_compatible: breaking.is_empty(),
        breaking_changes: breaking,
    }
}
