//! Judges statements the SQL parser does not support by their keywords.
//!
//! A statement is only treated as harmless when it is recognised. Everything
//! else is reported as `unparsed-statement`, never passed over in silence.

use altermath_core::{Finding, RiskCategory, RollbackDifficulty, Severity};
use altermath_parser::words::{contains_phrase, mentions, scan_words, upper_words, Literals};
use altermath_parser::{is_missing_sql, ParsedStatement};

use altermath_schema::model::ConstraintKind;

use crate::scope::{NewIndex, Scope};
use crate::session::setting;

/// Statements that remove data, wherever they appear in the text.
const DESTRUCTIVE: &[&[&str]] = &[
    &["DROP", "TABLE"],
    &["DROP", "COLUMN"],
    &["DROP", "SCHEMA"],
    &["DROP", "DATABASE"],
    &["DROP", "PARTITION"],
    &["DROP", "OWNED"],
    &["TRUNCATE"],
    &["DELETE", "FROM"],
];

/// First words of statements without risk for existing data or queries.
const HARMLESS: &[&str] = &[
    "ANALYZE",
    "BEGIN",
    "CHECKPOINT",
    "COMMENT",
    "COMMIT",
    "COPY",
    "END",
    "GRANT",
    "INSERT",
    "LISTEN",
    "MERGE",
    "NOTIFY",
    "PRAGMA",
    "REPLACE",
    "RESET",
    "REVOKE",
    "SECURITY",
    "SHOW",
    "START",
    "UNLOCK",
    "USE",
    "VACUUM",
];

/// Words of procedure bodies that change a schema or existing rows.
const CHANGES: &[&str] = &[
    "ALTER", "CALL", "CREATE", "DELETE", "DROP", "EXECUTE", "PREPARE", "RENAME", "TRUNCATE",
    "UPDATE",
];

/// Objects whose creation does not affect existing ones.
const CREATABLE: &[&str] = &[
    "AGGREGATE",
    "CAST",
    "COLLATION",
    "CONVERSION",
    "DATABASE",
    "DOMAIN",
    "EVENT",
    "EXTENSION",
    "FOREIGN",
    "FUNCTION",
    "LANGUAGE",
    "MATERIALIZED",
    "OPERATOR",
    "POLICY",
    "PROCEDURE",
    "PUBLICATION",
    "ROLE",
    "RULE",
    "SCHEMA",
    "SEQUENCE",
    "SERVER",
    "STATISTICS",
    "SUBSCRIPTION",
    "TABLE",
    "TABLESPACE",
    "TEXT",
    "TRIGGER",
    "TYPE",
    "USER",
    "VIEW",
    "VIRTUAL",
];

pub(crate) fn analyze(scope: &Scope, parsed: &ParsedStatement) -> Vec<Finding> {
    if is_missing_sql(&parsed.sql) {
        return vec![missing_sql(scope, parsed)];
    }
    let text = Text::of(&parsed.sql);
    if let Some(findings) = recognize(scope, &text, parsed) {
        return findings;
    }

    // A statement with a syntax tree but no rule, such as a query, is fine
    // unless it hides something destructive.
    let known = parsed.statement.is_some();
    let words = upper_words(
        &parsed.sql,
        if known {
            Literals::Skip
        } else {
            Literals::Include
        },
    );
    // With a new unique key, IGNORE deletes the rows that are duplicates.
    let destructive = DESTRUCTIVE
        .iter()
        .chain([["ALTER", "IGNORE"].as_slice()].iter())
        .any(|p| contains_phrase(&words, p));
    // In a block, EXECUTE runs a text and not a prepared statement.
    let block = parsed.block.is_some() && !scope.mysql();
    let dynamic = text.is(0, "EXECUTE") && (block || text.is(1, "IMMEDIATE"));
    if known && !destructive && !dynamic {
        return Vec::new();
    }
    vec![unparsed(scope, parsed, &words, destructive)]
}

pub(crate) fn has_word(sql: &str, word: &str) -> bool {
    upper_words(sql, Literals::Skip).iter().any(|w| w == word)
}

