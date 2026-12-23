//! Splits a migration file into statements without parsing them.

use altermath_core::DatabaseKind;

use crate::words::{upper_words, Literals};

/// One statement as written in the file, without leading comments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawStatement {
    pub sql: String,
    /// 1-based line of the first word.
    pub line: usize,
    /// Only run under a condition that the migration checks itself.
    pub conditional: bool,
}

/// Splits `content` at statement delimiters.
///
/// Knows about comments, quoting, dollar quotes, MySQL's `DELIMITER` and
/// executable comments, and `BEGIN ... END` bodies of triggers and routines.
pub fn split_sql_statements(content: &str, kind: DatabaseKind) -> Vec<RawStatement> {
    Splitter::new(content, kind, 1, true).run()
}

struct Splitter {
    chars: Vec<char>,
    kind: DatabaseKind,
    /// Keep `BEGIN ... END` bodies together.
    bodies: bool,
    pos: usize,
    line: usize,
    delimiter: Vec<char>,
    current: String,
    current_line: Option<usize>,
    statements: Vec<RawStatement>,
}

impl Splitter {
    fn new(content: &str, kind: DatabaseKind, line: usize, bodies: bool) -> Self {
        Self {
            chars: content.chars().collect(),
            kind,
            bodies,
            pos: 0,
            line,
            delimiter: vec![';'],
            current: String::new(),
            current_line: None,
            statements: Vec::new(),
        }
    }

    fn run(mut self) -> Vec<RawStatement> {
        let mysql = matches!(self.kind, DatabaseKind::MySQL | DatabaseKind::MariaDB);
        let mut in_executable_comment = false;

        while self.pos < self.chars.len() {
            let c = self.chars[self.pos];

            if mysql && self.read_delimiter_command() {
                continue;
            }
            if self.at("--") || (mysql && c == '#') {
                let end = self.find_from(self.pos, |s, i| s.chars[i] == '\n');
                self.take_comment(end);
                continue;
            }
            if mysql && self.at("/*!") {
                in_executable_comment = true;
                self.pos += 3;
                while self.chars.get(self.pos).is_some_and(char::is_ascii_digit) {
                    self.pos += 1;
                }
                continue;
            }
            if in_executable_comment && self.at("*/") {
                in_executable_comment = false;
                self.pos += 2;
                continue;
            }
            if self.at("/*") {
                let end = self.block_comment_end();
                self.take_comment(end);
                continue;
            }
            if matches!(c, '\'' | '"' | '`') {
                let end = self.quote_end(c, mysql);
                self.take(end);
                continue;
            }
            if c == '$' && !mysql {
                if let Some(end) = self.dollar_quote_end() {
                    self.take(end);
                    continue;
                }
            }
            if self.chars[self.pos..].starts_with(&self.delimiter) {
                if self.bodies && self.delimiter == [';'] && has_open_body(&self.current) {
                    self.take(self.pos + 1);
                } else {
                    self.pos += self.delimiter.len();
                    self.finish();
                }
                continue;
            }
            self.take(self.pos + 1);
        }

        // An unbalanced body would hide everything after it: split it plainly.
        if self.bodies && has_open_body(&self.current) {
            let line = self.current_line.unwrap_or(self.line);
            let rest = Splitter::new(self.current.trim_start(), self.kind, line, false).run();
            self.statements.extend(rest);
        } else {
            self.finish();
        }
        self.statements
    }

    fn at(&self, text: &str) -> bool {
        let mut rest = self.chars[self.pos..].iter();
        text.chars().all(|c| rest.next() == Some(&c))
    }

    fn find_from(&self, start: usize, matches: impl Fn(&Self, usize) -> bool) -> usize {
        (start..self.chars.len())
            .find(|&i| matches(self, i))
            .unwrap_or(self.chars.len())
    }

    /// Moves characters up to `end` into the current statement.
    fn take(&mut self, end: usize) {
        let end = end.min(self.chars.len());
        for i in self.pos..end {
            let c = self.chars[i];
            if self.current_line.is_none() && !c.is_whitespace() {
                self.current_line = Some(self.line);
            }
            if c == '\n' {
                self.line += 1;
            }
            self.current.push(c);
        }
        self.pos = end;
    }

