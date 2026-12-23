//! Lightweight word scanner for SQL the full parser does not understand.

/// A bare word or dotted name, with its byte range in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// Text without quoting, e.g. `public.Users` for `public."Users"`.
    pub text: String,
    pub start: usize,
    pub end: usize,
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
    let chars: Vec<(usize, char)> = sql.char_indices().collect();
    let offset = |i: usize| chars.get(i).map_or(sql.len(), |c| c.0);
    let at = |i: usize| chars.get(i).map(|c| c.1);

    let mut words = Vec::new();
    let mut current: Option<Word> = None;
    let mut i = 0;

    while let Some(c) = at(i) {
        let next = at(i + 1);

        // Quoted identifiers are part of the word they appear in.
        if c == '"' || c == '`' {
            let end = (i + 1..chars.len())
                .find(|&j| at(j) == Some(c))
                .unwrap_or(chars.len());
            let word = current.get_or_insert_with(|| Word {
                text: String::new(),
                start: offset(i),
                end: offset(i),
            });
            word.text.push_str(&sql[offset(i + 1)..offset(end)]);
            word.end = offset(end + 1);
            i = end + 1;
            continue;
        }

        if c.is_alphanumeric() || c == '_' || c == '.' {
            let word = current.get_or_insert_with(|| Word {
                text: String::new(),
                start: offset(i),
                end: offset(i),
            });
            word.text.push(c);
            word.end = offset(i + 1);
            i += 1;
            continue;
        }

        words.extend(current.take());

        if c == '-' && next == Some('-') {
            while at(i).is_some_and(|c| c != '\n') {
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            i += 2;
            while i < chars.len() && !(at(i) == Some('*') && at(i + 1) == Some('/')) {
                i += 1;
            }
            i += 2;
        } else if c == '\'' && literals == Literals::Skip {
            i += 1;
            while at(i).is_some_and(|c| c != '\'') {
                i += 1;
            }
            i += 1;
        } else if c == '$' && literals == Literals::Skip {
            i = dollar_quote_end(&chars, i).unwrap_or(i + 1);
        } else {
            i += 1;
        }
    }
    words.extend(current);
    words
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
    let chars: Vec<(usize, char)> = sql.char_indices().collect();
    let at = |i: usize| chars.get(i).map(|c| c.1);
    let find = |from: usize, quote: char| {
        (from..chars.len())
            .find(|&j| at(j) == Some(quote))
            .unwrap_or(chars.len())
    };
    let mut literals = Vec::new();
    let mut i = 0;
    while let Some(c) = at(i) {
        match c {
            '-' if at(i + 1) == Some('-') => i = find(i, '\n'),
            '/' if at(i + 1) == Some('*') => {
                i += 2;
                while i < chars.len() && !(at(i) == Some('*') && at(i + 1) == Some('/')) {
                    i += 1;
                }
                i += 1;
            }
            '"' | '`' => i = find(i + 1, c),
            '$' => i = dollar_quote_end(&chars, i).unwrap_or(i + 1) - 1,
            '\'' => {
                let mut text = String::new();
                i += 1;
                while let Some(c) = at(i) {
                    if c == '\'' {
                        if at(i + 1) != Some('\'') {
                            break;
                        }
                        i += 1;
                    }
                    text.push(c);
                    i += 1;
                }
                literals.push(text);
            }
            _ => {}
        }
        i += 1;
    }
    literals
}

/// Whether `phrase` occurs in `words` as consecutive words.
pub fn contains_phrase(words: &[String], phrase: &[&str]) -> bool {
    words.windows(phrase.len()).any(|w| w == phrase)
}

fn dollar_quote_end(chars: &[(usize, char)], start: usize) -> Option<usize> {
    let tag_len = chars[start + 1..].iter().position(|c| c.1 == '$')?;
    let tag = &chars[start..start + tag_len + 2];
    if !tag[1..tag.len() - 1]
        .iter()
        .all(|c| c.1.is_alphanumeric() || c.1 == '_')
    {
        return None;
    }
    let same = |a: &[(usize, char)]| a.iter().zip(tag).all(|(x, y)| x.1 == y.1);
    let body = start + tag.len();
    (body..chars.len().saturating_sub(tag.len() - 1))
        .find(|&i| same(&chars[i..i + tag.len()]))
        .map(|i| i + tag.len())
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
    fn spans_are_byte_offsets() {
        let sql = "سلام DROP";
        let word = &scan_words(sql, Literals::Skip)[1];
        assert_eq!(&sql[word.start..word.end], "DROP");
    }
}
