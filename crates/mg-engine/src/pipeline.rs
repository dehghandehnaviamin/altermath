use mg_analysis::{
    analyze_compatibility, analyze_locks, analyze_rollback, analyze_zero_downtime,
    enrich_findings_with_locks, findings_from_rollback,
};
use mg_core::{
    AnalysisReport, Config, MigrationStep, Result, ScoringEngine,
};
use mg_parser::MigrationInput;
use mg_risk::RiskEngine;
use mg_schema::{build_schema_from_statements, diff_schemas, SchemaChangeKind};

pub struct AnalysisPipeline {
    config: Config,
}

impl AnalysisPipeline {
    pub fn new(config: Config) -> Self {
        Self { config }
    }

    pub fn analyze(&self, input: &MigrationInput) -> Result<AnalysisReport> {
        let mut report = AnalysisReport::new(input.database, &input.source);

        report.migration_steps = input
            .statements
            .iter()
            .map(|s| MigrationStep {
                index: s.index,
                sql: s.sql.clone(),
                file: s.file.clone(),
                line: s.line,
            })
            .collect();

        let risk_engine = RiskEngine::new(input.database, self.config.rules.clone());
        let mut findings = risk_engine.analyze_statements(&input.statements);

        let locks = analyze_locks(&input.statements);
        enrich_findings_with_locks(&mut findings, &locks);

        let rollback = analyze_rollback(&input.statements);
        findings.extend(findings_from_rollback(&rollback));

        let _compatibility = analyze_compatibility(&findings);

        // Schema diff findings are added via compare()
        let _ = _schema_diff_findings;

        report.findings = findings;
        report.zero_downtime = analyze_zero_downtime(&input.statements, &report.findings);

        report.score = ScoringEngine::calculate(&report.findings);
        report.deployment_recommendation =
            ScoringEngine::deployment_recommendation(&report.score, &report.findings);
        report.deployment_reasoning = ScoringEngine::deployment_reasoning(
            report.deployment_recommendation,
            &report.score,
            &report.findings,
        );

        report.compute_statistics();
        Ok(report)
    }

    pub fn compare(
        &self,
        before: &MigrationInput,
        after: &MigrationInput,
    ) -> Result<AnalysisReport> {
        let before_schema = build_schema_from_statements(&before.statements);
        let after_schema = build_schema_from_statements(&after.statements);
        let changes = diff_schemas(&before_schema, &after_schema);

        let mut report = self.analyze(after)?;
        report.source = format!("compare: {} → {}", before.source, after.source);

        for change in changes {
            if let Some(finding) = change_to_finding(&change, after.database) {
                report.findings.push(finding);
            }
        }

        report.score = ScoringEngine::calculate(&report.findings);
        report.deployment_recommendation =
            ScoringEngine::deployment_recommendation(&report.score, &report.findings);
        report.deployment_reasoning = ScoringEngine::deployment_reasoning(
            report.deployment_recommendation,
            &report.score,
            &report.findings,
        );
        report.compute_statistics();

        Ok(report)
    }
}

fn _schema_diff_findings(
    _statements: &[mg_parser::ParsedStatement],
    _database: mg_core::DatabaseKind,
) -> Vec<mg_core::Finding> {
    Vec::new()
}

fn change_to_finding(
    change: &mg_schema::SchemaChange,
    database: mg_core::DatabaseKind,
) -> Option<mg_core::Finding> {
    use mg_core::{RiskCategory, RollbackDifficulty, Severity};

    let (severity, category, title) = match change.kind {
        SchemaChangeKind::TableRemoved => (
            Severity::Critical,
            RiskCategory::DataLoss,
            format!("Table removed: {}", change.object),
        ),
        SchemaChangeKind::ColumnRemoved => (
            Severity::Critical,
            RiskCategory::DataLoss,
            format!("Column removed: {}", change.object),
        ),
        SchemaChangeKind::ColumnTypeChanged => (
            Severity::High,
            RiskCategory::Breaking,
            format!("Column type changed: {}", change.object),
        ),
        SchemaChangeKind::ColumnNullableChanged => (
            Severity::Medium,
            RiskCategory::Integrity,
            format!("Nullable constraint changed: {}", change.object),
        ),
        SchemaChangeKind::TableAdded => (
            Severity::Info,
            RiskCategory::Information,
            format!("Table added: {}", change.object),
        ),
        SchemaChangeKind::ColumnAdded => (
            Severity::Low,
            RiskCategory::Information,
            format!("Column added: {}", change.object),
        ),
        SchemaChangeKind::IndexAdded => (
            Severity::Info,
            RiskCategory::Performance,
            format!("Index added: {}", change.object),
        ),
        SchemaChangeKind::IndexRemoved => (
            Severity::Medium,
            RiskCategory::Performance,
            format!("Index removed: {}", change.object),
        ),
        _ => return None,
    };

    Some(
        mg_core::Finding::builder()
            .severity(severity)
            .category(category)
            .database(database)
            .affected_objects(vec![change.object.clone()])
            .title(title)
            .description(change.details.clone())
            .technical_explanation(change.details.clone())
            .rollback_difficulty(RollbackDifficulty::Manual)
            .recommendation("Review schema diff and coordinate application deployment.")
            .confidence(0.85)
            .probability(0.7)
            .build(),
    )
}
