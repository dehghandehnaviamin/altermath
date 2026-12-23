//! Applies comments such as `-- altermath:ignore drop-column`.

use std::collections::HashSet;

use altermath_core::{find_rule, Finding, RiskCategory, RollbackDifficulty, RulesConfig, Severity};
use altermath_parser::{Ignore, MigrationInput};

/// A comment as file, line and rule.
type Key<'a> = (&'a str, usize, &'a str);

/// Removes ignored findings and returns how many there were. Comments without an
/// effect are reported, since they hide a typo or have become outdated.
pub(crate) fn apply(
    input: &MigrationInput,
    findings: &mut Vec<Finding>,
    config: &RulesConfig,
) -> usize {
    let own = input.statements.iter().any(|s| !s.ignores.is_empty());
    if !own && input.ignores.is_empty() {
        return 0;
    }
    let before = findings.len();
    let mut used: HashSet<Key> = HashSet::new();
    findings.retain(|finding| {
        // A schema diff has no line, and so no comment.
        let (Some(file), Some(_)) = (finding.file.as_deref(), finding.line) else {
            return true;
        };
        let own = input
            .statements
            .get(finding.migration_step)
            .filter(|s| s.file.as_deref() == Some(file))
            .into_iter()
            .flat_map(|s| &s.ignores);
        let whole = input
            .ignores
            .iter()
            .filter(|i| !i.dangling && i.file == file)
            .map(|i| &i.ignore);
        let mut ignored = false;
        for ignore in own.chain(whole).filter(|i| i.rule == finding.rule_id) {
            // The file is borrowed from the finding, which is about to go.
            if let Some(file) = file_of(input, finding.migration_step) {
                used.insert((file, ignore.line, &ignore.rule));
            }
            ignored = true;
        }
        !ignored
    });
    let ignored = before - findings.len();

    let mut seen: HashSet<Key> = HashSet::new();
    let statements = input.statements.iter().flat_map(|s| {
        let file = s.file.as_deref().unwrap_or_default();
        s.ignores.iter().map(move |i| (file, i, s.sql.as_str()))
    });
    let files = input
        .ignores
        .iter()
        .map(|i| (i.file.as_str(), &i.ignore, ""));
    let mut unused = Vec::new();
    for (file, ignore, sql) in statements.chain(files) {
        let key = (file, ignore.line, ignore.rule.as_str());
        let off = config.ignore_rules.contains(&ignore.rule);
        if !off && !used.contains(&key) && seen.insert(key) {
            unused.push(unused_ignore(input, file, ignore, sql));
        }
    }
    findings.extend(unused);
    ignored
}

fn file_of(input: &MigrationInput, step: usize) -> Option<&str> {
    input.statements.get(step)?.file.as_deref()
}

fn unused_ignore(input: &MigrationInput, file: &str, ignore: &Ignore, sql: &str) -> Finding {
    let rule = &ignore.rule;
    let known = find_rule(rule).is_some();
    let (title, description) = if rule.is_empty() {
        (
            "altermath:ignore without a rule".to_string(),
            "The comment does not say which rule to ignore, so it ignores none.".to_string(),
        )
    } else if known {
        (
            format!("Nothing to ignore for {rule}"),
            format!("`{rule}` does not report anything where the comment is."),
        )
    } else {
        (
            format!("Unknown rule {rule} in a comment"),
            format!("There is no rule `{rule}`, so the comment ignores nothing."),
        )
    };
    let step = input
        .statements
        .iter()
        .position(|s| s.file.as_deref() == Some(file) && s.line >= Some(ignore.line));
    let mut finding = Finding::builder()
        .rule_id("unused-ignore")
        .severity(Severity::Low)
        .category(RiskCategory::Information)
        .database(input.database)
        .sql_statement(sql)
        .migration_step(step.unwrap_or(input.statements.len().saturating_sub(1)))
        .title(title)
        .description(description)
        .technical_explanation(
            "A comment is for the statement it is in, for the next one, or for the one before it on \
             the same line. `altermath:ignore-file` is for the whole file.",
        )
        .operational_impact("None on the database.")
        .production_impact("None on the application.")
        .estimated_lock("None")
        .estimated_runtime("None")
        .rollback_difficulty(RollbackDifficulty::Automatic)
        .safer_alternative("-- altermath:ignore drop-column -- the reason")
        .recommendation(if known {
            "Remove the comment, or move it to the statement it is meant for."
        } else {
            "Name a rule as it is shown with a finding."
        })
        .documentation_url("https://altermath.bitcave.cloud/#ignore")
        .confidence(1.0)
        .probability(1.0)
        .build();
    finding.file = Some(file.to_string());
    finding.line = Some(ignore.line);
    finding
}
