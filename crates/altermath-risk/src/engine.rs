use altermath_core::{DatabaseKind, Finding, RiskCategory, RulesConfig};
use altermath_parser::words::{contains_phrase, created_table, scan_words, Literals};
use altermath_parser::ParsedStatement;
use altermath_schema::{table_key, Schema};
use sqlparser::ast::{AlterTableOperation, ObjectType, Statement};

use crate::foreign_keys;
use crate::online;
use crate::outline::Outline;
use crate::rules::{self, object_name};
use crate::scope::{without_public, FileState, Scope, Setting};
use crate::session::{setting, transaction_change, Session};

/// Applies every rule to a list of statements.
pub struct RiskEngine {
    database: DatabaseKind,
    config: RulesConfig,
}

impl RiskEngine {
    pub fn new(database: DatabaseKind, config: RulesConfig) -> Self {
        Self { database, config }
    }

    /// Files are judged independently: a table created by one migration is in
    /// use by the time the next one runs.
    pub fn analyze_statements(&self, statements: &[ParsedStatement]) -> Vec<Finding> {
        self.analyze_after(&mut Schema::default(), statements)
    }

    /// `known` is what the tables look like before the statements run. It is
    /// kept up to date with them.
    pub fn analyze_after(
        &self,
        known: &mut Schema,
        statements: &[ParsedStatement],
    ) -> Vec<Finding> {
        let mut findings = Vec::new();
        let mut rest = statements;
        while let Some(first) = rest.first() {
            let len = rest.iter().take_while(|s| s.file == first.file).count();
            let (file, others) = rest.split_at(len);
            findings.extend(self.analyze_file(file, known));
            rest = others;
        }
        findings
    }

    fn analyze_file(&self, statements: &[ParsedStatement], known: &mut Schema) -> Vec<Finding> {
        let mut state = FileState {
            outline: Outline::of(statements),
            ..FileState::default()
        };
        let postgres = matches!(
            self.database,
            DatabaseKind::PostgreSQL | DatabaseKind::Generic
        );
        // MySQL commits on every change of the schema anyway.
        state.tool_transaction =
            postgres && statements.first().is_some_and(|s| s.in_tool_transaction);
        state.in_transaction = state.tool_transaction;
        let mut session = Session::default();
        let mut findings = Vec::new();
        let mut keys = Vec::new();
        for (position, parsed) in statements.iter().enumerate() {
            state.position = position;
            // A block runs in a transaction even if none is open.
            let opened = postgres && parsed.block.is_some() && !state.in_transaction;
            state.in_transaction |= opened;
            let scope = Scope {
                database: self.database,
                config: &self.config,
                file: &state,
                known,
            };
            let mut found = online::apply(&scope, parsed, rules::analyze(&scope, parsed));
            found.retain(|finding| !is_harmless_if_new(&state, finding));
            found.extend(session.check(&scope, parsed));
            findings.extend(found.into_iter().map(|f| self.locate(f, parsed)));
            keys.extend(
                foreign_keys::added(parsed)
                    .into_iter()
                    .map(|key| (position, key)),
            );
            update_state(&mut state, known, parsed);
            known.replay(parsed);
            let next = statements.get(position + 1);
            if opened && next.is_none_or(|next| next.block != parsed.block) {
                session.end_transaction(position + 1);
            }
            state.in_transaction &= !opened;
        }
        // The index may follow at the end of the file. MySQL adds one itself.
        keys.retain(|(_, key)| postgres && key.lacks_index(known));
        if !keys.is_empty() {
            let scope = Scope {
                database: self.database,
                config: &self.config,
                file: &state,
                known,
            };
            for (position, key) in keys {
                findings.push(self.locate(key.finding(&scope), &statements[position]));
            }
            findings.sort_by_key(|finding| finding.migration_step);
        }
        findings
    }

    /// Says which statement a finding is about.
    fn locate(&self, mut finding: Finding, parsed: &ParsedStatement) -> Finding {
        finding.database = self.database;
        finding.sql_statement = parsed.sql.clone();
        finding.migration_step = parsed.index;
        finding.file = parsed.file.clone();
        finding.line = parsed.line;
        finding
    }
}

/// Whether a finding is only about the time a table is locked or the rows in
/// it, and this file most likely creates the table.
fn is_harmless_if_new(state: &FileState, finding: &Finding) -> bool {
    use RiskCategory::{Downtime, Integrity, Locking, Performance};

    let mut tables = finding
        .affected_objects
        .iter()
        .filter_map(|object| object.strip_prefix("table:"))
        .peekable();
    matches!(
        finding.category,
        Downtime | Integrity | Locking | Performance
    ) && tables.peek().is_some()
        && tables.all(|table| state.is_probably_new(table))
}

