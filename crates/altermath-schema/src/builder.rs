use altermath_parser::ParsedStatement;
use sqlparser::ast::{
    AlterColumnOperation, AlterTableOperation, ColumnDef, ColumnOption, DataType, Expr, Ident,
    ObjectName, ObjectType, Statement, TableConstraint,
};

use crate::model::{Column, Constraint, ConstraintKind, IndexDef, Schema, Table, ViewDef};

/// Replays the statements to find the schema they lead to. Statements without
/// a syntax tree have no effect.
pub fn build_schema_from_statements(statements: &[ParsedStatement]) -> Schema {
    let mut schema = Schema::default();
    for statement in statements.iter().filter_map(|s| s.statement.as_ref()) {
        apply_statement(&mut schema, statement);
    }
    schema
}

fn apply_statement(schema: &mut Schema, statement: &Statement) {
    match statement {
        Statement::CreateTable(create) => {
            let name = object_name(&create.name);
            if create.if_not_exists && schema.tables.contains_key(&name) {
                return;
            }
            let mut table = Table::default();
            for definition in &create.columns {
                add_column(&mut table, definition);
            }
            for constraint in &create.constraints {
                add_constraint(&mut table, constraint);
            }
            schema.tables.insert(name, table);
        }
        Statement::AlterTable {
            name, operations, ..
        } => {
            let mut name = object_name(name);
            for operation in operations {
                if let AlterTableOperation::RenameTable { table_name } = operation {
                    let new_name = object_name(table_name);
                    rename_table(schema, &name, &new_name);
                    name = new_name;
                } else {
                    alter_table(schema, &name, operation);
                }
            }
        }
        Statement::Drop {
            object_type, names, ..
        } => {
            for name in names.iter().map(object_name) {
                match object_type {
                    ObjectType::Table => {
                        schema.tables.shift_remove(&name);
                        schema.indexes.retain(|_, index| index.table != name);
                    }
                    ObjectType::Index => {
                        schema.indexes.shift_remove(&name);
                    }
                    ObjectType::View => {
                        schema.views.shift_remove(&name);
                    }
                    _ => {}
                }
            }
        }
        Statement::CreateIndex(create) => {
            let table = object_name(&create.table_name);
            let columns: Vec<String> = create.columns.iter().map(ToString::to_string).collect();
            let name = create
                .name
                .as_ref()
                .map_or_else(|| format!("{table}_{}_idx", columns.join("_")), object_name);
            schema.indexes.insert(
                name,
                IndexDef {
                    table,
                    columns,
                    unique: create.unique,
                    method: create.using.as_ref().map(identifier),
                    filter: create.predicate.as_ref().map(ToString::to_string),
                },
            );
        }
        Statement::CreateView {
            name,
            query,
            materialized,
            ..
        } => {
            schema.views.insert(
                object_name(name),
                ViewDef {
                    definition: query.to_string(),
                    materialized: *materialized,
                },
            );
        }
        _ => {}
    }
}

fn rename_table(schema: &mut Schema, old: &str, new: &str) {
    if let Some(table) = schema.tables.shift_remove(old) {
        schema.tables.insert(new.to_string(), table);
    }
    for index in schema.indexes.values_mut() {
        if index.table == old {
            index.table = new.to_string();
        }
    }
}

fn alter_table(schema: &mut Schema, name: &str, operation: &AlterTableOperation) {
    use AlterTableOperation as Op;

    let Some(table) = schema.tables.get_mut(name) else {
        return;
    };
    match operation {
        Op::AddColumn { column_def, .. } => add_column(table, column_def),
        Op::DropColumn { column_name, .. } => {
            let column = identifier(column_name);
            table.columns.shift_remove(&column);
            // Whatever uses the column goes with it.
            table.constraints.retain(|c| !c.columns.contains(&column));
            schema
                .indexes
                .retain(|_, index| index.table != name || !index.columns.contains(&column));
        }
        Op::RenameColumn {
            old_column_name,
            new_column_name,
        } => rename_column(
            table,
            &identifier(old_column_name),
            &identifier(new_column_name),
        ),
        Op::AlterColumn { column_name, op } => {
            if let Some(column) = table.columns.get_mut(&identifier(column_name)) {
                match op {
                    AlterColumnOperation::SetNotNull => column.nullable = false,
                    AlterColumnOperation::DropNotNull => column.nullable = true,
                    AlterColumnOperation::SetDefault { value } => {
                        column.default = Some(value.to_string());
                    }
                    AlterColumnOperation::DropDefault => column.default = None,
                    AlterColumnOperation::SetDataType { data_type, .. } => {
                        column.data_type = canonical_type(data_type);
                    }
                    AlterColumnOperation::AddGenerated { .. } => {}
                }
            }
        }
        Op::ModifyColumn {
            col_name,
            data_type,
            options,
            ..
        } => {
            let column = column(data_type, options.iter());
            table.columns.insert(identifier(col_name), column);
        }
        Op::ChangeColumn {
            old_name,
            new_name,
            data_type,
            options,
            ..
        } => {
            let new_name = identifier(new_name);
            rename_column(table, &identifier(old_name), &new_name);
            table
                .columns
                .insert(new_name, column(data_type, options.iter()));
        }
        Op::AddConstraint(constraint) => add_constraint(table, constraint),
        Op::DropConstraint {
            name: constraint, ..
        } => {
            let constraint = identifier(constraint);
            table
                .constraints
                .retain(|c| c.effective_name(name) != constraint);
        }
        Op::DropPrimaryKey => table
            .constraints
            .retain(|c| c.kind != ConstraintKind::PrimaryKey),
        _ => {}
    }
}

