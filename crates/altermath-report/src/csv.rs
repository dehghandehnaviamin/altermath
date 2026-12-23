use altermath_core::{AnalysisReport, Result};

/// One row per finding.
pub fn to_csv(report: &AnalysisReport) -> Result<String> {
    let mut csv = String::from(
        "rule_id,severity,category,file,line,title,description,recommendation,confidence,probability\n",
    );
    for f in &report.findings {
        let row = [
            f.rule_id.clone(),
            f.severity.as_str().to_string(),
            f.category.as_str().to_string(),
            f.file.clone().unwrap_or_default(),
            f.line.map(|line| line.to_string()).unwrap_or_default(),
            f.title.clone(),
            f.description.clone(),
            f.recommendation.clone(),
            f.confidence.to_string(),
            f.probability.to_string(),
        ];
        csv.push_str(&row.map(|field| escape(&field)).join(","));
        csv.push('\n');
    }
    Ok(csv)
}

fn escape(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use altermath_core::{DatabaseKind, Finding};

    #[test]
    fn quotes_fields_that_need_it() {
        let mut report = AnalysisReport::new(DatabaseKind::PostgreSQL, "a.sql");
        report.findings = vec![Finding::builder()
            .rule_id("drop-table")
            .title("a, \"b\"")
            .build()];
        let csv = to_csv(&report).unwrap();
        let row = csv.lines().nth(1).unwrap();
        assert!(row.starts_with("drop-table,INFO,INFORMATION,,,\"a, \"\"b\"\"\","));
    }
}
