use mg_core::{AnalysisReport, Result};

pub fn to_csv(report: &AnalysisReport) -> Result<String> {
    let mut csv = String::from(
        "severity,category,title,description,recommendation,confidence,probability\n",
    );

    for f in &report.findings {
        csv.push_str(&format!(
            "{},{},{},{},{},{},{}\n",
            f.severity.as_str(),
            f.category.as_str(),
            escape_csv(&f.title),
            escape_csv(&f.description),
            escape_csv(&f.recommendation),
            f.confidence,
            f.probability
        ));
    }

    Ok(csv)
}

fn escape_csv(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}
