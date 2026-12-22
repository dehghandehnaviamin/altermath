//! Identifiers of every rule that can produce a finding.
//!
//! These are the names users put in `ignore_rules` and `severity_overrides`.

/// All known rule identifiers.
pub const RULE_IDS: &[&str] = &[
    "drop-table",
    "drop-index",
    "drop-column",
    "drop-without-if-exists",
    "truncate-table",
    "delete-without-where",
    "update-without-where",
    "alter-column-type",
    "add-not-null-column",
    "rename-column",
    "create-index-not-concurrent",
    "create-unique-index",
    "rollback-concern",
    "diff-table-added",
    "diff-table-removed",
    "diff-column-added",
    "diff-column-removed",
    "diff-column-type-changed",
    "diff-column-nullable-changed",
    "diff-index-added",
    "diff-index-removed",
];
