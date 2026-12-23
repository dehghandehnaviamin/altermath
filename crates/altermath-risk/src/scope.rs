//! What the rules know besides the statement itself, and the findings that both
//! the syntax tree rules and the text fallback report.

use std::collections::{HashMap, HashSet};

use altermath_core::finding::FindingBuilder;
use altermath_core::{
    DatabaseKind, Finding, RiskCategory, RollbackDifficulty, RulesConfig, Severity,
};

use altermath_schema::model::ConstraintKind;
use altermath_schema::Schema;

use crate::outline::Outline;

/// Facts gathered while walking through one migration file.
#[derive(Debug, Default)]
pub(crate) struct FileState {
    /// Tables, views, types and sequences created earlier in the file. Nothing
    /// uses them yet, so changing them is safe.
    /// Names are compared exactly: in PostgreSQL `"Users"` and `users` are two
    /// tables, and mixing them up could hide the loss of one.
    pub created: HashSet<String>,
    /// Tables created with `IF NOT EXISTS`, or under a condition, that no
    /// earlier file creates. They are new unless the file runs for the second
    /// time, so nobody waits for their locks. In lower case, as some migrations
    /// spell a name in more than one way.
    pub probably_created: HashSet<String>,
    /// Tables dropped or renamed earlier in the file.
    pub gone: HashSet<String>,
    /// Data types of columns added earlier in the file, by table and column.
    pub added: HashMap<(String, String), String>,
    /// Procedures called earlier in the file.
    pub called: HashSet<String>,
    /// Constraints added earlier in the file, by table and name. The value is
    /// the column that the constraint requires, if that is what it does.
    pub constraints: HashMap<(String, String), Option<String>>,
    /// Columns without NULL, as a constraint checked in this file proves.
    pub proven: HashSet<(String, String)>,
    /// Tables with a validated constraint that an earlier file added.
    pub validated: HashSet<String>,
    /// Columns added earlier in the file that are still NULL in every row.
    pub blank: HashSet<(String, String)>,
    /// Words after `DROP INDEX` earlier in the file, among them the names.
    pub dropped_indexes: HashSet<String>,
    /// MySQL does not check foreign keys at the moment.
    pub foreign_keys_off: bool,
    /// PostgreSQL works in UTC, as the file asks for.
    pub utc: Option<Setting>,
    /// Required columns added with a default earlier in the file, as table and
    /// column.
    pub filled: HashSet<(String, String)>,
    pub in_transaction: bool,
    /// The migration tool runs the file in a transaction.
    pub tool_transaction: bool,
    /// Position of the current statement in the file.
    pub position: usize,
    pub outline: Outline,
}

/// How long a setting lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Setting {
    Session,
    Transaction,
}

impl FileState {
    pub fn is_new(&self, table: &str) -> bool {
        self.created.contains(without_public(table))
    }

    /// Like [`Self::is_new`], but not certain enough to accept a loss of data.
    pub fn is_probably_new(&self, table: &str) -> bool {
        self.is_new(table)
            || self
                .probably_created
                .contains(&without_public(table).to_lowercase())
    }

    /// The table that is rebuilt by dropping `table` now.
    pub fn rebuilt(&self, table: &str) -> Option<String> {
        self.outline.rebuilt(table, self.position)
    }
}

/// Tables are in the schema `public` by default.
pub(crate) fn without_public(name: &str) -> &str {
    name.strip_prefix("public.").unwrap_or(name)
}

pub(crate) struct Scope<'a> {
    pub database: DatabaseKind,
    pub config: &'a RulesConfig,
    pub file: &'a FileState,
    /// What earlier statements and files say about the tables.
    pub known: &'a Schema,
}

