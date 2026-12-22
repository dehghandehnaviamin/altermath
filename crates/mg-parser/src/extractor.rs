use mg_core::DatabaseKind;
use sqlparser::ast::Statement;

use crate::dialect::parse_sql;
use crate::splitter::{split_sql_statements, RawStatement};
use crate::words::{scan_words, Literals};

/// One migration statement.
#[derive(Debug, Clone)]
pub struct ParsedStatement {
    /// Position within the analyzed input.
    pub index: usize,
    /// Statement text as written, without leading comments.
    pub sql: String,
    /// Syntax tree, or `None` when the parser does not support the statement.
    pub statement: Option<Statement>,
    /// Why `statement` is `None`.
    pub parse_error: Option<String>,
    /// The statement adds a constraint with PostgreSQL's `NOT VALID`.
    pub not_valid: bool,
    pub file: Option<String>,
    pub line: Option<usize>,
}

/// Splits and parses `content`. Statements the parser rejects are kept with
/// their text, so the caller can still judge them.
pub fn extract_statements(content: &str, kind: DatabaseKind) -> Vec<ParsedStatement> {
    let mut statements: Vec<ParsedStatement> = split_sql_statements(content, kind)
        .into_iter()
        .flat_map(|raw| parse_raw(raw, kind))
        .collect();
    for (index, statement) in statements.iter_mut().enumerate() {
        statement.index = index;
    }
    statements
}

fn parse_raw(raw: RawStatement, kind: DatabaseKind) -> Vec<ParsedStatement> {
    let line = raw.line;
    let build = |sql: String, outcome: Outcome| ParsedStatement {
        index: 0,
        sql,
        statement: outcome.statement,
        parse_error: outcome.error,
        not_valid: outcome.not_valid,
        file: None,
        line: Some(line),
    };

    let outcome = parse_one(&raw.sql, kind);
    if outcome.error.is_some() {
        // One unsupported action must not hide the others in the same
        // ALTER TABLE, so retry them one at a time.
        if let Some(parts) = split_alter_table(&raw.sql) {
            return parts
                .into_iter()
                .map(|sql| {
                    let outcome = parse_one(&sql, kind);
                    build(sql, outcome)
                })
                .collect();
        }
    }
    vec![build(raw.sql, outcome)]
}

struct Outcome {
    statement: Option<Statement>,
    error: Option<String>,
    not_valid: bool,
}

fn parse_one(sql: &str, kind: DatabaseKind) -> Outcome {
    let parse = |sql: &str| parse_sql(sql, kind).map(|statements| statements.into_iter().next());
    let error = match parse(sql) {
        Ok(Some(statement)) => {
            return Outcome {
                statement: Some(statement),
                error: None,
                not_valid: false,
            }
        }
        Ok(None) => "empty statement".to_string(),
        Err(e) => e.to_string(),
    };

    // Clauses the parser does not know but that do not change what is altered.
    let mut rest = sql;
    let mut not_valid = false;
    loop {
        if let Some(stripped) = strip_not_valid(rest) {
            rest = stripped;
            not_valid = true;
        } else if let Some(stripped) = strip_online_ddl_clause(rest) {
            rest = stripped;
        } else {
            break;
        }
        if let Ok(Some(statement)) = parse(rest) {
            return Outcome {
                statement: Some(statement),
                error: None,
                not_valid,
            };
        }
    }

    Outcome {
        statement: None,
        error: Some(error),
        not_valid,
    }
}

/// Removes a trailing `NOT VALID`.
fn strip_not_valid(sql: &str) -> Option<&str> {
    let words = scan_words(sql, Literals::Skip);
    let [.., not, valid] = words.as_slice() else {
        return None;
    };
    (not.text.eq_ignore_ascii_case("NOT")
        && valid.text.eq_ignore_ascii_case("VALID")
        && valid.end == sql.trim_end().len())
    .then(|| sql[..not.start].trim_end())
}

