use std::collections::HashSet;

use altermath_core::text::one_line;
use altermath_core::{DatabaseKind, RollbackAnalysis, RollbackDifficulty};
use altermath_parser::words::{contains_phrase, scan_words, Literals};
use altermath_parser::{is_missing_sql, ParsedStatement};
use sqlparser::ast::{
    AlterColumnOperation, AlterTableOperation, ObjectName, ObjectType, Statement, TableConstraint,
};

/// First words of statements that leave nothing to undo.
const WITHOUT_EFFECT: &[&str] = &[
    "ANALYZE",
    "BEGIN",
    "COMMIT",
    "END",
    "EXPLAIN",
    "PRAGMA",
    "REFRESH",
    "REINDEX",
    "RESET",
    "ROLLBACK",
    "SAVEPOINT",
    "SELECT",
    "SET",
    "SHOW",
    "START",
    "USE",
    "VACUUM",
];

/// Works out how to undo the statements, last one first.
pub fn analyze_rollback(
    statements: &[ParsedStatement],
    database: DatabaseKind,
) -> RollbackAnalysis {
    let mut plan = Plan {
        database,
        created: HashSet::new(),
        sql: Vec::new(),
        warnings: Vec::new(),
        difficulty: RollbackDifficulty::Automatic,
    };
    for parsed in statements {
        plan.add(parsed);
    }
    plan.sql.reverse();
    RollbackAnalysis {
        difficulty: plan.difficulty,
        rollback_sql: plan.sql,
        warnings: plan.warnings,
    }
}

struct Plan {
    database: DatabaseKind,
    /// Tables whose removal undoes every change made to them.
    created: HashSet<String>,
    /// Reverse statements in the order of the originals.
    sql: Vec<String>,
    warnings: Vec<String>,
    difficulty: RollbackDifficulty,
}

impl Plan {
    fn undo(&mut self, sql: String) {
        self.sql.push(sql);
    }

    fn warn(&mut self, difficulty: RollbackDifficulty, warning: String) {
        self.difficulty = self.difficulty.max(difficulty);
        self.warnings.push(warning);
    }

    fn is_new(&self, table: &ObjectName) -> bool {
        self.created.contains(&plain(table).to_lowercase())
    }

    fn add(&mut self, parsed: &ParsedStatement) {
        use RollbackDifficulty::{Impossible, Manual};

        let Some(statement) = &parsed.statement else {
            return self.add_unknown(parsed);
        };
        match statement {
            Statement::CreateTable(table) if table.if_not_exists => self.warn(
                Manual,
                format!(
                    "Drop `{}` only if this migration created it (IF NOT EXISTS)",
                    plain(&table.name)
                ),
            ),
            Statement::CreateTable(table) if table.or_replace => self.warn(
                Impossible,
                format!(
                    "Restore the replaced table `{}` from a backup",
                    plain(&table.name)
                ),
            ),
            Statement::CreateTable(table) => {
                self.created.insert(plain(&table.name).to_lowercase());
                self.undo(format!("DROP TABLE {};", table.name));
            }
            Statement::CreateIndex(index) if self.is_new(&index.table_name) => {}
            Statement::CreateIndex(index) => match &index.name {
                Some(name)
                    if matches!(self.database, DatabaseKind::MySQL | DatabaseKind::MariaDB) =>
                {
                    self.undo(format!("DROP INDEX {name} ON {};", index.table_name));
                }
                Some(name) if index.concurrently => {
                    self.undo(format!("DROP INDEX CONCURRENTLY {name};"));
                }
                Some(name) => self.undo(format!("DROP INDEX {name};")),
                None => self.warn(
                    Manual,
                    format!(
                        "Look up the generated name of the index on `{}` and drop it",
                        plain(&index.table_name)
                    ),
                ),
            },
            Statement::CreateView {
                name,
                or_replace: false,
                materialized,
                ..
            } => {
                let kind = if *materialized {
                    "MATERIALIZED VIEW"
                } else {
                    "VIEW"
                };
                self.undo(format!("DROP {kind} {name};"));
            }
            Statement::AlterTable { name, .. } if self.is_new(name) => {}
            Statement::AlterTable {
                name, operations, ..
            } => {
                for operation in operations {
                    self.alter_table(name, operation, parsed.not_valid);
                }
            }
            Statement::Drop {
                object_type, names, ..
            } => {
                for name in names {
                    match object_type {
                        ObjectType::Table if self.is_new(name) => {}
                        ObjectType::Table | ObjectType::Schema | ObjectType::Database => self.warn(
                            Impossible,
                            format!("Restore {object_type} `{}` from a backup", plain(name)),
                        ),
                        _ => self.warn(
                            Manual,
                            format!(
                                "Recreate {object_type} `{}` from its definition",
                                plain(name)
                            ),
                        ),
                    }
                }
            }
            Statement::Truncate { table_names, .. } => {
                for table in table_names {
                    if !self.is_new(&table.name) {
                        self.warn(
                            Impossible,
                            format!("Restore the rows of `{}` from a backup", plain(&table.name)),
                        );
                    }
                }
            }
            Statement::Delete(_) | Statement::Update { .. } => self.warn(
                Impossible,
                format!(
                    "Restore the previous rows from a backup: {}",
                    one_line(&parsed.sql, 80)
                ),
            ),
            Statement::Insert(insert) if self.is_new(&insert.table_name) => {}
            Statement::Insert(insert) => self.warn(
                Manual,
                format!(
                    "Delete the rows inserted into `{}`",
                    plain(&insert.table_name)
                ),
            ),
            _ => self.add_unknown(parsed),
        }
    }

