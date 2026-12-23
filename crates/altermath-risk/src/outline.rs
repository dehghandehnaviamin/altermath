//! What a migration file does as a whole. Some statements can only be judged
//! together with later ones, such as a DROP before the object is created again.

use std::collections::HashMap;

use altermath_parser::words::{created_table, scan_words, Literals, Word};
use altermath_parser::ParsedStatement;
use sqlparser::ast::{AlterTableOperation, ObjectType, Statement, TableConstraint};

use crate::rules::object_name;
use crate::scope::without_public;
use crate::session::transaction_change;

/// Objects that are found by name, without tables.
const KINDS: &[&str] = &["EVENT", "FUNCTION", "INDEX", "PROCEDURE", "TRIGGER", "VIEW"];

/// A step from one table to another, at a position in the file.
#[derive(Debug)]
struct Step {
    at: usize,
    from: String,
    to: String,
}

#[derive(Debug)]
struct Change {
    at: usize,
    /// The table, if the statement names one.
    table: Option<String>,
    creates: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Outline {
    /// Tables renamed.
    renames: Vec<Step>,
    /// Types renamed, without their schemas.
    types_renamed: Vec<Step>,
    /// Rows read from one table and inserted into another.
    copies: Vec<Step>,
    tables_created: Vec<(usize, String)>,
    tables_dropped: Vec<(usize, String)>,
    /// Columns dropped, with their table.
    columns_dropped: Vec<(usize, String, String)>,
    /// Constraints added, with their table.
    constraints_added: Vec<(usize, String, String)>,
    /// Other objects created, by kind and name.
    objects: HashMap<(String, String), Vec<usize>>,
    /// Triggers with their table.
    triggers: Vec<(usize, String, String)>,
    /// Policies with their table.
    policies: Vec<(usize, String, String)>,
    /// Procedures with the statement that creates them.
    procedures: HashMap<String, String>,
    /// Statements that change rows or the schema.
    changes: Vec<Change>,
    /// Statements that open or end a transaction.
    boundaries: Vec<usize>,
}

impl Outline {
    pub fn of(statements: &[ParsedStatement]) -> Self {
        let mut outline = Self::default();
        for (at, parsed) in statements.iter().enumerate() {
            outline.add(at, parsed);
        }
        outline
    }

    fn add(&mut self, at: usize, parsed: &ParsedStatement) {
        match &parsed.statement {
            Some(Statement::CreateTable(table)) => {
                self.tables_created.push((at, object_name(&table.name)));
            }
            Some(Statement::Drop {
                object_type: ObjectType::Table,
                names,
                ..
            }) => self
                .tables_dropped
                .extend(names.iter().map(|name| (at, object_name(name)))),
            Some(Statement::AlterTable {
                name, operations, ..
            }) => {
                for operation in operations {
                    let table = object_name(name);
                    match operation {
                        AlterTableOperation::RenameTable { table_name } => {
                            self.renames.push(Step {
                                at,
                                from: table,
                                to: object_name(table_name),
                            });
                        }
                        AlterTableOperation::DropColumn { column_name, .. } => {
                            let column = column_name.value.clone();
                            self.columns_dropped.push((at, table, column));
                        }
                        AlterTableOperation::AddConstraint(
                            TableConstraint::Check { name, .. }
                            | TableConstraint::ForeignKey { name, .. }
                            | TableConstraint::PrimaryKey { name, .. }
                            | TableConstraint::Unique { name, .. },
                        ) => {
                            let name = name.as_ref().map(|name| name.value.clone());
                            self.constraints_added
                                .extend(name.map(|name| (at, table, name)));
                        }
                        _ => {}
                    }
                }
            }
            None => {
                let created = created_table(&parsed.sql);
                self.tables_created
                    .extend(created.map(|(name, _)| (at, name.text)));
            }
            _ => {}
        }

        let words = scan_words(&parsed.sql, Literals::Skip);
        let is = |i: usize, text: &str| is_word(&words, i, text);
        let name = |i: usize| words.get(i).map(|w| w.text.clone());

        let upper: Vec<String> = words.iter().map(|w| w.text.to_uppercase()).collect();
        if transaction_change(&upper).is_some() {
            self.boundaries.push(at);
        }
        if let Some(target) = changed_table(&upper) {
            self.changes.push(Change {
                at,
                table: name(target),
                creates: is(0, "CREATE"),
            });
        }

        let type_name = |i: usize| {
            let name = words.get(i).map_or("", |w| w.text.as_str());
            name.rsplit('.').next().unwrap_or_default().to_string()
        };
        if is(0, "ALTER") && is(1, "TYPE") && is(3, "RENAME") && is(4, "TO") {
            self.types_renamed.push(Step {
                at,
                from: type_name(2),
                to: type_name(5),
            });
        } else if is(0, "CREATE") && is(1, "POLICY") {
            let on = (3..words.len()).find(|&i| is(i, "ON"));
            if let (Some(policy), Some(table)) = (name(2), on.and_then(|on| name(on + 1))) {
                self.policies.push((at, policy, table));
            }
        } else if is(0, "CREATE") && is(1, "TYPE") {
            let key = ("TYPE".to_string(), type_name(2));
            self.objects.entry(key).or_default().push(at);
        }

        // INSERT INTO b SELECT ... FROM a, CREATE TABLE b AS SELECT ... FROM a
        let target = if is(0, "INSERT") || is(0, "REPLACE") {
            words
                .iter()
                .position(|w| w.text.eq_ignore_ascii_case("INTO"))
                .and_then(|into| name(into + 1))
        } else {
            match &parsed.statement {
                Some(Statement::CreateTable(table)) if table.query.is_some() => {
                    Some(object_name(&table.name))
                }
                _ => None,
            }
        };
        if let Some(to) = target {
            for pair in words.windows(2) {
                if is_word(pair, 0, "FROM") || is_word(pair, 0, "JOIN") {
                    self.copies.push(Step {
                        at,
                        from: pair[1].text.clone(),
                        to: to.clone(),
                    });
                }
            }
        }

        if !is(0, "CREATE") {
            return;
        }
        let Some(kind_at) = (1..words.len().min(7)).find(|&i| KINDS.iter().any(|k| is(i, k)))
        else {
            return;
        };
        let mut kind = words[kind_at].text.to_uppercase();
        if kind == "VIEW" && is(kind_at - 1, "MATERIALIZED") {
            kind = "MATERIALIZED VIEW".into();
        }
        let mut name_at = kind_at + 1;
        let concurrently = is(name_at, "CONCURRENTLY");
        if concurrently {
            name_at += 1;
        }
        if is(name_at, "IF") {
            name_at += 3;
        }
        let Some(object) = name(name_at) else {
            return;
        };
        match kind.as_str() {
            // ... TRIGGER name ... ON table
            "TRIGGER" => {
                let table = (name_at + 1..words.len())
                    .find(|&i| is(i, "ON"))
                    .and_then(|on| name(on + 1));
                self.triggers.extend(table.map(|t| (at, object, t)));
            }
            _ => {
                // The index of s.a is s.i, although it is created as i.
                let on = (name_at + 1..words.len()).find(|&i| is(i, "ON"));
                let table = on.and_then(|on| name(on + 1)).unwrap_or_default();
                if let (true, Some((schema, _))) = (concurrently, table.rsplit_once('.')) {
                    let key = (format!("{kind} CONCURRENTLY"), format!("{schema}.{object}"));
                    self.objects.entry(key).or_default().push(at);
                }
                if kind == "PROCEDURE" {
                    self.procedures.insert(object.clone(), parsed.sql.clone());
                }
                if concurrently {
                    let kind = format!("{kind} CONCURRENTLY");
                    let key = (kind, object.clone());
                    self.objects.entry(key).or_default().push(at);
                }
                self.objects.entry((kind, object)).or_default().push(at);
            }
        }
    }

