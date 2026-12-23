//! Finds the SQL inside of PostgreSQL's `DO` blocks, and of routines that the
//! migration creates and calls.
//!
//! Control statements such as `IF` are taken apart, and what they choose from
//! is kept as conditional. What cannot be told is kept as it is, so that it is
//! reported as not understood.

use std::collections::{HashMap, HashSet};

use altermath_core::DatabaseKind;

use crate::ignore::Ignore;
use crate::splitter::{split, RawStatement};
use crate::words::{scan_words, upper_words, Literals};

/// Statements of PL/pgSQL and MySQL that only steer the block.
const CONTROL: &[&str] = &[
    "ASSERT", "CLOSE", "CONTINUE", "END", "EXIT", "FETCH", "GET", "ITERATE", "LEAVE", "MOVE",
    "NULL", "OPEN", "RAISE", "RESIGNAL", "RETURN", "SIGNAL", "UNTIL",
];

/// Words that make what follows depend on something.
const CONDITIONS: &[&str] = &[
    "CASE",
    "ELSE",
    "EXCEPTION",
    "FOR",
    "FOREACH",
    "HANDLER",
    "IF",
    "LOOP",
    "REPEAT",
    "WHILE",
];

/// First words of statements that a block can put together and run.
const COMMANDS: &[&str] = &[
    "ALTER", "ANALYZE", "CALL", "CLUSTER", "COMMENT", "COPY", "CREATE", "DELETE", "DROP", "GRANT",
    "INSERT", "LOCK", "MERGE", "REASSIGN", "REFRESH", "REINDEX", "REVOKE", "SELECT", "SET",
    "TRUNCATE", "UPDATE", "VACUUM", "WITH",
];

/// Replaces blocks and calls by the statements they run.
pub(crate) fn expand(statements: Vec<RawStatement>, kind: DatabaseKind) -> Vec<RawStatement> {
    let starts_with = |raw: &RawStatement, words: &[&str]| {
        let start = raw.sql.split(|c: char| !c.is_ascii_alphabetic()).next();
        start.is_some_and(|start| words.iter().any(|w| w.eq_ignore_ascii_case(start)))
    };
    if kind == DatabaseKind::SQLite
        || !statements
            .iter()
            .any(|s| starts_with(s, &["DO", "CALL", "SELECT"]))
    {
        return statements;
    }
    let mut blocks = Blocks {
        kind,
        routines: HashMap::new(),
        called: HashSet::new(),
        expanded: Vec::with_capacity(statements.len()),
    };
    for raw in statements {
        if starts_with(&raw, &["DO", "CALL", "SELECT", "CREATE"]) {
            blocks.add(raw);
        } else {
            blocks.expanded.push(raw);
        }
    }
    blocks.expanded
}

/// The body of a routine, or of a block.
#[derive(Debug, Clone)]
struct Body {
    sql: String,
    line: usize,
}

struct Blocks {
    kind: DatabaseKind,
    /// Routines created so far, by name in lower case.
    routines: HashMap<String, Body>,
    called: HashSet<String>,
    expanded: Vec<RawStatement>,
}

impl Blocks {
    fn mysql(&self) -> bool {
        matches!(self.kind, DatabaseKind::MySQL | DatabaseKind::MariaDB)
    }

    fn add(&mut self, raw: RawStatement) {
        let words = scan_words(&raw.sql, Literals::Skip);
        let is = |i: usize, text: &str| {
            words
                .get(i)
                .is_some_and(|w| w.text.eq_ignore_ascii_case(text))
        };
        let name = |i: usize| {
            let name = words.get(i).map(|w| w.text.to_lowercase())?;
            Some(name.rsplit('.').next().unwrap_or_default().to_string())
        };
        if is(0, "DO") && !self.mysql() {
            match block_body(&raw) {
                Some(body) => self.run(&raw, &body),
                None => self.expanded.push(raw),
            }
            return;
        }
        if is(0, "CREATE") {
            let kind_at =
                (1..words.len().min(6)).find(|&i| is(i, "FUNCTION") || is(i, "PROCEDURE"));
            let body = kind_at.and_then(|at| {
                let body = self.routine_body(&raw)?;
                let at = if is(at + 1, "IF") { at + 4 } else { at + 1 };
                Some((name(at)?, body))
            });
            if let Some((name, body)) = body {
                self.called.remove(&name);
                self.routines.insert(name, body);
            }
            self.expanded.push(raw);
            return;
        }
        // CALL p(), or SELECT f()
        let called = name(1)
            .filter(|_| is(0, "CALL") || raw.sql[words[1].end..].trim_start().starts_with('('));
        let body = called.as_ref().and_then(|name| self.routines.get(name));
        match (called, body.cloned()) {
            (Some(name), Some(body)) => {
                // The second call does the same again.
                if self.called.insert(name) {
                    self.run(&raw, &body);
                }
            }
            _ => self.expanded.push(raw),
        }
    }

