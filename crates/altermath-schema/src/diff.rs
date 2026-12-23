use crate::model::{Column, Schema, Table};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaChangeKind {
    TableAdded,
    TableRemoved,
    ColumnAdded,
    ColumnRemoved,
    ColumnTypeChanged,
    ColumnNullableChanged,
    ColumnDefaultChanged,
    IndexAdded,
    IndexRemoved,
    IndexChanged,
    ConstraintAdded,
    ConstraintRemoved,
    ViewAdded,
    ViewRemoved,
    ViewChanged,
}

#[derive(Debug, Clone)]
pub struct SchemaChange {
    pub kind: SchemaChangeKind,
    /// Name with its type, such as `table:users`.
    pub object: String,
    pub details: String,
}

/// Lists what differs between two schemas. Renames appear as a removal and an
/// addition, since the files do not say that they belong together.
pub fn diff_schemas(before: &Schema, after: &Schema) -> Vec<SchemaChange> {
    use SchemaChangeKind as Kind;

    let mut changes = Changes(Vec::new());

    for name in before.tables.keys() {
        if !after.tables.contains_key(name) {
            changes.add(Kind::TableRemoved, format!("table:{name}"), "was removed");
        }
    }
    for (name, table) in &after.tables {
        match before.tables.get(name) {
            Some(previous) => changes.diff_table(name, previous, table),
            None => changes.add(Kind::TableAdded, format!("table:{name}"), "was added"),
        }
    }

    for name in before.indexes.keys() {
        if !after.indexes.contains_key(name) {
            changes.add(Kind::IndexRemoved, format!("index:{name}"), "was removed");
        }
    }
    for (name, index) in &after.indexes {
        let object = format!("index:{name}");
        match before.indexes.get(name) {
            None => {
                let text = format!("on `{}` was added", index.table);
                changes.add(Kind::IndexAdded, object, &text);
            }
            Some(previous) if previous != index => {
                changes.add(Kind::IndexChanged, object, "has a different definition");
            }
            Some(_) => {}
        }
    }

    for name in before.views.keys() {
        if !after.views.contains_key(name) {
            changes.add(Kind::ViewRemoved, format!("view:{name}"), "was removed");
        }
    }
    for (name, view) in &after.views {
        let object = format!("view:{name}");
        match before.views.get(name) {
            None => changes.add(Kind::ViewAdded, object, "was added"),
            Some(previous) if previous != view => {
                changes.add(Kind::ViewChanged, object, "has a different definition");
            }
            Some(_) => {}
        }
    }

    changes.0
}

struct Changes(Vec<SchemaChange>);

impl Changes {
    /// `text` completes a sentence that starts with the object.
    fn add(&mut self, kind: SchemaChangeKind, object: String, text: &str) {
        let (object_type, name) = object.split_once(':').unwrap_or(("object", &object));
        let details = format!("The {object_type} `{name}` {text}.");
        self.0.push(SchemaChange {
            kind,
            object,
            details,
        });
    }

    fn diff_table(&mut self, table: &str, before: &Table, after: &Table) {
        use SchemaChangeKind as Kind;

        for (name, column) in &after.columns {
            let object = format!("column:{table}.{name}");
            match before.columns.get(name) {
                Some(previous) => self.diff_column(&object, previous, column),
                None => {
                    let text = format!("({}) was added", column.data_type);
                    self.add(Kind::ColumnAdded, object, &text);
                }
            }
        }
        for name in before.columns.keys() {
            if !after.columns.contains_key(name) {
                self.add(
                    Kind::ColumnRemoved,
                    format!("column:{table}.{name}"),
                    "was removed",
                );
            }
        }

        let only_in = |a: &Table, b: &Table| -> Vec<String> {
            a.constraints
                .iter()
                .filter(|c| !b.constraints.iter().any(|other| c.is_equivalent(other)))
                .map(|c| c.describe())
                .collect()
        };
        for constraint in only_in(before, after) {
            let text = format!("no longer has the constraint {constraint}");
            self.add(Kind::ConstraintRemoved, format!("table:{table}"), &text);
        }
        for constraint in only_in(after, before) {
            let text = format!("has a new constraint {constraint}");
            self.add(Kind::ConstraintAdded, format!("table:{table}"), &text);
        }
    }