fn update_state(state: &mut FileState, known: &Schema, parsed: &ParsedStatement) {
    state.filled.extend(rules::columns_with_default(parsed));

    let words = scan_words(&parsed.sql, Literals::Skip);
    let upper: Vec<String> = words.iter().map(|w| w.text.to_uppercase()).collect();
    let unparsed = match &parsed.statement {
        None => created_table(&parsed.sql),
        Some(_) => None,
    };
    let probably = match &parsed.statement {
        Some(Statement::CreateTable(table)) => {
            let exists = known.tables.contains_key(&table_key(&table.name));
            (!exists).then(|| object_name(&table.name))
        }
        _ => unparsed.as_ref().map(|(name, _)| name.text.clone()),
    };
    state
        .probably_created
        .extend(probably.map(|name| without_public(&name).to_lowercase()));
    // What only happens under a condition is not certain to have happened.
    if !parsed.conditional {
        let certain = match unparsed {
            Some((name, guarded)) => {
                (!guarded || state.gone.contains(&name.text)).then_some(name.text)
            }
            None => certain_table(state, parsed),
        };
        if let Some(table) = certain {
            state.created.insert(without_public(&table).to_string());
        }
        state.gone.extend(removed_tables(parsed));
        if !contains_phrase(&upper, &["IF", "NOT", "EXISTS"]) {
            state.added.extend(rules::added_columns(parsed));
            state.blank.extend(rules::blank_columns(parsed));
        }
    }
    if let Some(open) = transaction_change(&upper) {
        state.in_transaction = open;
        if state.utc == Some(Setting::Transaction) {
            state.utc = None;
        }
    }
    rules::note_constraints(state, parsed);
    let first = upper.first().map(String::as_str);
    if matches!(first, Some("SET" | "SELECT" | "RESET" | "DISCARD")) {
        note_time_zone(state, &parsed.sql, &upper);
        if let Some(value) = setting(&parsed.sql, "foreign_key_checks") {
            state.foreign_keys_off = ["0", "OFF", "FALSE"].contains(&value.as_str());
        }
    }
    match first {
        Some("CREATE") => {
            // CREATE TYPE name, CREATE VIEW name and so on, but not the
            // forms that may leave an existing object in place.
            let kind = upper.get(1).map_or("", String::as_str);
            if ["TYPE", "VIEW", "SEQUENCE", "DOMAIN"].contains(&kind)
                && !contains_phrase(&upper, &["IF", "NOT", "EXISTS"])
            {
                let name = words.get(2).map(|w| without_public(&w.text).to_string());
                state.created.extend(name);
            }
        }
        Some("CALL") => {
            state.called.extend(words.get(1).map(|w| w.text.clone()));
            state.blank.clear();
        }
        // The rows may no longer be NULL in new columns. Without words it is a
        // step that runs Python code.
        None
        | Some(
            "COPY" | "DO" | "EXECUTE" | "INSERT" | "LOAD" | "MERGE" | "REPLACE" | "UPDATE" | "WITH",
        ) => state.blank.clear(),
        Some("DROP") if upper.get(1).is_some_and(|w| w == "INDEX") => {
            // CREATE INDEX names an index without its schema.
            let names = words
                .iter()
                .skip(2)
                .filter_map(|w| w.text.rsplit('.').next());
            state.dropped_indexes.extend(names.map(str::to_string));
        }
        _ => {}
    }
}

/// `SET timezone = 'UTC'`, `SET LOCAL TIME ZONE 'UTC'` and `RESET timezone`.
fn note_time_zone(state: &mut FileState, sql: &str, upper: &[String]) {
    let is = |i: usize, options: &[&str]| {
        let word = upper.get(i);
        word.is_some_and(|w| options.contains(&w.as_str()))
    };
    if is(0, &["RESET", "DISCARD"]) && is(1, &["TIMEZONE", "TIME", "ALL"]) {
        state.utc = None;
        return;
    }
    let value = setting(sql, "timezone").or_else(|| {
        let named = contains_phrase(upper, &["TIME", "ZONE"]);
        named.then(|| setting(sql, "zone")).flatten()
    });
    if let Some(value) = value {
        // Of Etc/UTC, only the first part is a word of its own.
        let utc = ["UTC", "GMT", "ETC", "ZULU", "0"].contains(&value.as_str());
        state.utc = utc.then_some(if is(1, &["LOCAL"]) {
            Setting::Transaction
        } else {
            Setting::Session
        });
    }
}

/// The table a statement is certain to create.
fn certain_table(state: &FileState, parsed: &ParsedStatement) -> Option<String> {
    let Some(Statement::CreateTable(table)) = &parsed.statement else {
        return None;
    };
    let name = object_name(&table.name);
    (!table.if_not_exists || state.gone.contains(&name)).then_some(name)
}

/// Tables that no longer exist under their name after the statement.
fn removed_tables(parsed: &ParsedStatement) -> Vec<String> {
    match &parsed.statement {
        Some(Statement::Drop {
            object_type: ObjectType::Table,
            names,
            ..
        }) => names.iter().map(object_name).collect(),
        Some(Statement::AlterTable {
            name, operations, ..
        }) if operations
            .iter()
            .any(|operation| matches!(operation, AlterTableOperation::RenameTable { .. })) =>
        {
            vec![object_name(name)]
        }
        _ => Vec::new(),
    }
}
