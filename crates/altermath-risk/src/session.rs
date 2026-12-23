//! Rules about what earlier statements of a file leave behind for later ones:
//! settings, locks and open transactions.

use altermath_core::{Finding, RiskCategory, RollbackDifficulty, Severity};
use altermath_parser::words::{contains_phrase, literals, mentions, scan_words, Literals};
use altermath_parser::ParsedStatement;
use sqlparser::ast::{BinaryOperator, Expr, Statement, Value};

use crate::fallback::{parts_of_with, validated_constraint, Text};
use crate::rules::always_true;
use crate::scope::{without_public, Scope};

/// From how many tables on one transaction is reported for its locks.
const MANY_TABLES: usize = 3;

#[derive(Debug, Default)]
pub(crate) struct Session {
    /// `lock_timeout` or `statement_timeout`; on MySQL `lock_wait_timeout`.
    lock_timeout: Timeout,
    statement_timeout: Timeout,
    timeout_reported: bool,
    transaction: Transaction,
}

/// The limit in milliseconds, for the session and for the current transaction.
#[derive(Debug, Default)]
struct Timeout {
    session: Option<u64>,
    local: Option<Option<u64>>,
}

impl Timeout {
    fn set(&mut self, text: &Text, limit: Option<u64>) {
        if text.is(1, "LOCAL") {
            self.local = Some(limit);
        } else {
            self.session = limit;
            self.local = None;
        }
    }

    fn limit(&self) -> Option<u64> {
        self.local.unwrap_or(self.session)
    }

    fn is_on(&self) -> bool {
        self.limit().is_some()
    }
}

/// What the current transaction has done so far.
#[derive(Debug, Default)]
struct Transaction {
    start: usize,
    /// Tables in use that stay locked until the transaction ends.
    locked: Vec<String>,
    /// Values added to enum types, with the type.
    enum_values: Vec<(String, String)>,
    work_reported: Option<Severity>,
    tables_reported: bool,
    commit_reported: bool,
}

/// Whether a statement opens (`true`) or ends (`false`) a transaction.
pub(crate) fn transaction_change(upper: &[String]) -> Option<bool> {
    match upper.first()?.as_str() {
        "BEGIN" => Some(true),
        "START" if contains_phrase(upper, &["START", "TRANSACTION"]) => Some(true),
        "COMMIT" | "END" => Some(false),
        // ROLLBACK TO SAVEPOINT stays in the transaction.
        "ROLLBACK" if !upper.iter().any(|w| w == "TO") => Some(false),
        _ => None,
    }
}

/// The value a `SET` statement, or PostgreSQL's `set_config`, gives a setting.
pub(crate) fn setting(sql: &str, name: &str) -> Option<String> {
    if !mentions(sql, name) {
        return None;
    }
    let words = scan_words(sql, Literals::Include);
    // Without the schema or scope, as in pg_catalog.set_config or @@session.name.
    let is = |i: usize, text: &str| {
        let word = words.get(i).and_then(|w| w.text.rsplit('.').next());
        word.is_some_and(|word| word.eq_ignore_ascii_case(text))
    };
    let sets = is(0, "SET") || (is(0, "SELECT") && is(1, "set_config"));
    if !sets {
        return None;
    }
    // SET @old = @@name, name = 0 mentions the name twice.
    let at = (0..words.len()).rev().find(|&i| is(i, name))?;
    let value = if is(at + 1, "TO") { at + 2 } else { at + 1 };
    words.get(value).map(|w| w.text.to_uppercase())
}

/// The milliseconds of a timeout such as `5s`. Zero means that there is none.
fn limit(value: &str) -> Option<u64> {
    let digits = value.find(|c: char| !c.is_ascii_digit() && c != '.');
    let (number, unit) = value.split_at(digits.unwrap_or(value.len()));
    let number: f64 = number.parse().ok()?;
    let unit = match unit {
        "S" => 1_000.0,
        "MIN" => 60_000.0,
        "H" => 3_600_000.0,
        "D" => 86_400_000.0,
        _ => 1.0,
    };
    // Less than a millisecond is still a limit.
    (number > 0.0).then_some((number * unit).max(1.0) as u64)
}

