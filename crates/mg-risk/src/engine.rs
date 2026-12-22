use mg_core::{DatabaseKind, Finding, RiskCategory, RollbackDifficulty, Severity};
use mg_parser::ParsedStatement;
use sqlparser::ast::{ObjectName, Statement};

use crate::rules::{
    analyze_alter_table, analyze_create_index, analyze_delete, analyze_drop, analyze_truncate,
    analyze_update,
};

pub struct RiskEngine {
    database: DatabaseKind,
    config: mg_core::RulesConfig,
}

impl RiskEngine {
    pub fn new(database: DatabaseKind, config: mg_core::RulesConfig) -> Self {
        Self { database, config }
    }

    pub fn analyze_statements(&self, statements: &[ParsedStatement]) -> Vec<Finding> {
        let mut findings = Vec::new();

        for stmt in statements {
            findings.extend(self.analyze_statement(stmt));
        }

        findings
    }

    fn analyze_statement(&self, parsed: &ParsedStatement) -> Vec<Finding> {
        let sql_upper = parsed.sql.to_uppercase();
        let is_concurrent = sql_upper.contains("CONCURRENTLY");

        match &parsed.statement {
            Statement::Drop {
                object_type,
                names,
                if_exists,
                ..
            } => analyze_drop(
                parsed,
                object_type,
                names,
                *if_exists,
                self.database,
                &self.config,
            ),
            Statement::Truncate { table_names, .. } => {
                let names: Vec<ObjectName> = table_names.iter().map(|t| t.name.clone()).collect();
                analyze_truncate(parsed, &names, self.database, &self.config)
            }
            Statement::Delete(delete) => {
                analyze_delete(parsed, delete.selection.as_ref(), self.database)
            }
            Statement::Update { selection, .. } => {
                analyze_update(parsed, selection.as_ref(), self.database)
            }
            Statement::AlterTable {
                name, operations, ..
            } => analyze_alter_table(parsed, name, operations, self.database),
            Statement::CreateIndex(create_index) => analyze_create_index(
                parsed,
                create_index.name.as_ref(),
                &create_index.table_name,
                create_index.unique,
                is_concurrent || create_index.concurrently,
                self.database,
                &self.config,
            ),
            _ => {
                if sql_upper.contains("DROP COLUMN") {
                    schema_change_findings(parsed, self.database)
                } else {
                    Vec::new()
                }
            }
        }
    }
}

fn schema_change_findings(parsed: &ParsedStatement, database: DatabaseKind) -> Vec<Finding> {
    vec![Finding::builder()
        .rule_id("drop-column")
        .severity(Severity::Critical)
        .category(RiskCategory::DataLoss)
        .database(database)
        .sql_statement(parsed.sql.clone())
        .migration_step(parsed.index)
        .title("DROP COLUMN detected")
        .description(
            "Removing a column permanently destroys data stored in that column.",
        )
        .technical_explanation(
            "DROP COLUMN removes the column definition and all row values. \
             PostgreSQL may rewrite the entire table, acquiring an ACCESS EXCLUSIVE lock.",
        )
        .operational_impact("Table may be locked for the duration of a full table rewrite.")
        .production_impact(
            "Applications reading or writing the column will fail immediately after deployment.",
        )
        .estimated_lock("Heavy to Exclusive — seconds to hours depending on table size")
        .estimated_runtime("Proportional to table row count and width")
        .rollback_difficulty(RollbackDifficulty::Impossible)
        .safer_alternative(
            "1. Stop writing to the column in application code\n\
             2. Deploy application changes\n\
             3. Verify column is unused\n\
             4. Remove column in a later migration with backup",
        )
        .recommendation(
            "Use the expand/contract pattern: deprecate the column, deploy, then remove in a follow-up release.",
        )
        .documentation_url(
            "https://www.postgresql.org/docs/current/ddl-alter.html#DDL-ALTER-REMOVING-COLUMN",
        )
        .confidence(0.95)
        .probability(1.0)
        .build()]
}
