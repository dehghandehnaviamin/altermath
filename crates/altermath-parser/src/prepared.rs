//! Finds the SQL that MySQL's `PREPARE ... FROM @variable` runs.
//!
//! MySQL has no `ADD COLUMN IF NOT EXISTS`, so migrations choose the statement
//! at run time: `SET @sql = IF(<missing>, 'ALTER TABLE ...', 'SELECT 1')`.

use std::collections::HashMap;

use crate::splitter::RawStatement;
use crate::words::{scan_words, upper_words, Literals, Word};

/// First words of statements that can be prepared and change something.
const COMMANDS: &[&str] = &[
    "ALTER", "ANALYZE", "CALL", "CREATE", "DELETE", "DROP", "INSERT", "OPTIMIZE", "RENAME",
    "REPLACE", "TRUNCATE", "UPDATE",
];

/// Functions that put SQL together from pieces.
const BUILDERS: &[&str] = &[
    "CONCAT",
    "CONCAT_WS",
    "FORMAT",
    "GROUP_CONCAT",
    "INSERT",
    "REPEAT",
    "REPLACE",
];

/// SQL a variable can hold, or `None` if it cannot be told.
type Value = Option<Vec<RawStatement>>;

/// Replaces each `PREPARE` whose SQL is known by that SQL, marked as
/// conditional. Others are kept, to be reported as not understood.
pub(crate) fn expand(statements: Vec<RawStatement>) -> Vec<RawStatement> {
    let mut variables: HashMap<String, Value> = HashMap::new();
    let mut expanded = Vec::with_capacity(statements.len());
    for raw in statements {
        if let Some(source) = prepared_source(&raw.sql) {
            match value_of(&raw, source, &variables) {
                Some(mut commands) if !commands.is_empty() => {
                    for command in &mut commands {
                        command.ignores.extend(raw.ignores.iter().cloned());
                    }
                    expanded.extend(commands);
                }
                _ => expanded.push(raw),
            }
            continue;
        }
        let targets = assigned_variables(&raw.sql);
        if !targets.is_empty() {
            let value = value_of(&raw, 0, &variables);
            for target in targets {
                variables.insert(target.text.to_lowercase(), value.clone());
            }
        }
        expanded.push(raw);
    }
    expanded
}

/// Where the source starts in `PREPARE name FROM source` or in
/// `EXECUTE IMMEDIATE source`.
fn prepared_source(sql: &str) -> Option<usize> {
    let words = scan_words(sql, Literals::Skip);
    let is = |i: usize, text: &str| {
        words
            .get(i)
            .is_some_and(|w| w.text.eq_ignore_ascii_case(text))
    };
    if is(0, "PREPARE") && is(2, "FROM") {
        Some(words[2].end)
    } else if is(0, "EXECUTE") && is(1, "IMMEDIATE") {
        Some(words[1].end)
    } else {
        None
    }
}

/// Variables set by `SET @a = ...` or `SELECT ... INTO @a`.
fn assigned_variables(sql: &str) -> Vec<Word> {
    let words = scan_words(sql, Literals::Skip);
    let is_variable = |i: usize| is_variable(sql, words[i].start);
    let first = words.first().map(|w| w.text.to_uppercase());
    let assigned: Vec<usize> = match first.as_deref() {
        Some("SET") => (1..words.len())
            .filter(|&i| {
                let rest = sql[words[i].end..].trim_start();
                is_variable(i) && (rest.starts_with('=') || rest.starts_with(":="))
            })
            .collect(),
        Some("SELECT") => {
            let Some(into) = words
                .iter()
                .rposition(|w| w.text.eq_ignore_ascii_case("INTO"))
            else {
                return Vec::new();
            };
            (into + 1..words.len())
                .filter(|&i| is_variable(i))
                .collect()
        }
        _ => Vec::new(),
    };
    assigned.into_iter().map(|i| words[i].clone()).collect()
}

/// Whether the word at `start` is a user variable, not a system one.
fn is_variable(sql: &str, start: usize) -> bool {
    sql[..start].ends_with('@') && !sql[..start].ends_with("@@")
}

/// The commands in the string literals of `raw` from byte `from` on. A query
/// among them only fills the other branch of a condition and is left out.
fn value_of(raw: &RawStatement, from: usize, variables: &HashMap<String, Value>) -> Value {
    let words = scan_words(&raw.sql, Literals::Skip);
    let targets = assigned_variables(&raw.sql);
    let mut commands = Vec::new();
    let add = |commands: &mut Vec<RawStatement>, command: RawStatement| {
        if !commands.contains(&command) {
            commands.push(command);
        }
    };
    for word in words.iter().filter(|w| w.start >= from) {
        if BUILDERS.contains(&word.text.to_uppercase().as_str())
            && raw.sql[word.end..].trim_start().starts_with('(')
        {
            return None;
        }
        if is_variable(&raw.sql, word.start) && !targets.contains(word) {
            for command in variables.get(&word.text.to_lowercase())?.clone()? {
                add(&mut commands, command);
            }
        }
    }
    for (start, text) in string_literals(&raw.sql) {
        let sql = text.trim().trim_end_matches(';').trim_end();
        let command = upper_words(sql, Literals::Skip)
            .first()
            .is_some_and(|w| COMMANDS.contains(&w.as_str()));
        // A single word is a value, such as a privilege name.
        if start >= from && command && sql.contains(char::is_whitespace) {
            let line = raw.line + raw.sql[..start].matches('\n').count();
            let command = RawStatement {
                conditional: true,
                block: raw.block,
                ..RawStatement::new(sql, line)
            };
            add(&mut commands, command);
        }
    }
    Some(commands)
}

