use mg_core::{DatabaseKind, Finding, RiskCategory, RollbackDifficulty, Severity};
use mg_parser::ParsedStatement;
use sqlparser::ast::{AlterColumnOperation, AlterTableOperation, Expr, ObjectName, ObjectType};

pub fn analyze_drop(
    parsed: &ParsedStatement,
    object_type: &ObjectType,
    names: &[ObjectName],
    if_exists: bool,
    database: DatabaseKind,
    config: &mg_core::RulesConfig,
) -> Vec<Finding> {
    let mut findings = Vec::new();

    let objects: Vec<String> = names
        .iter()
        .map(|n| {
            n.0.iter()
                .map(|i| i.value.clone())
                .collect::<Vec<_>>()
                .join(".")
        })
        .collect();

    match object_type {
        ObjectType::Table => {
            let severity = if config.disallow_drop_table {
                Severity::Critical
            } else {
                Severity::High
            };

            for obj in &objects {
                findings.push(
                    Finding::builder()
                        .rule_id("drop-table")
                        .severity(severity)
                        .category(RiskCategory::DataLoss)
                        .database(database)
                        .sql_statement(parsed.sql.clone())
                        .migration_step(parsed.index)
                        .affected_objects(vec![format!("table:{obj}")])
                        .title(format!("DROP TABLE {obj}"))
                        .description(format!(
                            "Dropping table `{obj}` permanently removes all data and dependent objects."
                        ))
                        .technical_explanation(
                            "DROP TABLE removes the table, its indexes, triggers, and rules. \
                             CASCADE will also drop dependent views and foreign keys.",
                        )
                        .operational_impact(
                            "Requires ACCESS EXCLUSIVE lock. Dependent queries will fail.",
                        )
                        .production_impact(
                            "All application code referencing this table will fail immediately.",
                        )
                        .estimated_lock("Exclusive — brief metadata lock, instant if CASCADE")
                        .estimated_runtime("Milliseconds for metadata; CASCADE may take longer")
                        .rollback_difficulty(RollbackDifficulty::Impossible)
                        .safer_alternative(format!(
                            "1. Rename table to `{obj}_deprecated`\n\
                             2. Deploy application to stop using it\n\
                             3. Archive data to cold storage\n\
                             4. Drop in a later release"
                        ))
                        .recommendation(
                            "Archive the table first. Verify no application references remain.",
                        )
                        .documentation_url("https://www.postgresql.org/docs/current/sql-droptable.html")
                        .confidence(0.98)
                        .probability(1.0)
                        .build(),
                );
            }
        }
        ObjectType::Index => {
            for obj in &objects {
                findings.push(
                    Finding::builder()
                        .rule_id("drop-index")
                        .severity(Severity::Medium)
                        .category(RiskCategory::Performance)
                        .database(database)
                        .sql_statement(parsed.sql.clone())
                        .migration_step(parsed.index)
                        .affected_objects(vec![format!("index:{obj}")])
                        .title(format!("DROP INDEX {obj}"))
                        .description(format!(
                            "Removing index `{obj}` may degrade query performance."
                        ))
                        .technical_explanation(
                            "Queries that relied on this index will use sequential scans.",
                        )
                        .operational_impact("Minimal lock during index drop.")
                        .production_impact("Read queries may become significantly slower.")
                        .estimated_lock("Light — SHARE UPDATE EXCLUSIVE")
                        .estimated_runtime("Seconds")
                        .rollback_difficulty(RollbackDifficulty::Manual)
                        .safer_alternative(format!(
                            "Recreate index: CREATE INDEX CONCURRENTLY {obj} ON ..."
                        ))
                        .recommendation(
                            "Verify query plans before and after. Keep rollback SQL ready.",
                        )
                        .documentation_url(
                            "https://www.postgresql.org/docs/current/sql-dropindex.html",
                        )
                        .confidence(0.9)
                        .probability(0.8)
                        .build(),
                );
            }
        }
        _ => {}
    }

    // MySQL has no DROP INDEX IF EXISTS.
    let if_exists_available =
        !(database == DatabaseKind::MySQL && matches!(object_type, ObjectType::Index));
    if config.require_if_exists && !if_exists && if_exists_available {
        findings.push(
            Finding::builder()
                .rule_id("drop-without-if-exists")
                .severity(Severity::Low)
                .category(RiskCategory::Compatibility)
                .database(database)
                .sql_statement(parsed.sql.clone())
                .migration_step(parsed.index)
                .title(format!(
                    "DROP {object_type} without IF EXISTS: {}",
                    objects.join(", ")
                ))
                .description("The statement fails if the object has already been removed.")
                .technical_explanation(
                    "Without IF EXISTS a re-run or a drifted environment aborts the migration.",
                )
                .operational_impact("Migration may stop partway through.")
                .production_impact("Deployment is interrupted if the object is missing.")
                .rollback_difficulty(RollbackDifficulty::Automatic)
                .safer_alternative(format!(
                    "DROP {object_type} IF EXISTS {}",
                    objects.join(", ")
                ))
                .recommendation("Add IF EXISTS so the migration can be re-run.")
                .confidence(0.95)
                .probability(0.2)
                .build(),
        );
    }

    findings
}

