use std::collections::HashSet;

use mg_core::{DatabaseKind, Finding, RulesConfig};
use mg_parser::words::{contains_phrase, scan_words, Literals};
use mg_parser::ParsedStatement;
use sqlparser::ast::{AlterTableOperation, Statement};

use crate::rules::{self, object_name};
use crate::scope::{key, FileState, Scope};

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
            replaced: replaced_tables(statements),
            ..FileState::default()
        };
        let mut findings = Vec::new();
        for parsed in statements {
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
    if let Some(table) = created_table(parsed) {
        state.created.insert(table);
    }

    let words = scan_words(&parsed.sql, Literals::Skip);
    let upper: Vec<String> = words.iter().map(|w| w.text.to_uppercase()).collect();
    match upper.first().map(String::as_str) {
        Some("CREATE") => {
            // CREATE TYPE name, CREATE VIEW name and so on, but not the
            // forms that may leave an existing object in place.
            let kind = upper.get(1).map_or("", String::as_str);
            if ["TYPE", "VIEW", "SEQUENCE", "DOMAIN"].contains(&kind)
                && !contains_phrase(&upper, &["IF", "NOT", "EXISTS"])
            {
                state.created.extend(words.get(2).map(|w| key(&w.text)));
            }
        }
        Some("BEGIN") => state.in_transaction = true,
        Some("START") if contains_phrase(&upper, &["START", "TRANSACTION"]) => {
            state.in_transaction = true;
        }
        Some("COMMIT" | "END") => state.in_transaction = false,
        // ROLLBACK TO SAVEPOINT stays in the transaction.
        Some("ROLLBACK") if !upper.iter().any(|w| w == "TO") => state.in_transaction = false,
        Some("ALTER") => {
            if let Some(at) = upper.iter().position(|w| w == "VALIDATE") {
                state.validated.insert(key(&words[at - 1].text));
            }
        }
        _ => {}
    }
}

/// The table a statement is certain to create.
fn created_table(parsed: &ParsedStatement) -> Option<String> {
    match &parsed.statement {
        Some(Statement::CreateTable(table)) if !table.if_not_exists => {
            Some(key(&object_name(&table.name)))
        }
        _ => None,
    }
}

/// Names that tables created in the file are renamed to.
fn replaced_tables(statements: &[ParsedStatement]) -> HashSet<String> {
    let mut created = HashSet::new();
    let mut replaced = HashSet::new();
    for parsed in statements {
        created.extend(created_table(parsed));
        let Some(Statement::AlterTable {
            name, operations, ..
        }) = &parsed.statement
        else {
            continue;
        };
        if !created.contains(&key(&object_name(name))) {
            continue;
        }
        for operation in operations {
            if let AlterTableOperation::RenameTable { table_name } = operation {
                replaced.insert(key(&object_name(table_name)));
            }
        }
    }
    replaced
}
