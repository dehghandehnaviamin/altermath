//! Text helpers shared by the output crates.

/// Shortens `s` to at most `max_chars` characters, appending `...` when cut.
///
/// Counts characters rather than bytes, so it never splits a UTF-8 sequence.
pub fn truncate(s: &str, max_chars: usize) -> String {
    match s.char_indices().nth(max_chars) {
        Some((end, _)) => format!("{}...", &s[..end]),
        None => s.to_string(),
    }
}

/// Puts `text` on one line and shortens it to `max_chars` characters.
pub fn one_line(text: &str, max_chars: usize) -> String {
    truncate(
        &text.split_whitespace().collect::<Vec<_>>().join(" "),
        max_chars,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_short_text() {
        assert_eq!(truncate("abc", 3), "abc");
        assert_eq!(truncate("سلام", 4), "سلام");
    }

    #[test]
    fn cuts_on_character_boundaries() {
        assert_eq!(truncate("abcd", 3), "abc...");
        assert_eq!(truncate("سلام دنیا", 4), "سلام...");
    }
}