pub fn analyze_truncate(
    parsed: &ParsedStatement,
    table_names: &[ObjectName],
    database: DatabaseKind,
    config: &mg_core::RulesConfig,
) -> Vec<Finding> {
    if !config.disallow_truncate {
        return Vec::new();
    }

    table_names
        .iter()
        .map(|name| {
            let table = name
                .0
                .iter()
                .map(|i| i.value.clone())
                .collect::<Vec<_>>()
                .join(".");
            Finding::builder()
                .rule_id("truncate-table")
                .severity(Severity::Critical)
                .category(RiskCategory::DataLoss)
                .database(database)
                .sql_statement(parsed.sql.clone())
                .migration_step(parsed.index)
                .affected_objects(vec![format!("table:{table}")])
                .title(format!("TRUNCATE TABLE {table}"))
                .description(format!(
                    "TRUNCATE removes all rows from `{table}` instantly and cannot be rolled back in most configurations."
                ))
                .technical_explanation(
                    "TRUNCATE is DDL that deallocates data pages. It bypasses row-level triggers by default \
                     and acquires ACCESS EXCLUSIVE lock.",
                )
                .operational_impact("Blocks all reads and writes on the table.")
                .production_impact("Complete data loss for all rows in the table.")
                .estimated_lock("Exclusive")
                .estimated_runtime("Fast, but blocking")
                .rollback_difficulty(RollbackDifficulty::Impossible)
                .safer_alternative("Use batched DELETE with WHERE clause and verify row counts.")
                .recommendation(
                    "Never TRUNCATE production tables without explicit approval and backup.",
                )
                .documentation_url("https://www.postgresql.org/docs/current/sql-truncate.html")
                .confidence(0.99)
                .probability(1.0)
                .build()
        })
        .collect()
}

pub fn analyze_delete(
    parsed: &ParsedStatement,
    selection: Option<&Expr>,
    database: DatabaseKind,
) -> Vec<Finding> {
    if selection.is_some() {
        return Vec::new();
    }

    vec![Finding::builder()
        .rule_id("delete-without-where")
        .severity(Severity::Critical)
        .category(RiskCategory::DataLoss)
        .database(database)
        .sql_statement(parsed.sql.clone())
        .migration_step(parsed.index)
        .title("DELETE without WHERE clause")
        .description("Unqualified DELETE removes all rows from the target table.")
        .technical_explanation(
            "DELETE without WHERE affects every row. On large tables this causes long transactions \
             and replication lag.",
        )
        .operational_impact("Long-running transaction, WAL bloat, replication delay.")
        .production_impact("All data in the target table will be deleted.")
        .estimated_lock("Row-level locks on all rows")
        .estimated_runtime("Proportional to table size")
        .rollback_difficulty(RollbackDifficulty::Partial)
        .safer_alternative("Add a WHERE clause. Use batched deletes for large tables.")
        .recommendation("Always include a WHERE clause. Test on a staging copy first.")
        .documentation_url("https://www.postgresql.org/docs/current/sql-delete.html")
        .confidence(0.99)
        .probability(1.0)
        .build()]
}

