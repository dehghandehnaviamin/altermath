use mg_core::{Finding, RollbackDifficulty, Severity};
use mg_parser::ParsedStatement;
use sqlparser::ast::Statement;

#[derive(Debug, Clone, Default)]
pub struct RollbackAnalysis {
    pub difficulty: RollbackDifficulty,
    pub rollback_sql: Vec<String>,
    pub warnings: Vec<String>,
    pub prerequisites: Vec<String>,
}

pub fn analyze_rollback(statements: &[ParsedStatement]) -> RollbackAnalysis {
    let mut analysis = RollbackAnalysis::default();
    let mut has_impossible = false;
    let mut has_manual = false;

    for parsed in statements {
        match &parsed.statement {
            Statement::Drop {
                object_type,
                names,
                ..
            } => {
                if *object_type == sqlparser::ast::ObjectType::Table {
                    for name in names {
                        let table = name
                            .0
                            .iter()
                            .map(|i| i.value.clone())
                            .collect::<Vec<_>>()
                            .join(".");
                        analysis.warnings.push(format!(
                            "DROP TABLE `{table}` cannot be automatically rolled back"
                        ));
                        analysis.prerequisites.push(format!(
                            "Restore `{table}` from backup or point-in-time recovery"
                        ));
                    }
                    has_impossible = true;
                }
            }
            Statement::AlterTable {
                name,
                operations,
                ..
            } => {
                let table = name
                    .0
                    .iter()
                    .map(|i| i.value.clone())
                    .collect::<Vec<_>>()
                    .join(".");
                for op in operations {
                    if matches!(
                        op,
                        sqlparser::ast::AlterTableOperation::DropColumn { .. }
                    ) {
                        analysis.warnings.push(format!(
                            "DROP COLUMN on `{table}` is irreversible without backup"
                        ));
                        has_impossible = true;
                    }
                }
            }
            Statement::CreateTable(create_table) => {
                let table = create_table
                    .name
                    .0
                    .iter()
                    .map(|i| i.value.clone())
                    .collect::<Vec<_>>()
                    .join(".");
                analysis
                    .rollback_sql
                    .push(format!("DROP TABLE IF EXISTS {table};"));
            }
            Statement::CreateIndex(create_index) => {
                if let Some(idx) = &create_index.name {
                    let idx_name = idx
                        .0
                        .iter()
                        .map(|i| i.value.clone())
                        .collect::<Vec<_>>()
                        .join(".");
                    analysis
                        .rollback_sql
                        .push(format!("DROP INDEX IF EXISTS {idx_name};"));
                } else {
                    let table = create_index
                        .table_name
                        .0
                        .iter()
                        .map(|i| i.value.clone())
                        .collect::<Vec<_>>()
                        .join(".");
                    analysis.warnings.push(format!(
                        "Anonymous index on `{table}` — manual rollback required"
                    ));
                    has_manual = true;
                }
            }
            Statement::Truncate { .. } => {
                analysis
                    .warnings
                    .push("TRUNCATE cannot be rolled back without backup".to_string());
                has_impossible = true;
            }
            _ => {}
        }
    }

    analysis.difficulty = if has_impossible {
        RollbackDifficulty::Impossible
    } else if has_manual {
        RollbackDifficulty::Manual
    } else if analysis.rollback_sql.is_empty() {
        RollbackDifficulty::Automatic
    } else {
        RollbackDifficulty::Partial
    };

    analysis
}

pub fn findings_from_rollback(analysis: &RollbackAnalysis) -> Vec<Finding> {
    if analysis.warnings.is_empty() {
        return Vec::new();
    }

    analysis
        .warnings
        .iter()
        .map(|w| {
            Finding::builder()
                .severity(Severity::Medium)
                .category(mg_core::RiskCategory::Rollback)
                .title("Rollback concern")
                .description(w.clone())
                .technical_explanation(w.clone())
                .rollback_difficulty(analysis.difficulty)
                .recommendation(
                    "Prepare rollback scripts and verify backup/recovery procedures before deploying.",
                )
                .confidence(0.85)
                .probability(0.7)
                .build()
        })
        .collect()
}
