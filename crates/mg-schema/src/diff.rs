#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchemaChangeKind {
    TableAdded,
    TableRemoved,
    TableRenamed,
    ColumnAdded,
    ColumnRemoved,
    ColumnRenamed,
    ColumnTypeChanged,
    ColumnNullableChanged,
    IndexAdded,
    IndexRemoved,
}

#[derive(Debug, Clone)]
pub struct SchemaChange {
    pub kind: SchemaChangeKind,
    pub object: String,
    pub details: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

pub fn diff_schemas(
    before: &crate::model::Schema,
    after: &crate::model::Schema,
) -> Vec<SchemaChange> {
    let mut changes = Vec::new();

    for name in before.table_names() {
        if !after.tables.contains_key(name) {
            changes.push(SchemaChange {
                kind: SchemaChangeKind::TableRemoved,
                object: format!("table:{name}"),
                details: format!("Table `{name}` was removed"),
                before: Some(name.to_string()),
                after: None,
            });
        }
    }

    for (name, after_table) in &after.tables {
        if let Some(before_table) = before.tables.get(name) {
            for (col_name, after_col) in &after_table.columns {
                if let Some(before_col) = before_table.columns.get(col_name) {
                    if before_col.data_type != after_col.data_type {
                        changes.push(SchemaChange {
                            kind: SchemaChangeKind::ColumnTypeChanged,
                            object: format!("column:{name}.{col_name}"),
                            details: format!(
                                "Column `{name}.{col_name}` type changed from {} to {}",
                                before_col.data_type, after_col.data_type
                            ),
                            before: Some(before_col.data_type.clone()),
                            after: Some(after_col.data_type.clone()),
                        });
                    }
                    if before_col.nullable != after_col.nullable {
                        changes.push(SchemaChange {
                            kind: SchemaChangeKind::ColumnNullableChanged,
                            object: format!("column:{name}.{col_name}"),
                            details: format!(
                                "Column `{name}.{col_name}` nullable changed from {} to {}",
                                before_col.nullable, after_col.nullable
                            ),
                            before: Some(before_col.nullable.to_string()),
                            after: Some(after_col.nullable.to_string()),
                        });
                    }
                } else {
                    changes.push(SchemaChange {
                        kind: SchemaChangeKind::ColumnAdded,
                        object: format!("column:{name}.{col_name}"),
                        details: format!("Column `{name}.{col_name}` was added"),
                        before: None,
                        after: Some(after_col.data_type.clone()),
                    });
                }
            }
            for col_name in before_table.columns.keys() {
                if !after_table.columns.contains_key(col_name) {
                    changes.push(SchemaChange {
                        kind: SchemaChangeKind::ColumnRemoved,
                        object: format!("column:{name}.{col_name}"),
                        details: format!("Column `{name}.{col_name}` was removed"),
                        before: Some(col_name.clone()),
                        after: None,
                    });
                }
            }
        } else {
            changes.push(SchemaChange {
                kind: SchemaChangeKind::TableAdded,
                object: format!("table:{name}"),
                details: format!("Table `{name}` was added"),
                before: None,
                after: Some(name.clone()),
            });
        }
    }

    for (idx_name, _) in &before.indexes {
        if !after.indexes.contains_key(idx_name) {
            changes.push(SchemaChange {
                kind: SchemaChangeKind::IndexRemoved,
                object: format!("index:{idx_name}"),
                details: format!("Index `{idx_name}` was removed"),
                before: Some(idx_name.clone()),
                after: None,
            });
        }
    }

    for (idx_name, idx) in &after.indexes {
        if !before.indexes.contains_key(idx_name) {
            changes.push(SchemaChange {
                kind: SchemaChangeKind::IndexAdded,
                object: format!("index:{idx_name}"),
                details: format!("Index `{idx_name}` on `{}` was added", idx.table),
                before: None,
                after: Some(idx_name.clone()),
            });
        }
    }

    changes
}