pub fn analyze_update(
    parsed: &ParsedStatement,
    selection: Option<&Expr>,
    database: DatabaseKind,
) -> Vec<Finding> {
    if selection.is_some() {
        return Vec::new();
    }

    vec![Finding::builder()
        .rule_id("update-without-where")
        .severity(Severity::High)
        .category(RiskCategory::DataLoss)
        .database(database)
        .sql_statement(parsed.sql.clone())
        .migration_step(parsed.index)
        .title("UPDATE without WHERE clause")
        .description("Unqualified UPDATE modifies every row in the target table.")
        .technical_explanation(
            "Mass UPDATE can trigger table bloat, index updates, and long-running locks.",
        )
        .operational_impact("High IO, replication lag, autovacuum pressure.")
        .production_impact(
            "All rows will be modified, potentially breaking application invariants.",
        )
        .estimated_lock("Row-level locks on all rows")
        .estimated_runtime("Proportional to table size")
        .rollback_difficulty(RollbackDifficulty::Partial)
        .safer_alternative("Add WHERE clause. Batch updates in chunks with LIMIT.")
        .recommendation("Scope updates with WHERE. Run during maintenance window for large tables.")
        .documentation_url("https://www.postgresql.org/docs/current/sql-update.html")
        .confidence(0.95)
        .probability(0.9)
        .build()]
}