impl Session {
    /// Forgets the transaction, since `position` ends it or starts another.
    pub fn end_transaction(&mut self, position: usize) {
        self.transaction = Transaction {
            start: position,
            ..Transaction::default()
        };
        self.lock_timeout.local = None;
        self.statement_timeout.local = None;
    }

    /// Judges a statement by what came before it, then takes note of it.
    pub fn check(&mut self, scope: &Scope, parsed: &ParsedStatement) -> Vec<Finding> {
        let text = Text::of(&parsed.sql);
        self.read_settings(scope, &text, &parsed.sql);
        if transaction_change(&text.upper).is_some() {
            self.end_transaction(scope.file.position);
            return Vec::new();
        }

        let mut findings = Vec::new();
        let locks = locked_tables(scope, &text, parsed);
        if locks.is_some() {
            findings.extend(self.missing_timeout(scope, &text));
        }
        if !scope.file.in_transaction {
            findings.extend(self.cancelled_build(scope, &text));
            return findings;
        }
        if scope.mysql() {
            findings.extend(self.implicit_commit(scope, &text));
        }
        if scope.postgres() {
            findings.extend(self.enum_value(scope, &text, &parsed.sql));
            findings.extend(self.work_under_lock(scope, &text, parsed));
            findings.extend(self.validation_under_lock(scope, parsed));
            for table in locks.into_iter().flatten() {
                if !self.transaction.locked.contains(&table) {
                    self.transaction.locked.push(table);
                }
            }
            findings.extend(self.many_tables(scope));
        }
        findings
    }

    fn read_settings(&mut self, scope: &Scope, text: &Text, sql: &str) {
        if text.is(0, "RESET") || text.is(0, "DISCARD") {
            for (name, timeout) in [
                ("LOCK_TIMEOUT", &mut self.lock_timeout),
                ("STATEMENT_TIMEOUT", &mut self.statement_timeout),
            ] {
                if text.is(1, name) || text.is(1, "ALL") {
                    timeout.set(text, None);
                }
            }
            return;
        }
        if !text.is(0, "SET") && !text.is(0, "SELECT") {
            return;
        }
        let lock_timeout = if scope.mysql() {
            "lock_wait_timeout"
        } else {
            "lock_timeout"
        };
        if let Some(value) = setting(sql, lock_timeout) {
            self.lock_timeout.set(text, limit(&value));
        }
        // It also ends the time a statement waits for a lock.
        if scope.postgres() {
            if let Some(value) = setting(sql, "statement_timeout") {
                self.statement_timeout.set(text, limit(&value));
            }
        }
    }

    /// Reported once per file, for the first statement that can queue.
    fn missing_timeout(&mut self, scope: &Scope, text: &Text) -> Option<Finding> {
        if !scope.config.require_lock_timeout
            || scope.sqlite()
            || self.timeout_reported
            || self.lock_timeout.is_on()
            || self.statement_timeout.is_on()
            // MariaDB: ALTER TABLE a WAIT 5 ADD ...
            || (scope.mysql() && (text.has("NOWAIT") || text.has("WAIT")))
        {
            return None;
        }
        self.timeout_reported = true;
        let setting = if scope.mysql() {
            "lock_wait_timeout"
        } else {
            "lock_timeout"
        };
        Some(
            scope
                .finding(
                    "missing-lock-timeout",
                    Severity::Low,
                    RiskCategory::Locking,
                    "runtime-config-client.html#GUC-LOCK-TIMEOUT",
                )
                .title(format!("No {setting} is set"))
                .description(
                    "If a long query is using the table, the statement waits for it, and every \
                     later query waits behind the statement.",
                )
                .technical_explanation(if scope.mysql() {
                    "Even a change that takes a millisecond needs the metadata lock for that \
                     moment. While it waits, new queries queue behind it. The default \
                     lock_wait_timeout is a year on MySQL and a day on MariaDB."
                } else {
                    "Even a change that takes a millisecond needs the table for itself for that \
                     moment. While it waits, new queries queue behind it. By default PostgreSQL \
                     waits without a limit."
                })
                .operational_impact("One forgotten session or slow report can block the table.")
                .production_impact("The application stops until the long query is over.")
                .estimated_lock(scope.brief_lock())
                .estimated_runtime("As long as the longest running query on the table")
                .rollback_difficulty(RollbackDifficulty::Automatic)
                .safer_alternative(if scope.mysql() {
                    "SET SESSION lock_wait_timeout = 5;"
                } else {
                    "SET lock_timeout = '5s';"
                })
                .recommendation(
                    "Set a timeout of a few seconds at the top of the file. If your migration tool \
                     sets one, use require_lock_timeout = false.",
                )
                .confidence(0.7)
                .probability(0.2)
                .build(),
        )
    }

