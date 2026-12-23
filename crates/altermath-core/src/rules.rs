//! Catalogue of every rule that can produce a finding.

/// A rule as shown to users.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleInfo {
    /// Stable identifier used in `ignore_rules`, `severity_overrides`, the
    /// JSON output and SARIF.
    pub id: &'static str,
    pub summary: &'static str,
}

const fn rule(id: &'static str, summary: &'static str) -> RuleInfo {
    RuleInfo { id, summary }
}

/// All rules, grouped by what they look at.
pub const RULES: &[RuleInfo] = &[
    rule("drop-table", "A table and its data are removed"),
    rule("drop-schema", "A whole schema or database is removed"),
    rule("drop-partition", "A partition and its data are removed"),
    rule("drop-column", "A column and its data are removed"),
    rule("drop-view", "A view that queries may depend on is removed"),
    rule("drop-index", "An index is removed"),
    rule(
        "drop-constraint",
        "A constraint that protects data is removed",
    ),
    rule(
        "drop-object",
        "A function, type, sequence or similar object is removed",
    ),
    rule(
        "drop-without-if-exists",
        "DROP fails when the object is already gone",
    ),
    rule("truncate-table", "All rows of a table are removed"),
    rule(
        "delete-without-where",
        "DELETE affects every row of a table",
    ),
    rule(
        "update-without-where",
        "UPDATE affects every row of a table",
    ),
    rule(
        "table-rebuild",
        "A table is replaced by a new copy of itself",
    ),
    rule("rename-table", "A table or other named object is renamed"),
    rule("rename-column", "A column is renamed"),
    rule("alter-column-type", "A column definition is changed"),
    rule("alter-type", "A user-defined type is changed incompatibly"),
    rule("enum-value-added", "A value is added to an enum type"),
    rule(
        "add-not-null-column",
        "A required column is added without a default",
    ),
    rule(
        "drop-default",
        "A new required column loses its default again",
    ),
    rule("set-not-null", "An existing column becomes required"),
    rule(
        "add-foreign-key",
        "A foreign key is validated while writes are blocked",
    ),
    rule(
        "add-check-constraint",
        "A check constraint is validated while the table is locked",
    ),
    rule(
        "add-unique-constraint",
        "A unique or primary key constraint builds its index under a lock",
    ),
    rule(
        "create-index-not-concurrent",
        "An index build blocks writes",
    ),
    rule(
        "create-unique-index",
        "A unique index fails on duplicate rows",
    ),
    rule(
        "concurrently-in-transaction",
        "CONCURRENTLY is used inside a transaction",
    ),
    rule(
        "invalid-index-kept",
        "IF NOT EXISTS accepts the broken index of a failed build",
    ),
    rule(
        "timeout-cancels-build",
        "A timeout can cancel a concurrent index build",
    ),
    rule(
        "foreign-key-without-index",
        "The columns of a foreign key have no index",
    ),
    rule("json-column", "A json column cannot be compared"),
    rule("table-rewrite", "The whole table is written again"),
    rule(
        "backfill-under-lock",
        "Rows are changed while the transaction still locks a table",
    ),
    rule(
        "validate-under-lock",
        "A constraint is validated while the transaction still locks the table",
    ),
    rule(
        "many-tables-locked",
        "One transaction locks three or more tables",
    ),
    rule(
        "missing-lock-timeout",
        "A statement can wait for a lock without a limit",
    ),
    rule(
        "blocking-maintenance",
        "A maintenance command blocks queries",
    ),
    rule(
        "partition-change",
        "Attaching, detaching or reorganizing a partition locks",
    ),
    rule(
        "integrity-checks-off",
        "Foreign keys or triggers are turned off",
    ),
    rule(
        "row-security-off",
        "Row level security is turned off for a table",
    ),
    rule(
        "row-security-without-policy",
        "Row level security hides every row until there is a policy",
    ),
    rule(
        "enum-value-in-transaction",
        "A new enum value is used before it is committed",
    ),
    rule(
        "implicit-commit",
        "A schema change ends the open transaction on MySQL",
    ),
    rule(
        "unsupported-by-dialect",
        "The statement fails on the selected database",
    ),
    rule(
        "unparsed-statement",
        "The statement could not be analyzed and needs a manual review",
    ),
    rule(
        "unused-ignore",
        "A comment that ignores a rule has no effect",
    ),
    rule("diff-table-added", "Schema diff: table added"),
    rule("diff-table-removed", "Schema diff: table removed"),
    rule("diff-column-added", "Schema diff: column added"),
    rule("diff-column-removed", "Schema diff: column removed"),
    rule(
        "diff-column-type-changed",
        "Schema diff: column type changed",
    ),
    rule(
        "diff-column-nullable-changed",
        "Schema diff: column nullability changed",
    ),
    rule(
        "diff-column-default-changed",
        "Schema diff: column default changed",
    ),
    rule("diff-index-added", "Schema diff: index added"),
    rule("diff-index-removed", "Schema diff: index removed"),
    rule(
        "diff-index-changed",
        "Schema diff: index definition changed",
    ),
    rule("diff-constraint-added", "Schema diff: constraint added"),
    rule("diff-constraint-removed", "Schema diff: constraint removed"),
    rule("diff-view-added", "Schema diff: view added"),
    rule("diff-view-removed", "Schema diff: view removed"),
    rule("diff-view-changed", "Schema diff: view definition changed"),
];

/// Looks up a rule by its identifier.
pub fn find_rule(id: &str) -> Option<&'static RuleInfo> {
    RULES.iter().find(|rule| rule.id == id)
}
