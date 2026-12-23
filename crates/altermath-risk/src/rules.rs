//! Rules that work on the syntax tree of a statement.

use altermath_core::{DatabaseKind, Finding, RiskCategory, RollbackDifficulty, Severity};
use altermath_parser::words::{scan_words, upper_words, Literals};
use altermath_parser::ParsedStatement;
use altermath_schema::model::{Column, ConstraintKind, IndexUse, Table};
use altermath_schema::{canonical_type, column_key, new_collation, table_key};
use sqlparser::ast::{
    AlterColumnOperation, AlterTableOperation, AssignmentTarget, BinaryOperator, ColumnDef,
    ColumnOption, DataType, Expr, FromTable, GeneratedAs, GeneratedExpressionMode, Ident,
    MySQLColumnPosition, ObjectName, ObjectType, Statement, TableConstraint, TableFactor,
    TableWithJoins, Value,
};

use crate::fallback;
use crate::scope::{without_public, FileState, NewIndex, Scope};
use crate::types::{self, TypeChange};
use crate::volatile;

pub(crate) fn analyze(scope: &Scope, parsed: &ParsedStatement) -> Vec<Finding> {
    let Some(statement) = &parsed.statement else {
        return fallback::analyze(scope, parsed);
    };

    match statement {
        // Temporary tables are only visible to the current session.
        Statement::Drop {
            temporary: true, ..
        } => Vec::new(),
        Statement::Drop {
            object_type,
            names,
            if_exists,
            cascade,
            ..
        } => drop_objects(scope, object_type, names, *if_exists, *cascade, parsed),
        Statement::Truncate { table_names, .. } => table_names
            .iter()
            .filter_map(|table| scope.truncate(&object_name(&table.name)))
            .collect(),
        Statement::Delete(delete) => {
            let (FromTable::WithFromKeyword(from) | FromTable::WithoutKeyword(from)) = &delete.from;
            let limited = delete.limit.is_some();
            match unconditional_target(scope, from.first(), delete.selection.as_ref()) {
                Some(table) if !limited => vec![scope.delete_all(&table)],
                _ => Vec::new(),
            }
        }
        Statement::Update {
            table,
            selection,
            assignments,
            ..
        } => unconditional_target(scope, Some(table), selection.as_ref())
            .map(|table| {
                let only_new = assignments.iter().all(|assignment| {
                    let AssignmentTarget::ColumnName(column) = &assignment.target else {
                        return false;
                    };
                    let column = column.0.last().map_or("", |part| part.value.as_str());
                    scope
                        .file
                        .added
                        .contains_key(&(table.clone(), column.to_string()))
                });
                if only_new {
                    scope.backfill(&table)
                } else {
                    scope.update_all(&table)
                }
            })
            .into_iter()
            .collect(),
        Statement::CreateIndex(index) => scope.create_index(&NewIndex {
            name: index
                .name
                .as_ref()
                .map_or_else(|| "unnamed_index".to_string(), object_name),
            table: object_name(&index.table_name),
            unique: index.unique,
            concurrent: index.concurrently,
            if_not_exists: index.if_not_exists,
            no_duplicates: index.nulls_distinct != Some(false)
                && index.columns.iter().any(|column| {
                    let Expr::Identifier(column) = &column.expr else {
                        return false;
                    };
                    let key = (object_name(&index.table_name), column.value.clone());
                    scope.file.blank.contains(&key)
                }),
        }),
        Statement::CreateTable(table) if table.or_replace => {
            scope.drop_table(&object_name(&table.name))
        }
        Statement::CreateTable(_) => Vec::new(),
        Statement::AlterTable {
            name, operations, ..
        } => {
            let table = object_name(name);
            if scope.file.is_new(&table) {
                return Vec::new();
            }
            let context = Alter {
                scope,
                known: scope.known.tables.get(&table_key(name)),
                sql: &parsed.sql,
                table,
                not_valid: parsed.not_valid,
                filled: columns_with_default(parsed),
                adds_primary: operations.iter().any(|operation| {
                    matches!(
                        operation,
                        AlterTableOperation::AddConstraint(TableConstraint::PrimaryKey { .. })
                    )
                }),
            };
            operations
                .iter()
                .flat_map(|operation| context.operation(operation))
                .collect()
        }
        _ => fallback::analyze(scope, parsed),
    }
}

/// Required columns the statement adds with a default, as table and column.
pub(crate) fn columns_with_default(parsed: &ParsedStatement) -> Vec<(String, String)> {
    let Some(Statement::AlterTable {
        name, operations, ..
    }) = &parsed.statement
    else {
        return Vec::new();
    };
    operations
        .iter()
        .filter_map(|operation| match operation {
            AlterTableOperation::AddColumn { column_def, .. } => Some(column_def),
            _ => None,
        })
        .filter(|column| {
            let traits = ColumnTraits::of(column);
            traits.required && traits.default.is_some()
        })
        .map(|column| (object_name(name), column.name.value.clone()))
        .collect()
}

/// Columns the statement adds that are NULL in every row.
pub(crate) fn blank_columns(parsed: &ParsedStatement) -> Vec<(String, String)> {
    let Some(Statement::AlterTable {
        name, operations, ..
    }) = &parsed.statement
    else {
        return Vec::new();
    };
    operations
        .iter()
        .filter_map(|operation| match operation {
            AlterTableOperation::AddColumn { column_def, .. } => Some(column_def),
            _ => None,
        })
        .filter(|column| {
            let traits = ColumnTraits::of(column);
            !traits.required
                && traits.default.is_none()
                && !traits.numbered
                && !traits.generated
                && !traits.stored
        })
        .map(|column| (object_name(name), column.name.value.clone()))
        .collect()
}

