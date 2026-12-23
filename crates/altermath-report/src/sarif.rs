use std::collections::BTreeSet;

use altermath_core::{find_rule, AnalysisReport, Finding, Result, Severity};
use serde_json::{json, Value};

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// Renders one or more reports as a single SARIF 2.1.0 run.
pub fn to_sarif(reports: &[AnalysisReport]) -> Result<String> {
    let findings = || reports.iter().flat_map(|report| &report.findings);

    let used: BTreeSet<&str> = findings().map(|f| f.rule_id.as_str()).collect();
    let rules: Vec<Value> = used
        .iter()
        .map(|id| {
            let summary = find_rule(id).map_or(*id, |rule| rule.summary);
            json!({
                "id": id,
                "shortDescription": { "text": summary },
                "fullDescription": { "text": summary },
                "helpUri": format!("{REPOSITORY}/blob/main/docs/rules.md#{id}"),
            })
        })
        .collect();
    let results: Vec<Value> = findings().map(result).collect();

    let sarif = json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "Altermath",
                    "semanticVersion": env!("CARGO_PKG_VERSION"),
                    "informationUri": REPOSITORY,
                    "rules": rules
                }
            },
            "results": results
        }]
    });

    serde_json::to_string_pretty(&sarif).map_err(|e| altermath_core::Error::Report(e.to_string()))
}

fn result(finding: &Finding) -> Value {
    let mut message = format!("{}. {}", finding.title, finding.description);
    if !finding.recommendation.is_empty() {
        message.push(' ');
        message.push_str(&finding.recommendation);
    }

    let mut result = json!({
        "ruleId": finding.rule_id,
        "level": level(finding.severity),
        "message": { "text": message },
        "partialFingerprints": { "altermath/v1": finding.id },
        "properties": {
            "severity": finding.severity.as_str(),
            "category": finding.category.as_str(),
        },
    });
    if let Some(file) = &finding.file {
        result["locations"] = json!([{
            "physicalLocation": {
                "artifactLocation": { "uri": uri(file) },
                "region": { "startLine": finding.line.unwrap_or(1) }
            }
        }]);
    }
    result
}

fn level(severity: Severity) -> &'static str {
    match severity {
        Severity::Critical | Severity::High => "error",
        Severity::Medium => "warning",
        Severity::Low | Severity::Info => "note",
    }
}

/// Turns a path into a URI reference; relative paths stay relative.
fn uri(path: &str) -> String {
    let path = path.replace('\\', "/");
    let path = path.trim_start_matches("./");
    let mut uri = String::new();
    if path.starts_with('/') {
        uri.push_str("file://");
    } else if path.get(1..3) == Some(":/") {
        uri.push_str("file:///");
    }
    for byte in path.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => {
                uri.push(char::from(byte));
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

#[cfg(test)]
mod tests {
    use super::*;
    use altermath_core::DatabaseKind;

    #[test]
    fn paths_become_uris() {
        for (path, expected) in [
            ("db/001.sql", "db/001.sql"),
            ("./db/001.sql", "db/001.sql"),
            ("db\\my file.sql", "db/my%20file.sql"),
            ("/tmp/é.sql", "file:///tmp/%C3%A9.sql"),
            ("C:\\db\\1.sql", "file:///C:/db/1.sql"),
        ] {
            assert_eq!(uri(path), expected);
        }
    }

    #[test]
    fn rules_are_listed_once_and_results_have_a_location() {
        let mut finding = Finding::builder()
            .rule_id("drop-table")
            .severity(Severity::Critical)
            .title("t")
            .build();
        finding.file = Some("a.sql".into());
        finding.line = Some(7);
        let mut report = AnalysisReport::new(DatabaseKind::PostgreSQL, "a.sql");
        report.findings = vec![finding.clone(), finding];

        let sarif: Value =
            serde_json::from_str(&to_sarif(&[report.clone(), report]).unwrap()).unwrap();
        let run = &sarif["runs"][0];
        assert_eq!(run["tool"]["driver"]["rules"].as_array().unwrap().len(), 1);
        assert_eq!(run["results"].as_array().unwrap().len(), 4);
        let result = &run["results"][0];
        assert_eq!(result["ruleId"], "drop-table");
        assert_eq!(result["level"], "error");
        let location = &result["locations"][0]["physicalLocation"];
        assert_eq!(location["artifactLocation"]["uri"], "a.sql");
        assert_eq!(location["region"]["startLine"], 7);
    }
}
