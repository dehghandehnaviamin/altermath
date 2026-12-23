//! Foreign keys whose columns have no index once the file has run.

use altermath_core::{Finding, RiskCategory, RollbackDifficulty, Severity};
use altermath_parser::ParsedStatement;
use altermath_schema::model::{ConstraintKind, Table};
use altermath_schema::{column_key, table_key, Schema};
use sqlparser::ast::{
    AlterTableOperation, ColumnDef, ColumnOption, Ident, ReferentialAction, Statement,
    TableConstraint,
};

use crate::scope::Scope;

/// A foreign key that a statement adds.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ForeignKey {
    table: String,
    columns: Vec<String>,
    referenced: String,
}

/// Whether the key says what to do with the rows once the one they refer to is
/// deleted. Without that, deletes may never happen.
fn expects_deletes(action: Option<&ReferentialAction>) -> bool {
    use ReferentialAction::{Cascade, SetDefault, SetNull};
    matches!(action, Some(Cascade | SetNull | SetDefault))
}

/// The foreign keys that `parsed` adds which change rows on a delete.
pub(crate) fn added(parsed: &ParsedStatement) -> Vec<ForeignKey> {
    let mut found = Vec::new();
    let mut add = |table: &str, columns: Vec<String>, referenced: String| {
        found.push(ForeignKey {
            table: table.to_string(),
            columns,
            referenced,
        });
    };
    let keys = |columns: &[Ident]| columns.iter().map(column_key).collect::<Vec<_>>();
    let inline = |column: &ColumnDef| {
        column
            .options
            .iter()
            .find_map(|option| match &option.option {
                ColumnOption::ForeignKey {
                    foreign_table,
                    on_delete,
                    ..
                } if expects_deletes(on_delete.as_ref()) => {
                    Some((vec![column_key(&column.name)], table_key(foreign_table)))
                }
                _ => None,
            })
    };
    let constraint = |constraint: &TableConstraint| match constraint {
        TableConstraint::ForeignKey {
            columns,
            foreign_table,
            on_delete,
            ..
        } if expects_deletes(on_delete.as_ref()) => Some((keys(columns), table_key(foreign_table))),
        _ => None,
    };
    match &parsed.statement {
        Some(Statement::CreateTable(create)) => {
            let table = table_key(&create.name);
            let columns = create.columns.iter().filter_map(inline);
            for (columns, referenced) in
                columns.chain(create.constraints.iter().filter_map(constraint))
            {
                add(&table, columns, referenced);
            }
        }
        Some(Statement::AlterTable {
            name, operations, ..
        }) => {
            let table = table_key(name);
            for operation in operations {
                let key = match operation {
                    AlterTableOperation::AddConstraint(added) => constraint(added),
                    AlterTableOperation::AddColumn { column_def, .. } => inline(column_def),
                    _ => None,
                };
                if let Some((columns, referenced)) = key {
                    add(&table, columns, referenced);
                }
            }
        }
        _ => {}
    }
    found
}

impl ForeignKey {
    /// Whether the table is known and none of its indexes helps to find the
    /// rows that refer to another.
    pub fn lacks_index(&self, known: &Schema) -> bool {
        let Some(table) = known.tables.get(&self.table) else {
            return false;
        };
        self.columns.iter().all(|c| table.columns.contains_key(c)) && !self.has_index(known, table)
    }

    fn has_index(&self, known: &Schema, table: &Table) -> bool {
        let leads = |columns: &[String]| {
            let first = columns.first().map_or("", String::as_str);
            let first = first.split(' ').next().unwrap_or_default();
            let name = first.trim_matches('"');
            // Spelled as written, so the case of names without quotes may differ.
            self.columns.iter().any(|c| c.eq_ignore_ascii_case(name))
        };
        table.constraints.iter().any(|constraint| {
            matches!(
                constraint.kind,
                ConstraintKind::PrimaryKey | ConstraintKind::Unique
            ) && leads(&constraint.columns)
        }) || known.indexes.values().any(|index| {
            // Rows without a value refer to nothing.
            let covers = index.filter.as_ref().is_none_or(|filter| {
                let filter = filter.to_uppercase();
                let filter = filter.trim_matches(['(', ')', ' ']);
                filter.ends_with(" IS NOT NULL") && !filter.contains(" AND ")
            });
            index.table == self.table && covers && leads(&index.columns)
        })
    }

    pub fn finding(&self, scope: &Scope) -> Finding {
        let Self {
            table,
            columns,
            referenced,
        } = self;
        let names = columns.join(", ");
        scope
            .finding(
                "foreign-key-without-index",
                Severity::Low,
                RiskCategory::Performance,
                "ddl-constraints.html#DDL-CONSTRAINTS-FK",
            )
            .affected_objects(vec![format!("table:{table}")])
            .title(format!("No index on {table} ({names})"))
            .description(format!(
                "Deleting a row of `{referenced}` reads all of `{table}` to find the rows that \
                 refer to it."
            ))
            .technical_explanation(
                "PostgreSQL creates an index for the referenced columns, but not for those that \
                 refer to them.",
            )
            .operational_impact("Each deleted row costs a scan, during which its lock is held.")
            .production_impact("Deletes get slower as the table grows, and joins may too.")
            .estimated_lock("None beyond the statement itself")
            .estimated_runtime("Not affected")
            .rollback_difficulty(RollbackDifficulty::Automatic)
            .safer_alternative(format!("CREATE INDEX CONCURRENTLY ON {table} ({names})"))
            .recommendation(format!(
                "Add the index, unless rows of `{referenced}` are never deleted."
            ))
            .confidence(0.9)
            .probability(0.3)
            .build()
    }
}