    /// MySQL cannot roll back a schema change.
    fn implicit_commit(&mut self, scope: &Scope, text: &Text) -> Option<Finding> {
        let changes_schema = ["ALTER", "CREATE", "DROP", "RENAME", "TRUNCATE"]
            .iter()
            .any(|w| text.is(0, w))
            && !text.is(1, "TEMPORARY");
        let outline = &scope.file.outline;
        if !changes_schema
            || self.transaction.commit_reported
            || !outline.shares_transaction(self.transaction.start, scope.file.position)
        {
            return None;
        }
        self.transaction.commit_reported = true;
        let database = if scope.database.as_str() == "mariadb" {
            "MariaDB"
        } else {
            "MySQL"
        };
        let docs = if database == "MySQL" {
            "https://dev.mysql.com/doc/refman/8.4/en/implicit-commit.html"
        } else {
            "https://mariadb.com/kb/en/sql-statements-that-cause-an-implicit-commit/"
        };
        Some(
            scope
                .finding(
                    "implicit-commit",
                    Severity::Medium,
                    RiskCategory::Rollback,
                    "",
                )
                .documentation_url(docs)
                .title(format!("{} ends the transaction", text.upper[0]))
                .description(format!(
                    "{database} commits everything before this statement. If a later one fails, \
                     the migration is left half done."
                ))
                .technical_explanation(
                    "Statements that change the schema commit the open transaction before and \
                     after they run. ROLLBACK then undoes nothing of it.",
                )
                .operational_impact("A failed migration has to be repaired by hand.")
                .production_impact("The schema can end up between two versions.")
                .estimated_lock("None beyond the statement itself")
                .estimated_runtime("Not affected")
                .rollback_difficulty(RollbackDifficulty::Manual)
                .safer_alternative("Put each schema change in a migration of its own.")
                .recommendation(
                    "Do not rely on BEGIN and COMMIT, and write each statement so that it can run \
                     again.",
                )
                .confidence(0.95)
                .probability(0.3)
                .build(),
        )
    }

    /// A new enum value that is used before it is committed.
    fn enum_value(&mut self, scope: &Scope, text: &Text, sql: &str) -> Option<Finding> {
        let values = literals(sql);
        if text.is(0, "ALTER") && text.is(1, "TYPE") {
            let name = text.name(2);
            if contains_phrase(&text.upper, &["ADD", "VALUE"]) && !scope.file.is_new(name) {
                let added = values.first().cloned();
                let added = added.map(|value| (value, name.to_string()));
                self.transaction.enum_values.extend(added);
            }
            return None;
        }
        // These only store the text.
        let stored = text.is(0, "COMMENT")
            || (text.is(0, "CREATE") && (text.has("FUNCTION") || text.has("PROCEDURE")));
        if stored {
            return None;
        }
        let used = |(value, _): &(String, String)| values.contains(value);
        let at = self.transaction.enum_values.iter().position(used)?;
        let (value, name) = self.transaction.enum_values.remove(at);
        Some(
            scope
                .finding(
                    "enum-value-in-transaction",
                    Severity::High,
                    RiskCategory::Compatibility,
                    "sql-altertype.html",
                )
                .affected_objects(vec![format!("type:{name}")])
                .title(format!("New value '{value}' of {name} is used too early"))
                .description(format!(
                    "PostgreSQL rejects the statement: '{value}' was added to `{name}` in the \
                     same transaction."
                ))
                .technical_explanation(
                    "A new enum value can only be used once the transaction that adds it is \
                     committed. The error is \"unsafe use of new value\".",
                )
                .operational_impact("The migration aborts and rolls back.")
                .production_impact("The deployment fails.")
                .estimated_lock("None, the statement fails")
                .estimated_runtime("None, the statement fails")
                .rollback_difficulty(RollbackDifficulty::Automatic)
                .safer_alternative("Commit after ALTER TYPE, or move it to an earlier migration.")
                .recommendation("Add the value in a migration of its own.")
                .confidence(0.85)
                .probability(0.95)
                .build(),
        )
    }

