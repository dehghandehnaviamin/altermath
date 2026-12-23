//! Splits a migration file into statements without parsing them.

use altermath_core::DatabaseKind;

use crate::ignore::{self, Ignore, Reach};
use crate::words::{scan_words, Literals};

/// One statement as written in the file, without leading comments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawStatement {
    pub sql: String,
    /// 1-based line of the first word.
    pub line: usize,
    /// Only run under a condition that the migration checks itself.
    pub conditional: bool,
    /// Line of the `DO` block or call that runs the statement, together with
    /// others in one transaction.
    pub block: Option<usize>,
    /// Rules that comments turn off for this statement.
    pub ignores: Vec<Ignore>,
}

impl RawStatement {
    pub(crate) fn new(sql: impl Into<String>, line: usize) -> Self {
        Self {
            sql: sql.into(),
            line,
            conditional: false,
            block: None,
            ignores: Vec::new(),
        }
    }
}

/// Rules that comments turn off outside of a single statement.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileIgnores {
    /// For the whole file.
    pub file: Vec<Ignore>,
    /// Meant for a statement, but none follows.
    pub dangling: Vec<Ignore>,
}

/// Splits `content` at statement delimiters.
///
/// Knows about comments, quoting, dollar quotes, MySQL's `DELIMITER` and
/// executable comments, and `BEGIN ... END` bodies of triggers and routines.
pub fn split_sql_statements(content: &str, kind: DatabaseKind) -> Vec<RawStatement> {
    split(content, kind, 1, true).0
}

/// Also returns what comments ignore. `line` is the number of the first line,
/// and `bodies` keeps `BEGIN ... END` bodies together.
pub(crate) fn split(
    content: &str,
    kind: DatabaseKind,
    line: usize,
    bodies: bool,
) -> (Vec<RawStatement>, FileIgnores) {
    let (mut statements, comments) = Splitter::new(content, kind, line, bodies).run();
    let mut ignores = FileIgnores::default();
    for (position, reach, found) in comments {
        match (reach, statements.get_mut(position)) {
            (Reach::File, _) => ignores.file.extend(found),
            (Reach::Statement, Some(statement)) => statement.ignores.extend(found),
            (Reach::Statement, None) => ignores.dangling.extend(found),
        }
    }
    (statements, ignores)
}