    /// Whether an object is created again after `now`.
    pub fn returns(&self, kind: &str, name: &str, now: usize) -> bool {
        self.created_at(kind, name).iter().any(|&at| at > now)
    }

    /// Whether an object was created before `now`.
    pub fn exists(&self, kind: &str, name: &str, now: usize) -> bool {
        self.created_at(kind, name).iter().any(|&at| at < now)
    }

    /// Whether a type takes the name of `name` after `now`.
    pub fn type_returns(&self, name: &str, now: usize) -> bool {
        let name = name.rsplit('.').next().unwrap_or_default();
        let renamed = self
            .types_renamed
            .iter()
            .any(|r| r.at > now && r.to == name);
        renamed || self.returns("TYPE", name, now)
    }

    /// Whether `name` was moved away before `now` to make room for another type.
    pub fn was_replaced(&self, name: &str, now: usize) -> bool {
        let name = name.rsplit('.').next().unwrap_or_default();
        self.types_renamed.iter().any(|r| {
            let before = self.exists("TYPE", &r.from, now);
            r.at < now && r.to == name && (before || self.type_returns(&r.from, r.at))
        })
    }

    /// Whether a constraint is added again by the statement at `now` or later.
    pub fn constraint_returns(&self, table: &str, name: &str, now: usize) -> bool {
        self.constraints_added.iter().any(|(at, on, constraint)| {
            *at >= now && constraint == name && without_public(on) == without_public(table)
        })
    }

    /// Whether a table, or one of its columns, is dropped by the statement at
    /// `now` or later. What belongs to them is then of no use.
    pub fn is_dropped(&self, table: &str, columns: &[String], now: usize) -> bool {
        let table = without_public(table);
        let gone = |at: usize, name: &str| at >= now && without_public(name) == table;
        self.tables_dropped.iter().any(|(at, name)| gone(*at, name))
            || self.columns_dropped.iter().any(|(at, name, column)| {
                gone(*at, name) && columns.iter().any(|c| c.trim_matches('"') == column)
            })
    }

    fn created_at(&self, kind: &str, name: &str) -> &[usize] {
        self.objects
            .get(&(kind.to_string(), name.to_string()))
            .map_or(&[], Vec::as_slice)
    }

