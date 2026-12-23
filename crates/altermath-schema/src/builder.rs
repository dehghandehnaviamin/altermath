use altermath_parser::words::{created_table, mentions, scan_words, upper_words, Literals, Word};
use altermath_parser::ParsedStatement;
use sqlparser::ast::{
    AlterColumnOperation, AlterIndexOperation, AlterTableOperation, ColumnDef, ColumnOption,
    DataType, Expr, Ident, ObjectName, ObjectType, Statement, TableConstraint,
};

use crate::model::{Column, Constraint, ConstraintKind, IndexDef, Schema, Table, ViewDef};

/// Replays the statements to find the schema they lead to. Statements without
/// a syntax tree have no effect.
pub fn build_schema_from_statements(statements: &[ParsedStatement]) -> Schema {
    let mut schema = Schema::default();
    for parsed in statements {
        if let Some(statement) = &parsed.statement {
            apply_statement(&mut schema, statement, !parsed.not_valid);
        }
    }
    schema
}

impl Schema {
    /// Replays a statement of a migration that ran earlier. What it leaves
    /// uncertain is forgotten, so that the rest can be relied on.
    pub fn replay(&mut self, parsed: &ParsedStatement) {
        self.note_definition(&parsed.sql);
        match &parsed.statement {
            Some(statement) if !parsed.conditional => {
                apply_statement(self, statement, !parsed.not_valid);
                self.note_collations(statement, &parsed.sql);
            }
            Some(statement) => self.forget(statement),
            None => {
                if let Some((name, guarded)) = created_table(&parsed.sql) {
                    let name = word_key(&parsed.sql, &name);
                    if parsed.conditional {
                        self.tables.shift_remove(&name);
                    } else if !guarded || !self.tables.contains_key(&name) {
                        // It exists, but nothing is known about its columns.
                        self.tables.insert(name, Table::default());
                    }
                } else if let Some(names) = dropped_indexes(&parsed.sql) {
                    for name in names {
                        self.drop_index(&name);
                    }
                } else if let Some((name, index)) = unparsed_index(&parsed.sql) {
                    self.indexes.insert(name, index);
                } else if let Some((table, constraint)) = validated_constraint(&parsed.sql) {
                    if let Some(table) = self.tables.get_mut(&table) {
                        for known in &mut table.constraints {
                            known.valid |= known.name.as_ref() == Some(&constraint);
                        }
                    }
                } else if !is_harmless(&parsed.sql) {
                    self.forget_mentioned(&parsed.sql);
                }
            }
        }
    }

    /// Remembers the collations of `ALTER COLUMN ... TYPE`, which are not part of
    /// the syntax tree.
    fn note_collations(&mut self, statement: &Statement, sql: &str) {
        let Statement::AlterTable {
            name, operations, ..
        } = statement
        else {
            return;
        };
        if !mentions(sql, "COLLATE") {
            return;
        }
        let Some(table) = self.tables.get_mut(&table_key(name)) else {
            return;
        };
        for operation in operations {
            if let AlterTableOperation::AlterColumn {
                column_name,
                op: AlterColumnOperation::SetDataType { .. },
            } = operation
            {
                if let Some(column) = table.columns.get_mut(&column_key(column_name)) {
                    column.collation = new_collation(sql, column_name);
                }
            }
        }
    }

    /// Forgets an index. That of `s.a` is `s.i`, although it is created as `i`.
    fn drop_index(&mut self, name: &str) {
        let short = name.rsplit_once('.');
        self.indexes.retain(|known, index| {
            let same = known == name
                || short.is_some_and(|(schema, short)| {
                    known == short
                        && index.table.rsplit_once('.').map_or("public", |(s, _)| s) == schema
                });
            !same
        });
    }

    /// Remembers functions and domains, which decide what a column default or
    /// a data type costs.
    fn note_definition(&mut self, sql: &str) {
        let starts = |word: &str| {
            let start = sql.get(..word.len());
            start.is_some_and(|start| start.eq_ignore_ascii_case(word))
        };
        if !starts("CREATE") {
            return;
        }
        let words = scan_words(sql, Literals::Skip);
        let is = |i: usize, text: &str| {
            let word = words.get(i);
            word.is_some_and(|w| w.text.eq_ignore_ascii_case(text))
        };
        if is(1, "POLICY") {
            let on = (2..words.len()).find(|&i| is(i, "ON"));
            if let Some(table) = on.and_then(|on| words.get(on + 1)) {
                let name = table.text.strip_prefix("public.").unwrap_or(&table.text);
                self.policies.insert(name.to_lowercase());
            }
            return;
        }
        let at = if is(1, "OR") { 3 } else { 1 };
        let Some(name) = words.get(at + 1) else {
            return;
        };
        let name = name.text.rsplit('.').next().unwrap_or_default();
        let name = name.to_lowercase();
        if is(at, "FUNCTION") {
            self.functions.insert(name, sql.to_string());
        } else if is(at, "DOMAIN") {
            self.domains.insert(name, sql.to_string());
        }
    }

