//! Lightweight word scanner for SQL the full parser does not understand.

/// A bare word or dotted name, with its byte range in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// Text without quoting, e.g. `public.Users` for `public."Users"`.
    pub text: String,
    pub start: usize,
    pub end: usize,
    /// How many parentheses are open around it.
    pub depth: usize,
}

/// What to do with text inside literals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Literals {
    /// Skip string literals and dollar-quoted bodies.
    Skip,
    /// Scan their content as if it were SQL.
    Include,
}

/// Returns the words of `sql`, leaving out comments and punctuation.
pub fn scan_words(sql: &str, literals: Literals) -> Vec<Word> {
    let bytes = sql.as_bytes();
    // The end of what starts at `from` and ends with `end`.
    let after = |from: usize, end: &str| {
        let rest = sql.get(from..).unwrap_or_default();
        rest.find(end).map_or(sql.len(), |at| from + at + end.len())
    };
    let mut words = Vec::with_capacity(sql.len() / 8);
    let mut current: Option<Word> = None;
    let mut depth = 0usize;
    let mut i = 0;

    while let Some(&byte) = bytes.get(i) {
        // Quoted identifiers are part of the word they appear in.
        let end = if byte == b'"' || byte == b'`' {
            after(i + 1, if byte == b'"' { "\"" } else { "`" })
        } else {
            i + word_length(&sql[i..])
        };
        if end > i {
            let text = if byte == b'"' || byte == b'`' {
                sql[i + 1..end].trim_end_matches(char::from(byte))
            } else {
                &sql[i..end]
            };
            match &mut current {
                Some(word) => {
                    word.text.push_str(text);
                    word.end = end;
                }
                None => {
                    current = Some(Word {
                        text: text.to_string(),
                        start: i,
                        end,
                        depth,
                    });
                }
            }
            i = end;
            continue;
        }

        words.extend(current.take());
        let next = bytes.get(i + 1);
        i = match byte {
            b'-' if next == Some(&b'-') => after(i, "\n"),
            b'/' if next == Some(&b'*') => after(i + 2, "*/"),
            b'\'' if literals == Literals::Skip => after(i + 1, "'"),
            b'$' if literals == Literals::Skip => dollar_quote_end(sql, i).unwrap_or(i + 1),
            b'(' => {
                depth += 1;
                i + 1
            }
            b')' => {
                depth = depth.saturating_sub(1);
                i + 1
            }
            _ => i + sql[i..].chars().next().map_or(1, char::len_utf8),
        };
    }
    words.extend(current);
    words
}

/// How many bytes at the start of `text` belong to a word without quotes.
fn word_length(text: &str) -> usize {
    let is_word = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'.';
    let ascii = text.bytes().take_while(is_word).count();
    if text.as_bytes().get(ascii).is_none_or(u8::is_ascii) {
        return ascii;
    }
    text.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
        .unwrap_or(text.len())
}

/// Upper-cased words of `sql`, for keyword matching.
pub fn upper_words(sql: &str, literals: Literals) -> Vec<String> {
    scan_words(sql, literals)
        .into_iter()
        .map(|w| w.text.to_uppercase())
        .collect()
}

/// The string literals of `sql` without their quotes. Those in dollar-quoted
/// bodies are left out.
pub fn literals(sql: &str) -> Vec<String> {
    let after = |from: usize, end: &str| {
        let rest = sql.get(from..).unwrap_or_default();
        rest.find(end).map_or(sql.len(), |at| from + at + end.len())
    };
    let mut literals = Vec::new();
    let mut i = 0;
    while let Some(at) = sql[i..].find(['-', '/', '"', '`', '$', '\'']) {
        i += at;
        let rest = &sql[i..];
        i = match rest.as_bytes()[0] {
            b'-' if rest.starts_with("--") => after(i, "\n"),
            b'/' if rest.starts_with("/*") => after(i + 2, "*/"),
            b'"' => after(i + 1, "\""),
            b'`' => after(i + 1, "`"),
            b'$' => dollar_quote_end(sql, i).unwrap_or(i + 1),
            b'\'' => {
                let mut text = String::new();
                let mut from = i + 1;
                loop {
                    let end = after(from, "'");
                    let closed = sql[from..end].ends_with('\'');
                    text.push_str(&sql[from..end - usize::from(closed)]);
                    from = end;
                    if !closed || !sql[end..].starts_with('\'') {
                        break;
                    }
                    text.push('\'');
                    from += 1;
                }
                literals.push(text);
                from
            }
            _ => i + 1,
        };
    }
    literals
}

/// Whether `phrase` occurs in `words` as consecutive words.
pub fn contains_phrase(words: &[String], phrase: &[&str]) -> bool {
    words.windows(phrase.len()).any(|w| w == phrase)
}