/// Remembers constraints the statement adds, checks or drops.
pub(crate) fn note_constraints(state: &mut FileState, parsed: &ParsedStatement) {
    let mut added = Vec::new();
    if let Some(Statement::AlterTable {
        name, operations, ..
    }) = &parsed.statement
    {
        let table = object_name(name);
        for operation in operations {
            match operation {
                AlterTableOperation::AddConstraint(constraint) => {
                    let (name, column) = match constraint {
                        TableConstraint::Check { name, expr } => (name, required_by(expr)),
                        TableConstraint::Unique { name, .. }
                        | TableConstraint::PrimaryKey { name, .. }
                        | TableConstraint::ForeignKey { name, .. } => (name, None),
                        _ => continue,
                    };
                    let name = name.as_ref().map(|name| name.value.clone());
                    added.push((table.clone(), name, column));
                }
                AlterTableOperation::DropConstraint { name, .. } => {
                    let key = (table.clone(), name.value.clone());
                    if let Some(Some(column)) = state.constraints.remove(&key) {
                        state.proven.remove(&(table.clone(), column));
                    }
                }
                _ => {}
            }
        }
    } else if let Some((table, name, column)) = fallback::not_null_constraint(parsed) {
        added.push((table, name, Some(column)));
    }
    for (table, name, column) in added {
        if !parsed.not_valid {
            let proven = column.clone().map(|column| (table.clone(), column));
            state.proven.extend(proven);
        }
        if let Some(name) = name {
            state.constraints.insert((table, name), column);
        }
    }

    if let Some((table, name)) = fallback::validated_constraint(parsed) {
        match state.constraints.get(&(table.clone(), name)) {
            Some(Some(column)) => {
                state.proven.insert((table, column.clone()));
            }
            Some(None) => {}
            None => {
                state.validated.insert(table);
            }
        }
    }
}

