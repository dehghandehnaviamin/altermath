//! Integration tests for migration_guard analysis pipeline.

use mg_core::{DeploymentRecommendation, Severity};
use mg_engine::AnalysisPipeline;
use mg_parser::{load_migration, load_migrations_from_dir};

#[test]
fn detects_drop_column_as_critical() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/unsafe/001_drop_column.sql");
    let input = load_migration(&path, mg_core::DatabaseKind::PostgreSQL).unwrap();
    let pipeline = AnalysisPipeline::new(mg_core::Config::default());
    let report = pipeline.analyze(&input).unwrap();

    assert!(report
        .findings
        .iter()
        .any(|f| f.severity == Severity::Critical));
    assert!(matches!(
        report.deployment_recommendation,
        DeploymentRecommendation::DoNotDeploy | DeploymentRecommendation::HighRisk
    ));
}

#[test]
fn safe_migration_has_high_score() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/safe/001_add_column.sql");
    let input = load_migration(&path, mg_core::DatabaseKind::PostgreSQL).unwrap();
    let pipeline = AnalysisPipeline::new(mg_core::Config::default());
    let report = pipeline.analyze(&input).unwrap();

    assert!(report.score.overall >= 70);
}

#[test]
fn compare_detects_schema_changes() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/schemas");
    let before = base.join("before.sql");
    let after = base.join("after.sql");

    let before_content = std::fs::read_to_string(&before).unwrap();
    let after_content = std::fs::read_to_string(&after).unwrap();
    let (before_input, after_input) = mg_parser::migration::load_from_strings(
        &before_content,
        &after_content,
        mg_core::DatabaseKind::PostgreSQL,
    )
    .unwrap();

    let pipeline = AnalysisPipeline::new(mg_core::Config::default());
    let report = pipeline.compare(&before_input, &after_input).unwrap();

    assert!(!report.findings.is_empty() || report.statistics.total_statements > 0);
}

#[test]
fn loads_migration_directory() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/safe");
    let input = load_migrations_from_dir(&dir, mg_core::DatabaseKind::PostgreSQL).unwrap();
    assert!(!input.statements.is_empty());
}

#[test]
fn scoring_engine_reduces_score_for_critical() {
    use mg_core::{Finding, RiskCategory, RollbackDifficulty, ScoringEngine};

    let findings = vec![Finding::builder()
        .severity(Severity::Critical)
        .category(RiskCategory::DataLoss)
        .title("DROP COLUMN users.email")
        .rollback_difficulty(RollbackDifficulty::Impossible)
        .build()];

    let score = ScoringEngine::calculate(&findings);
    assert!(score.overall < 70);
}
