use altermath_core::DatabaseKind;
use sqlparser::ast::Statement;

use crate::dialect::parse_sql;
use crate::prepared;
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
    /// Only run under a condition that the migration checks itself.
    pub conditional: bool,
    pub file: Option<String>,
    pub line: Option<usize>,
}

/// Whether `sql` is the comment that Django's `sqlmigrate` prints in place of an
/// operation without SQL, such as `RunPython`.
pub fn is_missing_sql(sql: &str) -> bool {
    sql.starts_with("--") && !sql.contains('\n') && sql.contains("CANNOT BE WRITTEN AS SQL")
}

/// Adds the steps that `content` only mentions in a comment.
fn add_missing_sql(content: &str, statements: &mut Vec<RawStatement>) {
    for (index, line) in content.lines().enumerate() {
        let (sql, line) = (line.trim(), index + 1);
        if !is_missing_sql(sql) {
            continue;
        }
        let at = statements.partition_point(|s| s.line < line);
        // Not a comment, but a line inside a string or a routine.
        let inside = at > 0 && {
            let before = &statements[at - 1];
            before.line + before.sql.matches('\n').count() >= line
        };
        if !inside {
            statements.insert(
                at,
                RawStatement {
                    sql: sql.to_string(),
                    line,
                    conditional: false,
                },
            );
        }
    }
}

/// Splits and parses `content`. Statements the parser rejects are kept with
/// their text, so the caller can still judge them.
pub fn extract_statements(content: &str, kind: DatabaseKind) -> Vec<ParsedStatement> {
    let mut raw = split_sql_statements(content, kind);
    if is_mysql(kind) {
        raw = prepared::expand(raw);
    }
    add_missing_sql(content, &mut raw);
    let mut statements: Vec<ParsedStatement> = raw
        .into_iter()
        .flat_map(|raw| parse_raw(raw, kind))
        .collect();
    for (index, statement) in statements.iter_mut().enumerate() {
        statement.index = index;
    }
    statements
}

fn is_mysql(kind: DatabaseKind) -> bool {
    matches!(kind, DatabaseKind::MySQL | DatabaseKind::MariaDB)
}