    fn add_unknown(&mut self, parsed: &ParsedStatement) {
        if is_missing_sql(&parsed.sql) {
            let warning = "Undo the step that has no SQL with your migration tool".to_string();
            return self.warn(RollbackDifficulty::Manual, warning);
        }
        let words = scan_words(&parsed.sql, Literals::Skip);
        let upper: Vec<String> = words.iter().map(|w| w.text.to_uppercase()).collect();
        let is = |at: usize, options: &[&str]| {
            upper.get(at).is_some_and(|w| options.contains(&w.as_str()))
        };
        if upper.is_empty() || is(0, WITHOUT_EFFECT) {
            return;
        }

        if is(0, &["CREATE"]) {
            let on = upper.iter().position(|w| w == "ON");
            let table = on.and_then(|at| words.get(at + 1));
            if table.is_some_and(|w| self.created.contains(&w.text.to_lowercase())) {
                return;
            }
            // The object did not exist before, so dropping it is enough.
            if is(1, &["DOMAIN", "SCHEMA", "SEQUENCE", "TYPE"]) && !is(2, &["IF"]) {
                if let Some(name) = words.get(2) {
                    let name = &parsed.sql[name.start..name.end];
                    self.undo(format!("DROP {} {name};", upper[1]));
                    return;
                }
            }
        }

        let loses_data = is(0, &["TRUNCATE"])
            || [["DROP", "TABLE"], ["DROP", "PARTITION"], ["DROP", "OWNED"]]
                .iter()
                .any(|phrase| contains_phrase(&upper, phrase));
        self.warn(
            if loses_data {
                RollbackDifficulty::Impossible
            } else {
                RollbackDifficulty::Manual
            },
            format!("Undo by hand: {}", one_line(&parsed.sql, 80)),
        );
    }

    fn alter_table(
        &mut self,
        table: &ObjectName,
        operation: &AlterTableOperation,
        not_valid: bool,
    ) {
        use AlterTableOperation as Op;
        use RollbackDifficulty::{Impossible, Manual, Partial};

        let label = plain(table);
        match operation {
            Op::AddColumn { column_def, .. } => {
                self.undo(format!(
                    "ALTER TABLE {table} DROP COLUMN {};",
                    column_def.name
                ));
            }
            Op::DropColumn { column_name, .. } => self.warn(
                Impossible,
                format!(
                    "Restore the values of `{label}.{}` from a backup",
                    column_name.value
                ),
            ),
            Op::RenameColumn {
                old_column_name,
                new_column_name,
            } => self.undo(format!(
                "ALTER TABLE {table} RENAME COLUMN {new_column_name} TO {old_column_name};"
            )),
            Op::RenameTable { table_name } => {
                // The new name of `s.a` renamed to `b` is `s.b`.
                let mut renamed = table.clone();
                if let ([new], Some(last)) = (table_name.0.as_slice(), renamed.0.last_mut()) {
                    *last = new.clone();
                } else {
                    renamed = table_name.clone();
                }
                let old = table.0.last().map(ToString::to_string).unwrap_or_default();
                self.undo(format!("ALTER TABLE {renamed} RENAME TO {old};"));
            }
            Op::RenameConstraint { old_name, new_name } => self.undo(format!(
                "ALTER TABLE {table} RENAME CONSTRAINT {new_name} TO {old_name};"
            )),
            Op::AddConstraint(constraint) => match self.drop_constraint_action(constraint) {
                Some(action) => self.undo(format!("ALTER TABLE {table} {action};")),
                None => self.warn(
                    Manual,
                    format!("Look up the generated name and drop it: {constraint}"),
                ),
            },
            Op::AlterColumn { column_name, op } => match op {
                AlterColumnOperation::SetNotNull => self.undo(format!(
                    "ALTER TABLE {table} ALTER COLUMN {column_name} DROP NOT NULL;"
                )),
                AlterColumnOperation::DropNotNull => {
                    self.undo(format!(
                        "ALTER TABLE {table} ALTER COLUMN {column_name} SET NOT NULL;"
                    ));
                    self.warn(
                        Partial,
                        format!(
                            "NULLs written to `{label}.{}` must be filled first",
                            column_name.value
                        ),
                    );
                }
                AlterColumnOperation::SetDataType { .. } => self.warn(
                    Partial,
                    format!(
                        "Change `{label}.{}` back; converted values may differ",
                        column_name.value
                    ),
                ),
                _ => self.warn(
                    Manual,
                    format!(
                        "Restore the previous default of `{label}.{}`",
                        column_name.value
                    ),
                ),
            },
            Op::ModifyColumn { col_name, .. } => self.warn(
                Partial,
                format!(
                    "Restore the previous definition of `{label}.{}`",
                    col_name.value
                ),
            ),
            Op::ChangeColumn {
                old_name, new_name, ..
            } => self.warn(
                Partial,
                format!(
                    "Restore `{label}.{}`, now `{}`, with its definition",
                    old_name.value, new_name.value
                ),
            ),
            Op::DropPartitions { .. } => self.warn(
                Impossible,
                format!("Restore the partition of `{label}` from a backup"),
            ),
            other => {
                let suffix = if not_valid { " NOT VALID" } else { "" };
                self.warn(
                    Manual,
                    format!("Undo by hand: ALTER TABLE {table} {other}{suffix}"),
                );
            }
        }
    }

