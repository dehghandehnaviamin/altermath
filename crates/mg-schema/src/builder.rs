use mg_parser::extractor::ParsedStatement;
use sqlparser::ast::{
    ColumnDef, ColumnOption, ObjectName, Statement, TableConstraint,
};

use crate::model::{
    Column, Constraint, ConstraintKind, IndexDef, Schema, Table, ViewDef,
};

pub fn build_schema_from_statements(statements: &[ParsedStatement]) -> Schema {
    let mut schema = Schema::default();

    for parsed in statements {
        apply_statement(&mut schema, &parsed.statement);
    }

    schema
}

fn apply_statement(schema: &mut Schema, statement: &Statement) {
    match statement {
        Statement::CreateTable(create_table) => {
            let table_name = object_name_to_string(&create_table.name);
            let mut table = Table {
                name: table_name.clone(),
                columns: Default::default(),
                constraints: Vec::new(),
            };

            for col in &create_table.columns {
                let column = column_def_to_column(col);
                table.columns.insert(column.name.clone(), column);
            }

            for constraint in &create_table.constraints {
                if let Some(c) = table_constraint_to_constraint(constraint) {
                    table.constraints.push(c);
                }
            }

            schema.tables.insert(table_name, table);
        }
        Statement::AlterTable {
            name,
            operations,
            ..
        } => {
            let table_name = object_name_to_string(name);
            if let Some(table) = schema.tables.get_mut(&table_name) {
                for op in operations {
                    match op {
                        sqlparser::ast::AlterTableOperation::AddColumn { column_def, .. } => {
                            let column = column_def_to_column(column_def);
                            table.columns.insert(column.name.clone(), column);
                        }
                        sqlparser::ast::AlterTableOperation::DropColumn { column_name, .. } => {
                            table.columns.shift_remove(&column_name.value);
                        }
                        sqlparser::ast::AlterTableOperation::RenameColumn {
                            old_column_name,
                            new_column_name,
                        } => {
                            if let Some(col) = table.columns.shift_remove(&old_column_name.value) {
                                let mut new_col = col;
                                new_col.name = new_column_name.value.clone();
                                table.columns.insert(new_column_name.value.clone(), new_col);
                            }
                        }
                        sqlparser::ast::AlterTableOperation::AlterColumn { column_name, op } => {
                            if let Some(col) = table.columns.get_mut(&column_name.value) {
                                if let sqlparser::ast::AlterColumnOperation::SetDataType {
                                    data_type,
                                    ..
                                } = op
                                {
                                    col.data_type = data_type.to_string();
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        Statement::Drop {
            object_type,
            names,
            ..
        } => {
            if *object_type == sqlparser::ast::ObjectType::Table {
                for name in names {
                    schema.tables.shift_remove(&object_name_to_string(name));
                }
            }
        }
        Statement::CreateIndex(create_index) => {
            let idx_name = create_index
                .name
                .as_ref()
                .map(object_name_to_string)
                .unwrap_or_else(|| format!("idx_{}", object_name_to_string(&create_index.table_name)));
            schema.indexes.insert(
                idx_name.clone(),
                IndexDef {
                    name: idx_name,
                    table: object_name_to_string(&create_index.table_name),
                    columns: create_index
                        .columns
                        .iter()
                        .filter_map(|c| expr_to_column_name(&c.expr))
                        .collect(),
                    unique: create_index.unique,
                    concurrent: create_index.concurrently,
                },
            );
        }
        Statement::CreateView {
            name,
            query,
            materialized,
            ..
        } => {
            let view_name = object_name_to_string(name);
            schema.views.insert(
                view_name.clone(),
                ViewDef {
                    name: view_name,
                    definition: query.to_string(),
                    materialized: *materialized,
                },
            );
        }
        _ => {}
    }
}

fn object_name_to_string(name: &ObjectName) -> String {
    name.0
        .iter()
        .map(|i| i.value.clone())
        .collect::<Vec<_>>()
        .join(".")
}

fn expr_to_column_name(expr: &sqlparser::ast::Expr) -> Option<String> {
    match expr {
        sqlparser::ast::Expr::Identifier(ident) => Some(ident.value.clone()),
        sqlparser::ast::Expr::CompoundIdentifier(idents) => {
            Some(idents.last()?.value.clone())
        }
        _ => None,
    }
}

fn column_def_to_column(col: &ColumnDef) -> Column {
    let nullable = !col
        .options
        .iter()
        .any(|o| matches!(o.option, ColumnOption::NotNull));

    let default = col.options.iter().find_map(|o| {
        if let ColumnOption::Default(expr) = &o.option {
            Some(expr.to_string())
        } else {
            None
        }
    });

    Column {
        name: col.name.value.clone(),
        data_type: col.data_type.to_string(),
        nullable,
        default,
    }
}

fn table_constraint_to_constraint(constraint: &TableConstraint) -> Option<Constraint> {
    match constraint {
        TableConstraint::PrimaryKey { columns, name, .. } => Some(Constraint {
            name: name.as_ref().map(|i| i.value.clone()),
            kind: ConstraintKind::PrimaryKey,
            columns: columns.iter().map(|i| i.value.clone()).collect(),
            reference_table: None,
            reference_columns: Vec::new(),
        }),
        TableConstraint::ForeignKey {
            columns,
            name,
            foreign_table,
            referred_columns,
            ..
        } => Some(Constraint {
            name: name.as_ref().map(|i| i.value.clone()),
            kind: ConstraintKind::ForeignKey,
            columns: columns.iter().map(|i| i.value.clone()).collect(),
            reference_table: Some(object_name_to_string(foreign_table)),
            reference_columns: referred_columns.iter().map(|i| i.value.clone()).collect(),
        }),
        TableConstraint::Unique { columns, name, .. } => Some(Constraint {
            name: name.as_ref().map(|i| i.value.clone()),
            kind: ConstraintKind::Unique,
            columns: columns.iter().map(|i| i.value.clone()).collect(),
            reference_table: None,
            reference_columns: Vec::new(),
        }),
        _ => None,
    }
}