pub fn analyze_alter_table(
    parsed: &ParsedStatement,
    name: &ObjectName,
    operations: &[AlterTableOperation],
    database: DatabaseKind,
) -> Vec<Finding> {
    let table = name
        .0
        .iter()
        .map(|i| i.value.clone())
        .collect::<Vec<_>>()
        .join(".");

    let mut findings = Vec::new();

    for op in operations {
        match op {
            AlterTableOperation::DropColumn { column_name, .. } => {
                findings.push(
                    Finding::builder()
                        .rule_id("drop-column")
                        .severity(Severity::Critical)
                        .category(RiskCategory::DataLoss)
                        .database(database)
                        .sql_statement(parsed.sql.clone())
                        .migration_step(parsed.index)
                        .affected_objects(vec![
                            format!("table:{table}"),
                            format!("column:{table}.{}", column_name.value),
                        ])
                        .title(format!("DROP COLUMN {}.{}", table, column_name.value))
                        .description(format!(
                            "Removing column `{}` from `{}` permanently destroys stored data.",
                            column_name.value, table
                        ))
                        .technical_explanation(
                            "DROP COLUMN is irreversible without backup. May trigger full table rewrite.",
                        )
                        .operational_impact("ACCESS EXCLUSIVE lock during rewrite.")
                        .production_impact("Clients using this column will error.")
                        .estimated_lock("Heavy to Exclusive")
                        .estimated_runtime("Depends on table size")
                        .rollback_difficulty(RollbackDifficulty::Impossible)
                        .safer_alternative(
                            "Deprecate column in application, deploy, verify unused, remove later.",
                        )
                        .recommendation("Follow expand/contract migration pattern.")
                        .documentation_url("https://www.postgresql.org/docs/current/ddl-alter.html")
                        .confidence(0.96)
                        .probability(1.0)
                        .build(),
                );
            }
            AlterTableOperation::AlterColumn {
                column_name,
                op: AlterColumnOperation::SetDataType { data_type, .. },
            } => {
                findings.push(
                    Finding::builder()
                        .rule_id("alter-column-type")
                        .severity(Severity::High)
                        .category(RiskCategory::Breaking)
                        .database(database)
                        .sql_statement(parsed.sql.clone())
                        .migration_step(parsed.index)
                        .affected_objects(vec![format!("column:{table}.{}", column_name.value)])
                        .title(format!(
                            "ALTER COLUMN type on {}.{}",
                            table, column_name.value
                        ))
                        .description(format!(
                            "Changing column type to {} may fail or cause data truncation.",
                            data_type
                        ))
                        .technical_explanation(
                            "Type changes may require table rewrite and cast existing values. \
                                 Incompatible casts will fail the migration.",
                        )
                        .operational_impact("Table rewrite with ACCESS EXCLUSIVE lock.")
                        .production_impact(
                            "Application may receive different types. Existing data may be lost.",
                        )
                        .estimated_lock("Exclusive during rewrite")
                        .estimated_runtime("Proportional to table size")
                        .rollback_difficulty(RollbackDifficulty::Manual)
                        .safer_alternative(
                            "Add new column, backfill, dual-write, switch reads, drop old column.",
                        )
                        .recommendation("Test cast behavior on production-sized data in staging.")
                        .documentation_url(
                            "https://www.postgresql.org/docs/current/sql-altertable.html",
                        )
                        .confidence(0.88)
                        .probability(0.7)
                        .build(),
                );
            }
            AlterTableOperation::AddColumn { column_def, .. } => {
                let has_not_null = column_def
                    .options
                    .iter()
                    .any(|o| matches!(o.option, sqlparser::ast::ColumnOption::NotNull));
                let has_default = column_def
                    .options
                    .iter()
                    .any(|o| matches!(o.option, sqlparser::ast::ColumnOption::Default(_)));

                if has_not_null && !has_default {
                    findings.push(
                        Finding::builder()
                            .rule_id("add-not-null-column")
                            .severity(Severity::High)
                            .category(RiskCategory::Integrity)
                            .database(database)
                            .sql_statement(parsed.sql.clone())
                            .migration_step(parsed.index)
                            .affected_objects(vec![format!(
                                "column:{table}.{}",
                                column_def.name.value
                            )])
                            .title(format!("ADD NOT NULL column without default on {table}"))
                            .description(
                                "Adding a NOT NULL column without a DEFAULT requires a full table scan \
                                 and will fail if rows exist.",
                            )
                            .technical_explanation(
                                "PostgreSQL must verify all existing rows satisfy NOT NULL. \
                                 Without DEFAULT, existing rows have NULL.",
                            )
                            .operational_impact("Full table scan and rewrite.")
                            .production_impact("Migration will fail on non-empty tables.")
                            .estimated_lock("Exclusive during validation")
                            .estimated_runtime("Proportional to row count")
                            .rollback_difficulty(RollbackDifficulty::Automatic)
                            .safer_alternative(
                                "1. ADD COLUMN nullable\n2. Backfill values\n3. SET NOT NULL in follow-up",
                            )
                            .recommendation(
                                "Add nullable first, backfill, then add NOT NULL constraint.",
                            )
                            .documentation_url(
                                "https://www.postgresql.org/docs/current/ddl-alter.html",
                            )
                            .confidence(0.92)
                            .probability(0.85)
                            .build(),
                    );
                }
            }
            AlterTableOperation::RenameColumn {
                old_column_name,
                new_column_name,
            } => {
                findings.push(
                    Finding::builder()
                        .rule_id("rename-column")
                        .severity(Severity::High)
                        .category(RiskCategory::Breaking)
                        .database(database)
                        .sql_statement(parsed.sql.clone())
                        .migration_step(parsed.index)
                        .affected_objects(vec![format!(
                            "column:{table}.{}",
                            old_column_name.value
                        )])
                        .title(format!(
                            "RENAME COLUMN {}.{} to {}",
                            table, old_column_name.value, new_column_name.value
                        ))
                        .description("Column rename is a breaking change for application code.")
                        .technical_explanation(
                            "RENAME COLUMN is metadata-only but breaks any query referencing the old name.",
                        )
                        .operational_impact("Brief ACCESS EXCLUSIVE lock.")
                        .production_impact(
                            "Deploy order matters: application must be updated before or simultaneously.",
                        )
                        .estimated_lock("Exclusive — brief")
                        .estimated_runtime("Milliseconds")
                        .rollback_difficulty(RollbackDifficulty::Manual)
                        .safer_alternative(
                            "Add new column, dual-write, migrate reads, drop old column.",
                        )
                        .recommendation("Coordinate application deployment with schema change.")
                        .documentation_url(
                            "https://www.postgresql.org/docs/current/sql-altertable.html",
                        )
                        .confidence(0.9)
                        .probability(0.95)
                        .build(),
                );
            }
            _ => {}
        }
    }

    findings
}