    /// The `ALTER TABLE` action that removes the constraint, if it has a name.
    fn drop_constraint_action(&self, constraint: &TableConstraint) -> Option<String> {
        let mysql = matches!(self.database, DatabaseKind::MySQL | DatabaseKind::MariaDB);
        match constraint {
            TableConstraint::PrimaryKey { .. } if mysql => Some("DROP PRIMARY KEY".into()),
            TableConstraint::Index { name, .. }
            | TableConstraint::FulltextOrSpatial {
                opt_index_name: name,
                ..
            } => name.as_ref().map(|name| format!("DROP INDEX {name}")),
            TableConstraint::Unique {
                name, index_name, ..
            } if mysql => name
                .as_ref()
                .or(index_name.as_ref())
                .map(|name| format!("DROP INDEX {name}")),
            TableConstraint::Unique { name, .. }
            | TableConstraint::PrimaryKey { name, .. }
            | TableConstraint::ForeignKey { name, .. }
            | TableConstraint::Check { name, .. } => {
                name.as_ref().map(|name| format!("DROP CONSTRAINT {name}"))
            }
        }
    }
}

/// Name without quotes, for messages.
fn plain(name: &ObjectName) -> String {
    let parts: Vec<&str> = name.0.iter().map(|part| part.value.as_str()).collect();
    parts.join(".")
}

#[cfg(test)]
mod tests {
    use super::*;
    use altermath_parser::extract_statements;
    use DatabaseKind::{MySQL, PostgreSQL};
    use RollbackDifficulty::*;

    fn rollback(database: DatabaseKind, sql: &str) -> RollbackAnalysis {
        analyze_rollback(&extract_statements(sql, database), database)
    }

    #[test]
    fn reverses_statements_in_reverse_order() {
        let plan = rollback(
            PostgreSQL,
            "BEGIN;\n\
             CREATE TABLE a (id INT);\n\
             CREATE INDEX ai ON a (id);\n\
             INSERT INTO a VALUES (1);\n\
             ALTER TABLE b ADD COLUMN x INT, ADD CONSTRAINT c CHECK (x > 0);\n\
             CREATE INDEX CONCURRENTLY bi ON b (x);\n\
             ALTER TABLE s.\"B\" RENAME TO \"C\";\n\
             COMMIT;",
        );
        assert_eq!(
            plan.rollback_sql,
            [
                "ALTER TABLE s.\"C\" RENAME TO \"B\";",
                "DROP INDEX CONCURRENTLY bi;",
                "ALTER TABLE b DROP CONSTRAINT c;",
                "ALTER TABLE b DROP COLUMN x;",
                "DROP TABLE a;",
            ]
        );
        assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);
        assert_eq!(plan.difficulty, Automatic);
    }

    #[test]
    fn difficulty_is_that_of_the_hardest_statement() {
        for (sql, difficulty) in [
            ("CREATE VIEW v AS SELECT 1", Automatic),
            ("ALTER TYPE t ADD VALUE 'x'", Manual),
            ("CREATE TABLE IF NOT EXISTS a (id INT)", Manual),
            ("DROP INDEX i", Manual),
            ("-- THIS OPERATION CANNOT BE WRITTEN AS SQL", Manual),
            ("ALTER TABLE a ALTER COLUMN x TYPE TEXT", Partial),
            ("ALTER TABLE a DROP COLUMN x", Impossible),
            ("DROP TABLE a; CREATE TABLE b (id INT)", Impossible),
            ("DELETE FROM a WHERE id = 1", Impossible),
        ] {
            let plan = rollback(PostgreSQL, sql);
            assert_eq!(plan.difficulty, difficulty, "{sql}");
            assert_eq!(plan.warnings.is_empty(), difficulty == Automatic, "{sql}");
        }
    }

    #[test]
    fn mysql_drops_an_index_through_its_table() {
        let plan = rollback(MySQL, "CREATE INDEX i ON a (x)");
        assert_eq!(plan.rollback_sql, ["DROP INDEX i ON a;"]);
    }
}