    /// Slow changes of rows while tables are locked by earlier statements.
    fn work_under_lock(
        &mut self,
        scope: &Scope,
        text: &Text,
        parsed: &ParsedStatement,
    ) -> Option<Finding> {
        let table = self.transaction.locked.first()?.clone();
        let (command, severity) = work(scope, text, parsed)?;
        let known = self.transaction.work_reported;
        if known.is_some_and(|known| known.weight() >= severity.weight()) {
            return None;
        }
        self.transaction.work_reported = Some(severity);
        let tables = self.transaction.locked.join("`, `");
        Some(
            scope
                .finding(
                    "backfill-under-lock",
                    severity,
                    RiskCategory::Downtime,
                    "explicit-locking.html",
                )
                .affected_objects(vec![format!("table:{table}")])
                .title(format!("{command} while {table} is locked"))
                .description(format!(
                    "`{tables}` stays locked until the transaction ends, so other queries wait \
                     until all rows are changed."
                ))
                .technical_explanation(
                    "A lock is held until COMMIT, not until the end of the statement that took \
                     it. The short lock of the schema change lasts as long as the slow statement \
                     after it.",
                )
                .operational_impact("Queries on the locked table queue up.")
                .production_impact("The table is out of use for the whole backfill.")
                .estimated_lock("Locks of earlier statements, held until COMMIT")
                .estimated_runtime("Proportional to the number of rows")
                .rollback_difficulty(RollbackDifficulty::Automatic)
                .safer_alternative(
                    "1. Commit the schema change\n\
                     2. Change the rows in batches, each in its own transaction",
                )
                .recommendation("Move the change of rows to a separate migration.")
                .confidence(0.9)
                .probability(0.7)
                .build(),
        )
    }

    /// `VALIDATE CONSTRAINT` in the transaction that adds the constraint.
    fn validation_under_lock(&self, scope: &Scope, parsed: &ParsedStatement) -> Option<Finding> {
        let (table, constraint) = validated_constraint(parsed)?;
        let mut locked = self.transaction.locked.iter();
        locked.find(|locked| without_public(locked) == without_public(&table))?;
        Some(
            scope
                .finding(
                    "validate-under-lock",
                    Severity::High,
                    RiskCategory::Locking,
                    "sql-altertable.html#SQL-ALTERTABLE-DESC-VALIDATE-CONSTRAINT",
                )
                .affected_objects(vec![format!("table:{table}")])
                .title(format!("VALIDATE {constraint} while {table} is locked"))
                .description(format!(
                    "An earlier statement of the transaction locks `{table}` until every row is \
                     checked."
                ))
                .technical_explanation(
                    "VALIDATE CONSTRAINT itself lets reads and writes continue. The lock that ADD \
                     CONSTRAINT takes is held until COMMIT, so NOT VALID gains nothing here.",
                )
                .operational_impact("Queries queue up for the whole check.")
                .production_impact("As with a constraint that is added without NOT VALID.")
                .estimated_lock("Locks of earlier statements, held until COMMIT")
                .estimated_runtime("Proportional to table size")
                .rollback_difficulty(RollbackDifficulty::Automatic)
                .safer_alternative(
                    "1. ADD CONSTRAINT ... NOT VALID, then COMMIT\n\
                     2. VALIDATE CONSTRAINT in a transaction of its own",
                )
                .recommendation("Move VALIDATE CONSTRAINT to the next migration.")
                .confidence(0.95)
                .probability(0.9)
                .build(),
        )
    }