    fn routine_body(&self, raw: &RawStatement) -> Option<Body> {
        let words = scan_words(&raw.sql, Literals::Skip);
        let line = |at: usize| raw.line + raw.sql[..at].matches('\n').count();
        if self.mysql() {
            let begin = words
                .iter()
                .find(|w| w.text.eq_ignore_ascii_case("BEGIN"))?;
            return Some(Body {
                sql: raw.sql[begin.start..].to_string(),
                line: line(begin.start),
            });
        }
        // Other languages do not run SQL directly.
        let language = words
            .iter()
            .position(|w| w.text.eq_ignore_ascii_case("LANGUAGE"))
            .and_then(|at| words.get(at + 1));
        let quoted = language.is_none();
        let known =
            language.is_some_and(|w| ["plpgsql", "sql"].contains(&w.text.to_lowercase().as_str()));
        if !quoted && !known {
            return None;
        }
        words
            .iter()
            .filter(|w| w.text.eq_ignore_ascii_case("AS"))
            .find_map(|word| {
                let rest = &raw.sql[word.end..];
                let start = word.end + (rest.len() - rest.trim_start().len());
                let literal = Literal::read(&raw.sql[start..])?;
                Some(Body {
                    sql: literal.text,
                    line: line(start + literal.start),
                })
            })
    }

    /// Adds the statements of a body in place of `raw`, which runs it.
    fn run(&mut self, raw: &RawStatement, body: &Body) {
        let words = upper_words(&body.sql, Literals::Skip);
        let conditional = raw.conditional || words.iter().any(|w| CONDITIONS.contains(&w.as_str()));
        let (pieces, _) = split(&body.sql, self.kind, body.line, false);
        let mut block = Block {
            mysql: self.mysql(),
            declaring: false,
            variables: HashMap::new(),
            found: Vec::new(),
        };
        for piece in &pieces {
            block.read(piece);
        }
        for (piece, (sql, line)) in block.found {
            let ignores = raw.ignores.iter().chain(&piece).cloned().collect();
            let statement = RawStatement {
                conditional,
                block: Some(raw.block.unwrap_or(raw.line)),
                ignores,
                ..RawStatement::new(sql, line)
            };
            // It may call a routine itself. Each one is only looked at once.
            let start = statement.sql.get(..6).unwrap_or_default();
            if start.eq_ignore_ascii_case("SELECT") || start.to_uppercase().starts_with("CALL") {
                self.add(statement);
            } else {
                self.expanded.push(statement);
            }
        }
    }
}

/// The body of `DO $$ ... $$ LANGUAGE plpgsql`.
fn block_body(raw: &RawStatement) -> Option<Body> {
    let words = scan_words(&raw.sql, Literals::Skip);
    let language = words
        .iter()
        .position(|w| w.text.eq_ignore_ascii_case("LANGUAGE"))
        .and_then(|at| words.get(at + 1));
    if language.is_some_and(|w| !w.text.eq_ignore_ascii_case("plpgsql")) {
        return None;
    }
    let mut at = words.first()?.end;
    if let [_, first, name, ..] = words.as_slice() {
        // DO LANGUAGE plpgsql $$ ... $$
        if first.text.eq_ignore_ascii_case("LANGUAGE") && raw.sql[at..first.start].trim().is_empty()
        {
            at = name.end;
        }
    }
    let rest = &raw.sql[at..];
    let start = at + (rest.len() - rest.trim_start().len());
    let literal = Literal::read(&raw.sql[start..])?;
    let line = raw.line + raw.sql[..start + literal.start].matches('\n').count();
    Some(Body {
        sql: literal.text,
        line,
    })
}

/// SQL with its line, and what comments in front of it ignore.
type Found = (Vec<Ignore>, (String, usize));