    /// Like [`Self::take`], but drops comments that precede the statement.
    fn take_comment(&mut self, end: usize) {
        if self.current_line.is_some() {
            self.take(end);
        } else {
            self.line += self.chars[self.pos..end]
                .iter()
                .filter(|c| **c == '\n')
                .count();
            self.pos = end;
        }
    }

    fn finish(&mut self) {
        if let Some(line) = self.current_line.take() {
            self.statements.push(RawStatement {
                sql: self.current.trim().to_string(),
                line,
                conditional: false,
            });
        }
        self.current.clear();
    }

    /// Handles a `DELIMITER xx` line of the mysql client.
    fn read_delimiter_command(&mut self) -> bool {
        const COMMAND: &str = "DELIMITER";
        if self.current_line.is_some() || !matches!(self.chars[self.pos], 'd' | 'D') {
            return false;
        }
        let end = self.find_from(self.pos, |s, i| s.chars[i] == '\n');
        let line: String = self.chars[self.pos..end].iter().collect();
        let mut parts = line.split_whitespace();
        if !parts
            .next()
            .is_some_and(|w| w.eq_ignore_ascii_case(COMMAND))
        {
            return false;
        }
        let Some(delimiter) = parts.next() else {
            return false;
        };
        self.delimiter = delimiter.chars().collect();
        self.pos = end;
        true
    }

    fn block_comment_end(&self) -> usize {
        let nested = self.kind == DatabaseKind::PostgreSQL;
        let mut depth = 0;
        let mut i = self.pos;
        while i < self.chars.len() {
            let pair = (self.chars[i], self.chars.get(i + 1).copied());
            if pair == ('/', Some('*')) && (nested || depth == 0) {
                depth += 1;
                i += 2;
            } else if pair == ('*', Some('/')) {
                depth -= 1;
                i += 2;
                if depth == 0 {
                    return i;
                }
            } else {
                i += 1;
            }
        }
        self.chars.len()
    }

    fn quote_end(&self, quote: char, mysql: bool) -> usize {
        // MySQL strings and PostgreSQL's E'' strings use backslash escapes.
        let escape_string = self.kind == DatabaseKind::PostgreSQL
            && quote == '\''
            && self.pos > 0
            && matches!(self.chars[self.pos - 1], 'e' | 'E')
            && !(self.pos > 1 && is_word_char(self.chars[self.pos - 2]));
        let escapes = (mysql && quote != '`') || escape_string;

        let mut i = self.pos + 1;
        while i < self.chars.len() {
            if escapes && self.chars[i] == '\\' {
                i += 2;
            } else if self.chars[i] == quote {
                return i + 1;
            } else {
                i += 1;
            }
        }
        self.chars.len()
    }