    fn diff_column(&mut self, object: &str, before: &Column, after: &Column) {
        use SchemaChangeKind as Kind;

        if before.data_type != after.data_type {
            let text = format!("changed from {} to {}", before.data_type, after.data_type);
            self.add(Kind::ColumnTypeChanged, object.to_string(), &text);
        }
        if before.nullable != after.nullable {
            let text = if after.nullable {
                "now accepts NULL"
            } else {
                "no longer accepts NULL"
            };
            self.add(Kind::ColumnNullableChanged, object.to_string(), text);
        }
        if before.default != after.default {
            let show = |default: &Option<String>| default.clone().unwrap_or("none".into());
            let text = format!(
                "changed its default from {} to {}",
                show(&before.default),
                show(&after.default)
            );
            self.add(Kind::ColumnDefaultChanged, object.to_string(), &text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_schema_from_statements;
    use altermath_core::DatabaseKind;
    use altermath_core::DatabaseKind::{MySQL, PostgreSQL};
    use altermath_parser::extract_statements;
    use SchemaChangeKind::*;

    fn diff_on(database: DatabaseKind, before: &str, after: &str) -> Vec<SchemaChangeKind> {
        let schema = |sql| build_schema_from_statements(&extract_statements(sql, database));
        diff_schemas(&schema(before), &schema(after))
            .iter()
            .map(|change| change.kind)
            .collect()
    }

    fn diff(before: &str, after: &str) -> Vec<SchemaChangeKind> {
        diff_on(PostgreSQL, before, after)
    }

    #[test]
    fn finds_every_kind_of_change() {
        let table = "CREATE TABLE a (id INT, x INT);";
        for (before, after, expected) in [
            ("", table, TableAdded),
            (table, "", TableRemoved),
            ("CREATE TABLE a (id INT)", table, ColumnAdded),
            (table, "CREATE TABLE a (id INT)", ColumnRemoved),
            (table, "CREATE TABLE a (id INT, x TEXT)", ColumnTypeChanged),
            (
                table,
                "CREATE TABLE a (id INT, x INT NOT NULL)",
                ColumnNullableChanged,
            ),
            (
                table,
                "CREATE TABLE a (id INT, x INT DEFAULT 1)",
                ColumnDefaultChanged,
            ),
            (
                table,
                "CREATE TABLE a (id INT, x INT UNIQUE)",
                ConstraintAdded,
            ),
            (
                "CREATE TABLE a (id INT, x INT, CHECK (x > 0))",
                table,
                ConstraintRemoved,
            ),
            ("", "CREATE INDEX i ON a (id)", IndexAdded),
            ("CREATE INDEX i ON a (id)", "", IndexRemoved),
            (
                "CREATE INDEX i ON a (id)",
                "CREATE INDEX i ON a (id) WHERE id > 0",
                IndexChanged,
            ),
            ("", "CREATE VIEW v AS SELECT 1", ViewAdded),
            ("CREATE VIEW v AS SELECT 1", "", ViewRemoved),
            (
                "CREATE VIEW v AS SELECT 1",
                "CREATE VIEW v AS SELECT 2",
                ViewChanged,
            ),
        ] {
            assert_eq!(diff(before, after), [expected], "{before} -> {after}");
        }
    }

    #[test]
    fn different_spellings_are_the_same_schema() {
        assert_eq!(
            diff(
                "CREATE TABLE Users (id INT PRIMARY KEY, name VARCHAR(10), x INT UNIQUE)",
                "CREATE TABLE users (ID integer, Name character varying(10), x int4, \
                 CONSTRAINT pk PRIMARY KEY (id), CONSTRAINT u UNIQUE (x))"
            ),
            []
        );
    }

    #[test]
    fn alterations_are_replayed() {
        assert_eq!(
            diff(
                "CREATE TABLE t (id INT, a INT, b INT DEFAULT 1, c INT NOT NULL UNIQUE, d INT);\n\
                 CREATE INDEX i ON t (a); CREATE INDEX j ON t (d); CREATE VIEW v AS SELECT 1;\n\
                 ALTER TABLE t ALTER COLUMN a SET NOT NULL;\n\
                 ALTER TABLE t ALTER COLUMN a SET DEFAULT 5;\n\
                 ALTER TABLE t ALTER COLUMN b DROP DEFAULT;\n\
                 ALTER TABLE t ALTER COLUMN b TYPE TEXT;\n\
                 ALTER TABLE t ALTER COLUMN c DROP NOT NULL;\n\
                 ALTER TABLE t DROP CONSTRAINT t_c_key;\n\
                 ALTER TABLE t DROP COLUMN d;\n\
                 ALTER TABLE t RENAME COLUMN c TO e;\n\
                 ALTER TABLE t ADD PRIMARY KEY (id);\n\
                 ALTER TABLE t RENAME TO s; DROP INDEX i; DROP VIEW v;",
                "CREATE TABLE s (id INT PRIMARY KEY, a INT NOT NULL DEFAULT 5, b TEXT, e INT)"
            ),
            []
        );
    }

    #[test]
    fn mysql_column_redefinitions_are_replayed() {
        assert_eq!(
            diff_on(
                MySQL,
                "CREATE TABLE t (a INT NOT NULL, b INT);\n\
                 ALTER TABLE t MODIFY COLUMN a BIGINT;\n\
                 ALTER TABLE t CHANGE COLUMN b c INT NOT NULL;",
                "CREATE TABLE t (a BIGINT, c INT NOT NULL)"
            ),
            []
        );
    }
}