struct Block {
    mysql: bool,
    /// Between `DECLARE` and `BEGIN` of PL/pgSQL.
    declaring: bool,
    /// Text that variables can hold. An error is an expression not understood.
    variables: HashMap<String, Vec<Result<String, String>>>,
    found: Vec<Found>,
}

impl Block {
    /// Reads one statement, along with the control words in front of it.
    fn read(&mut self, piece: &RawStatement) {
        let sql = piece.sql.as_str();
        let words = scan_words(sql, Literals::Skip);
        let upper: Vec<String> = words.iter().map(|w| w.text.to_uppercase()).collect();
        let after = |from: usize, targets: &[&str]| {
            (from..words.len())
                .find(|&i| targets.contains(&upper[i].as_str()))
                .map_or(words.len(), |i| i + 1)
        };
        let mut at = 0;
        while let Some(word) = words.get(at) {
            let start = word.start;
            let rest = sql[word.end..].trim_start();
            let emit = |sql: &str| {
                let line = piece.line + piece.sql[..start].matches('\n').count();
                (piece.ignores.clone(), (sql.trim().to_string(), line))
            };
            if self.declaring && upper[at] != "BEGIN" {
                self.assign(&word.text, &sql[word.end..]);
                return;
            }
            // <<label>> or label:
            let label = sql[..start].trim_end().ends_with("<<")
                || (rest.starts_with(':') && !rest.starts_with(":=") && !rest.starts_with("::"));
            if label {
                at += 1;
                continue;
            }
            match upper[at].as_str() {
                "DECLARE" if self.mysql => return,
                "DECLARE" => {
                    self.declaring = true;
                    at += 1;
                }
                "BEGIN" => {
                    self.declaring = false;
                    at = if upper.get(at + 1).is_some_and(|w| w == "ATOMIC") {
                        at + 2
                    } else {
                        at + 1
                    };
                }
                "ELSE" | "LOOP" => at += 1,
                "REPEAT" if self.mysql => at += 1,
                "IF" | "ELSIF" | "ELSEIF" | "WHEN" | "EXCEPTION" | "CASE" => {
                    at = after(at, &["THEN"])
                }
                "WHILE" | "FOR" | "FOREACH" => {
                    at = after(at, if self.mysql { &["DO"] } else { &["LOOP"] });
                }
                word if CONTROL.contains(&word) => return,
                "SELECT" if !self.mysql && upper[at..].iter().any(|w| w == "INTO") => return,
                "PERFORM" if !self.mysql => {
                    let found = emit(&format!("SELECT{}", &sql[word.end..]));
                    self.found.push(found);
                    return;
                }
                "EXECUTE" if !self.mysql => {
                    for text in self.value(&sql[word.end..]) {
                        match text {
                            Ok(text) => {
                                let (parts, _) = split(&text, DatabaseKind::PostgreSQL, 1, false);
                                self.found.extend(parts.iter().map(|part| emit(&part.sql)));
                            }
                            Err(text) => self.found.push(emit(&format!("EXECUTE {text}"))),
                        }
                    }
                    return;
                }
                _ if !self.mysql && (rest.starts_with(":=") || rest.starts_with('=')) => {
                    self.assign(&word.text, &sql[word.end..]);
                    return;
                }
                _ => {
                    self.found.push(emit(&sql[start..]));
                    return;
                }
            }
        }
    }

    /// Notes `name := value`, or the default of a declaration.
    fn assign(&mut self, name: &str, rest: &str) {
        let Some((_, value)) = rest.split_once('=') else {
            return;
        };
        let values = self.value(value);
        let known = self.variables.entry(name.to_lowercase()).or_default();
        for value in values {
            if !known.contains(&value) {
                known.push(value);
            }
        }
    }

    /// The commands an expression can stand for.
    fn value(&self, expression: &str) -> Vec<Result<String, String>> {
        let text = expression.trim();
        let words = scan_words(text, Literals::Skip);
        let variable = words
            .first()
            .filter(|w| w.start == 0)
            .filter(|w| {
                let next = words.get(1).map(|w| w.text.to_uppercase());
                w.end == text.len() || matches!(next.as_deref(), Some("USING" | "INTO"))
            })
            .and_then(|w| self.variables.get(&w.text.to_lowercase()));
        if let Some(values) = variable {
            return values.clone();
        }
        vec![Expression { text, at: 0 }
            .read()
            .filter(|sql| {
                let first = upper_words(sql, Literals::Skip).into_iter().next();
                first.is_some_and(|w| COMMANDS.contains(&w.as_str()))
            })
            .ok_or_else(|| text.to_string())]
    }
}