    fn dollar_quote_end(&self) -> Option<usize> {
        if self.pos > 0 && is_word_char(self.chars[self.pos - 1]) {
            return None;
        }
        let tag_len = self.chars[self.pos + 1..].iter().position(|&c| c == '$')?;
        let tag = &self.chars[self.pos..self.pos + tag_len + 2];
        if !tag[1..tag.len() - 1].iter().all(|&c| is_word_char(c)) {
            return None;
        }
        let body = self.pos + tag.len();
        let end = self.find_from(body, |s, i| s.chars[i..].starts_with(tag));
        Some((end + tag.len()).min(self.chars.len()))
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether `sql` creates a trigger or routine whose body is not closed yet.
fn has_open_body(sql: &str) -> bool {
    let words = upper_words(sql, Literals::Skip);
    let creates_routine = words.first().is_some_and(|w| w == "CREATE")
        && words
            .iter()
            .take(8)
            .any(|w| matches!(w.as_str(), "TRIGGER" | "PROCEDURE" | "FUNCTION" | "EVENT"));
    if !creates_routine {
        return false;
    }

    let mut depth = 0;
    let mut previous = "";
    for (i, word) in words.iter().enumerate() {
        match word.as_str() {
            "BEGIN" => depth += 1,
            "CASE" if previous != "END" => depth += 1,
            "END" => {
                let next = words.get(i + 1).map(String::as_str);
                if !matches!(next, Some("IF" | "LOOP" | "WHILE" | "REPEAT" | "FOR")) {
                    depth -= 1;
                }
            }
            _ => {}
        }
        previous = word;
    }
    depth > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(sql: &str, kind: DatabaseKind) -> Vec<String> {
        split_sql_statements(sql, kind)
            .into_iter()
            .map(|s| s.sql)
            .collect()
    }

    #[test]
    fn reports_lines_and_drops_leading_comments() {
        let sql = "-- first\n\nSELECT 1;\n/* two\nlines */ SELECT 2;\nSELECT\n 3";
        let lines: Vec<_> = split_sql_statements(sql, DatabaseKind::PostgreSQL)
            .into_iter()
            .map(|s| (s.sql, s.line))
            .collect();
        assert_eq!(
            lines,
            [
                ("SELECT 1".to_string(), 3),
                ("SELECT 2".to_string(), 5),
                ("SELECT\n 3".to_string(), 6)
            ]
        );
    }

    #[test]
    fn splits_dollar_quotes_after_non_ascii_text() {
        let sql = "-- سلام دنیا\nCREATE FUNCTION f() RETURNS int AS $$ SELECT 1; $$ LANGUAGE sql;\nSELECT 2;";
        assert_eq!(
            split(sql, DatabaseKind::PostgreSQL),
            [
                "CREATE FUNCTION f() RETURNS int AS $$ SELECT 1; $$ LANGUAGE sql",
                "SELECT 2"
            ]
        );
    }

    #[test]
    fn splits_tagged_dollar_quotes_with_non_ascii_body() {
        assert_eq!(
            split(
                "SELECT $body$ سلام; $$ دنیا; $body$; SELECT 2;",
                DatabaseKind::PostgreSQL
            ),
            ["SELECT $body$ سلام; $$ دنیا; $body$", "SELECT 2"]
        );
    }

    #[test]
    fn ignores_delimiters_in_quotes_and_comments() {
        let sql = "SELECT 'a;''b', \"c;d\" /* ; /* ; */ ; */ -- ;\n; SELECT E'\\';'; SELECT 2";
        assert_eq!(split(sql, DatabaseKind::PostgreSQL).len(), 3);
        let sql = "SELECT 'it\\'s; ok', `a;b`; # c;\nSELECT 2";
        assert_eq!(split(sql, DatabaseKind::MySQL).len(), 2);
    }

    #[test]
    fn keeps_trigger_bodies_together() {
        let sql = "CREATE TRIGGER t AFTER INSERT ON a BEGIN\n\
                   UPDATE b SET x = CASE WHEN 1 THEN 2 END; DELETE FROM c; END;\nDROP TABLE d;";
        let statements = split(sql, DatabaseKind::SQLite);
        assert_eq!(statements.len(), 2);
        assert_eq!(statements[1], "DROP TABLE d");
    }

    #[test]
    fn unbalanced_bodies_do_not_hide_later_statements() {
        let sql = "CREATE TRIGGER begin AFTER INSERT ON a FOR EACH ROW SET x = 1;\nDROP TABLE d;";
        let statements = split_sql_statements(sql, DatabaseKind::MySQL);
        assert_eq!(statements.len(), 2);
        assert_eq!(statements[1].sql, "DROP TABLE d");
        assert_eq!(statements[1].line, 2);
    }

    #[test]
    fn honours_mysql_delimiter_and_executable_comments() {
        let sql = "DELIMITER //\nCREATE PROCEDURE p() BEGIN SELECT 1; END//\nDELIMITER ;\n\
                   /*!40000 DROP TABLE x */;\nSELECT 2;";
        assert_eq!(
            split(sql, DatabaseKind::MySQL),
            [
                "CREATE PROCEDURE p() BEGIN SELECT 1; END",
                "DROP TABLE x",
                "SELECT 2"
            ]
        );
    }
}