    /// Forgets what a statement may or may not have changed.
    fn forget(&mut self, statement: &Statement) {
        match statement {
            Statement::AlterTable {
                name, operations, ..
            } => {
                let table = table_key(name);
                for operation in operations {
                    use AlterTableOperation as Op;
                    let column = match operation {
                        // The same with and without the change.
                        Op::AlterColumn {
                            column_name,
                            op: AlterColumnOperation::SetDataType { data_type, .. },
                        } if self.has_type(&table, column_name, data_type) => continue,
                        // Constraints that are not known have no effect here.
                        Op::AddConstraint(TableConstraint::PrimaryKey { .. }) => None,
                        Op::AddConstraint(_) => continue,
                        Op::AddColumn { column_def, .. } => Some(&column_def.name),
                        Op::DropColumn { column_name, .. }
                        | Op::AlterColumn { column_name, .. } => Some(column_name),
                        _ => None,
                    };
                    match (column, self.tables.get_mut(&table)) {
                        (Some(column), Some(table)) => {
                            table.columns.shift_remove(&column_key(column));
                        }
                        (None, Some(_)) => {
                            self.tables.shift_remove(&table);
                        }
                        (_, None) => {}
                    }
                }
            }
            Statement::CreateTable(create) => {
                self.tables.shift_remove(&table_key(&create.name));
            }
            Statement::Drop {
                object_type: ObjectType::Table,
                names,
                ..
            } => {
                for name in names {
                    self.tables.shift_remove(&table_key(name));
                }
            }
            _ => {}
        }
    }

    fn has_type(&self, table: &str, column: &Ident, data_type: &DataType) -> bool {
        let table = self.tables.get(table);
        let known = table.and_then(|table| table.columns.get(&column_key(column)));
        known.is_some_and(|known| known.data_type == canonical_type(data_type))
    }

    /// Forgets every table that a statement names.
    fn forget_mentioned(&mut self, sql: &str) {
        if self.tables.is_empty() {
            return;
        }
        for word in scan_words(sql, Literals::Include) {
            let name = word.text.strip_prefix("public.").unwrap_or(&word.text);
            if self.tables.shift_remove(name).is_none() {
                self.tables.shift_remove(&name.to_lowercase());
            }
        }
    }
}

/// Statements that leave tables as they are, although the parser does not know
/// them.
fn is_harmless(sql: &str) -> bool {
    let words = upper_words(sql, Literals::Skip);
    let is =
        |i: usize, options: &[&str]| words.get(i).is_some_and(|w| options.contains(&w.as_str()));
    is(
        0,
        &[
            "COMMENT", "GRANT", "REVOKE", "INSERT", "UPDATE", "DELETE", "ANALYZE", "REINDEX", "SET",
        ],
    ) || (is(0, &["ALTER", "CREATE", "DROP"])
        && !is(1, &["TABLE", "TYPE", "DOMAIN", "SCHEMA", "IGNORE"]))
        || (is(0, &["ALTER"]) && is(1, &["TABLE"]) && keeps_columns(&words))
}

/// Whether the action of `ALTER TABLE` is about storage, triggers or when a
/// constraint is checked.
fn keeps_columns(words: &[String]) -> bool {
    let is =
        |i: usize, options: &[&str]| words.get(i).is_some_and(|w| options.contains(&w.as_str()));
    let mut action = 3;
    if is(2, &["IF"]) {
        action += 2;
    }
    if is(action - 1, &["ONLY"]) {
        action += 1;
    }
    let options = [
        "CLUSTER", "DISABLE", "ENABLE", "FORCE", "NO", "OWNER", "REPLICA", "RESET", "SET",
    ];
    (is(action, &options) && !is(action + 1, &["SCHEMA"]))
        || (is(action, &["ALTER"])
            && (is(action + 1, &["CONSTRAINT"])
                || words
                    .windows(2)
                    .any(|w| w[0] == "SET" && ["STATISTICS", "STORAGE"].contains(&w[1].as_str()))))
}

