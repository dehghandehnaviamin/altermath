//! MySQL's `ALGORITHM` and `LOCK` clauses, which decide how a table is changed.

use altermath_core::{Finding, Severity};
use altermath_parser::ParsedStatement;

use crate::fallback::Text;
use crate::scope::Scope;

/// Rules about the time a statement blocks a table.
const BLOCKING: &[&str] = &[
    "add-check-constraint",
    "add-foreign-key",
    "add-unique-constraint",
    "alter-column-type",
    "create-index-not-concurrent",
    "partition-change",
    "table-rewrite",
];

/// Adjusts the findings to what the statement asks for. With `LOCK=NONE` it
/// fails at once instead of blocking the table, and with `ALGORITHM=COPY` it
/// blocks writes although it might not have to.
pub(crate) fn apply(
    scope: &Scope,
    parsed: &ParsedStatement,
    mut findings: Vec<Finding>,
) -> Vec<Finding> {
    if !scope.mysql() {
        return findings;
    }
    let text = Text::of(&parsed.sql);
    let table = match text.upper.first().map(String::as_str) {
        Some("ALTER") if text.is(1, "TABLE") => text.skip(2, &[&["IF", "EXISTS"]]),
        Some("CREATE" | "DROP") if text.has("INDEX") => {
            text.position("ON").map_or(usize::MAX, |on| on + 1)
        }
        _ => return findings,
    };
    let value = |name: &str| {
        let at = text.upper.iter().rposition(|w| w == name)?;
        text.upper.get(at + 1).map(String::as_str)
    };
    let (algorithm, lock) = (value("ALGORITHM"), value("LOCK"));

    if lock == Some("NONE") || matches!(algorithm, Some("INSTANT" | "NOCOPY")) {
        findings.retain(|f| !BLOCKING.contains(&f.rule_id.as_str()));
        return findings;
    }
    let table = text.name(table);
    if scope.file.is_new(table) {
        return findings;
    }
    let blocks = findings
        .iter()
        .any(|f| BLOCKING.contains(&f.rule_id.as_str()) && f.severity == Severity::High);
    match (algorithm, lock) {
        (_, Some(lock @ ("SHARED" | "EXCLUSIVE"))) if !blocks => {
            findings.push(scope.maintenance(
                &format!("LOCK={lock} on {table}"),
                "LOCK=NONE, which fails if the change cannot be made without blocking.",
                Severity::High,
            ));
        }
        (Some("COPY"), _) if !blocks => findings.push(scope.rewrite(
            table,
            "ALGORITHM=COPY",
            "Leave the clause out, or use ALGORITHM=INPLACE, LOCK=NONE to be sure.",
        )),
        // These build in place, but not while others write.
        (Some("INPLACE"), None | Some("DEFAULT")) => findings.retain(|f| {
            !BLOCKING.contains(&f.rule_id.as_str())
                || ["create-index-not-concurrent", "partition-change"].contains(&f.rule_id.as_str())
        }),
        _ => {}
    }
    findings
}