/// Reports a step that Django runs as Python code.
fn missing_sql(scope: &Scope, parsed: &ParsedStatement) -> Finding {
    let description = "It runs Python code, such as RunPython, and what that changes is not in \
                       the file.";
    let recommendation = "Read the code. Change rows in batches, in a migration of its own with \
                          atomic = False.";
    let mut finding = unparsed(scope, parsed, &[], false);
    finding.title = "A step of this migration has no SQL".into();
    finding.description = description.into();
    finding.technical_explanation = if scope.postgres() && scope.file.in_transaction {
        "Django prints this comment in place of the step. It runs in the same transaction, so \
         locks of earlier statements are held until the code is done."
    } else {
        "Django prints this comment in place of the step."
    }
    .into();
    finding.recommendation = recommendation.into();
    finding
}

/// Reports a statement that needs to be read by a person.
fn unparsed(
    scope: &Scope,
    parsed: &ParsedStatement,
    words: &[String],
    destructive: bool,
) -> Finding {
    let start = words.iter().take(3).cloned().collect::<Vec<_>>().join(" ");

    scope
        .finding(
            "unparsed-statement",
            if destructive {
                Severity::High
            } else {
                Severity::Medium
            },
            RiskCategory::Information,
            "sql-commands.html",
        )
        .title(format!("Could not analyze: {start}"))
        .description(if destructive {
            "The statement contains commands that remove data, but its effect could not be \
             determined."
        } else {
            "The statement was not understood, so its risk is unknown."
        })
        .technical_explanation(
            parsed
                .parse_error
                .clone()
                .unwrap_or_else(|| "Not supported by the SQL parser.".into()),
        )
        .operational_impact("Unknown")
        .production_impact("Unknown")
        .estimated_lock("Unknown")
        .estimated_runtime("Unknown")
        .rollback_difficulty(RollbackDifficulty::Manual)
        .recommendation(
            "Review the statement by hand and check that the selected dialect is right.",
        )
        .confidence(0.3)
        .probability(0.5)
        .build()
}

/// Upper-cased keywords next to the original spelling.
pub(crate) struct Text {
    pub upper: Vec<String>,
    pub names: Vec<String>,
    /// How many parentheses are open around each word.
    depths: Vec<usize>,
    /// Where each word ends in the source.
    ends: Vec<usize>,
}

impl Text {
    pub fn of(sql: &str) -> Self {
        let words = scan_words(sql, Literals::Skip);
        Self {
            upper: words.iter().map(|w| w.text.to_uppercase()).collect(),
            ends: words.iter().map(|w| w.end).collect(),
            depths: words.iter().map(|w| w.depth).collect(),
            names: words.into_iter().map(|w| w.text).collect(),
        }
    }

    /// Byte offset where a word ends, or 0 if there is none.
    pub fn end(&self, at: usize) -> usize {
        self.ends.get(at).copied().unwrap_or(0)
    }

    pub fn is(&self, at: usize, word: &str) -> bool {
        self.upper.get(at).is_some_and(|w| w == word)
    }

    pub fn starts(&self, at: usize, phrase: &[&str]) -> bool {
        phrase.iter().enumerate().all(|(i, w)| self.is(at + i, w))
    }

    pub fn has(&self, word: &str) -> bool {
        self.upper.iter().any(|w| w == word)
    }

    /// Whether a `WHERE` belongs to the statement and not to a query in it.
    pub fn has_condition(&self) -> bool {
        let mut words = self.upper.iter().zip(&self.depths);
        words.any(|(w, depth)| w == "WHERE" && Some(depth) == self.depths.first())
    }

    pub fn position(&self, word: &str) -> Option<usize> {
        self.upper.iter().position(|w| w == word)
    }

    pub fn name(&self, at: usize) -> &str {
        self.names.get(at).map_or("unknown", String::as_str)
    }

    /// Position after optional words such as `IF EXISTS`.
    pub fn skip(&self, mut at: usize, optional: &[&[&str]]) -> usize {
        for phrase in optional {
            if self.starts(at, phrase) {
                at += phrase.len();
            }
        }
        at
    }
}