/// A string that starts a text.
struct Literal {
    text: String,
    /// Where the content starts and the literal ends, in bytes.
    start: usize,
    end: usize,
}

impl Literal {
    fn read(sql: &str) -> Option<Self> {
        if let Some(rest) = sql.strip_prefix('$') {
            let tag = &sql[..rest.find('$')? + 2];
            let length = sql[tag.len()..].find(tag)?;
            return Some(Self {
                text: sql[tag.len()..tag.len() + length].to_string(),
                start: tag.len(),
                end: 2 * tag.len() + length,
            });
        }
        let escapes = sql.starts_with(['e', 'E']);
        let start = if escapes { 2 } else { 1 };
        if !sql.get(..start)?.ends_with('\'') {
            return None;
        }
        let mut text = String::new();
        let mut chars = sql[start..].char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            match c {
                '\\' if escapes => text.extend(chars.next().map(|(_, c)| match c {
                    'n' | 'r' | 't' => ' ',
                    c => c,
                })),
                '\'' if chars.next_if(|c| c.1 == '\'').is_none() => {
                    return Some(Self {
                        text,
                        start,
                        end: start + at + 1,
                    });
                }
                c => text.push(c),
            }
        }
        None
    }
}

/// Puts text together from literals, `||` and `format`. Names that are only
/// known at run time are replaced by the name of their variable.
struct Expression<'a> {
    text: &'a str,
    at: usize,
}

impl Expression<'_> {
    /// Reads up to the end, `INTO` or `USING`.
    fn read(&mut self) -> Option<String> {
        let mut value = self.operand()?;
        loop {
            let rest = self.rest();
            if rest.starts_with("||") {
                self.at += 2;
                value.push_str(&self.operand()?);
                continue;
            }
            let word = rest.split(|c: char| !c.is_alphabetic()).next()?;
            let ends = rest.is_empty()
                || rest.starts_with([')', ','])
                || ["INTO", "USING"]
                    .iter()
                    .any(|w| w.eq_ignore_ascii_case(word));
            return ends.then_some(value);
        }
    }

    fn rest(&mut self) -> &str {
        let rest = &self.text[self.at..];
        self.at += rest.len() - rest.trim_start().len();
        &self.text[self.at..]
    }

    fn operand(&mut self) -> Option<String> {
        if let Some(literal) = Literal::read(self.rest()) {
            self.at += literal.end;
            self.cast();
            return Some(literal.text);
        }
        if self.rest().starts_with('(') {
            self.at += 1;
            let value = self.read()?;
            self.close()?;
            self.cast();
            return Some(value);
        }
        let words = scan_words(self.rest(), Literals::Skip);
        let word = words.first().filter(|w| w.start == 0)?;
        self.at += word.end;
        if !self.rest().starts_with('(') {
            self.cast();
            return placeholder(&word.text);
        }
        self.at += 1;
        let value = match word.text.to_lowercase().as_str() {
            "format" => self.format()?,
            "quote_ident" => self.read()?,
            "quote_literal" | "quote_nullable" => format!("'{}'", self.read()?.replace('\'', "''")),
            _ => return None,
        };
        self.close()?;
        self.cast();
        Some(value)
    }

    fn close(&mut self) -> Option<()> {
        self.rest().starts_with(')').then(|| self.at += 1)
    }

    /// Skips `::text` and `::regclass`.
    fn cast(&mut self) {
        while self.rest().starts_with("::") {
            self.at += 2;
            let words = scan_words(self.rest(), Literals::Skip);
            self.at += words.first().map_or(0, |w| w.end);
        }
    }

    /// `format('ALTER TABLE %I', name)`, from the first argument on.
    fn format(&mut self) -> Option<String> {
        let pattern = self.read()?;
        let mut arguments = Vec::new();
        while self.rest().starts_with(',') {
            self.at += 1;
            let start = self.at;
            // What it is does not matter as long as it is not used as SQL.
            let argument = self.read();
            if argument.is_none() {
                self.at = start;
                self.skip_argument();
            }
            arguments.push(argument);
        }
        let mut value = String::new();
        let mut next = 0;
        let mut chars = pattern.chars();
        while let Some(c) = chars.next() {
            if c != '%' {
                value.push(c);
                continue;
            }
            // %I, %2$I and %-10s
            let options: String = chars
                .by_ref()
                .take_while(|c| !matches!(c, 'I' | 'L' | 's' | '%'))
                .collect();
            let kind = pattern[..pattern.len() - chars.as_str().len()]
                .chars()
                .last()?;
            if kind == '%' {
                value.push('%');
                continue;
            }
            if let Some(number) = options.split_once('$') {
                next = number.0.parse::<usize>().ok()?.checked_sub(1)?;
            }
            let argument = arguments.get(next)?.clone();
            next += 1;
            match (kind, argument) {
                ('L', argument) => {
                    let text = argument.unwrap_or_default().replace('\'', "''");
                    value.push_str(&format!("'{text}'"));
                }
                ('I', argument) => {
                    let name = argument.unwrap_or_else(|| "unknown".to_string());
                    let plain = name.chars().all(|c| c.is_alphanumeric() || c == '_');
                    value.push_str(&if plain {
                        name
                    } else {
                        format!("\"{}\"", name.replace('"', ""))
                    });
                }
                (_, argument) => value.push_str(&argument?),
            }
        }
        Some(value)
    }

    /// Moves to the `,` or `)` after an argument.
    fn skip_argument(&mut self) {
        let mut depth = 0;
        while let Some(c) = self.rest().chars().next() {
            if let Some(literal) = Literal::read(self.rest()) {
                self.at += literal.end;
                continue;
            }
            match c {
                ',' | ')' if depth == 0 => return,
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            self.at += c.len_utf8();
        }
    }
}

