use mg_core::{AnalysisReport, Result};

pub fn to_sarif(report: &AnalysisReport) -> Result<String> {
    let rules: Vec<serde_json::Value> = report
        .findings
        .iter()
        .enumerate()
        .map(|(i, f)| {
            serde_json::json!({
                "id": format!("MG{:04}", i + 1),
                "name": f.title,
                "shortDescription": { "text": f.title },
                "fullDescription": { "text": f.description },
                "defaultConfiguration": {
                    "level": sarif_level(f.severity)
                }
            })
        })
        .collect();

    let results: Vec<serde_json::Value> = report
        .findings
        .iter()
        .enumerate()
        .map(|(i, f)| {
            serde_json::json!({
                "ruleId": format!("MG{:04}", i + 1),
                "level": sarif_level(f.severity),
                "message": { "text": f.description },
                "locations": [{
                    "physicalLocation": {
                        "artifactLocation": { "uri": f.affected_objects.first().cloned().unwrap_or_default() }
                    }
                }]
            })
        })
        .collect();

    let sarif = serde_json::json!({
        "$schema": "https://raw.githubusercontent.com/oasis-tcs/sarif-spec/master/Schemata/sarif-schema-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "migration_guard",
                    "version": report.version,
                    "informationUri": "https://github.com/migration-guard/migration_guard",
                    "rules": rules
                }
            },
            "results": results
        }]
    });

    serde_json::to_string_pretty(&sarif).map_err(|e| mg_core::Error::Report(e.to_string()))
}

fn sarif_level(severity: mg_core::Severity) -> &'static str {
    match severity {
        mg_core::Severity::Critical | mg_core::Severity::High => "error",
        mg_core::Severity::Medium => "warning",
        mg_core::Severity::Low => "note",
        mg_core::Severity::Info => "none",
    }
}