/// Findings for a recognised statement, or `None` if it is unknown.
fn recognize(scope: &Scope, text: &Text, parsed: &ParsedStatement) -> Option<Vec<Finding>> {
    match text.upper.first()?.as_str() {
        "ALTER" => alter(scope, text, parsed),
        "CREATE" => create(scope, text),
        "DROP" => drop_statement(scope, text),
        "TRUNCATE" => {
            let at = text.skip(1, &[&["TABLE"], &["ONLY"]]);
            Some(scope.truncate(text.name(at)).into_iter().collect())
        }
        "RENAME" if text.is(1, "TABLE") => {
            // RENAME TABLE a TO b, c TO d
            Some(
                (2..text.names.len())
                    .filter(|&i| text.is(i, "TO"))
                    .filter_map(|i| {
                        scope.rename_object("TABLE", text.name(i - 1), text.name(i + 1))
                    })
                    .collect(),
            )
        }
        "WITH" => Some(with(scope, &parsed.sql)),
        "SELECT" | "VALUES" if !is_destructive(&parsed.sql, Literals::Include) => Some(Vec::new()),
        "DELETE" if text.is(1, "FROM") && !text.has_condition() => {
            let at = text.skip(2, &[&["ONLY"]]);
            Some(vec![scope.delete_all(text.name(at))])
        }
        "UPDATE" if !text.has_condition() => {
            let at = text.skip(1, &[&["ONLY"]]);
            Some(vec![scope.update_all(text.name(at))])
        }
        "DELETE" | "UPDATE" => Some(Vec::new()),
        "REINDEX" => Some(if text.has("CONCURRENTLY") {
            scope
                .concurrently_in_transaction("REINDEX")
                .into_iter()
                .collect()
        } else {
            vec![scope.maintenance("REINDEX", "REINDEX ... CONCURRENTLY", Severity::High)]
        }),
        "LOCK" => Some(vec![scope.maintenance(
            "LOCK TABLE",
            "Rely on the locks the statements take themselves.",
            Severity::Medium,
        )]),
        "SET" => Some(checks_turned_off(scope, &parsed.sql).into_iter().collect()),
        "OPTIMIZE" if scope.mysql() => {
            let at = text.skip(1, &[&["NO_WRITE_TO_BINLOG"], &["LOCAL"], &["TABLE"]]);
            Some(vec![scope.rebuild(text.name(at), "OPTIMIZE TABLE")])
        }
        // With REPLACE it deletes rows that have the same key.
        "LOAD" if !text.has("REPLACE") => Some(Vec::new()),
        "REFRESH" => Some(if text.has("CONCURRENTLY") {
            Vec::new()
        } else {
            vec![scope.maintenance(
                "REFRESH MATERIALIZED VIEW",
                "REFRESH MATERIALIZED VIEW CONCURRENTLY, which needs a unique index",
                Severity::Medium,
            )]
        }),
        "VACUUM" if text.has("FULL") => {
            let at = text.position("FULL").map_or(1, |i| i + 1);
            Some(vec![scope.rewrite(
                text.name(at),
                "VACUUM FULL",
                "Plain VACUUM, or pg_repack to shrink the table online.",
            )])
        }
        "CLUSTER" => Some(vec![scope.rewrite(
            text.name(1),
            "CLUSTER",
            "pg_repack orders the table without a long lock.",
        )]),
        "CALL" => call(scope, text, parsed),
        "EXECUTE" if text.is(1, "IMMEDIATE") => None,
        word if HARMLESS.contains(&word) => Some(Vec::new()),
        _ => None,
    }
}

fn is_destructive(sql: &str, literals: Literals) -> bool {
    let words = upper_words(sql, literals);
    DESTRUCTIVE.iter().any(|p| contains_phrase(&words, p))
}