/// The names in `DROP INDEX CONCURRENTLY IF EXISTS a, b`.
fn dropped_indexes(sql: &str) -> Option<Vec<String>> {
    let words = scan_words(sql, Literals::Skip);
    let is = |i: usize, text: &str| {
        let word = words.get(i);
        word.is_some_and(|w| w.text.eq_ignore_ascii_case(text))
    };
    if !is(0, "DROP") || !is(1, "INDEX") {
        return None;
    }
    let mut at = 2;
    if is(at, "CONCURRENTLY") {
        at += 1;
    }
    if is(at, "IF") {
        at += 2;
    }
    let names = words.get(at..).unwrap_or_default();
    Some(names.iter().map(|word| word_key(sql, word)).collect())
}

/// The collation in `ALTER COLUMN column TYPE ... COLLATE name`, without its
/// schema. `None` stands for the one of the database.
pub fn new_collation(sql: &str, column: &Ident) -> Option<String> {
    let words = scan_words(sql, Literals::Skip);
    let is = |i: usize, options: &[&str]| {
        let word = words.get(i);
        word.is_some_and(|w| options.iter().any(|o| w.text.eq_ignore_ascii_case(o)))
    };
    let start = (3..words.len()).find(|&i| {
        // ALTER [COLUMN] x [SET DATA] TYPE
        let name = if is(i - 1, &["DATA"]) && is(i - 2, &["SET"]) {
            i.checked_sub(3)
        } else {
            Some(i - 1)
        };
        words[i].depth == 0
            && is(i, &["TYPE"])
            && name.is_some_and(|at| word_key(sql, &words[at]) == identifier(column))
    })?;
    let collate = (start + 1..words.len())
        .take_while(|&i| !(words[i].depth == 0 && is(i, &["ADD", "ALTER", "DROP", "USING"])))
        .find(|&i| is(i, &["COLLATE"]))?;
    collation_name(&words.get(collate + 1)?.text)
}

fn collation_name(name: &str) -> Option<String> {
    let name = name.rsplit('.').next().unwrap_or_default();
    (name != "default").then(|| name.to_string())
}

/// A name as it is used in a [`Schema`], see [`table_key`].
fn word_key(sql: &str, word: &Word) -> String {
    let name = word.text.strip_prefix("public.").unwrap_or(&word.text);
    if sql[word.start..word.end].contains('"') {
        name.to_string()
    } else {
        name.to_lowercase()
    }
}

/// The name, table and columns of `CREATE INDEX`, if the parser does not
/// know a part of it.
fn unparsed_index(sql: &str) -> Option<(String, IndexDef)> {
    let words = scan_words(sql, Literals::Skip);
    let find = |text: &str, from: usize| {
        (from..words.len())
            .find(|&i| words[i].depth == 0 && words[i].text.eq_ignore_ascii_case(text))
    };
    if !words.first()?.text.eq_ignore_ascii_case("CREATE") {
        return None;
    }
    let index = find("INDEX", 1).filter(|&at| at < 3)?;
    let on = find("ON", index)?;
    let table = words[on + 1..]
        .iter()
        .find(|w| !w.text.eq_ignore_ascii_case("ONLY"))?;
    let first = words.iter().skip(on + 1).position(|w| w.depth > 0)? + on + 1;
    let keys = words[first..].iter().take_while(|w| w.depth > 0);
    let last = keys.clone().last()?;
    let columns = if keys.clone().any(|w| w.depth > 1) {
        // Expressions are kept as they are, after the first word.
        let text = &sql[words[first].start..last.end];
        vec![words[first].text.clone(), format!("({text})")]
    } else {
        keys.map(|w| w.text.clone()).collect()
    };
    let filter = find("WHERE", on).map(|at| sql[words[at].end..].trim().to_string());
    let name = &words[on - 1].text;
    let table = table.text.strip_prefix("public.").unwrap_or(&table.text);
    Some((
        name.clone(),
        IndexDef {
            table: table.to_string(),
            columns,
            unique: words[1].text.eq_ignore_ascii_case("UNIQUE"),
            method: None,
            filter,
        },
    ))
}

/// `ALTER TABLE a VALIDATE CONSTRAINT c`, as table and name.
fn validated_constraint(sql: &str) -> Option<(String, String)> {
    let words = scan_words(sql, Literals::Skip);
    let at = words
        .iter()
        .position(|w| w.text.eq_ignore_ascii_case("VALIDATE"))?;
    let key = |i: usize| words.get(i).map(|word| word_key(sql, word));
    let is_constraint = words.get(at + 1)?.text.eq_ignore_ascii_case("CONSTRAINT");
    is_constraint.then_some((key(at.checked_sub(1)?)?, key(at + 2)?))
}