    /// `CREATE INDEX CONCURRENTLY` or `REINDEX` with a timeout that this file sets.
    fn cancelled_build(&self, scope: &Scope, text: &Text) -> Option<Finding> {
        const HOUR: u64 = 3_600_000;
        let builds = text.is(0, "REINDEX") || (text.is(0, "CREATE") && text.has("INDEX"));
        if !scope.postgres() || !builds {
            return None;
        }
        let at = text.position("CONCURRENTLY")? + 1;
        let index = text.name(text.skip(at, &[&["IF", "NOT", "EXISTS"]]));
        let table = text.position("ON").map_or("", |on| text.name(on + 1));
        if scope.file.is_probably_new(table) {
            return None;
        }
        if self.statement_timeout.limit().is_some_and(|ms| ms < HOUR) {
            return Some(scope.timeout_cancels_build("statement_timeout", Severity::Medium, index));
        }
        // What a failed build leaves is cleared away before the next one.
        let cleared = scope.file.dropped_indexes.contains(index);
        let waits = self.lock_timeout.limit().is_some_and(|ms| ms < HOUR);
        (waits && !cleared)
            .then(|| scope.timeout_cancels_build("lock_timeout", Severity::Low, index))
    }

    fn many_tables(&mut self, scope: &Scope) -> Option<Finding> {
        let locked = &self.transaction.locked;
        if self.transaction.tables_reported || locked.len() < MANY_TABLES {
            return None;
        }
        self.transaction.tables_reported = true;
        Some(
            scope
                .finding(
                    "many-tables-locked",
                    Severity::Medium,
                    RiskCategory::Locking,
                    "explicit-locking.html#LOCKING-DEADLOCKS",
                )
                .affected_objects(locked.iter().map(|t| format!("table:{t}")).collect())
                .title(format!("One transaction locks {}", locked.join(", ")))
                .description(
                    "Each table stays locked while the migration waits for the next one, and all \
                     are released only at the end.",
                )
                .technical_explanation(
                    "Locks add up until COMMIT. A query that holds one of the tables and needs \
                     another ends in a deadlock with the migration.",
                )
                .operational_impact("Waiting for one busy table blocks the others too.")
                .production_impact("Queries on all of these tables can stop together.")
                .estimated_lock("Locks of all statements, held until COMMIT")
                .estimated_runtime("Until the last lock is granted and the transaction ends")
                .rollback_difficulty(RollbackDifficulty::Automatic)
                .safer_alternative("Change one table per transaction.")
                .recommendation("Split the migration, one table at a time.")
                .confidence(0.85)
                .probability(0.4)
                .build(),
        )
    }
}

/// The command that changes many rows of a table in use, and how much that
/// matters.
fn work(scope: &Scope, text: &Text, parsed: &ParsedStatement) -> Option<(String, Severity)> {
    let command = |text: &Text| text.upper.first().cloned();
    if text.is(0, "WITH") {
        return parts_of_with(&parsed.sql)
            .into_iter()
            .map(Text::of)
            .filter_map(|part| Some((command(&part)?, changed_rows(scope, &part, None)?)))
            .max_by_key(|(_, severity)| severity.weight());
    }
    let severity = changed_rows(scope, text, parsed.statement.as_ref())?;
    Some((command(text)?, severity))
}

fn changed_rows(scope: &Scope, text: &Text, statement: Option<&Statement>) -> Option<Severity> {
    let target = match text.upper.first()?.as_str() {
        "UPDATE" => text.skip(1, &[&["ONLY"]]),
        "DELETE" => text.skip(1, &[&["FROM"], &["ONLY"]]),
        // INSERT INTO b SELECT ... FROM a
        "INSERT" => text.position("FROM")? + 1,
        _ => return None,
    };
    if scope.file.is_probably_new(text.name(target))
        || text.has("LIMIT")
        || changes_one_row(statement)
    {
        return None;
    }
    let everything = match statement {
        Some(Statement::Update { selection, .. }) => selection.as_ref().is_none_or(always_true),
        Some(Statement::Delete(delete)) => delete.selection.as_ref().is_none_or(always_true),
        _ => !text.has("WHERE"),
    };
    Some(if everything {
        Severity::High
    } else {
        Severity::Medium
    })
}