/// `WITH`, which is as risky as the statements it is made of.
fn with(scope: &Scope, sql: &str) -> Vec<Finding> {
    let mut findings = Vec::new();
    for part in parts_of_with(sql) {
        let text = Text::of(part);
        let deletes = text.is(0, "DELETE");
        if !deletes && !text.is(0, "UPDATE") {
            continue;
        }
        let table = text.skip(1, &[&["FROM"], &["ONLY"]]);
        let table = text.name(table);
        // A join also limits the rows.
        let limited = text.has_condition() || text.has("JOIN");
        if !limited && !scope.file.is_new(table) {
            findings.push(if deletes {
                scope.delete_all(table)
            } else {
                scope.update_all(table)
            });
        }
    }
    findings
}

/// The statements in `WITH a AS (DELETE ...) UPDATE ...`.
pub(crate) fn parts_of_with(sql: &str) -> Vec<&str> {
    let words = scan_words(sql, Literals::Skip);
    let is = |i: usize, options: &[&str]| {
        let word = words.get(i);
        word.is_some_and(|w| options.iter().any(|o| w.text.eq_ignore_ascii_case(o)))
    };
    let mut parts = Vec::new();
    for at in 1..words.len() {
        let depth = words[at].depth;
        let starts = is(
            at,
            &["DELETE", "INSERT", "MERGE", "SELECT", "UPDATE", "VALUES"],
        ) && (depth == 0 || (depth == 1 && is(at - 1, &["AS", "MATERIALIZED"])));
        if !starts {
            continue;
        }
        let inside = words[at..].iter().take_while(|w| w.depth >= depth);
        let end = inside.last().map_or(sql.len(), |w| w.end);
        parts.push(&sql[words[at].start..end]);
        // The main statement comes last.
        if depth == 0 {
            break;
        }
    }
    parts
}

/// `SET` that turns foreign keys off.
fn checks_turned_off(scope: &Scope, sql: &str) -> Option<Finding> {
    if !scope.file.outline.changes_after(scope.file.position) {
        return None;
    }
    if scope.mysql() {
        let value = setting(sql, "foreign_key_checks")?;
        ["0", "OFF", "FALSE"]
            .contains(&value.as_str())
            .then(|| scope.checks_off("FOREIGN_KEY_CHECKS = 0", true, None))
    } else if scope.postgres() {
        let value = setting(sql, "session_replication_role")?;
        (value == "REPLICA")
            .then(|| scope.checks_off("session_replication_role = replica", true, None))
    } else {
        None
    }
}

/// PostgreSQL 18: `ALTER TABLE a ADD [CONSTRAINT c] NOT NULL x`, as table, name
/// and column.
pub(crate) fn not_null_constraint(
    parsed: &ParsedStatement,
) -> Option<(String, Option<String>, String)> {
    if !mentions(&parsed.sql, "NOT") {
        return None;
    }
    let text = Text::of(&parsed.sql);
    if !text.starts(0, &["ALTER", "TABLE"]) {
        return None;
    }
    let table = text.skip(2, &[&["IF", "EXISTS"], &["ONLY"]]);
    if !text.is(table + 1, "ADD") {
        return None;
    }
    let named = text.is(table + 2, "CONSTRAINT");
    let at = if named { table + 4 } else { table + 2 };
    text.starts(at, &["NOT", "NULL"]).then(|| {
        (
            text.name(table).to_string(),
            named.then(|| text.name(table + 3).to_string()),
            text.name(at + 2).to_string(),
        )
    })
}

/// `ALTER TABLE a VALIDATE CONSTRAINT c`, as table and name.
pub(crate) fn validated_constraint(parsed: &ParsedStatement) -> Option<(String, String)> {
    if !mentions(&parsed.sql, "VALIDATE") {
        return None;
    }
    let text = Text::of(&parsed.sql);
    let at = text.position("VALIDATE").filter(|&at| at > 2)?;
    (text.starts(0, &["ALTER", "TABLE"]) && text.is(at + 1, "CONSTRAINT"))
        .then(|| (text.name(at - 1).to_string(), text.name(at + 2).to_string()))
}

