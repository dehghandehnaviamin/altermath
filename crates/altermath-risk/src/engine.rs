use altermath_core::{DatabaseKind, Finding, RulesConfig};
use altermath_parser::words::{contains_phrase, scan_words, Literals};
use altermath_parser::ParsedStatement;
use sqlparser::ast::{AlterTableOperation, ObjectType, Statement};

use crate::outline::Outline;
use crate::rules::{self, object_name};
use crate::scope::{FileState, Scope};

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
        let mut findings = Vec::new();
        let mut rest = statements;
        while let Some(first) = rest.first() {
            let len = rest.iter().take_while(|s| s.file == first.file).count();
            let (file, others) = rest.split_at(len);
            findings.extend(self.analyze_file(file));
            rest = others;
        }
        findings
    }

    fn analyze_file(&self, statements: &[ParsedStatement]) -> Vec<Finding> {
        let mut state = FileState {
            outline: Outline::of(statements),
            ..FileState::default()
        };
        let mut findings = Vec::new();
        for (position, parsed) in statements.iter().enumerate() {
            state.position = position;
            let scope = Scope {
                database: self.database,
                config: &self.config,
                file: &state,
            };
            for mut finding in rules::analyze(&scope, parsed) {
                finding.database = self.database;
                finding.sql_statement = parsed.sql.clone();
                finding.migration_step = parsed.index;
                finding.file = parsed.file.clone();
                finding.line = parsed.line;
                findings.push(finding);
            }
            update_state(&mut state, parsed);
        }
        findings
    }
}

fn update_state(state: &mut FileState, parsed: &ParsedStatement) {
    state.filled.extend(rules::columns_with_default(parsed));

    let words = scan_words(&parsed.sql, Literals::Skip);
    let upper: Vec<String> = words.iter().map(|w| w.text.to_uppercase()).collect();
    // What only happens under a condition is not certain to have happened.
    if !parsed.conditional {
        if let Some(table) = created_table(state, parsed) {
            state.created.insert(table);
        }
        state.gone.extend(removed_tables(parsed));
        if !contains_phrase(&upper, &["IF", "NOT", "EXISTS"]) {
            state.added.extend(rules::added_columns(parsed));
        }
    }
    match upper.first().map(String::as_str) {
        Some("CREATE") => {
            // CREATE TYPE name, CREATE VIEW name and so on, but not the
            // forms that may leave an existing object in place.
            let kind = upper.get(1).map_or("", String::as_str);
            if ["TYPE", "VIEW", "SEQUENCE", "DOMAIN"].contains(&kind)
                && !contains_phrase(&upper, &["IF", "NOT", "EXISTS"])
            {
                state.created.extend(words.get(2).map(|w| w.text.clone()));
            }
        }
        Some("BEGIN") => state.in_transaction = true,
        Some("START") if contains_phrase(&upper, &["START", "TRANSACTION"]) => {
            state.in_transaction = true;
        }
        Some("CALL") => state.called.extend(words.get(1).map(|w| w.text.clone())),
        Some("COMMIT" | "END") => state.in_transaction = false,
        // ROLLBACK TO SAVEPOINT stays in the transaction.
        Some("ROLLBACK") if !upper.iter().any(|w| w == "TO") => state.in_transaction = false,
        Some("ALTER") => {
            if let Some(at) = upper.iter().position(|w| w == "VALIDATE") {
                state.validated.insert(words[at - 1].text.clone());
            }
        }
        _ => {}
    }
}

/// The table a statement is certain to create.
fn created_table(state: &FileState, parsed: &ParsedStatement) -> Option<String> {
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
