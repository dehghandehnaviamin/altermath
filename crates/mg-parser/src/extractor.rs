use mg_core::{DatabaseKind, Error, Result};
use sqlparser::ast::Statement;

use crate::dialect::dialect_for;

#[derive(Debug, Clone)]
pub struct ParsedStatement {
    pub index: usize,
    pub sql: String,
    pub statement: Statement,
    pub file: Option<String>,
    pub line: Option<usize>,
}

pub fn extract_statements(sql: &str, kind: DatabaseKind) -> Result<Vec<ParsedStatement>> {
    let dialect = dialect_for(kind);
    let statements = sqlparser::parser::Parser::parse_sql(&*dialect, sql)
        .map_err(|e| Error::Parse(e.to_string()))?;

    Ok(statements
        .into_iter()
        .enumerate()
        .map(|(index, statement)| {
            let sql = statement.to_string();
            ParsedStatement {
                index,
                sql,
                statement,
                file: None,
                line: None,
            }
        })
        .collect())
}

pub fn split_sql_statements(content: &str) -> Vec<String> {
    let mut statements = Vec::new();
    let mut current = String::new();
    let mut in_single_quote = false;
    let mut in_double_quote = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    let mut dollar_tag: Option<String> = None;

    let chars: Vec<char> = content.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();

        if in_line_comment {
            current.push(c);
            if c == '\n' {
                in_line_comment = false;
            }
            i += 1;
            continue;
        }

        if in_block_comment {
            current.push(c);
            if c == '*' && next == Some('/') {
                current.push('/');
                i += 2;
                in_block_comment = false;
                continue;
            }
            i += 1;
            continue;
        }

        if let Some(ref tag) = dollar_tag {
            if c == '$' {
                let closing: Vec<char> = format!("${tag}$").chars().collect();
                if chars[i..].starts_with(&closing) {
                    current.extend(&closing);
                    i += closing.len();
                    dollar_tag = None;
                    continue;
                }
            }
            current.push(c);
            i += 1;
            continue;
        }

        if !in_single_quote && !in_double_quote && c == '$' {
            if let Some(end) = chars[i + 1..].iter().position(|&ch| ch == '$') {
                let tag = &chars[i + 1..i + 1 + end];
                if tag
                    .iter()
                    .all(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                {
                    dollar_tag = Some(tag.iter().collect());
                    current.extend(&chars[i..i + end + 2]);
                    i += end + 2;
                    continue;
                }
            }
        }

        if !in_double_quote && c == '\'' {
            in_single_quote = !in_single_quote;
            current.push(c);
            i += 1;
            continue;
        }

        if !in_single_quote && c == '"' {
            in_double_quote = !in_double_quote;
            current.push(c);
            i += 1;
            continue;
        }

        if !in_single_quote && !in_double_quote {
            if c == '-' && next == Some('-') {
                in_line_comment = true;
                current.push(c);
                i += 1;
                continue;
            }
            if c == '/' && next == Some('*') {
                in_block_comment = true;
                current.push(c);
                i += 1;
                continue;
            }
            if c == ';' {
                let trimmed = current.trim();
                if !trimmed.is_empty() {
                    statements.push(trimmed.to_string());
                }
                current.clear();
                i += 1;
                continue;
            }
        }

        current.push(c);
        i += 1;
    }

    let trimmed = current.trim();
    if !trimmed.is_empty() {
        statements.push(trimmed.to_string());
    }

    statements
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_dollar_quotes_after_non_ascii_text() {
        let sql = "-- سلام دنیا\nCREATE FUNCTION f() RETURNS int AS $$ SELECT 1; $$ LANGUAGE sql;\nSELECT 2;";
        let statements = split_sql_statements(sql);
        assert_eq!(statements.len(), 2);
        assert!(statements[0].ends_with("$$ SELECT 1; $$ LANGUAGE sql"));
        assert_eq!(statements[1], "SELECT 2");
    }

    #[test]
    fn splits_tagged_dollar_quotes_with_non_ascii_body() {
        let sql = "SELECT $body$ سلام; $$ دنیا; $body$; SELECT 2;";
        assert_eq!(
            split_sql_statements(sql),
            ["SELECT $body$ سلام; $$ دنیا; $body$", "SELECT 2"]
        );
    }
}