/// `CALL`, which is as risky as the body of the procedure.
fn call(scope: &Scope, text: &Text, parsed: &ParsedStatement) -> Option<Vec<Finding>> {
    let name = text.name(1);
    if scope.file.called.contains(name) {
        return Some(Vec::new());
    }
    let body = scope.file.outline.procedure(name);
    let words = body.map_or_else(Vec::new, |sql| upper_words(sql, Literals::Include));
    // The first word is the CREATE of the procedure itself.
    let changes = words.iter().skip(1).any(|w| CHANGES.contains(&w.as_str()));
    if body.is_some() && !changes {
        return Some(Vec::new());
    }
    let destructive = DESTRUCTIVE.iter().any(|p| contains_phrase(&words, p));
    let mut finding = unparsed(scope, parsed, &text.upper, destructive);
    finding.title = format!("Could not analyze: CALL {name}");
    finding.description = if destructive {
        format!(
            "`{name}` contains commands that remove data, but its effect could not be determined."
        )
    } else {
        format!("The effect of `{name}` could not be determined.")
    };
    finding.technical_explanation = if body.is_some() {
        "The commands in the body of a procedure are not analyzed.".into()
    } else {
        "The procedure is not created in this file.".into()
    };
    Some(vec![finding])
}

fn create(scope: &Scope, text: &Text) -> Option<Vec<Finding>> {
    if text.upper.iter().take(3).any(|w| w == "INDEX") {
        let index = text.position("INDEX")?;
        let on = text.position("ON")?;
        if text.is(1, "FULLTEXT") || text.is(1, "SPATIAL") {
            let table = text.name(on + 1);
            return Some(if scope.file.is_new(table) {
                Vec::new()
            } else {
                vec![scope.fulltext_index(table)]
            });
        }
        let concurrent = text.is(index + 1, "CONCURRENTLY");
        let start = if concurrent { index + 2 } else { index + 1 };
        let name = text.skip(start, &[&["IF", "NOT", "EXISTS"]]);
        let table = text.skip(on + 1, &[&["ONLY"]]);
        return Some(scope.create_index(&NewIndex {
            name: if name < on {
                text.name(name).to_string()
            } else {
                "unnamed_index".to_string()
            },
            table: text.name(table).to_string(),
            unique: text.is(1, "UNIQUE"),
            concurrent,
            if_not_exists: name > start,
            no_duplicates: false,
        }));
    }
    text.upper
        .iter()
        .skip(1)
        .take(6)
        .any(|w| CREATABLE.contains(&w.as_str()))
        .then(Vec::new)
}

fn drop_statement(scope: &Scope, text: &Text) -> Option<Vec<Finding>> {
    let (kind, at) = match text.upper.get(1)?.as_str() {
        "MATERIALIZED" => ("MATERIALIZED VIEW", 3),
        "EVENT" if text.is(2, "TRIGGER") => ("EVENT TRIGGER", 3),
        "FOREIGN" if text.is(2, "TABLE") => ("FOREIGN TABLE", 3),
        "OWNED" => ("OWNED", 3),
        // Only visible to the current session.
        "TEMPORARY" => return Some(Vec::new()),
        kind => (kind, 2),
    };
    let concurrent = text.is(at, "CONCURRENTLY");
    let at = text.skip(at, &[&["CONCURRENTLY"]]);
    let if_exists = text.starts(at, &["IF", "EXISTS"]);
    let name = text.name(if if_exists { at + 2 } else { at });
    let cascade = text.has("CASCADE");
    if scope.file.is_new(name) {
        return Some(Vec::new());
    }
    let table = text.position("ON").map(|on| text.name(on + 1));
    if !cascade && scope.is_replaced(kind, name, table) {
        return Some(Vec::new());
    }

    let mut findings = match kind {
        "TABLE" => scope.drop_table(name),
        "SCHEMA" | "DATABASE" => vec![scope.drop_schema(kind, name)],
        "OWNED" => vec![scope.drop_schema("OWNED BY", name)],
        "INDEX" => scope.drop_index(name, concurrent, if_exists),
        "VIEW" | "MATERIALIZED VIEW" => vec![scope.drop_view(kind, name, cascade)],
        "PREPARE" => return None,
        _ => vec![scope.drop_object(kind, name, cascade)],
    };
    if !if_exists && kind != "OWNED" {
        findings.extend(scope.missing_if_exists(kind, name));
    }
    Some(findings)
}