/// The column in `CHECK (column IS NOT NULL)`.
fn required_by(check: &Expr) -> Option<String> {
    match check {
        Expr::Nested(inner) => required_by(inner),
        Expr::IsNotNull(inner) => match &**inner {
            Expr::Identifier(column) => Some(column.value.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// Columns the statement adds, by table and column, with their data types.
pub(crate) fn added_columns(parsed: &ParsedStatement) -> Vec<((String, String), String)> {
    let Some(Statement::AlterTable {
        name, operations, ..
    }) = &parsed.statement
    else {
        return Vec::new();
    };
    operations
        .iter()
        .filter_map(|operation| match operation {
            AlterTableOperation::AddColumn { column_def, .. } => Some((
                (object_name(name), column_def.name.value.clone()),
                type_name(&column_def.data_type),
            )),
            _ => None,
        })
        .collect()
}

/// A data type in a form that can be compared.
fn type_name(data_type: &DataType) -> String {
    data_type.to_string().to_lowercase()
}

pub(crate) fn object_name(name: &ObjectName) -> String {
    name.0
        .iter()
        .map(|part| part.value.as_str())
        .collect::<Vec<_>>()
        .join(".")
}

fn drop_objects(
    scope: &Scope,
    object_type: &ObjectType,
    names: &[ObjectName],
    if_exists: bool,
    cascade: bool,
    parsed: &ParsedStatement,
) -> Vec<Finding> {
    let mut names: Vec<String> = names
        .iter()
        .map(object_name)
        .filter(|name| !scope.file.is_new(name))
        .collect();
    let kind = object_type.to_string();
    let concurrent = fallback::has_word(&parsed.sql, "CONCURRENTLY");
    if !cascade {
        names.retain(|name| !scope.is_replaced(&kind, name, None));
    }

    let mut findings: Vec<Finding> = names
        .iter()
        .flat_map(|name| match object_type {
            ObjectType::Table => scope.drop_table(name),
            ObjectType::Schema | ObjectType::Database => vec![scope.drop_schema(&kind, name)],
            ObjectType::Index => scope.drop_index(name, concurrent, if_exists),
            ObjectType::View => vec![scope.drop_view(&kind, name, cascade)],
            _ => vec![scope.drop_object(&kind, name, cascade)],
        })
        .collect();

    if !if_exists && !names.is_empty() {
        names.retain(|name| scope.file.rebuilt(name).is_none());
        if !names.is_empty() {
            findings.extend(scope.missing_if_exists(&kind, &names.join(", ")));
        }
    }
    findings
}

/// The table a DELETE or UPDATE changes, if no condition limits the rows.
fn unconditional_target(
    scope: &Scope,
    target: Option<&TableWithJoins>,
    condition: Option<&Expr>,
) -> Option<String> {
    let target = target?;
    let limited = condition.is_some_and(|expr| !always_true(expr)) || !target.joins.is_empty();
    let table = match &target.relation {
        TableFactor::Table { name, .. } => object_name(name),
        other => other.to_string(),
    };
    (!limited && !scope.file.is_new(&table)).then_some(table)
}

pub(crate) fn always_true(expr: &Expr) -> bool {
    match expr {
        Expr::Value(Value::Boolean(value)) => *value,
        Expr::Value(Value::Number(number, _)) => number != "0",
        Expr::Nested(inner) => always_true(inner),
        Expr::BinaryOp {
            left,
            op: BinaryOperator::Eq,
            right,
        } => matches!(**left, Expr::Value(_)) && left == right,
        _ => false,
    }
}

struct Alter<'a> {
    scope: &'a Scope<'a>,
    /// What earlier statements say about the table.
    known: Option<&'a Table>,
    sql: &'a str,
    table: String,
    not_valid: bool,
    /// See [`columns_with_default`], for this statement.
    filled: Vec<(String, String)>,
    /// The statement adds a primary key, so one it drops is only replaced.
    adds_primary: bool,
}

impl Alter<'_> {
    fn operation(&self, operation: &AlterTableOperation) -> Vec<Finding> {
        use AlterTableOperation as Op;

        let scope = self.scope;
        match operation {
            Op::AddColumn { column_def, .. } => self.add_column(column_def),
            Op::DropColumn { column_name, .. } => vec![self.drop_column(&column_name.value)],
            Op::RenameColumn {
                old_column_name,
                new_column_name,
            } => vec![self.rename_column(&old_column_name.value, &new_column_name.value)],
            Op::RenameTable { table_name } => scope
                .rename_object("TABLE", &self.table, &object_name(table_name))
                .into_iter()
                .collect(),
            Op::AlterColumn { column_name, op } => self.alter_column(column_name, op),
            Op::ModifyColumn {
                col_name,
                data_type,
                options,
                column_position,
            } => self.redefine_column(
                "MODIFY COLUMN",
                col_name,
                data_type,
                options,
                column_position,
            ),
            Op::ChangeColumn {
                old_name,
                new_name,
                data_type,
                options,
                column_position,
            } => {
                let mut findings = self.redefine_column(
                    "CHANGE COLUMN",
                    old_name,
                    data_type,
                    options,
                    column_position,
                );
                if scope.mysql() && !old_name.value.eq_ignore_ascii_case(&new_name.value) {
                    findings.push(self.rename_column(&old_name.value, &new_name.value));
                }
                findings
            }
            Op::DropConstraint { name, .. }
                if self.adds_primary && name.value.to_lowercase().ends_with("_pkey") =>
            {
                Vec::new()
            }
            Op::DropPrimaryKey if self.adds_primary => Vec::new(),
            // It protected nothing before this migration.
            Op::DropConstraint { name, .. }
                if scope
                    .file
                    .constraints
                    .contains_key(&(self.table.clone(), name.value.clone())) =>
            {
                Vec::new()
            }
            Op::AddConstraint(constraint) => self.add_constraint(constraint),
            Op::DropConstraint { name, .. } if !scope.sqlite() => {
                let kind = self.constraint_kind(name);
                scope
                    .drop_constraint(&self.table, &name.value, kind)
                    .into_iter()
                    .collect()
            }
            Op::DropPrimaryKey if !scope.sqlite() => {
                let kind = Some(ConstraintKind::PrimaryKey);
                scope
                    .drop_constraint(&self.table, "PRIMARY KEY", kind)
                    .into_iter()
                    .collect()
            }
            Op::DropConstraint { .. } | Op::DropPrimaryKey => {
                vec![self.unsupported("DROP CONSTRAINT")]
            }
            Op::DisableTrigger { name } if !scope.file.is_new(&self.table) => {
                let all = name.value.eq_ignore_ascii_case("ALL");
                let what = format!("DISABLE TRIGGER {name}");
                vec![scope.checks_off(&what, all, Some(&self.table))]
            }
            Op::DisableRowLevelSecurity => vec![scope.row_security_off(&self.table)],
            Op::EnableRowLevelSecurity
                if !scope.file.outline.has_policy(&self.table)
                    && !scope
                        .known
                        .policies
                        .contains(&without_public(&self.table).to_lowercase()) =>
            {
                vec![scope.row_security_without_policy(&self.table)]
            }
            Op::DropPartitions { .. } => vec![scope.drop_partition(&self.table)],
            Op::AttachPartition { .. } => vec![scope.partition_change(&self.table, "ATTACH")],
            Op::DetachPartition { .. } => vec![scope.partition_change(&self.table, "DETACH")],
            _ => Vec::new(),
        }
    }

    fn add_column(&self, definition: &ColumnDef) -> Vec<Finding> {
        let scope = self.scope;
        let column = &definition.name.value;
        let traits = ColumnTraits::of(definition);
        let filled = traits.default.is_some() || traits.numbered || traits.generated;
        let mut findings = Vec::new();

        if scope.sqlite() {
            if traits.unique || traits.primary {
                findings.push(self.unsupported("ADD COLUMN with UNIQUE or PRIMARY KEY"));
            }
            if traits.stored {
                findings.push(self.unsupported("ADD COLUMN with a STORED generated value"));
            }
            if traits.default.is_some_and(|expr| !is_constant(expr)) {
                findings.push(self.unsupported("ADD COLUMN with a default that is not constant"));
            }
        } else {
            let volatile = |expr: &Expr| {
                let functions = scope.postgres().then_some(&scope.known.functions);
                volatile::is_volatile(&expr.to_string(), functions)
            };
            let checked_type = scope.postgres() && self.has_checked_domain(&definition.data_type);
            let computed = traits.stored || traits.default.is_some_and(volatile) || checked_type;
            if computed || traits.numbered {
                findings.push(scope.rewrite(
                    &self.table,
                    &format!("ADD COLUMN {column}"),
                    if checked_type {
                        "Use the type that the domain is made of, and add its check to the table \
                         with NOT VALID."
                    } else {
                        "1. Add the column as nullable without a default\n\
                         2. Set the default for new rows\n\
                         3. Backfill existing rows in batches"
                    },
                ));
            }
            // Numbers never repeat, and MySQL builds the key during the rewrite.
            let numbered_key = traits.numbered && scope.mysql();
            if traits.primary && !numbered_key {
                findings.push(scope.unique_constraint(&self.table, "PRIMARY KEY"));
            } else if traits.unique && !numbered_key {
                let mut finding = scope.unique_constraint(&self.table, "UNIQUE constraint");
                if traits.default.is_some() && !computed {
                    finding.description = format!(
                        "The migration fails if `{}` has more than one row, since all of them \
                         get the same default.",
                        self.table
                    );
                }
                findings.push(finding);
            }
            // Existing rows all get the same value. PostgreSQL still reads them,
            // MySQL copies the table, and MariaDB does neither.
            if traits.check && scope.database != DatabaseKind::MariaDB {
                findings.push(self.check_constraint(if scope.mysql() {
                    Severity::High
                } else {
                    Severity::Medium
                }));
            }
            // MySQL parses inline REFERENCES but ignores it. PostgreSQL does not
            // check existing rows when the new column has no default, but does
            // when that is NULL.
            let checked = match scope.database {
                DatabaseKind::MySQL => false,
                DatabaseKind::MariaDB => !scope.file.foreign_keys_off,
                _ => filled || traits.explicit_null,
            };
            if traits.foreign_key && checked {
                findings.push(self.foreign_key());
            }
        }
        if traits.required && !filled {
            findings.push(self.required_column(column));
        }
        if scope.postgres() && matches!(definition.data_type, DataType::JSON) {
            findings.push(self.json_column(column));
        }
        findings
    }

    fn json_column(&self, column: &str) -> Finding {
        let scope = self.scope;
        let table = &self.table;
        scope
            .finding(
                "json-column",
                Severity::Low,
                RiskCategory::Compatibility,
                "datatype-json.html",
            )
            .affected_objects(self.column_objects(column))
            .title(format!("ADD COLUMN {table}.{column} as json"))
            .description(format!(
                "Queries such as `SELECT DISTINCT` over all columns of `{table}` fail."
            ))
            .technical_explanation(
                "json has no equality operator, so DISTINCT, GROUP BY and UNION cannot compare the \
                 rows. jsonb has one, and it can be indexed.",
            )
            .operational_impact("None")
            .production_impact("Queries that worked before end with an error.")
            .estimated_lock(scope.brief_lock())
            .estimated_runtime("Milliseconds")
            .rollback_difficulty(RollbackDifficulty::Automatic)
            .safer_alternative(format!("ALTER TABLE {table} ADD COLUMN {column} jsonb"))
            .recommendation("Use jsonb, unless the exact text of the document matters.")
            .confidence(0.9)
            .probability(0.2)
            .build()
    }

    /// Whether the type is a domain with a constraint, which PostgreSQL checks by
    /// writing the table again.
    fn has_checked_domain(&self, data_type: &DataType) -> bool {
        let DataType::Custom(name, _) = data_type else {
            return false;
        };
        let name = name.0.last().map_or("", |part| part.value.as_str());
        let domain = self.scope.known.domains.get(&name.to_lowercase());
        domain.is_some_and(|sql| {
            let words = upper_words(sql, Literals::Skip);
            words.iter().any(|w| w == "CHECK" || w == "NOT")
        })
    }

    fn required_column(&self, column: &str) -> Finding {
        let scope = self.scope;
        let table = &self.table;
        let implicit_default = scope.mysql();
        scope
            .finding(
                "add-not-null-column",
                if implicit_default {
                    Severity::Medium
                } else {
                    Severity::High
                },
                RiskCategory::Integrity,
                "ddl-alter.html#DDL-ALTER-ADDING-A-COLUMN",
            )
            .affected_objects(self.column_objects(column))
            .title(format!("ADD COLUMN {column} NOT NULL without DEFAULT"))
            .description(if implicit_default {
                format!(
                    "INSERT statements that do not know the column fail, and existing rows of \
                     `{table}` get 0 or an empty string."
                )
            } else {
                format!("The migration fails if `{table}` contains any row.")
            })
            .technical_explanation(
                "Existing rows need a value for the new column and none is given. Application \
                 versions that do not know the column also fail to insert rows.",
            )
            .operational_impact(if implicit_default {
                "The migration itself succeeds, so the problem shows up later."
            } else {
                "The migration aborts on tables with data."
            })
            .production_impact("Inserts from the previous application version are rejected.")
            .estimated_lock(scope.brief_lock())
            .estimated_runtime("Short")
            .rollback_difficulty(RollbackDifficulty::Manual)
            .safer_alternative(format!(
                "1. ALTER TABLE {table} ADD COLUMN {column} ... NULL, or with a DEFAULT\n\
                 2. Backfill existing rows in batches\n\
                 3. Make the column NOT NULL in a later migration"
            ))
            .recommendation("Add the column with a default, or as nullable first.")
            .confidence(0.92)
            .probability(0.85)
            .build()
    }

    fn drop_column(&self, column: &str) -> Finding {
        let scope = self.scope;
        let table = &self.table;
        scope
            .finding(
                "drop-column",
                Severity::Critical,
                RiskCategory::DataLoss,
                "ddl-alter.html#DDL-ALTER-REMOVING-A-COLUMN",
            )
            .affected_objects(self.column_objects(column))
            .title(format!("DROP COLUMN {table}.{column}"))
            .description(format!(
                "Dropping `{table}.{column}` permanently removes the data in the column."
            ))
            .technical_explanation(if scope.postgres() {
                "PostgreSQL only marks the column as dropped, so the statement is fast, but the \
                 values can no longer be read. Indexes and constraints on the column go too."
            } else {
                "The values are removed, and depending on the version the table is rebuilt."
            })
            .operational_impact("Waits for, and then blocks, other queries on the table.")
            .production_impact("Application code that still uses the column fails immediately.")
            .estimated_lock(if scope.sqlite() {
                scope.long_lock()
            } else {
                scope.brief_lock()
            })
            .estimated_runtime(if scope.postgres() {
                "Milliseconds"
            } else {
                "Milliseconds on recent versions, otherwise proportional to table size"
            })
            .rollback_difficulty(RollbackDifficulty::Impossible)
            .safer_alternative(
                "1. Stop using the column in application code and deploy\n\
                 2. Archive the values\n\
                 3. Drop the column in a later release",
            )
            .recommendation("Drop the column only after no deployed version uses it.")
            .confidence(0.98)
            .probability(1.0)
            .build()
    }

    fn rename_column(&self, old: &str, new: &str) -> Finding {
        let scope = self.scope;
        let table = &self.table;
        scope
            .finding(
                "rename-column",
                Severity::High,
                RiskCategory::Breaking,
                "sql-altertable.html",
            )
            .affected_objects(self.column_objects(old))
            .title(format!("RENAME COLUMN {table}.{old} to {new}"))
            .description(format!(
                "Queries that use `{old}` fail as soon as the migration runs."
            ))
            .technical_explanation(
                "The rename itself is fast, but old and new application versions cannot both \
                 work with the same schema.",
            )
            .operational_impact("Short exclusive lock.")
            .production_impact("Errors until every application instance uses the new name.")
            .estimated_lock(scope.brief_lock())
            .estimated_runtime("Milliseconds")
            .rollback_difficulty(RollbackDifficulty::Manual)
            .safer_alternative(format!(
                "1. Add `{new}` and write to both columns\n\
                 2. Backfill `{new}` and switch reads\n\
                 3. Drop `{old}` in a later release"
            ))
            .recommendation("Use the expand/contract pattern instead of renaming in place.")
            .confidence(0.95)
            .probability(0.95)
            .build()
    }

    /// What a constraint of the table does, if an earlier statement adds it.
    fn constraint_kind(&self, name: &Ident) -> Option<ConstraintKind> {
        let (table, name) = (self.known?, column_key(name));
        let constraint = table
            .constraints
            .iter()
            .find(|c| c.effective_name(&self.table) == name)?;
        Some(constraint.kind)
    }

    /// Whether earlier statements leave no NULL in the column.
    fn has_no_null(&self, column: &Ident) -> bool {
        let Some(table) = self.known else {
            return false;
        };
        let column = column_key(column);
        let required = table.columns.get(&column).is_some_and(|c| !c.nullable);
        required
            || table.constraints.iter().any(|constraint| {
                let words = scan_words(&constraint.details, Literals::Skip);
                constraint.valid
                    && constraint.kind == ConstraintKind::Check
                    && matches!(words.as_slice(), [name, is, not, null]
                        if name.text.eq_ignore_ascii_case(&column)
                            && is.text == "IS" && not.text == "NOT" && null.text == "NULL")
            })
    }

    fn alter_column(&self, name: &Ident, operation: &AlterColumnOperation) -> Vec<Finding> {
        use AlterColumnOperation as Op;

        let column = name.value.as_str();

        let scope = self.scope;
        let sets_default = matches!(operation, Op::SetDefault { .. } | Op::DropDefault);
        if scope.sqlite() || (scope.mysql() && !sets_default) {
            return vec![self.unsupported(&format!("ALTER COLUMN {column} {operation}"))];
        }
        match operation {
            Op::SetNotNull => {
                let key = (self.table.clone(), column.to_string());
                if scope.file.proven.contains(&key) || self.has_no_null(name) {
                    Vec::new()
                } else {
                    vec![scope.set_not_null(&self.table, column)]
                }
            }
            Op::SetDataType { data_type, using } => {
                let new = canonical_type(data_type);
                let converts = using
                    .as_ref()
                    .is_some_and(|using| !is_cast(using, name, &new));
                let change = self.known.map_or(TypeChange::Unclear, |table| {
                    types::postgres(table, &column_key(name), &new, converts)
                });
                // Text is not converted without USING, so this is a time.
                let from_time = change == TypeChange::Unclear
                    && using.is_none()
                    && new.starts_with("timestamp");
                let in_place = matches!(change, TypeChange::Same | TypeChange::Cheap)
                    || (change == TypeChange::TimeZone && scope.file.utc.is_some());
                match change {
                    _ if in_place => {
                        let sorts_anew =
                            change == TypeChange::TimeZone || self.changes_collation(name);
                        let indexes = self.rebuilt_indexes(name, sorts_anew);
                        if indexes.is_empty() {
                            Vec::new()
                        } else {
                            vec![self.rebuild_indexes(name, data_type, &indexes)]
                        }
                    }
                    TypeChange::TimeZone => vec![self.change_time_zone(name, &new)],
                    _ if from_time => vec![self.change_time_zone(name, &new)],
                    _ if using.as_ref().is_some_and(shifts_time)
                        && new.starts_with("timestamp") =>
                    {
                        let mut finding =
                            self.change_type("ALTER COLUMN TYPE", name, data_type, change);
                        finding.safer_alternative = IN_UTC.into();
                        vec![finding]
                    }
                    _ => vec![self.change_type("ALTER COLUMN TYPE", name, data_type, change)],
                }
            }
            Op::DropDefault => {
                let key = (self.table.clone(), column.to_string());
                if scope.file.filled.contains(&key) || self.filled.contains(&key) {
                    vec![self.drop_default(column)]
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        }
    }

    /// Whether `ALTER COLUMN ... TYPE` gives a known column another collation.
    fn changes_collation(&self, name: &Ident) -> bool {
        let known = self.known.and_then(|t| t.columns.get(&column_key(name)));
        known.is_some_and(|column| column.collation != new_collation(self.sql, name))
    }

    /// The indexes that PostgreSQL builds again although the rows stay as they
    /// are. `sorts_anew` is set if the values are compared in another way.
    fn rebuilt_indexes(&self, name: &Ident, sorts_anew: bool) -> Vec<String> {
        let column = column_key(name);
        let table = without_public(&self.table);
        let known = &self.scope.known.indexes;
        let indexes = known.iter().filter(|(_, index)| {
            // Names without quotes may differ in case.
            index.table.eq_ignore_ascii_case(table)
                && match index.uses(&column) {
                    Some(IndexUse::Computed) => true,
                    Some(IndexUse::Key) => sorts_anew,
                    None => false,
                }
        });
        let constraints = self.known.into_iter().flat_map(|table| &table.constraints);
        let keys = constraints.filter(|constraint| {
            matches!(
                constraint.kind,
                ConstraintKind::PrimaryKey | ConstraintKind::Unique
            ) && sorts_anew
                && constraint.columns.contains(&column)
        });
        indexes
            .map(|(name, _)| name.clone())
            .chain(keys.map(|key| key.effective_name(table)))
            .collect()
    }

    fn rebuild_indexes(&self, name: &Ident, data_type: &DataType, indexes: &[String]) -> Finding {
        let scope = self.scope;
        let table = &self.table;
        let column = name.value.as_str();
        let names = indexes.join("`, `");
        let mut objects = self.column_objects(column);
        objects.extend(indexes.iter().map(|index| format!("index:{index}")));
        scope
            .finding(
                "alter-column-type",
                Severity::High,
                RiskCategory::Downtime,
                "sql-altertable.html#SQL-ALTERTABLE-NOTES",
            )
            .affected_objects(objects)
            .title(format!("ALTER COLUMN TYPE {table}.{column} to {data_type}"))
            .description(format!(
                "`{table}` is locked for reads and writes while `{names}` is built again."
            ))
            .technical_explanation(
                "The rows stay as they are, but the index does not. PostgreSQL builds it again if \
                 the values are compared in another way, as with another collation or between \
                 timestamp and timestamptz, and always if it has an expression or a WHERE clause.",
            )
            .operational_impact("The whole table is read for each index.")
            .production_impact("Queries on the table wait until the indexes are built.")
            .estimated_lock(scope.long_lock())
            .estimated_runtime("Proportional to table size")
            .rollback_difficulty(RollbackDifficulty::Partial)
            .safer_alternative(
                "1. DROP INDEX CONCURRENTLY for the index, if queries can do without it\n\
                 2. Change the type, which then takes milliseconds\n\
                 3. CREATE INDEX CONCURRENTLY to build it again",
            )
            .recommendation("Build the index outside of the lock on a large table.")
            .confidence(0.9)
            .probability(0.9)
            .build()
    }

    /// Between `timestamp` and `timestamptz`.
    fn change_time_zone(&self, name: &Ident, new: &str) -> Finding {
        let scope = self.scope;
        let table = &self.table;
        let column = name.value.as_str();
        scope
            .finding(
                "alter-column-type",
                Severity::Medium,
                RiskCategory::Downtime,
                "sql-altertable.html#SQL-ALTERTABLE-NOTES",
            )
            .affected_objects(self.column_objects(column))
            .title(format!("ALTER COLUMN TYPE {table}.{column} to {new}"))
            .description(format!(
                "`{table}` is rewritten while it is locked, unless the session uses UTC."
            ))
            .technical_explanation(
                "The values are converted with the time zone of the session. If that is UTC, they \
                 stay the same and PostgreSQL 12 and newer only change the catalogue.",
            )
            .operational_impact("Heavy I/O and disk space for a second copy of the table.")
            .production_impact(
                "Queries wait for the rewrite, and with a wrong time zone every value is shifted.",
            )
            .estimated_lock(scope.long_lock())
            .estimated_runtime("Milliseconds in UTC, otherwise proportional to table size")
            .rollback_difficulty(RollbackDifficulty::Manual)
            .safer_alternative(IN_UTC)
            .recommendation(
                "Set the time zone in the file, so that it does not depend on the server.",
            )
            .confidence(0.8)
            .probability(0.4)
            .build()
    }

    fn drop_default(&self, column: &str) -> Finding {
        let scope = self.scope;
        let table = &self.table;
        scope
            .finding(
                "drop-default",
                Severity::Medium,
                RiskCategory::Integrity,
                "ddl-alter.html#DDL-ALTER-COLUMN-DEFAULT",
            )
            .affected_objects(self.column_objects(column))
            .title(format!("DROP DEFAULT on new column {table}.{column}"))
            .description(format!(
                "Inserts into `{table}` that do not set `{column}` fail, such as those of the \
                 previous application version."
            ))
            .technical_explanation(
                "The column is NOT NULL, and the default that filled it for existing rows is \
                 removed again. An application version that does not know the column cannot \
                 insert rows any more.",
            )
            .operational_impact("None beyond the ALTER itself.")
            .production_impact("Inserts fail while the previous version is still running.")
            .estimated_lock(scope.brief_lock())
            .estimated_runtime("Milliseconds")
            .rollback_difficulty(RollbackDifficulty::Automatic)
            .safer_alternative(format!(
                "1. Add `{column}` and keep its default (`db_default` in Django 5 or newer)\n\
                 2. Deploy the application version that sets the column\n\
                 3. Drop the default in a later migration, if at all"
            ))
            .recommendation("Keep the default until every running version sets the column.")
            .confidence(0.9)
            .probability(0.6)
            .build()
    }

    /// MySQL's `MODIFY` and `CHANGE`.
    fn redefine_column(
        &self,
        action: &str,
        name: &Ident,
        data_type: &DataType,
        options: &[ColumnOption],
        position: &Option<MySQLColumnPosition>,
    ) -> Vec<Finding> {
        let scope = self.scope;
        if !scope.mysql() {
            return vec![self.unsupported(action)];
        }
        let new = Column {
            data_type: canonical_type(data_type),
            nullable: !options.iter().any(|o| matches!(o, ColumnOption::NotNull)),
            default: None,
            collation: None,
        };
        // The character set and values that are computed also decide.
        let others = options.iter().any(|option| {
            matches!(
                option,
                ColumnOption::Generated { .. }
                    | ColumnOption::DialectSpecific(_)
                    | ColumnOption::CharacterSet(_)
                    | ColumnOption::Unique { .. }
            )
        }) || ["CHARACTER", "CHARSET", "COLLATE", "BINARY"]
            .iter()
            .any(|word| fallback::has_word(self.sql, word));
        let old = self.known.and_then(|t| t.columns.get(&column_key(name)));
        let change = match old {
            Some(old) if !others => types::mysql(old, &new),
            _ => TypeChange::Unclear,
        };
        let key = (self.table.clone(), name.value.clone());
        let same = scope.file.added.get(&key) == Some(&type_name(data_type));
        match (change, old) {
            (TypeChange::Same | TypeChange::Cheap, Some(old))
                if old.nullable == new.nullable && position.is_none() =>
            {
                Vec::new()
            }
            (TypeChange::Same, _) => vec![self.change_attributes(action, &name.value)],
            _ if same => vec![self.change_attributes(action, &name.value)],
            _ => vec![self.change_type(action, name, data_type, change)],
        }
    }

    fn change_type(
        &self,
        action: &str,
        name: &Ident,
        data_type: &DataType,
        change: TypeChange,
    ) -> Finding {
        let scope = self.scope;
        let table = &self.table;
        let column = name.value.as_str();
        let old = self.known.and_then(|t| t.columns.get(&column_key(name)));
        let certain = change == TypeChange::Rewrite;
        scope
            .finding(
                "alter-column-type",
                Severity::High,
                RiskCategory::Downtime,
                "sql-altertable.html#SQL-ALTERTABLE-NOTES",
            )
            .affected_objects(self.column_objects(column))
            .title(format!("{action} {table}.{column} to {data_type}"))
            .description(match old {
                Some(old) if certain => format!(
                    "Changing `{}` to `{}` rewrites `{table}` while it is locked.",
                    old.data_type,
                    canonical_type(data_type)
                ),
                _ => format!("Changing the column can rewrite `{table}` while it is locked."),
            })
            .technical_explanation(if scope.postgres() {
                "Most type changes rewrite the table and its indexes. Exceptions are widening a \
                 VARCHAR and changing VARCHAR to TEXT."
            } else {
                "Changing the data type copies the table. Attributes that the new definition \
                 leaves out, such as NOT NULL, DEFAULT and COMMENT, are removed."
            })
            .operational_impact("Heavy I/O and disk space for a second copy of the table.")
            .production_impact(
                "Queries wait for the rewrite, and values that do not fit abort it or are cut.",
            )
            .estimated_lock(scope.long_lock())
            .estimated_runtime("Proportional to table size")
            .rollback_difficulty(RollbackDifficulty::Partial)
            .safer_alternative(
                "1. Add a new column with the new type\n\
                 2. Write to both and backfill in batches\n\
                 3. Switch reads and drop the old column later",
            )
            .recommendation(if certain {
                "Avoid the rewrite on a large table."
            } else {
                "Compare the current type first; avoid rewrites on large tables."
            })
            .confidence(if certain { 0.95 } else { 0.8 })
            .probability(if certain { 0.95 } else { 0.8 })
            .build()
    }

    /// MySQL has to repeat the type to change NOT NULL or the default.
    fn change_attributes(&self, action: &str, column: &str) -> Finding {
        let scope = self.scope;
        let table = &self.table;
        scope
            .finding(
                "alter-column-type",
                Severity::Medium,
                RiskCategory::Performance,
                "sql-altertable.html",
            )
            .affected_objects(self.column_objects(column))
            .title(format!("{action} {table}.{column} keeps the type"))
            .description(format!(
                "`{table}` may be rebuilt to change the column, while reads and writes continue."
            ))
            .technical_explanation(
                "The type is the one the column was added with, so only attributes such as NOT \
                 NULL change. InnoDB does that in place, but a change of NOT NULL rebuilds the \
                 table.",
            )
            .operational_impact("Heavy I/O and disk space for a second copy of the table.")
            .production_impact("Adding NOT NULL fails if a row is still NULL.")
            .estimated_lock(scope.brief_lock())
            .estimated_runtime("Up to proportional to table size")
            .rollback_difficulty(RollbackDifficulty::Automatic)
            .safer_alternative(
                "Add ALGORITHM=INPLACE, LOCK=NONE so the statement fails instead of blocking \
                 writes.",
            )
            .recommendation("Fill every row first and run it in a quiet period.")
            .confidence(0.8)
            .probability(0.6)
            .build()
    }

    fn add_constraint(&self, constraint: &TableConstraint) -> Vec<Finding> {
        let scope = self.scope;
        if scope.sqlite() {
            return vec![self.unsupported("ADD CONSTRAINT")];
        }
        match constraint {
            TableConstraint::Unique { .. } => {
                vec![scope.unique_constraint(&self.table, "UNIQUE constraint")]
            }
            TableConstraint::PrimaryKey { .. } => {
                vec![scope.unique_constraint(&self.table, "PRIMARY KEY")]
            }
            TableConstraint::ForeignKey { .. } | TableConstraint::Check { .. }
                if self.not_valid =>
            {
                Vec::new()
            }
            // MySQL then adds the key without a look at the rows.
            TableConstraint::ForeignKey { .. } if scope.file.foreign_keys_off => Vec::new(),
            TableConstraint::ForeignKey { .. } => vec![self.foreign_key()],
            TableConstraint::Check { .. } => vec![self.check_constraint(Severity::High)],
            TableConstraint::FulltextOrSpatial { .. } => {
                vec![scope.fulltext_index(&self.table)]
            }
            TableConstraint::Index { .. } => Vec::new(),
        }
    }

    fn foreign_key(&self) -> Finding {
        let scope = self.scope;
        let table = &self.table;
        scope
            .finding(
                "add-foreign-key",
                Severity::High,
                RiskCategory::Locking,
                "sql-altertable.html",
            )
            .affected_objects(vec![format!("table:{table}")])
            .title(format!("ADD FOREIGN KEY on {table}"))
            .description("Writes are blocked on both tables while existing rows are checked.")
            .technical_explanation(if scope.postgres() {
                "A SHARE ROW EXCLUSIVE lock is held on the referencing and the referenced table \
                 until every row is validated."
            } else {
                "With foreign_key_checks enabled the table is copied and concurrent writes are \
                 blocked."
            })
            .operational_impact("Writes queue up for the whole check.")
            .production_impact("Write timeouts; orphaned rows abort the migration.")
            .estimated_lock(if scope.postgres() {
                "SHARE ROW EXCLUSIVE on both tables: writes blocked"
            } else {
                scope.long_lock()
            })
            .estimated_runtime("Proportional to table size")
            .rollback_difficulty(RollbackDifficulty::Automatic)
            .safer_alternative(if scope.postgres() {
                "1. ADD CONSTRAINT ... FOREIGN KEY ... NOT VALID\n\
                 2. VALIDATE CONSTRAINT in a separate transaction"
            } else {
                "Use gh-ost or pt-online-schema-change, or add it in a quiet period."
            })
            .recommendation("Remove orphaned rows first and separate adding from validating.")
            .build()
    }

    fn check_constraint(&self, severity: Severity) -> Finding {
        let scope = self.scope;
        let table = &self.table;
        scope
            .finding(
                "add-check-constraint",
                severity,
                RiskCategory::Locking,
                "sql-altertable.html",
            )
            .affected_objects(vec![format!("table:{table}")])
            .title(format!("ADD CHECK constraint on {table}"))
            .description(format!("`{table}` is locked while every row is checked."))
            .technical_explanation(
                "The constraint is validated against all existing rows as part of the statement.",
            )
            .operational_impact("Queries queue up for the whole check.")
            .production_impact("Timeouts; rows that violate the check abort the migration.")
            .estimated_lock(scope.long_lock())
            .estimated_runtime("Proportional to table size")
            .rollback_difficulty(RollbackDifficulty::Automatic)
            .safer_alternative(if scope.postgres() {
                "1. ADD CONSTRAINT ... CHECK (...) NOT VALID\n\
                 2. VALIDATE CONSTRAINT, which does not block reads or writes"
            } else {
                "Add the constraint in a quiet period, after checking the data."
            })
            .recommendation("Separate adding the constraint from validating it.")
            .build()
    }

    fn unsupported(&self, action: &str) -> Finding {
        let scope = self.scope;
        let database = scope.database.as_str();
        scope
            .finding(
                "unsupported-by-dialect",
                Severity::High,
                RiskCategory::Compatibility,
                "sql-altertable.html",
            )
            .affected_objects(vec![format!("table:{}", self.table)])
            .title(format!("{action} is not supported by {database}"))
            .description(format!("Most {database} versions reject this statement."))
            .technical_explanation(if scope.sqlite() {
                "SQLite's ALTER TABLE can only rename tables and columns, and add or drop simple \
                 columns."
            } else {
                "The syntax belongs to another database."
            })
            .operational_impact("The migration stops at this statement.")
            .production_impact("The deployment fails.")
            .estimated_lock("None, the statement fails")
            .estimated_runtime("None, the statement fails")
            .rollback_difficulty(RollbackDifficulty::Automatic)
            .safer_alternative(if scope.sqlite() {
                "Create a new table, copy the rows, drop the old table and rename the new one."
            } else {
                "Use the equivalent statement of the target database."
            })
            .recommendation("Check that --dialect names the database the migration runs on.")
            .confidence(0.85)
            .probability(0.95)
            .build()
    }

    fn column_objects(&self, column: &str) -> Vec<String> {
        vec![
            format!("column:{}.{column}", self.table),
            format!("table:{}", self.table),
        ]
    }
}

/// What the options of a column definition mean for existing rows.
#[derive(Default)]
struct ColumnTraits<'a> {
    required: bool,
    default: Option<&'a Expr>,
    /// `DEFAULT NULL`, which is not a default otherwise.
    explicit_null: bool,
    unique: bool,
    primary: bool,
    check: bool,
    foreign_key: bool,
    /// Computed from other columns.
    generated: bool,
    /// Computed and written to every row.
    stored: bool,
    /// SERIAL, IDENTITY or AUTO_INCREMENT.
    numbered: bool,
}

impl<'a> ColumnTraits<'a> {
    fn of(definition: &'a ColumnDef) -> Self {
        let data_type = definition.data_type.to_string().to_lowercase();
        let mut traits = Self {
            numbered: matches!(
                data_type.as_str(),
                "serial" | "bigserial" | "smallserial" | "serial2" | "serial4" | "serial8"
            ),
            ..Self::default()
        };
        for option in &definition.options {
            match &option.option {
                ColumnOption::NotNull => traits.required = true,
                ColumnOption::Default(Expr::Value(Value::Null)) => traits.explicit_null = true,
                ColumnOption::Default(expr) => traits.default = Some(expr),
                ColumnOption::Unique { is_primary, .. } => {
                    traits.unique = true;
                    traits.primary |= is_primary;
                    traits.required |= is_primary;
                }
                ColumnOption::Check(_) => traits.check = true,
                ColumnOption::ForeignKey { .. } => traits.foreign_key = true,
                ColumnOption::Identity(_) => traits.numbered = true,
                ColumnOption::Generated {
                    generation_expr: None,
                    ..
                } => traits.numbered = true,
                ColumnOption::Generated {
                    generated_as,
                    generation_expr_mode,
                    ..
                } => {
                    traits.generated = true;
                    traits.stored = *generated_as == GeneratedAs::ExpStored
                        || matches!(generation_expr_mode, Some(GeneratedExpressionMode::Stored));
                }
                ColumnOption::DialectSpecific(tokens) => {
                    traits.numbered |= tokens
                        .iter()
                        .any(|t| t.to_string().to_uppercase().starts_with("AUTO"));
                }
                _ => {}
            }
        }
        traits
    }
}

/// Whether `USING` only repeats the column, as in `x::text`.
fn is_cast(using: &Expr, column: &Ident, new: &str) -> bool {
    match using {
        Expr::Identifier(name) => column_key(name) == column_key(column),
        Expr::Nested(inner) => is_cast(inner, column, new),
        Expr::Cast {
            expr, data_type, ..
        } => canonical_type(data_type) == new && is_cast(expr, column, new),
        _ => false,
    }
}

/// `x AT TIME ZONE 'UTC'`
fn shifts_time(using: &Expr) -> bool {
    matches!(using, Expr::AtTimeZone { .. })
}

/// How to change between `timestamp` and `timestamptz` at once.
const IN_UTC: &str = "If the values are in UTC, leave out USING and run in the same session:\n\
                      1. SET timezone = 'UTC'\n\
                      2. ALTER TABLE ... ALTER COLUMN ... TYPE ...";

/// Whether SQLite accepts the expression as the default of an added column.
fn is_constant(expr: &Expr) -> bool {
    match expr {
        Expr::Value(_) => true,
        Expr::UnaryOp { expr, .. } => is_constant(expr),
        // TRUE and FALSE may be read as identifiers.
        Expr::Identifier(ident) => !ident.value.to_uppercase().starts_with("CURRENT_"),
        _ => false,
    }
}