/// Removes a trailing MySQL `ALGORITHM=...` or `LOCK=...` clause.
fn strip_online_ddl_clause(sql: &str) -> Option<&str> {
    let words = scan_words(sql, Literals::Skip);
    let [.., name, value] = words.as_slice() else {
        return None;
    };
    let is_clause = ["ALGORITHM", "LOCK"]
        .iter()
        .any(|k| name.text.eq_ignore_ascii_case(k))
        && sql[name.end..value.start].trim() == "="
        && value.end == sql.trim_end().len();
    is_clause.then(|| {
        sql[..name.start]
            .trim_end()
            .trim_end_matches(',')
            .trim_end()
    })
}

/// Splits `ALTER TABLE t a, b` into `ALTER TABLE t a` and `ALTER TABLE t b`.
fn split_alter_table(sql: &str) -> Option<Vec<String>> {
    let words = scan_words(sql, Literals::Skip);
    let is = |i: usize, text: &str| {
        words
            .get(i)
            .is_some_and(|w| w.text.eq_ignore_ascii_case(text))
    };
    if !is(0, "ALTER") || !is(1, "TABLE") {
        return None;
    }
    let mut name = 2;
    if is(name, "IF") && is(name + 1, "EXISTS") {
        name += 2;
    }
    if is(name, "ONLY") {
        name += 1;
    }
    let header_end = words.get(name)?.end;

    let actions = split_top_level(&sql[header_end..]);
    if actions.len() < 2 {
        return None;
    }
    let header = &sql[..header_end];
    Some(
        actions
            .into_iter()
            .map(|action| format!("{header} {action}"))
            .collect(),
    )
}

/// Splits at commas that are outside parentheses and quotes.
fn split_top_level(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut depth = 0;
    let mut quote: Option<char> = None;
    for (i, c) in text.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                '\'' | '"' | '`' => quote = Some(c),
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    parts.push(text[start..i].trim());
                    start = i + 1;
                }
                _ => {}
            },
        }
    }
    parts.push(text[start..].trim());
    parts.retain(|p| !p.is_empty());
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlparser::ast::AlterTableOperation;

    #[test]
    fn keeps_statements_the_parser_rejects() {
        let statements = extract_statements(
            "DO $$ BEGIN PERFORM 1; END $$; DROP TABLE a;",
            DatabaseKind::PostgreSQL,
        );
        assert_eq!(statements.len(), 2);
        assert!(statements[0].statement.is_none());
        assert!(statements[0].parse_error.is_some());
        assert!(statements[1].statement.is_some());
        assert_eq!(statements[1].index, 1);
    }

    #[test]
    fn understands_not_valid() {
        let statements = extract_statements(
            "ALTER TABLE a ADD CONSTRAINT c CHECK (x > 0) NOT VALID;",
            DatabaseKind::PostgreSQL,
        );
        assert!(statements[0].statement.is_some());
        assert!(statements[0].not_valid);
    }

    #[test]
    fn understands_mysql_online_ddl_clauses() {
        let statements = extract_statements(
            "ALTER TABLE a DROP COLUMN b, ALGORITHM=INPLACE, LOCK=NONE;",
            DatabaseKind::MySQL,
        );
        assert_eq!(statements.len(), 1);
        assert!(statements[0].statement.is_some());
    }

    #[test]
    fn separates_actions_when_one_is_unsupported() {
        let statements = extract_statements(
            "ALTER TABLE a SET LOGGED, DROP COLUMN b, ADD c NUMERIC(1, 2) DEFAULT 1;",
            DatabaseKind::PostgreSQL,
        );
        assert_eq!(statements.len(), 3);
        assert!(statements[0].statement.is_none());
        assert!(matches!(
            &statements[1].statement,
            Some(Statement::AlterTable { operations, .. })
                if matches!(operations[0], AlterTableOperation::DropColumn { .. })
        ));
        assert!(statements[2].statement.is_some());
    }
}