/// What a comment ignores, with the position of the statement it is for.
type Comment = (usize, Reach, Vec<Ignore>);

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
    body: Body,
    statements: Vec<RawStatement>,
    /// Line on which the last statement ended.
    last_line: usize,
    comments: Vec<Comment>,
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
            body: Body::default(),
            statements: Vec::new(),
            last_line: 0,
            comments: Vec::new(),
        }
    }

    fn run(mut self) -> (Vec<RawStatement>, Vec<Comment>) {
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
                if self.bodies && self.delimiter == [';'] && self.body.is_open(&self.current) {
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
        if self.bodies && self.body.is_open(&self.current) {
            let line = self.current_line.unwrap_or(self.line);
            let (rest, comments) =
                Splitter::new(self.current.trim_start(), self.kind, line, false).run();
            let position = self.statements.len();
            let inside = |ignores: &[Ignore]| ignores.iter().any(|i| i.line >= line);
            self.comments
                .retain(|(at, _, ignores)| *at < position || !inside(ignores));
            self.comments.extend(
                comments
                    .into_iter()
                    .map(|(at, reach, ignores)| (at + position, reach, ignores)),
            );
            self.statements.extend(rest);
        } else {
            self.finish();
        }
        (self.statements, self.comments)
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
        let comment: String = self.chars[self.pos..end].iter().collect();
        if let Some((reach, ignores)) = ignore::read(&comment, self.line) {
            // Behind a statement, on the same line, it is for that statement.
            let behind = self.current_line.is_none() && self.last_line == self.line;
            let position = self.statements.len() - usize::from(behind);
            self.comments.push((position, reach, ignores));
        }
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
            let statement = RawStatement::new(self.current.trim(), line);
            self.statements.push(statement);
            self.last_line = self.line;
        }
        self.current.clear();
        self.body = Body::default();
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

/// How deep the current statement is in the body of a trigger or routine.
#[derive(Default)]
struct Body {
    /// Whether the statement creates something with a body, once it is known.
    creates: Option<bool>,
    depth: i32,
    /// Bytes of the statement that were looked at.
    seen: usize,
}

impl Body {
    /// Whether the body is still open at a `;`, which ends `sql`.
    fn is_open(&mut self, sql: &str) -> bool {
        if self.creates == Some(false) {
            return false;
        }
        let part = &sql[self.seen..];
        if self.creates.is_none() {
            let start = part.trim_start().as_bytes().get(..6);
            if !start.is_some_and(|word| word.eq_ignore_ascii_case(b"CREATE")) {
                self.creates = Some(false);
                return false;
            }
        }
        self.seen = sql.len();
        let words = scan_words(part, Literals::Skip);
        let is = |i: usize, text: &str| words[i].text.eq_ignore_ascii_case(text);
        if self.creates.is_none() {
            let creates = (0..words.len().min(8)).any(|i| {
                ["TRIGGER", "PROCEDURE", "FUNCTION", "EVENT"]
                    .iter()
                    .any(|word| is(i, word))
            });
            self.creates = Some(creates);
            if !creates {
                return false;
            }
        }
        for i in 0..words.len() {
            if is(i, "BEGIN") || (is(i, "CASE") && (i == 0 || !is(i - 1, "END"))) {
                self.depth += 1;
            } else if is(i, "END") {
                let closes_other = i + 1 < words.len()
                    && ["IF", "LOOP", "WHILE", "REPEAT", "FOR"]
                        .iter()
                        .any(|word| is(i + 1, word));
                if !closes_other {
                    self.depth -= 1;
                }
            }
        }
        self.depth > 0
    }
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
    fn comments_belong_to_the_nearest_statement() {
        let sql = "-- altermath:ignore-file rename-table\n\
                   -- altermath:ignore drop-table\nDROP TABLE a; -- altermath:ignore drop-index\n\
                   ALTER TABLE a -- altermath:ignore drop-column\nDROP COLUMN x;\n\
                   SELECT '-- altermath:ignore truncate-table';\n-- altermath:ignore drop-view";
        let (statements, others) = super::split(sql, DatabaseKind::PostgreSQL, 1, true);
        let rules = |ignores: &[Ignore]| -> Vec<String> {
            ignores.iter().map(|i| i.rule.clone()).collect()
        };
        assert_eq!(rules(&statements[0].ignores), ["drop-table", "drop-index"]);
        assert_eq!(rules(&statements[1].ignores), ["drop-column"]);
        assert_eq!(rules(&statements[2].ignores), [""; 0]);
        assert_eq!(rules(&others.file), ["rename-table"]);
        assert_eq!(rules(&others.dangling), ["drop-view"]);

        // Split a second time, since the body never ends.
        let sql = "CREATE TRIGGER begin AFTER INSERT ON a FOR EACH ROW SET x = 1;\n\
                   -- altermath:ignore drop-table\nDROP TABLE d;";
        let (statements, _) = super::split(sql, DatabaseKind::MySQL, 1, true);
        assert_eq!(rules(&statements[1].ignores), ["drop-table"]);
        assert_eq!(statements[1].ignores[0].line, 2);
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
    fn an_end_before_if_closes_its_block() {
        let sql = "CREATE PROCEDURE p() BEGIN\nDECLARE EXIT HANDLER FOR SQLEXCEPTION BEGIN END;\n\
                   IF 1 THEN SELECT 1; END IF;\nCASE 1 WHEN 1 THEN SELECT 1; END CASE;\nEND;\n\
                   DROP TABLE d;";
        assert_eq!(split(sql, DatabaseKind::MySQL).len(), 2);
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