/// The name that stands for the value of a variable or a field of a record.
fn placeholder(name: &str) -> Option<String> {
    let name = name.rsplit('.').next().unwrap_or_default();
    let is_name = name.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    is_name.then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::splitter::split_sql_statements;

    fn expanded(sql: &str, kind: DatabaseKind) -> Vec<(String, usize, bool)> {
        expand(split_sql_statements(sql, kind), kind)
            .into_iter()
            .map(|s| (s.sql, s.line, s.conditional))
            .collect()
    }

    fn texts(sql: &str) -> Vec<String> {
        let found = expanded(sql, DatabaseKind::PostgreSQL);
        found.into_iter().map(|s| s.0).collect()
    }

    #[test]
    fn finds_statements_between_control_words() {
        let sql = "DO $$\nDECLARE\n  n int := 0;\n  r record;\nBEGIN\n\
                   IF NOT EXISTS (SELECT 1 FROM pg_type WHERE typname = 't') THEN\n\
                   CREATE TYPE t AS ENUM ('a');\nELSE\nALTER TYPE t ADD VALUE 'b';\nEND IF;\n\
                   FOR r IN SELECT 1 LOOP UPDATE a SET x = 1 WHERE id = r.id; END LOOP;\n\
                   n := n + 1; SELECT count(*) INTO n FROM a; RAISE NOTICE 'DROP TABLE a';\n\
                   PERFORM setval('s', 1);\nEXCEPTION WHEN others THEN NULL;\nEND $$;";
        assert_eq!(
            expanded(sql, DatabaseKind::PostgreSQL),
            [
                ("CREATE TYPE t AS ENUM ('a')".to_string(), 7, true),
                ("ALTER TYPE t ADD VALUE 'b'".to_string(), 9, true),
                ("UPDATE a SET x = 1 WHERE id = r.id".to_string(), 11, true),
                ("SELECT setval('s', 1)".to_string(), 13, true),
            ]
        );
        assert_eq!(
            expanded("DO $$ BEGIN DROP TABLE a; END $$", DatabaseKind::PostgreSQL),
            [("DROP TABLE a".to_string(), 1, false)]
        );
        for sql in [
            "DO LANGUAGE plpgsql $x$ BEGIN DROP TABLE a; END $x$",
            "DO 'BEGIN DROP TABLE a; END'",
            "DO $$ <<b>> BEGIN DROP TABLE a; END b $$ LANGUAGE 'plpgsql'",
            "DO $$ << b >> DECLARE x INT; BEGIN DROP TABLE a; END $$",
            "DO $$ DECLARE BEGIN BEGIN DROP TABLE a; END; END $$",
        ] {
            assert_eq!(texts(sql), ["DROP TABLE a"], "{sql}");
        }
        let python = "DO $$ BEGIN; DROP TABLE a; $$ LANGUAGE plpython3u";
        assert_eq!(texts(python), [python]);
    }

    #[test]
    fn puts_dynamic_statements_together() {
        let run = |body: &str| texts(&format!("DO $$ BEGIN {body} END $$"));
        for (body, expected) in [
            ("EXECUTE 'DROP TABLE a';", "DROP TABLE a"),
            ("EXECUTE $q$DROP TABLE a$q$ USING 1;", "DROP TABLE a"),
            (
                "EXECUTE 'ALTER TABLE a DROP CONSTRAINT ' || quote_ident(r.conname);",
                "ALTER TABLE a DROP CONSTRAINT conname",
            ),
            (
                "EXECUTE 'DROP TABLE \"' || name::text || '\" CASCADE' INTO x;",
                "DROP TABLE \"name\" CASCADE",
            ),
            (
                "EXECUTE format('ALTER TABLE %I.%2$I SET DEFAULT %L', s, 'My t', f(1, ')'));",
                "ALTER TABLE s.\"My t\" SET DEFAULT ''",
            ),
            (
                "EXECUTE format('DROP TABLE %s -- 100%%', t);",
                "DROP TABLE t -- 100%",
            ),
            ("q := 'DROP TABLE a'; EXECUTE q;", "DROP TABLE a"),
            // Not understood
            (
                "EXECUTE 'DROP TABLE ' || f(x);",
                "EXECUTE 'DROP TABLE ' || f(x)",
            ),
            ("EXECUTE unknown;", "EXECUTE unknown"),
            (
                "q := 'DROP TABLE ' || f(x); EXECUTE q;",
                "EXECUTE 'DROP TABLE ' || f(x)",
            ),
        ] {
            let found = run(body);
            assert_eq!(found, [expected], "{body}");
        }
    }

    #[test]
    fn separates_statements_that_run_together() {
        let sql = "DO $a$ BEGIN\nEXECUTE format($$\nALTER TABLE %1$I DROP CONSTRAINT c;\n\
                   ALTER TABLE %1$I ADD CONSTRAINT c CHECK (x > 0); $$, i); END $a$";
        assert_eq!(
            texts(sql),
            [
                "ALTER TABLE i DROP CONSTRAINT c",
                "ALTER TABLE i ADD CONSTRAINT c CHECK (x > 0)"
            ]
        );
    }

    #[test]
    fn follows_calls_of_routines_in_the_file() {
        let create = "CREATE FUNCTION s.f(x text DEFAULT 'a') RETURNS void AS $$\n\
                      BEGIN\nDROP TABLE a;\nPERFORM f(); END $$ LANGUAGE plpgsql;";
        let found = expanded(
            &format!("{create} SELECT s.f('b'); SELECT f(); SELECT g(); SELECT 1;"),
            DatabaseKind::PostgreSQL,
        );
        assert_eq!(found[1], ("DROP TABLE a".to_string(), 3, false));
        assert_eq!(found.len(), 4);

        let sql = "CREATE PROCEDURE p()\nBEGIN\nDECLARE n INT DEFAULT 0;\n\
                   DECLARE EXIT HANDLER FOR SQLEXCEPTION BEGIN END;\n\
                   IF n = 0 THEN ALTER TABLE a ADD x INT; END IF;\nEND;\nCALL p();";
        let found = expanded(sql, DatabaseKind::MySQL);
        assert_eq!(found.len(), 2);
        assert_eq!(found[1], ("ALTER TABLE a ADD x INT".to_string(), 5, true));
    }

    #[test]
    fn comments_reach_into_blocks() {
        let sql = "-- altermath:ignore drop-table\nDO $$ BEGIN\nDROP TABLE a;\n\
                   -- altermath:ignore drop-index\nDROP INDEX i; END $$";
        let found = expand(
            split_sql_statements(sql, DatabaseKind::PostgreSQL),
            DatabaseKind::PostgreSQL,
        );
        let rules =
            |i: usize| -> Vec<&str> { found[i].ignores.iter().map(|i| i.rule.as_str()).collect() };
        assert_eq!(rules(0), ["drop-table"]);
        assert_eq!(rules(1), ["drop-table", "drop-index"]);
    }
}