fn apply_statement(schema: &mut Schema, statement: &Statement, valid: bool) {
    match statement {
        Statement::CreateTable(create) => {
            let name = table_key(&create.name);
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
            let mut name = table_key(name);
            for operation in operations {
                if let AlterTableOperation::RenameTable { table_name } = operation {
                    let new_name = table_key(table_name);
                    rename_table(schema, &name, &new_name);
                    name = new_name;
                } else {
                    alter_table(schema, &name, operation, valid);
                }
            }
        }
        Statement::Drop {
            object_type, names, ..
        } => {
            for name in names.iter().map(table_key) {
                match object_type {
                    ObjectType::Table => {
                        schema.tables.shift_remove(&name);
                        schema.indexes.retain(|_, index| index.table != name);
                    }
                    ObjectType::Index => schema.drop_index(&name),
                    ObjectType::View => {
                        schema.views.shift_remove(&name);
                    }
                    _ => {}
                }
            }
        }
        Statement::CreateIndex(create) => {
            let table = table_key(&create.table_name);
            let columns: Vec<String> = create.columns.iter().map(ToString::to_string).collect();
            let name = create
                .name
                .as_ref()
                .map_or_else(|| format!("{table}_{}_idx", columns.join("_")), table_key);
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
        Statement::AlterIndex {
            name,
            operation: AlterIndexOperation::RenameIndex { index_name },
        } => {
            let known = schema.indexes.shift_remove(&table_key(name));
            schema
                .indexes
                .extend(known.map(|index| (table_key(index_name), index)));
        }
        Statement::CreateView {
            name,
            query,
            materialized,
            ..
        } => {
            schema.views.insert(
                table_key(name),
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

fn alter_table(schema: &mut Schema, name: &str, operation: &AlterTableOperation, valid: bool) {
    use AlterTableOperation as Op;

    let Some(table) = schema.tables.get_mut(name) else {
        return;
    };
    match operation {
        Op::AddColumn {
            column_def,
            if_not_exists: true,
            ..
        } if table.columns.contains_key(&identifier(&column_def.name)) => {}
        Op::AddColumn { column_def, .. } => add_column(table, column_def),
        Op::DropColumn { column_name, .. } => {
            let column = identifier(column_name);
            table.columns.shift_remove(&column);
            // Whatever uses the column goes with it.
            table.constraints.retain(|c| !c.columns.contains(&column));
            schema
                .indexes
                .retain(|_, index| index.table != name || index.uses(&column).is_none());
        }
        Op::RenameColumn {
            old_column_name,
            new_column_name,
        } => {
            let (old, new) = (identifier(old_column_name), identifier(new_column_name));
            rename_column(table, &old, &new);
            let indexes = schema.indexes.values_mut().filter(|i| i.table == name);
            for key in indexes.flat_map(|index| &mut index.columns) {
                if key.trim_matches('"').eq_ignore_ascii_case(&old) {
                    *key = new.clone();
                }
            }
        }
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
                        column.collation = None;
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
        Op::AddConstraint(constraint) => {
            let before = table.constraints.len();
            add_constraint(table, constraint);
            for constraint in &mut table.constraints[before..] {
                constraint.valid = valid;
            }
        }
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
            valid: true,
        });
    }
    let mut column = column(&definition.data_type, options());
    column.collation = definition.collation.as_ref().and_then(|collation| {
        let name = collation.0.last()?;
        collation_name(&name.value)
    });
    table.columns.insert(name, column);
}

fn column<'a>(data_type: &DataType, options: impl Iterator<Item = &'a ColumnOption>) -> Column {
    let mut column = Column {
        data_type: canonical_type(data_type),
        nullable: true,
        default: None,
        collation: None,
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
        valid: true,
    });
}

fn push_check(table: &mut Table, name: Option<&Ident>, expr: &Expr) {
    table.constraints.push(Constraint {
        name: name.map(identifier),
        kind: ConstraintKind::Check,
        columns: Vec::new(),
        details: format!("({expr})"),
        valid: true,
    });
}

fn reference(table: &ObjectName, columns: &[Ident]) -> String {
    let columns: Vec<String> = columns.iter().map(identifier).collect();
    format!("REFERENCES {} ({})", table_key(table), columns.join(", "))
}

/// The name of a table as it is used in a [`Schema`]. `public` is left out,
/// since it is where tables are by default.
pub fn table_key(name: &ObjectName) -> String {
    let parts: Vec<String> = name.0.iter().map(identifier).collect();
    match parts.as_slice() {
        [schema, name] if schema == "public" => name.clone(),
        parts => parts.join("."),
    }
}

/// The name of a column as it is used in a [`Schema`].
pub fn column_key(name: &Ident) -> String {
    identifier(name)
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
pub fn canonical_type(data_type: &DataType) -> String {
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