fn parse_raw(raw: RawStatement, kind: DatabaseKind) -> Vec<ParsedStatement> {
    let RawStatement {
        line, conditional, ..
    } = raw;
    let build = |sql: String, outcome: Outcome| ParsedStatement {
        index: 0,
        sql,
        statement: outcome.statement,
        parse_error: outcome.error,
        not_valid: outcome.not_valid,
        conditional,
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
    let simplified = if is_mysql(kind) {
        simplify_mysql(sql)
    } else {
        None
    };
    if let Some(Ok(Some(statement))) = simplified.as_deref().map(parse) {
        return Outcome {
            statement: Some(statement),
            error: None,
            not_valid: false,
        };
    }
    let mut rest = simplified.as_deref().unwrap_or(sql);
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

/// Rewrites MySQL and MariaDB syntax the parser does not know to a form it
/// does. Returns `None` if there is nothing to rewrite.
fn simplify_mysql(sql: &str) -> Option<String> {
    let words = scan_words(sql, Literals::Skip);
    let is = |i: usize, text: &str| {
        words
            .get(i)
            .is_some_and(|w| w.text.eq_ignore_ascii_case(text))
    };
    // Byte ranges with their replacement, in order.
    let mut edits: Vec<(usize, usize, &str)> = Vec::new();
    let mut remove = |first: usize, last: usize| {
        edits.push((words[first].start, words[last].end, ""));
    };

    if is(0, "CREATE") && is(1, "OR") && is(2, "REPLACE") {
        let index = if is(3, "UNIQUE") { 4 } else { 3 };
        if is(index, "INDEX") {
            remove(1, 2);
        }
    }
    let ignore = is(0, "ALTER") && is(1, "IGNORE") && is(2, "TABLE");
    if ignore {
        // With a new unique key, IGNORE deletes the rows that are duplicates.
        if (3..words.len()).any(|i| is(i, "UNIQUE") || is(i, "PRIMARY")) {
            return None;
        }
        remove(1, 1);
    }
    if ignore || (is(0, "ALTER") && is(1, "TABLE")) {
        let changes_column = (3..words.len()).any(|i| is(i, "MODIFY") || is(i, "CHANGE"));
        for i in 2..words.len() {
            // MODIFY [COLUMN] IF EXISTS c, ADD [COLUMN] IF NOT EXISTS c
            if ["ADD", "CHANGE", "DROP", "MODIFY"].iter().any(|w| is(i, w)) {
                let at = if is(i + 1, "COLUMN") { i + 2 } else { i + 1 };
                if is(at, "IF") && is(at + 1, "EXISTS") {
                    remove(at, at + 1);
                } else if is(at, "IF") && is(at + 1, "NOT") && is(at + 2, "EXISTS") {
                    remove(at, at + 2);
                }
            }
            // MODIFY c TEXT CHARACTER SET x COLLATE y NOT NULL
            if changes_column && i + 1 < words.len() {
                if is(i, "COLLATE") || is(i, "CHARSET") {
                    remove(i, i + 1);
                } else if is(i, "CHARACTER") && is(i + 1, "SET") && i + 2 < words.len() {
                    remove(i, i + 2);
                }
            }
            // ADD COLUMN x INT INVISIBLE
            if i > 4 && (is(i, "INVISIBLE") || is(i, "VISIBLE")) {
                remove(i, i);
            }
            // VARCHAR(20) BINARY, which chooses a collation
            if is(i, "BINARY") && sql[..words[i].start].trim_end().ends_with(')') {
                remove(i, i);
            }
        }
        // ALTER TABLE a RENAME b
        let last = words.len() - 1;
        if is(last - 1, "RENAME") && last > 2 {
            edits.push((words[last].start, words[last].start, "TO "));
        }
    }

    if edits.is_empty() {
        return None;
    }
    let mut simplified = String::with_capacity(sql.len());
    let mut end = 0;
    for (from, to, replacement) in edits {
        simplified.push_str(&sql[end..from]);
        simplified.push_str(replacement);
        end = to;
    }
    simplified.push_str(&sql[end..]);
    Some(simplified)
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
/// MySQL's `ALGORITHM` and `LOCK` clauses belong to every action.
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

    let parts = split_top_level(&sql[header_end..]);
    if parts.len() < 2 {
        return None;
    }
    let header = &sql[..header_end];
    let (clauses, actions): (Vec<&str>, Vec<&str>) = parts
        .into_iter()
        .partition(|part| is_online_ddl_clause(part));
    let clauses: String = clauses.iter().map(|clause| format!(", {clause}")).collect();
    Some(
        actions
            .into_iter()
            .map(|action| format!("{header} {action}{clauses}"))
            .collect(),
    )
}

/// `ALGORITHM=INPLACE` or `LOCK NONE`, the `=` is optional.
fn is_online_ddl_clause(action: &str) -> bool {
    let words = scan_words(action, Literals::Skip);
    words.len() == 2
        && ["ALGORITHM", "LOCK"]
            .iter()
            .any(|k| words[0].text.eq_ignore_ascii_case(k))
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
    fn understands_mysql_and_mariadb_variants() {
        for sql in [
            "ALTER TABLE a MODIFY IF EXISTS x VARCHAR(20) DEFAULT ''",
            "ALTER TABLE a MODIFY COLUMN IF EXISTS x DATETIME AFTER y",
            "ALTER TABLE a CHANGE COLUMN IF EXISTS x z VARCHAR(20)",
            "ALTER TABLE a ADD COLUMN IF NOT EXISTS x DATETIME AFTER y",
            "ALTER TABLE a MODIFY COLUMN x VARCHAR(20) BINARY",
            "ALTER TABLE a MODIFY x VARCHAR(20) CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL",
            "ALTER TABLE a MODIFY x VARCHAR(20) COLLATE utf8mb4_bin GENERATED ALWAYS AS (y) STORED",
            "ALTER IGNORE TABLE a CHANGE x z INT UNSIGNED NOT NULL",
            "ALTER TABLE a RENAME b",
            "CREATE OR REPLACE INDEX i ON a (x)",
            "CREATE OR REPLACE UNIQUE INDEX i ON a (x)",
        ] {
            let statements = extract_statements(sql, DatabaseKind::MariaDB);
            assert_eq!(statements.len(), 1, "{sql}");
            assert!(statements[0].statement.is_some(), "{sql}");
            assert_eq!(statements[0].sql, sql);
        }
        let sql = "ALTER IGNORE TABLE a ADD UNIQUE (x)";
        assert!(extract_statements(sql, DatabaseKind::MariaDB)[0]
            .statement
            .is_none());
    }

    #[test]
    fn online_ddl_clauses_belong_to_every_action() {
        let parts = |sql: &str| -> Vec<String> {
            extract_statements(sql, DatabaseKind::MySQL)
                .into_iter()
                .map(|s| s.sql)
                .collect()
        };
        assert_eq!(
            parts("ALTER TABLE a ALGORITHM=INPLACE, LOCK=NONE, DROP PARTITION p"),
            ["ALTER TABLE a DROP PARTITION p, ALGORITHM=INPLACE, LOCK=NONE"]
        );
        assert_eq!(
            parts("ALTER TABLE a FORCE, ADD x INT, ALGORITHM=COPY"),
            [
                "ALTER TABLE a FORCE, ALGORITHM=COPY",
                "ALTER TABLE a ADD x INT, ALGORITHM=COPY"
            ]
        );
    }

    #[test]
    fn keeps_the_steps_django_cannot_write_as_sql() {
        let sql = "BEGIN;\n--\n-- Raw Python operation\n--\n\
                   -- THIS OPERATION CANNOT BE WRITTEN AS SQL\nCOMMIT;\n\
                   SELECT '\n-- THIS OPERATION CANNOT BE WRITTEN AS SQL\n';";
        let found: Vec<_> = extract_statements(sql, DatabaseKind::PostgreSQL)
            .into_iter()
            .map(|s| (is_missing_sql(&s.sql), s.line))
            .collect();
        assert_eq!(
            found,
            [
                (false, Some(1)),
                (true, Some(5)),
                (false, Some(6)),
                (false, Some(7))
            ]
        );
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