fn alter(scope: &Scope, text: &Text, parsed: &ParsedStatement) -> Option<Vec<Finding>> {
    let kind = text.upper.get(1)?.as_str();
    match kind {
        "TABLE" => alter_table(scope, text, parsed),
        "TYPE" => Some(alter_type(scope, text)),
        "MATERIALIZED" | "VIEW" | "SEQUENCE" | "SCHEMA" | "FUNCTION" | "PROCEDURE" => {
            let at = if kind == "MATERIALIZED" { 3 } else { 2 };
            let at = text.skip(at, &[&["IF", "EXISTS"]]);
            let renamed = contains_phrase(&text.upper, &["RENAME", "TO"])
                || contains_phrase(&text.upper, &["SET", "SCHEMA"]);
            Some(if renamed {
                let new = text.names.last().map_or("unknown", String::as_str);
                scope
                    .rename_object(kind, text.name(at), new)
                    .into_iter()
                    .collect()
            } else {
                Vec::new()
            })
        }
        "DATABASE" | "DEFAULT" | "EXTENSION" | "GROUP" | "INDEX" | "PUBLICATION" | "ROLE"
        | "STATISTICS" | "TRIGGER" | "USER" => Some(Vec::new()),
        _ => None,
    }
}

fn alter_type(scope: &Scope, text: &Text) -> Vec<Finding> {
    let name = text.name(2);
    // Another type takes its place.
    let replaced = scope.file.outline.type_returns(name, scope.file.position);
    if scope.file.is_new(name) || (text.starts(3, &["RENAME", "TO"]) && replaced) {
        return Vec::new();
    }
    if contains_phrase(&text.upper, &["ADD", "VALUE"]) {
        return vec![scope
            .finding(
                "enum-value-added",
                Severity::Low,
                RiskCategory::Compatibility,
                "sql-altertype.html",
            )
            .affected_objects(vec![format!("type:{name}")])
            .title(format!("ALTER TYPE {name} ADD VALUE"))
            .description("The new enum value cannot be removed again.")
            .technical_explanation(
                "PostgreSQL has no command to drop an enum value. The new value also cannot be \
                 used in the transaction that adds it, and before version 12 the command fails \
                 inside a transaction.",
            )
            .operational_impact("Short lock on the type.")
            .production_impact("Older application versions may not know the value.")
            .estimated_lock("Brief")
            .estimated_runtime("Milliseconds")
            .rollback_difficulty(RollbackDifficulty::Manual)
            .safer_alternative("Deploy code that accepts the value before any row uses it.")
            .recommendation("Keep the statement in its own migration.")
            .probability(0.3)
            .build()];
    }
    let compatible = contains_phrase(&text.upper, &["ADD", "ATTRIBUTE"])
        || contains_phrase(&text.upper, &["OWNER", "TO"]);
    if compatible {
        return Vec::new();
    }
    vec![scope
        .finding(
            "alter-type",
            Severity::High,
            RiskCategory::Breaking,
            "sql-altertype.html",
        )
        .affected_objects(vec![format!("type:{name}")])
        .title(format!("ALTER TYPE {name}"))
        .description("Values or names that existing code relies on change.")
        .technical_explanation(
            "Renaming or removing parts of a type affects every column, function and query that \
             uses it.",
        )
        .operational_impact("Tables that use the type may be rewritten or locked.")
        .production_impact("Queries with the old names fail.")
        .estimated_lock(scope.brief_lock())
        .estimated_runtime("Depends on the tables that use the type")
        .rollback_difficulty(RollbackDifficulty::Manual)
        .safer_alternative("Create a new type and move the columns over step by step.")
        .recommendation("Coordinate the change with the application deployment.")
        .confidence(0.8)
        .build()]
}