pub fn analyze_create_index(
    parsed: &ParsedStatement,
    name: Option<&ObjectName>,
    table_name: &ObjectName,
    unique: bool,
    concurrent: bool,
    database: DatabaseKind,
    config: &mg_core::RulesConfig,
) -> Vec<Finding> {
    let table = table_name
        .0
        .iter()
        .map(|i| i.value.clone())
        .collect::<Vec<_>>()
        .join(".");

    let idx_name = name
        .map(|n| {
            n.0.iter()
                .map(|i| i.value.clone())
                .collect::<Vec<_>>()
                .join(".")
        })
        .unwrap_or_else(|| "unnamed_index".into());

    if database == DatabaseKind::PostgreSQL && config.require_concurrent_index && !concurrent {
        return vec![Finding::builder()
            .rule_id("create-index-not-concurrent")
            .severity(Severity::Medium)
            .category(RiskCategory::Locking)
            .database(database)
            .sql_statement(parsed.sql.clone())
            .migration_step(parsed.index)
            .affected_objects(vec![format!("index:{idx_name}"), format!("table:{table}")])
            .title(format!("CREATE INDEX without CONCURRENTLY on {table}"))
            .description(
                "Non-concurrent index creation blocks writes on the table for the entire build duration.",
            )
            .technical_explanation(
                "Standard CREATE INDEX acquires SHARE lock, blocking INSERT/UPDATE/DELETE.",
            )
            .operational_impact("Write queries queue until index build completes.")
            .production_impact("Application write latency spikes or timeouts.")
            .estimated_lock("Moderate to Heavy — SHARE")
            .estimated_runtime("Proportional to table size")
            .rollback_difficulty(RollbackDifficulty::Automatic)
            .safer_alternative(format!(
                "CREATE INDEX CONCURRENTLY {idx_name} ON {table} (...)"
            ))
            .recommendation("Use CREATE INDEX CONCURRENTLY for production tables with traffic.")
            .documentation_url(
                "https://www.postgresql.org/docs/current/sql-createindex.html#SQL-CREATEINDEX-CONCURRENTLY",
            )
            .confidence(0.93)
            .probability(0.9)
            .build()];
    }

    if unique && !concurrent {
        vec![Finding::builder()
            .rule_id("create-unique-index")
            .severity(Severity::Low)
            .category(RiskCategory::Locking)
            .database(database)
            .sql_statement(parsed.sql.clone())
            .migration_step(parsed.index)
            .affected_objects(vec![format!("index:{idx_name}")])
            .title(format!("CREATE UNIQUE INDEX on {table}"))
            .description("Unique index creation validates all existing rows.")
            .technical_explanation(
                "Will fail if duplicate values exist. Consider CONCURRENTLY for large tables.",
            )
            .operational_impact("Table scan required for uniqueness validation.")
            .production_impact("Migration fails if duplicates exist.")
            .estimated_lock(if concurrent { "Light" } else { "Moderate" })
            .estimated_runtime("Proportional to table size")
            .rollback_difficulty(RollbackDifficulty::Automatic)
            .safer_alternative("Verify no duplicates first. Use CONCURRENTLY.")
            .recommendation("Run duplicate check query before migration.")
            .documentation_url("https://www.postgresql.org/docs/current/sql-createindex.html")
            .confidence(0.85)
            .probability(0.6)
            .build()]
    } else {
        Vec::new()
    }
}