/// `WHERE id = 1`
fn changes_one_row(statement: Option<&Statement>) -> bool {
    let condition = match statement {
        Some(Statement::Update { selection, .. }) => selection.as_ref(),
        Some(Statement::Delete(delete)) => delete.selection.as_ref(),
        _ => None,
    };
    let Some(Expr::BinaryOp {
        left,
        op: BinaryOperator::Eq,
        right,
    }) = condition
    else {
        return false;
    };
    let is_id = match &**left {
        Expr::Identifier(name) => name.value.eq_ignore_ascii_case("id"),
        Expr::CompoundIdentifier(names) => names
            .last()
            .is_some_and(|name| name.value.eq_ignore_ascii_case("id")),
        _ => false,
    };
    is_id
        && matches!(
            &**right,
            Expr::Value(Value::Number(..) | Value::SingleQuotedString(_))
        )
}

/// Tables in use whose queries, or at least writes, wait for the statement.
/// `None` if there is no such lock; empty if the table is not named.
fn locked_tables(scope: &Scope, text: &Text, parsed: &ParsedStatement) -> Option<Vec<String>> {
    let mut tables = Vec::new();
    match text.upper.first()?.as_str() {
        "ALTER" if text.is(1, "TABLE") => {
            let at = text.skip(2, &[&["IF", "EXISTS"], &["ONLY"]]);
            let is = |phrase: &[&str]| text.starts(at + 1, phrase);
            if scope.postgres() {
                // SHARE UPDATE EXCLUSIVE, which lets reads and writes continue.
                let gentle = is(&["VALIDATE"])
                    || is(&["CLUSTER"])
                    || (is(&["DETACH"]) && (text.has("CONCURRENTLY") || text.has("FINALIZE")))
                    || (is(&["ALTER"]) && contains_phrase(&text.upper, &["SET", "STATISTICS"]))
                    || (is(&["SET"])
                        && parsed.sql[text.end(at + 1)..].trim_start().starts_with('('));
                if gentle {
                    return None;
                }
            }
            // The parent of a new partition stays usable.
            let attach = scope.postgres() && is(&["ATTACH", "PARTITION"]);
            tables.push(text.name(if attach { at + 3 } else { at }));
            if scope.file.is_probably_new(tables[0]) {
                tables.clear();
            }
            if scope.postgres() {
                let referenced = text.position("REFERENCES").map(|i| text.name(i + 1));
                tables.extend(referenced);
            }
        }
        // The parent is locked for a moment.
        "CREATE" if scope.postgres() && text.is(1, "TABLE") => {
            let of = text
                .position("PARTITION")
                .filter(|&i| text.is(i + 1, "OF"))?;
            tables.push(text.name(of + 2));
        }
        "DROP" if text.is(1, "TABLE") => {
            let at = text.skip(2, &[&["IF", "EXISTS"]]);
            let names = text.names[at.min(text.names.len())..].iter();
            tables.extend(
                names.map(String::as_str).filter(|name| {
                    !["CASCADE", "RESTRICT"].contains(&name.to_uppercase().as_str())
                }),
            );
        }
        "TRUNCATE" => tables.push(text.name(text.skip(1, &[&["TABLE"], &["ONLY"]]))),
        "RENAME" if text.is(1, "TABLE") => tables.push(text.name(2)),
        "DROP" if text.is(1, "INDEX") && !text.has("CONCURRENTLY") => match text.position("ON") {
            Some(on) => tables.push(text.name(on + 1)),
            None => return Some(Vec::new()),
        },
        "CREATE"
            if !text.has("CONCURRENTLY")
                && text
                    .upper
                    .iter()
                    .take(5)
                    .any(|w| w == "INDEX" || w == "TRIGGER") =>
        {
            let on = text.position("ON")?;
            tables.push(text.name(text.skip(on + 1, &[&["ONLY"]])));
        }
        _ => return None,
    }
    let scratch = |table: &str| {
        let outline = &scope.file.outline;
        outline.is_scratch(table, scope.file.position)
    };
    tables.retain(|table| !scope.file.is_probably_new(table) && !scratch(table));
    let tables: Vec<String> = tables.into_iter().map(str::to_string).collect();
    (!tables.is_empty()).then_some(tables)
}