/// `ALTER TABLE` with a single action the parser does not know.
fn alter_table(scope: &Scope, text: &Text, parsed: &ParsedStatement) -> Option<Vec<Finding>> {
    let at = text.skip(2, &[&["IF", "EXISTS"], &["ONLY"]]);
    let table = text.name(at);
    let action = at + 1;
    if scope.file.is_new(table) {
        return Some(Vec::new());
    }

    let is = |phrase: &[&str]| text.starts(action, phrase);
    let findings = match text.upper.get(action)?.as_str() {
        // There are no rows to check.
        "ATTACH" if is_empty(scope, text.name(action + 2)) => Vec::new(),
        "ATTACH" => vec![scope.partition_change(table, "ATTACH")],
        "DETACH" if text.has("CONCURRENTLY") || text.has("FINALIZE") => Vec::new(),
        "DETACH" => vec![scope.partition_change(table, "DETACH")],
        "DROP" | "TRUNCATE" if text.is(action + 1, "PARTITION") => {
            vec![scope.drop_partition(table)]
        }
        // MySQL: DROP FOREIGN KEY fk, DROP CHECK c, DROP INDEX i
        "DROP" if is(&["DROP", "FOREIGN", "KEY"]) => {
            let kind = Some(ConstraintKind::ForeignKey);
            let dropped = scope.drop_constraint(table, text.name(action + 3), kind);
            dropped.into_iter().collect()
        }
        "DROP" if is(&["DROP", "CHECK"]) => {
            let kind = Some(ConstraintKind::Check);
            let dropped = scope.drop_constraint(table, text.name(action + 2), kind);
            dropped.into_iter().collect()
        }
        "DROP" if is(&["DROP", "INDEX"]) || is(&["DROP", "KEY"]) => {
            scope.drop_index(text.name(action + 2), false, false)
        }
        "SET" if is(&["SET", "SCHEMA"]) => scope
            .rename_object("TABLE", table, &format!("schema {}", text.name(action + 2)))
            .into_iter()
            .collect(),
        "SET" => match text.upper.get(action + 1)?.as_str() {
            what @ ("TABLESPACE" | "LOGGED" | "UNLOGGED" | "ACCESS") => vec![scope.rewrite(
                table,
                &format!("SET {what}"),
                "Create a new table with the setting and copy the data in batches.",
            )],
            // Storage parameters: SET (fillfactor = 70)
            _ if follows_with_parenthesis(&parsed.sql, action) => Vec::new(),
            "STATISTICS" | "WITHOUT" => Vec::new(),
            _ => return None,
        },
        _ if scope.mysql() && mysql_action(scope, text, table, action).is_some() => {
            mysql_action(scope, text, table, action)?
        }
        "ADD" => match not_null_constraint(parsed) {
            Some(_) if parsed.not_valid => Vec::new(),
            Some((_, _, column)) => vec![scope.set_not_null(table, &column)],
            None if contains_phrase(&text.upper, &["USING", "INDEX"]) => {
                key_from_index(scope, text, table)
            }
            None if text.has("EXCLUDE") => {
                vec![scope.unique_constraint(table, "EXCLUDE constraint")]
            }
            None => return None,
        },
        // When the constraint is checked does not matter for existing rows.
        "ALTER" if is(&["ALTER", "CONSTRAINT"]) => {
            let enforced = text.position("ENFORCED");
            if enforced.is_some_and(|at| !text.is(at - 1, "NOT")) {
                return None;
            }
            Vec::new()
        }
        "ALTER" => {
            let column = text.skip(action + 1, &[&["COLUMN"]]);
            let change = column + 1;
            if text.starts(change, &["SET", "EXPRESSION"]) {
                vec![scope.rewrite(
                    table,
                    "SET EXPRESSION",
                    "Add a new generated column and switch to it.",
                )]
            } else if ["STATISTICS", "STORAGE", "COMPRESSION"]
                .iter()
                .any(|w| text.starts(change, &["SET", w]))
                || text.starts(change, &["RESTART"])
            {
                Vec::new()
            } else {
                return None;
            }
        }
        "VALIDATE" | "OWNER" | "RESET" | "REPLICA" | "CLUSTER" | "INHERIT" | "COMMENT"
        | "AUTO_INCREMENT" | "ENABLE" | "DISABLE" | "NO" => Vec::new(),
        "RENAME" if text.is(action + 1, "INDEX") || text.is(action + 1, "KEY") => Vec::new(),
        _ => return None,
    };
    Some(findings)
}