impl Scope<'_> {
    /// PostgreSQL semantics, which the generic dialect also assumes.
    pub fn postgres(&self) -> bool {
        matches!(
            self.database,
            DatabaseKind::PostgreSQL | DatabaseKind::Generic
        )
    }

    pub fn mysql(&self) -> bool {
        matches!(self.database, DatabaseKind::MySQL | DatabaseKind::MariaDB)
    }

    pub fn sqlite(&self) -> bool {
        self.database == DatabaseKind::SQLite
    }

    /// Starts a finding with the documentation link for the database.
    /// `page` is the page of the PostgreSQL manual.
    pub fn finding(
        &self,
        rule_id: &str,
        severity: Severity,
        category: RiskCategory,
        page: &str,
    ) -> FindingBuilder {
        let docs = match self.database {
            DatabaseKind::PostgreSQL | DatabaseKind::Generic => {
                format!("https://www.postgresql.org/docs/current/{page}")
            }
            DatabaseKind::MySQL => {
                "https://dev.mysql.com/doc/refman/8.4/en/innodb-online-ddl-operations.html".into()
            }
            DatabaseKind::MariaDB => "https://mariadb.com/kb/en/innodb-online-ddl-overview/".into(),
            DatabaseKind::SQLite => "https://www.sqlite.org/lang_altertable.html".into(),
        };
        Finding::builder()
            .rule_id(rule_id)
            .severity(severity)
            .category(category)
            .documentation_url(docs)
            .confidence(0.9)
            .probability(0.9)
    }

    /// Lock taken by a change that only touches metadata.
    pub fn brief_lock(&self) -> &'static str {
        if self.mysql() {
            "Exclusive metadata lock, brief once running queries finish"
        } else if self.sqlite() {
            "Database write lock"
        } else {
            "ACCESS EXCLUSIVE, brief once running queries finish"
        }
    }

    /// Lock held while the table is scanned or rewritten.
    pub fn long_lock(&self) -> &'static str {
        if self.mysql() {
            "Writes blocked while the table is copied"
        } else if self.sqlite() {
            "Database write lock while the table is processed"
        } else {
            "ACCESS EXCLUSIVE while the table is processed: reads and writes blocked"
        }
    }

    pub fn drop_table(&self, table: &str) -> Vec<Finding> {
        let scratch = self.file.outline.is_scratch(table, self.file.position);
        if self.file.is_new(table) || scratch {
            return Vec::new();
        }
        if let Some(table) = self.file.rebuilt(table) {
            return vec![self
                .finding(
                    "table-rebuild",
                    Severity::Medium,
                    RiskCategory::DataLoss,
                    "sql-altertable.html",
                )
                .affected_objects(vec![format!("table:{table}")])
                .title(format!("Rebuild of table {table}"))
                .description(format!(
                    "`{table}` is replaced by a table created in this migration, and the old one is \
                     dropped."
                ))
                .technical_explanation(
                    "Rows, indexes, triggers and foreign keys that are not copied to the new \
                     table are lost, as are writes made between the copy and the swap.",
                )
                .operational_impact("Copying takes time proportional to the table size.")
                .production_impact("Missing columns or concurrent writes lead to silent data loss.")
                .estimated_lock(self.brief_lock())
                .estimated_runtime("Proportional to table size")
                .rollback_difficulty(RollbackDifficulty::Impossible)
                .safer_alternative(
                    "Run the copy and the swap in one transaction with writes paused.",
                )
                .recommendation(
                    "Compare row counts before the drop and recreate every index and trigger.",
                )
                .build()];
        }

        let severity = if self.config.disallow_drop_table {
            Severity::Critical
        } else {
            Severity::High
        };
        vec![self
            .finding(
                "drop-table",
                severity,
                RiskCategory::DataLoss,
                "sql-droptable.html",
            )
            .affected_objects(vec![format!("table:{table}")])
            .title(format!("DROP TABLE {table}"))
            .description(format!(
                "Dropping table `{table}` permanently removes all of its data."
            ))
            .technical_explanation(
                "DROP TABLE removes the rows together with the table's indexes, triggers and \
                 constraints. With CASCADE, dependent views and foreign keys go too.",
            )
            .operational_impact("Waits for, and then blocks, every query on the table.")
            .production_impact("Application code that still uses the table fails immediately.")
            .estimated_lock(self.brief_lock())
            .estimated_runtime("Short, independent of table size on most systems")
            .rollback_difficulty(RollbackDifficulty::Impossible)
            .safer_alternative(format!(
                "1. Deploy application code that no longer uses the table\n\
                 2. Rename it to `{table}_deprecated` and watch for errors\n\
                 3. Archive the data\n\
                 4. Drop it in a later release"
            ))
            .recommendation("Archive the table first and verify that nothing references it.")
            .confidence(0.98)
            .probability(1.0)
            .build()]
    }

    pub fn drop_schema(&self, kind: &str, name: &str) -> Finding {
        self.finding(
            "drop-schema",
            Severity::Critical,
            RiskCategory::DataLoss,
            "sql-dropschema.html",
        )
        .affected_objects(vec![format!("schema:{name}")])
        .title(format!("DROP {kind} {name}"))
        .description(format!(
            "Every table in `{name}` can be removed together with its data."
        ))
        .technical_explanation(
            "Dropping a schema with CASCADE, or a database, removes all objects in it. The \
             migration does not list what is lost.",
        )
        .operational_impact("Blocks every query on the affected tables.")
        .production_impact("All application code that uses the schema fails immediately.")
        .estimated_lock(self.brief_lock())
        .estimated_runtime("Proportional to the number of objects")
        .rollback_difficulty(RollbackDifficulty::Impossible)
        .safer_alternative("Drop the objects one by one, after checking each is unused.")
        .recommendation("Take a backup and list the contents before dropping.")
        .confidence(0.98)
        .probability(1.0)
        .build()
    }

    pub fn drop_view(&self, kind: &str, name: &str, cascade: bool) -> Finding {
        self.finding(
            "drop-view",
            if cascade {
                Severity::High
            } else {
                Severity::Medium
            },
            RiskCategory::Breaking,
            "sql-dropview.html",
        )
        .affected_objects(vec![format!("view:{name}")])
        .title(format!("DROP {kind} {name}"))
        .description(if cascade {
            format!("Removes `{name}` and, through CASCADE, every object that depends on it.")
        } else {
            format!("Queries that use `{name}` fail once it is removed.")
        })
        .technical_explanation(
            "The definition is lost unless it is kept elsewhere. No table data is removed.",
        )
        .operational_impact("Short exclusive lock on the view.")
        .production_impact("Application code and reports that read the view fail.")
        .estimated_lock(self.brief_lock())
        .estimated_runtime("Milliseconds")
        .rollback_difficulty(RollbackDifficulty::Manual)
        .safer_alternative("Deploy code that no longer reads the view, then drop it.")
        .recommendation("Keep the view definition so it can be recreated.")
        .build()
    }

    pub fn drop_object(&self, kind: &str, name: &str, cascade: bool) -> Finding {
        self.finding(
            "drop-object",
            if cascade {
                Severity::High
            } else {
                Severity::Medium
            },
            RiskCategory::Breaking,
            "ddl-depend.html",
        )
        .affected_objects(vec![format!("{}:{name}", kind.to_lowercase())])
        .title(format!("DROP {kind} {name}"))
        .description(if cascade {
            format!(
                "Removes `{name}` and, through CASCADE, everything that depends on it, \
                 which can include columns."
            )
        } else {
            format!("Anything that uses `{name}` fails once it is removed.")
        })
        .technical_explanation("The definition is lost unless it is kept elsewhere.")
        .operational_impact("Short lock on the object and what it belongs to.")
        .production_impact("Queries, defaults or triggers that rely on it stop working.")
        .estimated_lock(self.brief_lock())
        .estimated_runtime("Milliseconds")
        .rollback_difficulty(RollbackDifficulty::Manual)
        .safer_alternative("Remove every use of the object first, then drop it without CASCADE.")
        .recommendation("Check the dependencies and keep the definition.")
        .confidence(0.85)
        .probability(0.7)
        .build()
    }

    /// Whether an object is only dropped to be created again, or is a helper
    /// procedure of this file.
    pub fn is_replaced(&self, kind: &str, name: &str, table: Option<&str>) -> bool {
        let (outline, now) = (&self.file.outline, self.file.position);
        match kind {
            "TRIGGER" | "POLICY" if table.is_some_and(|t| outline.is_dropped(t, &[], now)) => true,
            "TRIGGER" => outline.trigger_returns(name, table, now),
            // Other databases let queries run between the two statements, and
            // PostgreSQL has functions that share a name.
            "INDEX" if !self.sqlite() => false,
            "FUNCTION" | "PROCEDURE" => {
                outline.exists(kind, name, now)
                    || (self.mysql() && outline.returns(kind, name, now))
            }
            "POLICY" => outline.policy_returns(name, table, now),
            // What is left of a type that another one replaced
            "TYPE" => outline.type_returns(name, now) || outline.was_replaced(name, now),
            _ => outline.returns(kind, name, now),
        }
    }

    pub fn drop_index(&self, index: &str, concurrent: bool, if_exists: bool) -> Vec<Finding> {
        // Clears away what a failed build left, so that the file can run again.
        let retry = concurrent
            && if_exists
            && self
                .file
                .outline
                .returns("INDEX CONCURRENTLY", index, self.file.position);
        let useless = self
            .known
            .indexes
            .get(without_public(index))
            .is_some_and(|known| {
                let outline = &self.file.outline;
                outline.is_dropped(&known.table, &known.columns, self.file.position)
            });
        if self.is_replaced("INDEX", index, None)
            || (retry && !self.file.in_transaction)
            || (useless && !concurrent)
        {
            return Vec::new();
        }
        let blocking = self.postgres() && !concurrent;
        let mut findings = vec![self
            .finding(
                "drop-index",
                if concurrent {
                    Severity::Low
                } else {
                    Severity::Medium
                },
                RiskCategory::Performance,
                "sql-dropindex.html",
            )
            .affected_objects(vec![format!("index:{index}")])
            .title(format!("DROP INDEX {index}"))
            .description(format!(
                "Queries that rely on index `{index}` may become much slower."
            ))
            .technical_explanation(
                "Without the index those queries fall back to other indexes or full scans.",
            )
            .operational_impact(if blocking {
                "Without CONCURRENTLY the table is locked until running queries finish."
            } else {
                "Little locking."
            })
            .production_impact("Read latency can rise sharply under load.")
            .estimated_lock(if blocking {
                self.brief_lock()
            } else {
                "Does not block reads or writes"
            })
            .estimated_runtime("Seconds")
            .rollback_difficulty(RollbackDifficulty::Manual)
            .safer_alternative(if blocking {
                format!("DROP INDEX CONCURRENTLY {index}")
            } else {
                "Make the index invisible or check its usage statistics first.".to_string()
            })
            .recommendation("Confirm from usage statistics that the index is unused.")
            .confidence(0.9)
            .probability(0.6)
            .build()];
        if concurrent {
            findings.extend(self.concurrently_in_transaction("DROP INDEX"));
        }
        findings
    }

    /// `DROP ... ` without `IF EXISTS`, when the configuration asks for it.
    pub fn missing_if_exists(&self, kind: &str, names: &str) -> Option<Finding> {
        // MySQL has no DROP INDEX IF EXISTS.
        let available = !(self.database == DatabaseKind::MySQL && kind == "INDEX");
        if !self.config.require_if_exists
            || !available
            || self.file.is_new(names)
            || self.file.rebuilt(names).is_some()
            || self.is_replaced(kind, names, None)
        {
            return None;
        }
        Some(
            self.finding(
                "drop-without-if-exists",
                Severity::Low,
                RiskCategory::Compatibility,
                "sql-droptable.html",
            )
            .title(format!("DROP {kind} without IF EXISTS: {names}"))
            .description("The statement fails if the object has already been removed.")
            .technical_explanation(
                "Without IF EXISTS a re-run or a drifted environment aborts the migration.",
            )
            .operational_impact("The migration may stop partway through.")
            .production_impact("The deployment is interrupted if the object is missing.")
            .estimated_lock("None beyond the DROP itself")
            .estimated_runtime("Milliseconds")
            .rollback_difficulty(RollbackDifficulty::Automatic)
            .safer_alternative(format!("DROP {kind} IF EXISTS {names}"))
            .recommendation("Add IF EXISTS so the migration can be re-run.")
            .confidence(0.95)
            .probability(0.2)
            .build(),
        )
    }

    pub fn truncate(&self, table: &str) -> Option<Finding> {
        if self.file.is_new(table) {
            return None;
        }
        let severity = if self.config.disallow_truncate {
            Severity::Critical
        } else {
            Severity::High
        };
        Some(
            self.finding(
                "truncate-table",
                severity,
                RiskCategory::DataLoss,
                "sql-truncate.html",
            )
            .affected_objects(vec![format!("table:{table}")])
            .title(format!("TRUNCATE TABLE {table}"))
            .description(format!("TRUNCATE removes all rows from `{table}`."))
            .technical_explanation(if self.mysql() {
                "TRUNCATE drops and recreates the table. It commits implicitly, so it cannot be \
                 rolled back."
            } else {
                "TRUNCATE deallocates the data without visiting rows. Once committed it can only \
                 be undone from a backup."
            })
            .operational_impact("Blocks all reads and writes on the table.")
            .production_impact("Complete data loss for the table.")
            .estimated_lock(self.brief_lock())
            .estimated_runtime("Short")
            .rollback_difficulty(RollbackDifficulty::Impossible)
            .safer_alternative("Delete the rows that must go in batches, with a WHERE clause.")
            .recommendation("Never truncate production tables without approval and a backup.")
            .confidence(0.99)
            .probability(1.0)
            .build(),
        )
    }

    pub fn delete_all(&self, table: &str) -> Finding {
        self.finding(
            "delete-without-where",
            Severity::Critical,
            RiskCategory::DataLoss,
            "sql-delete.html",
        )
        .affected_objects(vec![format!("table:{table}")])
        .title(format!("DELETE without a condition on {table}"))
        .description(format!("The statement removes every row of `{table}`."))
        .technical_explanation(
            "The WHERE clause is missing or always true. On large tables this is also one long \
             transaction.",
        )
        .operational_impact("Long transaction, log growth and replication delay.")
        .production_impact("All data in the table is deleted.")
        .estimated_lock("Row locks on the whole table until commit")
        .estimated_runtime("Proportional to table size")
        .rollback_difficulty(RollbackDifficulty::Impossible)
        .safer_alternative("Add a WHERE clause and delete in batches.")
        .recommendation("Limit the rows and test on a copy of production data.")
        .confidence(0.99)
        .probability(1.0)
        .build()
    }

    pub fn update_all(&self, table: &str) -> Finding {
        self.finding(
            "update-without-where",
            Severity::High,
            RiskCategory::DataLoss,
            "sql-update.html",
        )
        .affected_objects(vec![format!("table:{table}")])
        .title(format!("UPDATE without a condition on {table}"))
        .description(format!("The statement overwrites every row of `{table}`."))
        .technical_explanation(
            "The WHERE clause is missing or always true. Every row is rewritten and locked in \
             one transaction.",
        )
        .operational_impact("High I/O, replication delay and table bloat.")
        .production_impact("Writes to the table wait, and the previous values are lost.")
        .estimated_lock("Row locks on the whole table until commit")
        .estimated_runtime("Proportional to table size")
        .rollback_difficulty(RollbackDifficulty::Impossible)
        .safer_alternative("Backfill in batches by primary key, outside the schema migration.")
        .recommendation("Limit the rows with WHERE and update in batches.")
        .confidence(0.95)
        .build()
    }

    /// Fills columns that this migration added, so no value is lost.
    pub fn backfill(&self, table: &str) -> Finding {
        self.finding(
            "update-without-where",
            Severity::Medium,
            RiskCategory::Locking,
            "sql-update.html",
        )
        .affected_objects(vec![format!("table:{table}")])
        .title(format!("UPDATE of every row of {table}"))
        .description(format!(
            "The new columns are filled in every row of `{table}` at once."
        ))
        .technical_explanation(
            "Every row is rewritten and locked in one transaction. Only columns added by this \
             migration change, so no earlier value is lost.",
        )
        .operational_impact("High I/O, replication delay and table bloat.")
        .production_impact("Writes to the table wait until the update is committed.")
        .estimated_lock("Row locks on the whole table until commit")
        .estimated_runtime("Proportional to table size")
        .rollback_difficulty(RollbackDifficulty::Automatic)
        .safer_alternative("Backfill in batches by primary key, outside the schema migration.")
        .recommendation("Update in batches on large tables.")
        .confidence(0.9)
        .build()
    }

    pub fn rename_object(&self, kind: &str, old: &str, new: &str) -> Option<Finding> {
        let moved = || {
            let outline = &self.file.outline;
            outline.moved_for_rebuild(old, new, self.file.position)
        };
        if self.file.is_new(old) || (kind == "TABLE" && moved()) {
            return None;
        }
        Some(
            self.finding(
                "rename-table",
                Severity::High,
                RiskCategory::Breaking,
                "sql-altertable.html",
            )
            .affected_objects(vec![format!("{}:{old}", kind.to_lowercase())])
            .title(format!("RENAME {kind} {old} to {new}"))
            .description(format!(
                "Code that uses the name `{old}` fails as soon as the migration runs."
            ))
            .technical_explanation(
                "The rename itself is fast, but old and new application versions cannot both \
                 work with the same schema.",
            )
            .operational_impact("Short exclusive lock.")
            .production_impact("Errors until every application instance uses the new name.")
            .estimated_lock(self.brief_lock())
            .estimated_runtime("Milliseconds")
            .rollback_difficulty(RollbackDifficulty::Manual)
            .safer_alternative(format!(
                "Keep the old name working during the rollout, for example with a view named \
                 `{old}` over `{new}`."
            ))
            .recommendation("Deploy the rename together with a compatibility view.")
            .probability(0.95)
            .build(),
        )
    }

    pub fn create_index(&self, index: &NewIndex) -> Vec<Finding> {
        let NewIndex {
            name,
            table,
            unique,
            concurrent,
            if_not_exists,
            no_duplicates,
        } = index;
        let mut findings = Vec::new();
        if *concurrent {
            findings.extend(self.concurrently_in_transaction("CREATE INDEX"));
        }
        if self.file.is_new(table) {
            return findings;
        }
        let objects = vec![format!("index:{name}"), format!("table:{table}")];

        let cleared = self.file.dropped_indexes.contains(name);
        if self.postgres() && *concurrent && *if_not_exists && !cleared {
            findings.push(self.invalid_index_kept(name, table, *unique));
        }
        if self.postgres() && !concurrent {
            findings.push(
                self.finding(
                    "create-index-not-concurrent",
                    if self.config.require_concurrent_index {
                        Severity::High
                    } else {
                        Severity::Medium
                    },
                    RiskCategory::Locking,
                    "sql-createindex.html#SQL-CREATEINDEX-CONCURRENTLY",
                )
                .affected_objects(objects.clone())
                .title(format!("CREATE INDEX without CONCURRENTLY on {table}"))
                .description(format!(
                    "Writes to `{table}` are blocked until the index is built."
                ))
                .technical_explanation(
                    "A plain CREATE INDEX holds a SHARE lock, which blocks INSERT, UPDATE and \
                     DELETE but not reads.",
                )
                .operational_impact("Writes queue up for the whole build.")
                .production_impact("Write latency spikes or timeouts on large tables.")
                .estimated_lock("SHARE for the whole build: writes blocked")
                .estimated_runtime("Proportional to table size")
                .rollback_difficulty(RollbackDifficulty::Automatic)
                .safer_alternative(format!(
                    "CREATE INDEX CONCURRENTLY {name} ON {table} (...), outside a transaction"
                ))
                .recommendation("Use CREATE INDEX CONCURRENTLY for tables with traffic.")
                .confidence(0.93)
                .build(),
            );
        }
        if *unique && !no_duplicates {
            findings.push(
                self.finding(
                    "create-unique-index",
                    Severity::Low,
                    RiskCategory::Integrity,
                    "sql-createindex.html",
                )
                .affected_objects(objects)
                .title(format!("CREATE UNIQUE INDEX on {table}"))
                .description("The migration fails if the table contains duplicate values.")
                .technical_explanation(if *concurrent {
                    "On duplicates a concurrent build leaves an INVALID index behind, which must \
                     be dropped before trying again."
                } else {
                    "Every existing row is checked while the index is built."
                })
                .operational_impact("The whole table is read.")
                .production_impact("The deployment stops if duplicates exist.")
                .estimated_lock("Same as the index build")
                .estimated_runtime("Proportional to table size")
                .rollback_difficulty(RollbackDifficulty::Automatic)
                .safer_alternative("Remove duplicates in an earlier migration.")
                .recommendation("Query for duplicates before running the migration.")
                .confidence(0.85)
                .probability(0.3)
                .build(),
            );
        }
        findings
    }

    fn invalid_index_kept(&self, name: &str, table: &str, unique: bool) -> Finding {
        self.finding(
            "invalid-index-kept",
            Severity::Medium,
            RiskCategory::Performance,
            "sql-createindex.html#SQL-CREATEINDEX-CONCURRENTLY",
        )
        .affected_objects(vec![format!("index:{name}"), format!("table:{table}")])
        .title(format!("IF NOT EXISTS can keep a broken index {name}"))
        .description(
            "If an earlier attempt failed, its unusable index is still there. The statement then \
             does nothing and reports success.",
        )
        .technical_explanation(
            "A concurrent build that fails leaves an INVALID index behind. IF NOT EXISTS only \
             looks at the name, not at whether the index works.",
        )
        .operational_impact("The broken index is updated on every write but never read.")
        .production_impact(if unique {
            "Queries stay slow, and existing duplicates are not noticed."
        } else {
            "Queries stay as slow as without the index."
        })
        .estimated_lock("Does not block reads or writes")
        .estimated_runtime("Proportional to table size")
        .rollback_difficulty(RollbackDifficulty::Automatic)
        .safer_alternative(format!(
            "1. DROP INDEX CONCURRENTLY IF EXISTS {name}\n\
             2. CREATE INDEX CONCURRENTLY {name} ON {table} (...)"
        ))
        .recommendation("Drop what a failed attempt left and leave out IF NOT EXISTS.")
        .confidence(0.9)
        .probability(0.2)
        .build()
    }

    /// A timeout that also ends the build of an index.
    pub fn timeout_cancels_build(&self, setting: &str, severity: Severity, index: &str) -> Finding {
        let waits = setting == "lock_timeout";
        self.finding(
            "timeout-cancels-build",
            severity,
            RiskCategory::Performance,
            "sql-createindex.html#SQL-CREATEINDEX-CONCURRENTLY",
        )
        .affected_objects(vec![format!("index:{index}")])
        .title(format!("{setting} can cancel the build of {index}"))
        .description(if waits {
            "The build waits for older transactions. If one takes longer than the timeout, the \
             build fails and leaves an unusable index."
        } else {
            "A build that takes longer than the timeout fails and leaves an unusable index."
        })
        .technical_explanation(
            "A concurrent build takes longer than a plain one and waits for every transaction \
             that could still use the table. What a cancelled build leaves is INVALID: it is \
             updated on every write but never read.",
        )
        .operational_impact("The migration stops, and the index has to be dropped by hand.")
        .production_impact("Queries stay as slow as without the index.")
        .estimated_lock("Does not block reads or writes")
        .estimated_runtime("Proportional to table size")
        .rollback_difficulty(RollbackDifficulty::Manual)
        .safer_alternative(format!("SET {setting} = 0;"))
        .recommendation(
            "Turn the timeout off for this statement. Other queries do not wait for the build.",
        )
        .confidence(0.9)
        .probability(if waits { 0.3 } else { 0.5 })
        .build()
    }

    pub fn row_security_off(&self, table: &str) -> Finding {
        self.finding(
            "row-security-off",
            Severity::High,
            RiskCategory::Security,
            "ddl-rowsecurity.html",
        )
        .affected_objects(vec![format!("table:{table}")])
        .title(format!("DISABLE ROW LEVEL SECURITY on {table}"))
        .description(format!(
            "Every role that can read `{table}` sees all of its rows, whatever the policies say."
        ))
        .technical_explanation(
            "Policies stay in place but are not used. What a role may do depends on GRANT alone.",
        )
        .operational_impact("Short exclusive lock.")
        .production_impact("Users can see and change the data of others.")
        .estimated_lock(self.brief_lock())
        .estimated_runtime("Milliseconds")
        .rollback_difficulty(RollbackDifficulty::Automatic)
        .safer_alternative("Change the policy that is in the way, or grant BYPASSRLS to one role.")
        .recommendation("Check who has access to the table before turning it off.")
        .confidence(0.95)
        .probability(0.7)
        .build()
    }

    pub fn row_security_without_policy(&self, table: &str) -> Finding {
        self.finding(
            "row-security-without-policy",
            Severity::Medium,
            RiskCategory::Breaking,
            "ddl-rowsecurity.html",
        )
        .affected_objects(vec![format!("table:{table}")])
        .title(format!("ROW LEVEL SECURITY on {table} without a policy"))
        .description(format!(
            "Roles other than the owner find no rows in `{table}` and cannot add any."
        ))
        .technical_explanation(
            "Without a policy, everything is denied. Queries do not fail, they return nothing. The \
             owner of the table, superusers and roles with BYPASSRLS are not affected.",
        )
        .operational_impact("Short exclusive lock.")
        .production_impact("The table looks empty to the application if it does not own it.")
        .estimated_lock(self.brief_lock())
        .estimated_runtime("Milliseconds")
        .rollback_difficulty(RollbackDifficulty::Automatic)
        .safer_alternative("Create the policies first. They take effect once security is enabled.")
        .recommendation("Add the policies in the same file, before ENABLE ROW LEVEL SECURITY.")
        .confidence(0.8)
        .probability(0.4)
        .build()
    }

    /// Foreign keys or triggers that the statement turns off.
    pub fn checks_off(&self, what: &str, all: bool, object: Option<&str>) -> Finding {
        let docs = if self.mysql() {
            "https://dev.mysql.com/doc/refman/8.4/en/server-system-variables.html\
             #sysvar_foreign_key_checks"
        } else {
            "https://www.postgresql.org/docs/current/sql-altertable.html\
             #SQL-ALTERTABLE-DESC-DISABLE-ENABLE-TRIGGER"
        };
        self.finding(
            "integrity-checks-off",
            if all && !self.mysql() {
                Severity::High
            } else {
                Severity::Medium
            },
            RiskCategory::Integrity,
            "",
        )
        .documentation_url(docs)
        .affected_objects(object.map(|t| format!("table:{t}")).into_iter().collect())
        .title(format!("{what} turns off integrity checks"))
        .description(if all {
            "Rows that violate a foreign key are accepted, and nothing checks them later."
        } else {
            "Changes made meanwhile skip what the trigger does, such as keeping a copy or a log."
        })
        .technical_explanation(if self.mysql() {
            "Turning the checks on again does not look at rows written in between. DROP TABLE also \
             succeeds while other tables still refer to the table."
        } else if all {
            "Foreign keys are enforced by internal triggers. Turning them on again does not look at \
             rows written in between."
        } else {
            "The trigger is off for every session, not only for the migration."
        })
        .operational_impact("The database no longer protects the data.")
        .production_impact("Wrong rows show up much later, when the cause is hard to find.")
        .estimated_lock(if self.postgres() && object.is_some() {
            "SHARE ROW EXCLUSIVE, brief: writes wait"
        } else {
            "None"
        })
        .estimated_runtime("Milliseconds")
        .rollback_difficulty(RollbackDifficulty::Manual)
        .safer_alternative(
            "Load the rows in an order that satisfies the foreign keys, parents first.",
        )
        .recommendation("Leave the checks on, or look for orphaned rows afterwards.")
        .confidence(0.9)
        .probability(0.4)
        .build()
    }

    /// MySQL FULLTEXT and SPATIAL indexes, which are not built online.
    pub fn fulltext_index(&self, table: &str) -> Finding {
        self.finding(
            "create-index-not-concurrent",
            Severity::High,
            RiskCategory::Locking,
            "sql-createindex.html",
        )
        .affected_objects(vec![format!("table:{table}")])
        .title(format!("FULLTEXT or SPATIAL index on {table}"))
        .description(format!(
            "Writes to `{table}` are blocked until the index is built."
        ))
        .technical_explanation(
            "Unlike ordinary secondary indexes, these do not allow concurrent writes during the \
             build. The first FULLTEXT index also rebuilds the table.",
        )
        .operational_impact("Writes queue up for the whole build.")
        .production_impact("Write latency spikes or timeouts on large tables.")
        .estimated_lock("SHARED for the whole build: writes blocked")
        .estimated_runtime("Proportional to table size")
        .rollback_difficulty(RollbackDifficulty::Automatic)
        .safer_alternative("Use gh-ost or pt-online-schema-change.")
        .recommendation("Build the index in a quiet period.")
        .build()
    }

    pub fn concurrently_in_transaction(&self, command: &str) -> Option<Finding> {
        if !self.postgres() || !self.file.in_transaction {
            return None;
        }
        Some(
            self.finding(
                "concurrently-in-transaction",
                Severity::High,
                RiskCategory::Compatibility,
                "sql-createindex.html#SQL-CREATEINDEX-CONCURRENTLY",
            )
            .title(format!("{command} CONCURRENTLY inside a transaction"))
            .description(if self.file.tool_transaction {
                "The migration tool runs the file in a transaction, where PostgreSQL rejects this \
                 statement."
            } else {
                "PostgreSQL rejects this statement inside a transaction block."
            })
            .technical_explanation(
                "Concurrent index operations commit several times and cannot be part of a \
                 surrounding transaction.",
            )
            .operational_impact("The migration aborts and rolls back.")
            .production_impact("The deployment fails.")
            .estimated_lock("None, the statement fails")
            .estimated_runtime("None, the statement fails")
            .rollback_difficulty(RollbackDifficulty::Automatic)
            .safer_alternative(if self.file.tool_transaction {
                "Move the statement to its own migration and turn the transaction of the tool off."
            } else {
                "Move the statement to its own migration without BEGIN/COMMIT."
            })
            .recommendation("Run it outside a transaction.")
            .confidence(0.99)
            .probability(1.0)
            .build(),
        )
    }

    pub fn unique_constraint(&self, table: &str, kind: &str) -> Finding {
        let long = self.postgres();
        self.finding(
            "add-unique-constraint",
            if long {
                Severity::High
            } else if kind == "PRIMARY KEY" {
                Severity::Medium
            } else {
                Severity::Low
            },
            if long {
                RiskCategory::Locking
            } else {
                RiskCategory::Integrity
            },
            "sql-altertable.html",
        )
        .affected_objects(vec![format!("table:{table}")])
        .title(format!("ADD {kind} on {table}"))
        .description(if long {
            format!("`{table}` is locked for reads and writes while the index is built.")
        } else {
            "The migration fails if the table contains duplicate values.".to_string()
        })
        .technical_explanation(
            "The constraint needs a unique index over all existing rows, built as part of the \
             statement.",
        )
        .operational_impact("The whole table is read.")
        .production_impact("Queries wait during the build; duplicates abort the migration.")
        .estimated_lock(if long {
            self.long_lock()
        } else {
            "Brief; writes continue during the build"
        })
        .estimated_runtime("Proportional to table size")
        .rollback_difficulty(RollbackDifficulty::Automatic)
        .safer_alternative(if long {
            "1. CREATE UNIQUE INDEX CONCURRENTLY idx ON ...\n\
             2. ALTER TABLE ... ADD CONSTRAINT ... USING INDEX idx"
        } else {
            "Remove duplicates in an earlier migration."
        })
        .recommendation("Check for duplicates first and build the index without blocking.")
        .build()
    }

    pub fn drop_constraint(
        &self,
        table: &str,
        name: &str,
        kind: Option<ConstraintKind>,
    ) -> Option<Finding> {
        let primary = kind == Some(ConstraintKind::PrimaryKey);
        let copies = primary && self.mysql();
        let (outline, now) = (&self.file.outline, self.file.position);
        let known = self.known.tables.get(without_public(table));
        let columns = known
            .and_then(|known| {
                let mut constraints = known.constraints.iter();
                constraints.find(|c| c.effective_name(table) == name)
            })
            .map_or(&[][..], |constraint| &constraint.columns);
        if outline.is_dropped(table, columns, now)
            || (!copies && outline.constraint_returns(table, name, now))
        {
            return None;
        }
        // PostgreSQL names primary keys `<table>_pkey` by default.
        let primary = primary || (kind.is_none() && name.to_lowercase().ends_with("_pkey"));
        let finding = self
            .finding(
                "drop-constraint",
                if primary {
                    Severity::High
                } else {
                    Severity::Medium
                },
                RiskCategory::Integrity,
                "sql-altertable.html",
            )
            .affected_objects(vec![format!("table:{table}")])
            .title(format!("DROP CONSTRAINT {name} on {table}"))
            .description(if primary && self.postgres() {
                "The database accepts duplicate rows, and if the table is published for logical \
             replication, every UPDATE and DELETE on it fails."
            } else {
                match kind {
                    Some(ConstraintKind::ForeignKey) => {
                        "The database accepts rows that refer to rows which do not exist."
                    }
                    Some(ConstraintKind::Unique) => {
                        "The database accepts duplicate values, and queries lose the index."
                    }
                    _ => "The database no longer rejects rows that violate the constraint.",
                }
            })
            .technical_explanation(if primary {
                "Without a primary key rows can be duplicated, lookups lose their index and \
             replication cannot identify rows."
            } else {
                "Invalid rows written meanwhile prevent the constraint from being added again."
            })
            .operational_impact(if copies {
                "The table is copied, since its rows are stored in primary key order."
            } else {
                "Short exclusive lock."
            })
            .production_impact("Invalid data can be stored without an error.")
            .estimated_lock(if copies {
                self.long_lock()
            } else {
                self.brief_lock()
            })
            .estimated_runtime(if copies {
                "Proportional to table size"
            } else {
                "Milliseconds"
            })
            .rollback_difficulty(RollbackDifficulty::Manual)
            .safer_alternative("Add the replacement constraint before dropping this one.")
            .recommendation("Confirm that the application does not rely on the constraint.")
            .probability(0.6)
            .build();
        Some(finding)
    }

    pub fn set_not_null(&self, table: &str, column: &str) -> Finding {
        let validated = self.file.validated.contains(table);
        self.finding(
            "set-not-null",
            if validated {
                Severity::Low
            } else {
                Severity::High
            },
            RiskCategory::Locking,
            "sql-altertable.html#SQL-ALTERTABLE-DESC-SET-DROP-NOT-NULL",
        )
        .affected_objects(vec![
            format!("column:{table}.{column}"),
            format!("table:{table}"),
        ])
        .title(format!("SET NOT NULL on {table}.{column}"))
        .description(if validated {
            "Fast if the constraint validated earlier in this file proves there are no NULLs."
                .to_string()
        } else {
            format!("`{table}` is locked while every row is checked for NULL.")
        })
        .technical_explanation(
            "PostgreSQL scans the table under an ACCESS EXCLUSIVE lock, unless a validated \
                 CHECK (column IS NOT NULL) constraint makes the scan unnecessary.",
        )
        .operational_impact("All queries on the table wait for the scan.")
        .production_impact("Fails if any row is NULL, and rejects inserts without a value.")
        .estimated_lock(if validated {
            self.brief_lock()
        } else {
            self.long_lock()
        })
        .estimated_runtime("Proportional to table size")
        .rollback_difficulty(RollbackDifficulty::Automatic)
        .safer_alternative(format!(
            "1. ALTER TABLE {table} ADD CONSTRAINT c CHECK ({column} IS NOT NULL) NOT VALID\n\
                 2. ALTER TABLE {table} VALIDATE CONSTRAINT c\n\
                 3. ALTER TABLE {table} ALTER COLUMN {column} SET NOT NULL\n\
                 4. ALTER TABLE {table} DROP CONSTRAINT c"
        ))
        .recommendation("Validate a CHECK constraint first (PostgreSQL 12 or newer).")
        .build()
    }

    /// The table is copied or rewritten under a lock.
    pub fn rewrite(&self, table: &str, action: &str, safer: &str) -> Finding {
        self.finding(
            "table-rewrite",
            Severity::High,
            RiskCategory::Downtime,
            "sql-altertable.html#SQL-ALTERTABLE-NOTES",
        )
        .affected_objects(vec![format!("table:{table}")])
        .title(format!("{action} rewrites {table}"))
        .description(format!(
            "Every row of `{table}` is written again while the table is locked."
        ))
        .technical_explanation(
            "The change cannot be done in the catalogue alone. The database writes a new copy of \
             the table and rebuilds its indexes.",
        )
        .operational_impact("Needs free disk space for a second copy and causes heavy I/O.")
        .production_impact("Queries on the table wait until the rewrite is done.")
        .estimated_lock(self.long_lock())
        .estimated_runtime("Proportional to table size")
        .rollback_difficulty(RollbackDifficulty::Manual)
        .safer_alternative(safer)
        .recommendation("Avoid the rewrite, or schedule it for a maintenance window.")
        .build()
    }

    /// The table is built again, but stays usable meanwhile.
    pub fn rebuild(&self, table: &str, action: &str) -> Finding {
        self.finding(
            "table-rewrite",
            Severity::Medium,
            RiskCategory::Performance,
            "",
        )
        .affected_objects(vec![format!("table:{table}")])
        .title(format!("{action} rebuilds {table}"))
        .description(format!(
            "Every row of `{table}` is written again. Reads and writes continue if it is an InnoDB \
             table without a FULLTEXT index."
        ))
        .technical_explanation(
            "InnoDB rebuilds the table in place. Tables of other engines, and those with a \
             FULLTEXT index, are copied while writes are blocked.",
        )
        .operational_impact("Needs free disk space for a second copy and causes heavy I/O.")
        .production_impact("Queries get slower, and replicas can fall behind.")
        .estimated_lock(self.brief_lock())
        .estimated_runtime("Proportional to table size")
        .rollback_difficulty(RollbackDifficulty::Automatic)
        .safer_alternative("Use gh-ost or pt-online-schema-change, which can be slowed down.")
        .recommendation("Add LOCK=NONE where possible and run it in a quiet period.")
        .confidence(0.8)
        .probability(0.6)
        .build()
    }

    pub fn maintenance(&self, command: &str, safer: &str, severity: Severity) -> Finding {
        self.finding(
            "blocking-maintenance",
            severity,
            RiskCategory::Locking,
            "explicit-locking.html",
        )
        .title(format!("{command} blocks queries"))
        .description("The command locks what it works on until it is finished.")
        .technical_explanation(
            "The non-concurrent form takes a lock that conflicts with normal queries.",
        )
        .operational_impact("Queries queue up behind the lock.")
        .production_impact("Timeouts on busy tables.")
        .estimated_lock("Held for the whole command")
        .estimated_runtime("Proportional to table size")
        .rollback_difficulty(RollbackDifficulty::Automatic)
        .safer_alternative(safer)
        .recommendation("Use the concurrent form, or run it in a maintenance window.")
        .build()
    }

    pub fn drop_partition(&self, table: &str) -> Finding {
        self.finding(
            "drop-partition",
            Severity::Critical,
            RiskCategory::DataLoss,
            "ddl-partitioning.html",
        )
        .affected_objects(vec![format!("table:{table}")])
        .title(format!("Partition of {table} is emptied or dropped"))
        .description("All rows in the partition are removed permanently.")
        .technical_explanation("The partition's storage is released without visiting its rows.")
        .operational_impact("Short exclusive lock on the table.")
        .production_impact("The data of the partition is gone.")
        .estimated_lock(self.brief_lock())
        .estimated_runtime("Short")
        .rollback_difficulty(RollbackDifficulty::Impossible)
        .safer_alternative("Move the partition to its own table and archive it first.")
        .recommendation("Archive the partition before removing it.")
        .confidence(0.97)
        .probability(1.0)
        .build()
    }

    /// MySQL moves the rows of a partition to others.
    pub fn partition_rebuild(&self, table: &str, action: &str) -> Finding {
        self.finding(
            "partition-change",
            Severity::High,
            RiskCategory::Locking,
            "",
        )
        .affected_objects(vec![format!("table:{table}")])
        .title(format!("{action} PARTITION on {table}"))
        .description(format!(
            "Writes to `{table}` wait until the rows of the partitions are copied."
        ))
        .technical_explanation(
            "The rows move to new partitions, which MySQL cannot do while others write.",
        )
        .operational_impact("Writes queue up for the whole copy.")
        .production_impact("Write timeouts, longer for large partitions.")
        .estimated_lock("Writes blocked while the partitions are copied")
        .estimated_runtime("Proportional to the size of the partitions")
        .rollback_difficulty(RollbackDifficulty::Manual)
        .safer_alternative("Add new partitions while they are still empty.")
        .recommendation("Split a partition before it holds rows, or in a quiet period.")
        .build()
    }

    pub fn partition_change(&self, table: &str, action: &str) -> Finding {
        self.finding(
            "partition-change",
            Severity::Medium,
            RiskCategory::Locking,
            "ddl-partitioning.html",
        )
        .affected_objects(vec![format!("table:{table}")])
        .title(format!("{action} PARTITION on {table}"))
        .description(if action == "ATTACH" {
            "The new partition is scanned under a lock unless a matching constraint exists."
        } else if action == "EXCHANGE" {
            "The rows of the partition and of the other table change places."
        } else {
            "Queries on the partitioned table wait while the partition is detached."
        })
        .technical_explanation(if action == "ATTACH" {
            "PostgreSQL checks that every row fits the partition bounds. A validated CHECK \
             constraint with the same bounds lets it skip the scan."
        } else if action == "EXCHANGE" {
            "Only the names change places, but every row of the other table is first checked \
             against the bounds of the partition."
        } else {
            "Without CONCURRENTLY, DETACH PARTITION needs an ACCESS EXCLUSIVE lock."
        })
        .operational_impact("Waits for running queries, and new ones queue behind it.")
        .production_impact("Short stalls, longer for large partitions.")
        .estimated_lock(self.brief_lock())
        .estimated_runtime("Milliseconds to minutes")
        .rollback_difficulty(RollbackDifficulty::Manual)
        .safer_alternative(if action == "ATTACH" {
            "Add and validate a CHECK constraint with the partition bounds first."
        } else if action == "EXCHANGE" {
            "Exchange with an empty table to take rows out of the partition."
        } else {
            "ALTER TABLE ... DETACH PARTITION ... CONCURRENTLY"
        })
        .recommendation("Set a lock_timeout and retry.")
        .confidence(0.85)
        .probability(0.6)
        .build()
    }
}

pub(crate) struct NewIndex {
    pub name: String,
    pub table: String,
    pub unique: bool,
    pub concurrent: bool,
    pub if_not_exists: bool,
    /// A column of the index is still NULL in every row.
    pub no_duplicates: bool,
}
