use altermath_core::report::SCHEMA_VERSION;
use altermath_core::{AnalysisReport, Error, Result};

pub fn to_json(report: &AnalysisReport) -> Result<String> {
    serde_json::to_string_pretty(report).map_err(|e| Error::Report(e.to_string()))
}

/// Reads a report written by [`to_json`].
pub fn from_json(content: &str) -> Result<AnalysisReport> {
    let value: serde_json::Value = serde_json::from_str(content)
        .map_err(|e| Error::Report(format!("not a JSON report: {e}")))?;
    let version = &value["schema_version"];
    if *version != SCHEMA_VERSION {
        return Err(Error::Report(format!(
            "unsupported schema_version {version}, this version of Altermath reads \
             {SCHEMA_VERSION}"
        )));
    }
    serde_json::from_value(value).map_err(|e| Error::Report(format!("invalid report: {e}")))
}