/// The name in `CREATE TABLE name`, and whether the statement has
/// `IF NOT EXISTS`. For statements that the full parser does not understand.
pub fn created_table(sql: &str) -> Option<(Word, bool)> {
    let words = scan_words(sql, Literals::Skip);
    let is = |i: usize, text: &str| {
        let word = words.get(i);
        word.is_some_and(|w| w.text.eq_ignore_ascii_case(text))
    };
    if !is(0, "CREATE") {
        return None;
    }
    // CREATE UNLOGGED TABLE, CREATE GLOBAL TEMPORARY TABLE
    let table = (1..4).find(|&i| is(i, "TABLE"))?;
    if is(table - 1, "FOREIGN") {
        return None;
    }
    let guarded = is(table + 1, "IF") && is(table + 2, "NOT") && is(table + 3, "EXISTS");
    let name = if guarded { table + 4 } else { table + 1 };
    Some((words.get(name)?.clone(), guarded))
}

/// Where the text quoted with `$tag$` that starts at `start` ends.
pub(crate) fn dollar_quote_end(sql: &str, start: usize) -> Option<usize> {
    let rest = &sql[start + 1..];
    let length = rest.find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
    if !rest[length..].starts_with('$') {
        return None;
    }
    let body = start + length + 2;
    let tag = &sql[start..body];
    let end = sql[body..].find(tag)?;
    Some(body + end + tag.len())
}

/// Whether `text` contains `ascii`, whatever the case. Much cheaper than a scan,
/// so it rules out most statements first.
pub fn mentions(text: &str, ascii: &str) -> bool {
    let (text, wanted) = (text.as_bytes(), ascii.as_bytes());
    let Some(first) = wanted.first() else {
        return true;
    };
    text.len() >= wanted.len()
        && (0..=text.len() - wanted.len()).any(|at| {
            text[at].eq_ignore_ascii_case(first)
                && text[at..at + wanted.len()].eq_ignore_ascii_case(wanted)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(sql: &str, literals: Literals) -> Vec<String> {
        scan_words(sql, literals)
            .into_iter()
            .map(|w| w.text)
            .collect()
    }

    #[test]
    fn joins_quoted_names_and_skips_comments() {
        assert_eq!(
            texts(
                "ALTER /* DROP */ TABLE public.\"My Table\" -- TRUNCATE\nADD x",
                Literals::Skip
            ),
            ["ALTER", "TABLE", "public.My Table", "ADD", "x"]
        );
    }

    #[test]
    fn literals_can_be_skipped_or_scanned() {
        let sql = "DO $body$ EXECUTE 'DROP TABLE x' $body$ LANGUAGE sql";
        assert_eq!(texts(sql, Literals::Skip), ["DO", "LANGUAGE", "sql"]);
        let all = upper_words(sql, Literals::Include);
        assert!(contains_phrase(&all, &["DROP", "TABLE"]));
    }

    #[test]
    fn finds_string_literals() {
        assert_eq!(
            literals("SELECT 'a', \"b'\", /* 'c' */ 'it''s' -- 'd'\n, $$ 'e' $$, $1, 'سلام'"),
            ["a", "it's", "سلام"]
        );
        assert_eq!(literals("SELECT 'open"), ["open"]);
        assert_eq!(literals("SELECT /* open"), [""; 0]);
    }

    #[test]
    fn counts_open_parentheses() {
        let words = scan_words("WITH a AS (SELECT f(')', x)) -- (\nDELETE", Literals::Skip);
        let depths: Vec<_> = words.iter().map(|w| (w.text.as_str(), w.depth)).collect();
        assert_eq!(
            depths,
            [
                ("WITH", 0),
                ("a", 0),
                ("AS", 0),
                ("SELECT", 1),
                ("f", 1),
                ("x", 2),
                ("DELETE", 0)
            ]
        );
    }

    #[test]
    fn finds_the_name_of_a_new_table() {
        for (sql, expected) in [
            ("CREATE TABLE s.\"B\" PARTITION OF a", Some(("s.B", false))),
            (
                "CREATE UNLOGGED TABLE IF NOT EXISTS b ()",
                Some(("b", true)),
            ),
            ("CREATE GLOBAL TEMPORARY TABLE b ()", Some(("b", false))),
            ("CREATE INDEX i ON b (x)", None),
            ("CREATE TABLE", None),
            ("ALTER TABLE b", None),
        ] {
            let found = created_table(sql);
            let found = found
                .as_ref()
                .map(|(w, guarded)| (w.text.as_str(), *guarded));
            assert_eq!(found, expected, "{sql}");
        }
    }

    #[test]
    fn text_that_does_not_end_is_read_to_the_end() {
        for sql in [
            "a \"b", "a 'b", "a $$ b", "a /* b", "a -- b", "a $1", "é \"", "a '",
        ] {
            assert!(scan_words(sql, Literals::Skip).len() <= 2, "{sql}");
            assert!(literals(sql).len() <= 1, "{sql}");
        }
    }

    #[test]
    fn spans_are_byte_offsets() {
        let sql = "سلام DROP";
        let word = &scan_words(sql, Literals::Skip)[1];
        assert_eq!(&sql[word.start..word.end], "DROP");
    }
}
