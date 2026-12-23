//! Integration tests for altermath analysis pipeline.

use altermath_core::{DeploymentRecommendation, Severity};
use altermath_engine::AnalysisPipeline;
use altermath_parser::{load_migration, load_migrations_from_dir};

#[test]
fn detects_drop_column_as_critical() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/unsafe/001_drop_column.sql");
    let input = load_migration(&path, altermath_core::DatabaseKind::PostgreSQL).unwrap();
    let pipeline = AnalysisPipeline::new(altermath_core::Config::default());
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
    let input = load_migration(&path, altermath_core::DatabaseKind::PostgreSQL).unwrap();
    let pipeline = AnalysisPipeline::new(altermath_core::Config::default());
    let report = pipeline.analyze(&input).unwrap();

    assert!(report.score.overall >= 70);
}

#[test]
fn compare_detects_schema_changes() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/schemas");
    let before = base.join("before.sql");
    let after = base.join("after.sql");

    let database = altermath_core::DatabaseKind::PostgreSQL;
    let before_input = load_migration(&before, database).unwrap();
    let after_input = load_migration(&after, database).unwrap();

    let pipeline = AnalysisPipeline::new(altermath_core::Config::default());
    let report = pipeline.compare(&before_input, &after_input).unwrap();

    let ids: Vec<&str> = report.findings.iter().map(|f| f.rule_id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "diff-column-added",
            "diff-column-removed",
            "diff-index-added"
        ]
    );
}

#[test]
fn loads_migration_directory() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/safe");
    let input = load_migrations_from_dir(&dir, altermath_core::DatabaseKind::PostgreSQL).unwrap();
    assert!(!input.statements.is_empty());
}

#[test]
fn scoring_engine_reduces_score_for_critical() {
    use altermath_core::{Finding, RiskCategory, RollbackDifficulty, ScoringEngine};

    let findings = vec![Finding::builder()
        .severity(Severity::Critical)
        .category(RiskCategory::DataLoss)
        .title("DROP COLUMN users.email")
        .rollback_difficulty(RollbackDifficulty::Impossible)
        .build()];

    let score = ScoringEngine::calculate(&findings, RollbackDifficulty::Impossible);
    assert!(score.overall < 70);
}

#[test]
fn compare_names_statements_it_could_not_follow() {
    use altermath_parser::MigrationInput;

    let database = altermath_core::DatabaseKind::PostgreSQL;
    let before = MigrationInput::from_sql("CREATE TABLE a (id INT)", database, "before.sql");
    let after = MigrationInput::from_sql(
        "CREATE TABLE a (id INT); ALTER TABLE a SPLIT id;",
        database,
        "after.sql",
    );
    let report = AnalysisPipeline::new(altermath_core::Config::default())
        .compare(&before, &after)
        .unwrap();
    assert_eq!(report.findings.len(), 1);
    assert_eq!(report.findings[0].rule_id, "unparsed-statement");
    assert_eq!(report.findings[0].file.as_deref(), Some("after.sql"));
}