    /// Whether the trigger is created again after `now`. MySQL drops triggers
    /// without naming the table.
    pub fn trigger_returns(&self, trigger: &str, table: Option<&str>, now: usize) -> bool {
        self.triggers.iter().any(|(at, name, on)| {
            *at > now && name == trigger && table.is_none_or(|table| table == on)
        })
    }

    /// Whether the policy is created again after `now`.
    pub fn policy_returns(&self, policy: &str, table: Option<&str>, now: usize) -> bool {
        self.policies.iter().any(|(at, name, on)| {
            *at > now
                && name == policy
                && table.is_none_or(|table| without_public(table) == without_public(on))
        })
    }

    pub fn has_policy(&self, table: &str) -> bool {
        let mut policies = self.policies.iter();
        policies.any(|(_, _, on)| without_public(on) == without_public(table))
    }

    pub fn procedure(&self, name: &str) -> Option<&str> {
        self.procedures.get(name).map(String::as_str)
    }

    /// The table that is rebuilt when `dropped` is dropped at `now`, because
    /// its rows were copied to the table that takes its place.
    pub fn rebuilt(&self, dropped: &str, now: usize) -> Option<String> {
        let copied = |to: &str| self.copied(dropped, to, 0, now);

        // CREATE new; copy; DROP old; RENAME new TO old
        let replaced = self
            .renames
            .iter()
            .any(|r| r.to == dropped && copied(&r.from) && self.creates(&r.from, 0, r.at));
        // Copy to a temporary table; DROP old; CREATE old; copy back
        let restored = self.creates(dropped, now, usize::MAX)
            && self
                .copies
                .iter()
                .any(|c| c.to == dropped && c.at > now && copied(&c.from));
        if replaced || restored {
            return Some(dropped.to_string());
        }
        // RENAME old TO backup; CREATE old; copy; DROP backup
        self.renames
            .iter()
            .find(|r| r.to == dropped && self.creates(&r.from, r.at, now) && copied(&r.from))
            .map(|r| r.from.clone())
    }

    /// Whether `table` only held rows of a table while that was rebuilt.
    pub fn is_scratch(&self, table: &str, now: usize) -> bool {
        self.creates(table, 0, now)
            && self
                .copies
                .iter()
                .any(|c| c.at < now && c.to == table && self.copied(table, &c.from, c.at, now))
    }

    /// Whether rows are copied to `table` before `now`.
    pub fn is_filled(&self, table: &str, now: usize) -> bool {
        self.copies.iter().any(|c| c.at < now && c.to == table)
    }

    /// Whether a table that the file does not create is changed after `now`.
    pub fn changes_after(&self, now: usize) -> bool {
        self.changes.iter().any(|change| {
            let table = change.table.as_ref();
            change.at > now
                && !change.creates
                && !table.is_some_and(|table| self.creates(table, 0, change.at))
        })
    }

    /// Whether the transaction opened at `start` holds another change besides
    /// the one at `now`.
    pub fn shares_transaction(&self, start: usize, now: usize) -> bool {
        let end = self.boundaries.iter().find(|&&at| at > now);
        let end = end.copied().unwrap_or(usize::MAX);
        self.changes
            .iter()
            .any(|c| c.at != now && (start..end).contains(&c.at))
    }

    /// Whether renaming `old` at `now` only moves it away for a rebuild, which
    /// is reported when the renamed table is dropped.
    pub fn moved_for_rebuild(&self, old: &str, new: &str, now: usize) -> bool {
        self.tables_dropped.iter().any(|(at, name)| {
            *at > now && name == new && self.rebuilt(new, *at).as_deref() == Some(old)
        })
    }

    fn creates(&self, table: &str, after: usize, before: usize) -> bool {
        self.tables_created
            .iter()
            .any(|(at, name)| name == table && (after..before).contains(at))
    }

    fn copied(&self, from: &str, to: &str, after: usize, before: usize) -> bool {
        self.copies
            .iter()
            .any(|c| c.from == from && c.to == to && (after..before).contains(&c.at))
    }
}

/// Where the name of the changed table is, if the statement changes anything.
fn changed_table(upper: &[String]) -> Option<usize> {
    let is = |i: usize, word: &str| upper.get(i).is_some_and(|w| w == word);
    let after = |word: &str| {
        let at = upper.iter().position(|w| w == word);
        at.map_or(usize::MAX, |at| at + 1)
    };
    Some(match upper.first()?.as_str() {
        "INSERT" | "REPLACE" => after("INTO"),
        "UPDATE" => 1,
        "DELETE" => after("FROM"),
        "ALTER" | "DROP" if is(1, "TABLE") && is(2, "IF") => 4,
        "ALTER" | "DROP" if is(1, "TABLE") => 2,
        "ALTER" | "CREATE" | "DROP" if is(1, "TEMPORARY") => return None,
        "ALTER" | "CREATE" | "DROP" | "LOAD" | "RENAME" | "TRUNCATE" => usize::MAX,
        _ => return None,
    })
}

fn is_word(words: &[Word], at: usize, text: &str) -> bool {
    words
        .get(at)
        .is_some_and(|w| w.text.eq_ignore_ascii_case(text))
}