/// `ADD PRIMARY KEY USING INDEX i`, which also makes the columns NOT NULL.
fn key_from_index(scope: &Scope, text: &Text, table: &str) -> Vec<Finding> {
    let index = text.position("INDEX").map_or("", |at| text.name(at + 1));
    let known = |name: &str| name.strip_prefix("public.").unwrap_or(name).to_string();
    let columns = scope.known.tables.get(&known(table)).map(|t| &t.columns);
    let (Some(columns), Some(index), true) = (
        columns,
        scope.known.indexes.get(&known(index)),
        text.has("PRIMARY"),
    ) else {
        return Vec::new();
    };
    let names = index.columns.iter().map(|name| name.trim_matches('"'));
    names
        .filter(|name| {
            let key = (table.to_string(), name.to_string());
            columns.get(*name).is_some_and(|c| c.nullable) && !scope.file.proven.contains(&key)
        })
        .map(|name| scope.set_not_null(table, name))
        .collect()
}

/// Whether the file creates the table and copies no rows to it.
fn is_empty(scope: &Scope, table: &str) -> bool {
    scope.file.is_new(table) && !scope.file.outline.is_filled(table, scope.file.position)
}

/// Actions of `ALTER TABLE` that only MySQL and MariaDB have.
fn mysql_action(scope: &Scope, text: &Text, table: &str, action: usize) -> Option<Vec<Finding>> {
    const COPY: &str = "Use gh-ost or pt-online-schema-change to copy the table online.";
    let is = |phrase: &[&str]| text.starts(action, phrase);
    let word = text.upper.get(action)?.as_str();
    Some(match word {
        "ENGINE" if text.is(action + 1, "INNODB") => vec![scope.rebuild(table, "ENGINE=InnoDB")],
        "FORCE" | "ROW_FORMAT" => vec![scope.rebuild(table, word)],
        "OPTIMIZE" => vec![scope.rebuild(table, "OPTIMIZE PARTITION")],
        "ENGINE" | "CONVERT" => vec![scope.rewrite(table, word, COPY)],
        "PARTITION" => vec![scope.rewrite(table, "PARTITION BY", COPY)],
        "REMOVE" => vec![scope.rewrite(table, "REMOVE PARTITIONING", COPY)],
        "REORGANIZE" | "REBUILD" | "COALESCE" => vec![scope.partition_rebuild(table, word)],
        // The rows of a table without ranges are spread anew.
        "ADD" if is(&["ADD", "PARTITION", "PARTITIONS"]) => {
            vec![scope.partition_rebuild(table, "ADD")]
        }
        "ADD" if is(&["ADD", "PARTITION"]) => Vec::new(),
        "EXCHANGE" => vec![scope.partition_change(table, "EXCHANGE")],
        // Indexes on expressions
        "ADD" if is(&["ADD", "INDEX"]) || is(&["ADD", "KEY"]) => Vec::new(),
        "ADD" if is(&["ADD", "UNIQUE"]) && !text.has("IGNORE") => {
            vec![scope.unique_constraint(table, "UNIQUE constraint")]
        }
        // ALTER INDEX i INVISIBLE, and defaults for new columns or statements
        "ALTER" if is(&["ALTER", "INDEX"]) => Vec::new(),
        "ALGORITHM" | "ANALYZE" | "CHARACTER" | "CHARSET" | "CHECK" | "COLLATE" | "DEFAULT"
        | "LOCK" => Vec::new(),
        _ => return None,
    })
}

/// Whether the word at `index` is directly followed by `(`.
fn follows_with_parenthesis(sql: &str, index: usize) -> bool {
    scan_words(sql, Literals::Skip)
        .get(index)
        .is_some_and(|w| sql[w.end..].trim_start().starts_with('('))
}
