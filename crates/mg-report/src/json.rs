use mg_core::{AnalysisReport, Result};

pub fn to_json(report: &AnalysisReport) -> Result<String> {
    serde_json::to_string_pretty(report).map_err(|e| mg_core::Error::Report(e.to_string()))
}

pub fn to_json_compact(report: &AnalysisReport) -> Result<String> {
    serde_json::to_string(report).map_err(|e| mg_core::Error::Report(e.to_string()))
}