fn rename_column(table: &mut Table, old: &str, new: &str) {
    if let Some(column) = table.columns.shift_remove(old) {
        table.columns.insert(new.to_string(), column);
    }
    for name in table.constraints.iter_mut().flat_map(|c| &mut c.columns) {
        if name == old {
            *name = new.to_string();
        }
    }
}

fn add_column(table: &mut Table, definition: &ColumnDef) {
    let name = identifier(&definition.name);
    let options = || definition.options.iter().map(|o| &o.option);

    for option in definition.options.iter() {
        let (kind, details) = match &option.option {
            ColumnOption::Unique {
                is_primary: true, ..
            } => (ConstraintKind::PrimaryKey, String::new()),
            ColumnOption::Unique { .. } => (ConstraintKind::Unique, String::new()),
            ColumnOption::ForeignKey {
                foreign_table,
                referred_columns,
                ..
            } => (
                ConstraintKind::ForeignKey,
                reference(foreign_table, referred_columns),
            ),
            ColumnOption::Check(expr) => {
                push_check(table, option.name.as_ref(), expr);
                continue;
            }
            _ => continue,
        };
        table.constraints.push(Constraint {
            name: option.name.as_ref().map(identifier),
            kind,
            columns: vec![name.clone()],
            details,
        });
    }
    table
        .columns
        .insert(name, column(&definition.data_type, options()));
}

fn column<'a>(data_type: &DataType, options: impl Iterator<Item = &'a ColumnOption>) -> Column {
    let mut column = Column {
        data_type: canonical_type(data_type),
        nullable: true,
        default: None,
    };
    for option in options {
        match option {
            ColumnOption::NotNull
            | ColumnOption::Unique {
                is_primary: true, ..
            } => column.nullable = false,
            ColumnOption::Default(expr) => column.default = Some(expr.to_string()),
            _ => {}
        }
    }
    column
}

fn add_constraint(table: &mut Table, constraint: &TableConstraint) {
    let (name, kind, columns, details) = match constraint {
        TableConstraint::PrimaryKey { name, columns, .. } => {
            for column in columns.iter().map(identifier) {
                if let Some(column) = table.columns.get_mut(&column) {
                    column.nullable = false;
                }
            }
            (name, ConstraintKind::PrimaryKey, columns, String::new())
        }
        TableConstraint::Unique { name, columns, .. } => {
            (name, ConstraintKind::Unique, columns, String::new())
        }
        TableConstraint::ForeignKey {
            name,
            columns,
            foreign_table,
            referred_columns,
            ..
        } => (
            name,
            ConstraintKind::ForeignKey,
            columns,
            reference(foreign_table, referred_columns),
        ),
        TableConstraint::Check { name, expr } => {
            push_check(table, name.as_ref(), expr);
            return;
        }
        TableConstraint::Index { .. } | TableConstraint::FulltextOrSpatial { .. } => return,
    };
    table.constraints.push(Constraint {
        name: name.as_ref().map(identifier),
        kind,
        columns: columns.iter().map(identifier).collect(),
        details,
    });
}

fn push_check(table: &mut Table, name: Option<&Ident>, expr: &Expr) {
    table.constraints.push(Constraint {
        name: name.map(identifier),
        kind: ConstraintKind::Check,
        columns: Vec::new(),
        details: format!("({expr})"),
    });
}

fn reference(table: &ObjectName, columns: &[Ident]) -> String {
    let columns: Vec<String> = columns.iter().map(identifier).collect();
    format!("REFERENCES {} ({})", object_name(table), columns.join(", "))
}

fn object_name(name: &ObjectName) -> String {
    let parts: Vec<String> = name.0.iter().map(identifier).collect();
    parts.join(".")
}

/// Unquoted identifiers ignore case.
fn identifier(ident: &Ident) -> String {
    if ident.quote_style.is_some() {
        ident.value.clone()
    } else {
        ident.value.to_lowercase()
    }
}

/// Spells synonyms of a type the same way.
fn canonical_type(data_type: &DataType) -> String {
    let text = data_type.to_string().to_lowercase();
    let (name, arguments) = match text.find('(') {
        Some(at) => (text[..at].trim_end(), &text[at..]),
        None => (text.as_str(), ""),
    };
    let name = match name {
        "int" | "int4" => "integer",
        "int2" => "smallint",
        "int8" => "bigint",
        "bool" => "boolean",
        "float4" => "real",
        "float8" | "double" => "double precision",
        "decimal" | "dec" => "numeric",
        "char" => "character",
        "varchar" | "char varying" => "character varying",
        "timestamp without time zone" => "timestamp",
        "timestamptz" => "timestamp with time zone",
        other => other,
    };
    format!("{name}{arguments}")
}
