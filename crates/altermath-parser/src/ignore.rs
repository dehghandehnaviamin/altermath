//! Comments that tell Altermath to leave out findings:
//!
//! ```sql
//! -- altermath:ignore drop-column -- nothing has read it since May
//! ALTER TABLE users DROP COLUMN email;
//! ```

use altermath_core::find_rule;

const PREFIX: &str = "altermath:";

/// A rule that a comment turns off.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Ignore {
    /// As written. Empty if the comment names no rule.
    pub rule: String,
    /// 1-based line of the comment.
    pub line: usize,
}

/// How far a comment reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    Statement,
    File,
}

/// Reads a comment, including its markers. `None` if it is not for Altermath.
pub(crate) fn read(comment: &str, line: usize) -> Option<(Reach, Vec<Ignore>)> {
    // Most comments end here.
    if !comment.contains(PREFIX) {
        return None;
    }
    let text = comment
        .trim_start_matches(|c: char| c.is_whitespace() || "-#/*!".contains(c))
        .strip_prefix(PREFIX)?;
    let line = line + comment[..comment.find(PREFIX)?].matches('\n').count();
    let text = text.lines().next().unwrap_or_default();
    let text = text.trim_end().trim_end_matches("*/");
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    let (command, rest) = text.split_at(end);
    let reach = match command {
        "ignore" => Reach::Statement,
        "ignore-file" => Reach::File,
        // Reported as a rule that does not exist, not passed over.
        _ => {
            let rule = format!("{PREFIX}{command}");
            return Some((Reach::Statement, vec![Ignore { rule, line }]));
        }
    };

    let names = rest.split(" -- ").next().unwrap_or_default();
    let mut ignores = Vec::new();
    let mut listed = true;
    for word in names.split_whitespace() {
        // After the names, a reason can follow without a separator.
        if !listed && !word.starts_with(',') && !is_rule(word) {
            break;
        }
        listed = word.ends_with(',');
        let words = word.split(',').filter(|word| !word.is_empty());
        ignores.extend(words.map(|rule| Ignore {
            rule: rule.to_string(),
            line,
        }));
    }
    if ignores.is_empty() {
        ignores.push(Ignore {
            rule: String::new(),
            line,
        });
    }
    Some((reach, ignores))
}

fn is_rule(word: &str) -> bool {
    word.split(',')
        .any(|word| !word.is_empty() && find_rule(word).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(comment: &str) -> Vec<String> {
        let (_, ignores) = read(comment, 1).unwrap();
        ignores.into_iter().map(|ignore| ignore.rule).collect()
    }

    #[test]
    fn reads_names_and_leaves_out_the_reason() {
        for comment in [
            "-- altermath:ignore drop-column, rename-table -- unused since May",
            "--altermath:ignore drop-column,rename-table",
            "# altermath:ignore drop-column rename-table",
            "/* altermath:ignore drop-column , rename-table because it is unused */",
            "/*\n * altermath:ignore drop-column, rename-table\n */",
        ] {
            assert_eq!(rules(comment), ["drop-column", "rename-table"], "{comment}");
        }
        assert_eq!(rules("-- altermath:ignore"), [""]);
        assert_eq!(rules("-- altermath:ignore -- all of it"), [""]);
        assert_eq!(rules("-- altermath:ignore no-rule"), ["no-rule"]);
        assert_eq!(
            rules("-- altermath:ignore drop-column, typo"),
            ["drop-column", "typo"]
        );
        assert_eq!(rules("-- altermath:disable x"), ["altermath:disable"]);
    }

    #[test]
    fn tells_how_far_it_reaches() {
        let reach = |comment| read(comment, 1).map(|(reach, _)| reach);
        assert_eq!(
            reach("-- altermath:ignore drop-table"),
            Some(Reach::Statement)
        );
        assert_eq!(
            reach("-- altermath:ignore-file drop-table"),
            Some(Reach::File)
        );
        assert_eq!(reach("-- see altermath:ignore"), None);
        assert_eq!(reach("-- a comment"), None);
        let (_, ignores) = read("/*\n\naltermath:ignore drop-table */", 4).unwrap();
        assert_eq!(ignores[0].line, 6);
    }
}