/// String literals with their start, without quotes and escapes.
fn string_literals(sql: &str) -> Vec<(usize, String)> {
    let mut literals = Vec::new();
    let mut chars = sql.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        let next = chars.peek().map(|c| c.1);
        match c {
            '#' => while chars.next_if(|c| c.1 != '\n').is_some() {},
            '-' if next == Some('-') => while chars.next_if(|c| c.1 != '\n').is_some() {},
            '/' if next == Some('*') => {
                chars.next();
                let mut previous = ' ';
                for (_, c) in chars.by_ref() {
                    if previous == '*' && c == '/' {
                        break;
                    }
                    previous = c;
                }
            }
            '`' => while chars.next().is_some_and(|c| c.1 != '`') {},
            '\'' | '"' => {
                let mut text = String::new();
                while let Some((_, inner)) = chars.next() {
                    if inner == '\\' {
                        text.extend(chars.next().map(|(_, c)| match c {
                            'n' | 'r' | 't' => ' ',
                            c => c,
                        }));
                    } else if inner != c || chars.next_if(|next| next.1 == c).is_some() {
                        text.push(inner);
                    } else {
                        break;
                    }
                }
                literals.push((start, text));
            }
            _ => {}
        }
    }
    literals
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::splitter::split_sql_statements;
    use altermath_core::DatabaseKind;

    fn expanded(sql: &str) -> Vec<(String, usize, bool)> {
        expand(split_sql_statements(sql, DatabaseKind::MySQL))
            .into_iter()
            .filter(|s| !s.sql.starts_with("SET") && !s.sql.starts_with("SELECT"))
            .map(|s| (s.sql, s.line, s.conditional))
            .collect()
    }

    #[test]
    fn finds_the_statement_a_condition_chooses() {
        let sql = "SET @missing = (SELECT COUNT(*) = 0 FROM information_schema.columns);\n\
                   SET @sql = IF(@missing,\n\
                   'ALTER TABLE a ADD x INT DEFAULT ''1'' COMMENT \\'it\\';',\n\
                   'SELECT 1');\n\
                   PREPARE s FROM @sql;";
        assert_eq!(
            expanded(sql),
            [(
                "ALTER TABLE a ADD x INT DEFAULT '1' COMMENT 'it'".to_string(),
                3,
                true
            )]
        );
        let sql = "SELECT IF(1, 'DROP TABLE a', 'DROP TABLE b') INTO @S; PREPARE s FROM @s;";
        assert_eq!(expanded(sql).len(), 2);
        let sql = "SET @a = 'DROP TABLE a'; SET @b = IF(1, @a, 'SELECT 1'); PREPARE s FROM @b;";
        assert_eq!(expanded(sql)[0].0, "DROP TABLE a");
    }

    #[test]
    fn an_assignment_replaces_the_previous_value() {
        let sql = "SET @sql = 'DROP TABLE a'; PREPARE s FROM @sql;\n\
                   SET @sql = 'DROP TABLE b'; PREPARE s FROM @sql;";
        let found: Vec<_> = expanded(sql).into_iter().map(|s| s.0).collect();
        assert_eq!(found, ["DROP TABLE a", "DROP TABLE b"]);
        // Values that refer to each other must not grow without end.
        let step = "SET @sql = IF(1, @sql, @sql); SET @sql = IF(@sql, 'DROP TABLE b', @sql);";
        let sql = format!(
            "SET @sql = 'DROP TABLE a'; {} PREPARE s FROM @sql",
            step.repeat(100)
        );
        assert_eq!(expanded(&sql).len(), 2);
    }

    #[test]
    fn reads_literals_and_immediate_statements() {
        let sql = "PREPARE s FROM 'DROP TABLE a'; EXECUTE IMMEDIATE \"DROP TABLE b\"";
        let found: Vec<_> = expanded(sql).into_iter().map(|s| s.0).collect();
        assert_eq!(found, ["DROP TABLE a", "DROP TABLE b"]);
    }

    #[test]
    fn keeps_what_cannot_be_told() {
        for sql in [
            "PREPARE s FROM @unknown",
            "SET @sql = CONCAT('DROP TABLE ', @name); PREPARE s FROM @sql",
            "SET @name = 'a'; SET @sql = CONCAT('DROP TABLE ', @name); PREPARE s FROM @sql",
            "SET @sql = IF(1, 'DROP TABLE a', @other); PREPARE s FROM @sql",
            "SELECT body FROM scripts INTO @sql; PREPARE s FROM @sql",
            "SET @sql = 'SELECT 1'; PREPARE s FROM @sql",
        ] {
            let found = expanded(sql);
            assert_eq!(found.len(), 1, "{sql}");
            assert!(found[0].0.starts_with("PREPARE"), "{sql}");
        }
    }
}
