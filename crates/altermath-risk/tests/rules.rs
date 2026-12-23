//! One table of statements per topic, with the findings each must produce.

use std::collections::BTreeSet;

use altermath_core::DatabaseKind::{self, *};
use altermath_core::{Finding, RulesConfig, Severity};
use altermath_parser::MigrationInput;
use altermath_risk::RiskEngine;

fn analyze_with(config: RulesConfig, database: DatabaseKind, sql: &str) -> Vec<Finding> {
    let input = MigrationInput::from_sql(sql, database, "test.sql");
    RiskEngine::new(database, config).analyze_statements(&input.statements)
}

fn relaxed() -> RulesConfig {
    RulesConfig {
        require_if_exists: false,
        ..RulesConfig::default()
    }
}

/// Findings as `rule-id SEVERITY`, in order.
fn found(database: DatabaseKind, sql: &str) -> Vec<String> {
    describe(&analyze_with(relaxed(), database, sql))
}

fn describe(findings: &[Finding]) -> Vec<String> {
    findings
        .iter()
        .map(|f| format!("{} {}", f.rule_id, f.severity.as_str()))
        .collect()
}

#[track_caller]
fn check(database: DatabaseKind, cases: &[(&str, &[&str])]) {
    for (sql, expected) in cases {
        assert_eq!(&found(database, sql), expected, "{database:?}: {sql}");
    }
}

const POSTGRES: &[(&str, &[&str])] = &[
    // Data loss
    ("DROP TABLE a", &["drop-table CRITICAL"]),
    (
        "DROP TABLE a, b CASCADE",
        &["drop-table CRITICAL", "drop-table CRITICAL"],
    ),
    ("DROP SCHEMA s CASCADE", &["drop-schema CRITICAL"]),
    ("DROP DATABASE d", &["drop-schema CRITICAL"]),
    ("TRUNCATE a", &["truncate-table CRITICAL"]),
    (
        "TRUNCATE TABLE ONLY a RESTART IDENTITY",
        &["truncate-table CRITICAL"],
    ),
    ("DELETE FROM a", &["delete-without-where CRITICAL"]),
    (
        "DELETE FROM a WHERE true",
        &["delete-without-where CRITICAL"],
    ),
    (
        "DELETE FROM a WHERE 1 = 1",
        &["delete-without-where CRITICAL"],
    ),
    ("DELETE FROM a WHERE id = 1", &[]),
    ("UPDATE a SET x = 1", &["update-without-where HIGH"]),
    ("UPDATE a SET x = 1 WHERE id < 100", &[]),
    ("ALTER TABLE a DROP COLUMN x", &["drop-column CRITICAL"]),
    (
        "ALTER TABLE a DROP COLUMN x, DROP COLUMN y",
        &["drop-column CRITICAL", "drop-column CRITICAL"],
    ),
    // Other removed objects
    ("DROP VIEW v", &["drop-view MEDIUM"]),
    ("DROP VIEW v CASCADE", &["drop-view HIGH"]),
    ("DROP MATERIALIZED VIEW v", &["drop-view MEDIUM"]),
    ("DROP INDEX i", &["drop-index MEDIUM"]),
    ("DROP INDEX CONCURRENTLY i", &["drop-index MEDIUM"]),
    ("DROP TYPE t", &["drop-object MEDIUM"]),
    ("DROP TYPE t CASCADE", &["drop-object HIGH"]),
    ("DROP FUNCTION f(int)", &["drop-object MEDIUM"]),
    ("DROP TRIGGER tr ON a", &["drop-object MEDIUM"]),
    ("DROP EXTENSION hstore CASCADE", &["drop-object HIGH"]),
    (
        "ALTER TABLE a DROP CONSTRAINT c",
        &["drop-constraint MEDIUM"],
    ),
    (
        "ALTER TABLE a DROP CONSTRAINT a_pkey",
        &["drop-constraint HIGH"],
    ),
    // Names
    ("ALTER TABLE a RENAME TO b", &["rename-table HIGH"]),
    ("ALTER TABLE a SET SCHEMA s", &["rename-table HIGH"]),
    ("ALTER VIEW v RENAME TO w", &["rename-table HIGH"]),
    (
        "ALTER TABLE a RENAME COLUMN x TO y",
        &["rename-column HIGH"],
    ),
    ("ALTER TABLE a RENAME CONSTRAINT x TO y", &[]),
    // Columns
    ("ALTER TABLE a ADD COLUMN x INT", &[]),
    ("ALTER TABLE a ADD COLUMN x INT NOT NULL DEFAULT 0", &[]),
    (
        "ALTER TABLE a ADD COLUMN x TIMESTAMPTZ NOT NULL DEFAULT now()",
        &[],
    ),
    (
        "ALTER TABLE a ADD COLUMN x INT NOT NULL",
        &["add-not-null-column HIGH"],
    ),
    (
        "ALTER TABLE a ADD COLUMN x INT NOT NULL DEFAULT NULL",
        &["add-not-null-column HIGH"],
    ),
    (
        "ALTER TABLE a ADD COLUMN x UUID DEFAULT gen_random_uuid()",
        &["table-rewrite HIGH"],
    ),
    (
        "ALTER TABLE a ADD COLUMN x UUID NOT NULL \
         DEFAULT '00000000-0000-0000-0000-000000000001'::uuid",
        &[],
    ),
    (
        "ALTER TABLE a ADD COLUMN x TEXT DEFAULT gen_random_uuid()::text",
        &["table-rewrite HIGH"],
    ),
    (
        "ALTER TABLE a ADD COLUMN x BIGSERIAL",
        &["table-rewrite HIGH"],
    ),
    (
        "ALTER TABLE a ADD COLUMN x INT GENERATED ALWAYS AS IDENTITY",
        &["table-rewrite HIGH"],
    ),
    (
        "ALTER TABLE a ADD COLUMN x INT GENERATED ALWAYS AS (y * 2) STORED",
        &["table-rewrite HIGH"],
    ),
    (
        "ALTER TABLE a ADD COLUMN x INT UNIQUE",
        &["add-unique-constraint HIGH"],
    ),
    (
        "ALTER TABLE a ADD COLUMN x INT DEFAULT 1 REFERENCES b (id)",
        &["add-foreign-key MEDIUM"],
    ),
    // All rows are NULL, which PostgreSQL knows without a look at them.
    ("ALTER TABLE a ADD COLUMN x INT REFERENCES b (id)", &[]),
    (
        "ALTER TABLE a ADD COLUMN x INT CHECK (x > 0)",
        &["add-check-constraint MEDIUM"],
    ),
    (
        "ALTER TABLE a ALTER COLUMN x TYPE BIGINT",
        &["alter-column-type HIGH"],
    ),
    (
        "ALTER TABLE a ALTER COLUMN x SET NOT NULL",
        &["set-not-null HIGH"],
    ),
    ("ALTER TABLE a ALTER COLUMN x DROP NOT NULL", &[]),
    ("ALTER TABLE a ALTER COLUMN x SET DEFAULT 1", &[]),
    ("ALTER TABLE a ALTER COLUMN x DROP DEFAULT", &[]),
    (
        "ALTER TABLE a ADD COLUMN x INT DEFAULT 0 NOT NULL; \
         ALTER TABLE a ALTER COLUMN x DROP DEFAULT",
        &["drop-default MEDIUM"],
    ),
    (
        "ALTER TABLE a ADD COLUMN x INT DEFAULT 0 NOT NULL, ALTER COLUMN x DROP DEFAULT",
        &["drop-default MEDIUM"],
    ),
    // Inserts without the column store NULL, or belong to another column.
    (
        "ALTER TABLE a ADD COLUMN x INT DEFAULT 0; ALTER TABLE a ALTER COLUMN x DROP DEFAULT",
        &[],
    ),
    (
        "ALTER TABLE a ADD COLUMN x INT DEFAULT 0 NOT NULL; \
         ALTER TABLE b ALTER COLUMN x DROP DEFAULT; ALTER TABLE a ALTER COLUMN y DROP DEFAULT",
        &[],
    ),
    ("ALTER TABLE a ALTER COLUMN x SET STATISTICS 500", &[]),
    (
        "ALTER TABLE a MODIFY COLUMN x INT",
        &["unsupported-by-dialect HIGH"],
    ),
    // Constraints
    (
        "ALTER TABLE a ADD CONSTRAINT c FOREIGN KEY (x) REFERENCES b (id)",
        &["add-foreign-key MEDIUM"],
    ),
    (
        "ALTER TABLE a ADD CONSTRAINT c FOREIGN KEY (x) REFERENCES b (id) NOT VALID",
        &[],
    ),
    (
        "ALTER TABLE a ADD CONSTRAINT c CHECK (x > 0)",
        &["add-check-constraint HIGH"],
    ),
    (
        "ALTER TABLE a ADD CONSTRAINT c CHECK (x > 0) NOT VALID",
        &[],
    ),
    ("ALTER TABLE a VALIDATE CONSTRAINT c", &[]),
    (
        "ALTER TABLE a ADD CONSTRAINT c UNIQUE (x)",
        &["add-unique-constraint HIGH"],
    ),
    (
        "ALTER TABLE a ADD PRIMARY KEY (x)",
        &["add-unique-constraint HIGH"],
    ),
    ("ALTER TABLE a ADD CONSTRAINT c UNIQUE USING INDEX i", &[]),
    (
        "ALTER TABLE a ADD CONSTRAINT c EXCLUDE USING gist (x WITH &&)",
        &["add-unique-constraint HIGH"],
    ),
    // Indexes
    (
        "CREATE INDEX i ON a (x)",
        &["create-index-not-concurrent MEDIUM"],
    ),
    ("CREATE INDEX CONCURRENTLY i ON a (x)", &[]),
    ("CREATE INDEX CONCURRENTLY IF NOT EXISTS i ON a (x)", &[]),
    (
        "CREATE INDEX i ON a USING gin (x gin_trgm_ops)",
        &["create-index-not-concurrent MEDIUM"],
    ),
    (
        "CREATE UNIQUE INDEX CONCURRENTLY i ON a (x)",
        &["create-unique-index LOW"],
    ),
    (
        "CREATE UNIQUE INDEX i ON a (x)",
        &[
            "create-index-not-concurrent MEDIUM",
            "create-unique-index LOW",
        ],
    ),
    (
        "BEGIN; CREATE INDEX CONCURRENTLY i ON a (x); COMMIT",
        &["concurrently-in-transaction HIGH"],
    ),
    ("BEGIN; COMMIT; CREATE INDEX CONCURRENTLY i ON a (x)", &[]),
    // Table level changes
    ("ALTER TABLE a SET TABLESPACE fast", &["table-rewrite HIGH"]),
    ("ALTER TABLE a SET UNLOGGED", &["table-rewrite HIGH"]),
    ("ALTER TABLE a SET (fillfactor = 70)", &[]),
    ("ALTER TABLE a ENABLE ROW LEVEL SECURITY", &[]),
    ("ALTER TABLE a OWNER TO app", &[]),
    (
        "ALTER TABLE a ATTACH PARTITION p FOR VALUES FROM (1) TO (2)",
        &["partition-change MEDIUM"],
    ),
    (
        "ALTER TABLE a DETACH PARTITION p",
        &["partition-change MEDIUM"],
    ),
    ("ALTER TABLE a DETACH PARTITION p CONCURRENTLY", &[]),
    ("VACUUM a", &[]),
    ("VACUUM FULL a", &["table-rewrite HIGH"]),
    ("CLUSTER a USING i", &["table-rewrite HIGH"]),
    ("REINDEX TABLE a", &["blocking-maintenance HIGH"]),
    ("REINDEX TABLE CONCURRENTLY a", &[]),
    ("LOCK TABLE a", &["blocking-maintenance MEDIUM"]),
    (
        "REFRESH MATERIALIZED VIEW v",
        &["blocking-maintenance MEDIUM"],
    ),
    // Types
    ("ALTER TYPE t ADD VALUE 'x'", &["enum-value-added LOW"]),
    ("ALTER TYPE t RENAME VALUE 'x' TO 'y'", &["alter-type HIGH"]),
    // Harmless
    ("CREATE TABLE a (id INT PRIMARY KEY)", &[]),
    ("CREATE EXTENSION IF NOT EXISTS pgcrypto", &[]),
    ("CREATE TYPE t AS ENUM ('a', 'b')", &[]),
    ("COMMENT ON TABLE a IS 'DROP TABLE a'", &[]),
    ("GRANT SELECT ON a TO app", &[]),
    ("SET lock_timeout = '5s'", &[]),
    ("INSERT INTO a (x) VALUES (1)", &[]),
    ("SELECT 1", &[]),
    ("ANALYZE a", &[]),
    (
        "CREATE FUNCTION f() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN DELETE FROM a; RETURN NEW; END $$",
        &[],
    ),
    // Not understood
    (
        "DO $$ BEGIN PERFORM 1; END $$",
        &["unparsed-statement MEDIUM"],
    ),
    (
        "DO $$ BEGIN EXECUTE 'DROP TABLE a'; END $$",
        &["unparsed-statement HIGH"],
    ),
    ("ALTR TABLE a", &["unparsed-statement MEDIUM"]),
    (
        "ALTER TABLE a SET LOGGED, DROP COLUMN x",
        &["table-rewrite HIGH", "drop-column CRITICAL"],
    ),
];

const MYSQL: &[(&str, &[&str])] = &[
    (
        "ALTER TABLE a MODIFY COLUMN x BIGINT",
        &["alter-column-type HIGH"],
    ),
    (
        "ALTER TABLE a CHANGE COLUMN x x BIGINT",
        &["alter-column-type HIGH"],
    ),
    (
        "ALTER TABLE a CHANGE COLUMN x y BIGINT",
        &["alter-column-type HIGH", "rename-column HIGH"],
    ),
    ("RENAME TABLE a TO b", &["rename-table HIGH"]),
    (
        "RENAME TABLE a TO b, c TO d",
        &["rename-table HIGH", "rename-table HIGH"],
    ),
    (
        "ALTER TABLE a ADD COLUMN x INT NOT NULL",
        &["add-not-null-column LOW"],
    ),
    (
        "ALTER TABLE a ADD COLUMN x INT NOT NULL DEFAULT 0, ALGORITHM=INSTANT",
        &[],
    ),
    (
        "ALTER TABLE a ADD COLUMN x CHAR(36) DEFAULT (UUID())",
        &["table-rewrite HIGH"],
    ),
    (
        "ALTER TABLE a ADD UNIQUE KEY k (x)",
        &["add-unique-constraint LOW"],
    ),
    (
        "ALTER TABLE a ADD PRIMARY KEY (x)",
        &["add-unique-constraint MEDIUM"],
    ),
    (
        "ALTER TABLE `a` ADD COLUMN `x` INT DEFAULT 0 NOT NULL; \
         ALTER TABLE `a` ALTER COLUMN `x` DROP DEFAULT",
        &["drop-default MEDIUM"],
    ),
    ("ALTER TABLE a DROP PRIMARY KEY", &["drop-constraint HIGH"]),
    ("ALTER TABLE a ADD INDEX k (x)", &[]),
    (
        "ALTER TABLE a ADD FULLTEXT INDEX k (x)",
        &["create-index-not-concurrent MEDIUM"],
    ),
    (
        "CREATE FULLTEXT INDEX k ON a (x)",
        &["create-index-not-concurrent MEDIUM"],
    ),
    ("CREATE INDEX i ON a (x)", &[]),
    ("DROP INDEX i ON a", &["drop-index MEDIUM"]),
    ("ALTER TABLE a DROP INDEX i", &["drop-index MEDIUM"]),
    (
        "ALTER TABLE a DROP FOREIGN KEY f, ADD COLUMN x INT",
        &["drop-constraint MEDIUM"],
    ),
    (
        "ALTER TABLE a ADD CONSTRAINT c FOREIGN KEY (x) REFERENCES b (id)",
        &["add-foreign-key MEDIUM"],
    ),
    (
        "ALTER TABLE a ADD CONSTRAINT c CHECK (x > 0)",
        &["add-check-constraint MEDIUM"],
    ),
    ("ALTER TABLE a ENGINE=InnoDB", &["table-rewrite HIGH"]),
    (
        "ALTER TABLE a CONVERT TO CHARACTER SET utf8mb4",
        &["table-rewrite HIGH"],
    ),
    (
        "ALTER TABLE a DROP PARTITION p0",
        &["drop-partition CRITICAL"],
    ),
    (
        "ALTER TABLE a TRUNCATE PARTITION p0",
        &["drop-partition CRITICAL"],
    ),
    ("ALTER TABLE a AUTO_INCREMENT = 1000", &[]),
    ("DROP TEMPORARY TABLE a", &[]),
    ("DELETE FROM a LIMIT 100", &[]),
    // A new key column is numbered, so there are no duplicates.
    (
        "ALTER TABLE a ADD id INT AUTO_INCREMENT PRIMARY KEY",
        &["table-rewrite HIGH"],
    ),
    // The primary key is replaced, not lost.
    (
        "ALTER TABLE a DROP PRIMARY KEY, ADD PRIMARY KEY (x)",
        &["add-unique-constraint MEDIUM"],
    ),
    // The type of the new column stays the same.
    (
        "ALTER TABLE a ADD x INT; ALTER TABLE a MODIFY x INT NOT NULL",
        &["alter-column-type MEDIUM"],
    ),
    (
        "ALTER TABLE a ADD x INT; ALTER TABLE a MODIFY x BIGINT NOT NULL",
        &["alter-column-type HIGH"],
    ),
    // Syntax the parser does not know
    ("ALTER TABLE a RENAME b", &["rename-table HIGH"]),
    (
        "ALTER TABLE a MODIFY COLUMN IF EXISTS x INT AFTER y",
        &["alter-column-type HIGH"],
    ),
    (
        "CREATE OR REPLACE UNIQUE INDEX i ON a (x)",
        &["create-unique-index LOW"],
    ),
    // IGNORE deletes rows that are duplicates.
    (
        "ALTER IGNORE TABLE a ADD UNIQUE (x)",
        &["unparsed-statement HIGH"],
    ),
    // Statements chosen at run time
    (
        "SET @n = (SELECT COUNT(*) FROM information_schema.columns); \
         SET @s = IF(@n > 0, 'ALTER TABLE a DROP COLUMN x', 'SELECT 1'); \
         PREPARE s FROM @s; EXECUTE s; DEALLOCATE PREPARE s",
        &["drop-column CRITICAL"],
    ),
    (
        "SET @s = CONCAT('DROP TABLE ', @t); PREPARE s FROM @s; EXECUTE s",
        &["unparsed-statement MEDIUM"],
    ),
    // The table may exist already.
    (
        "SET @s = IF(@@version > 8, 'CREATE TABLE a (x INT)', 'SELECT 1'); PREPARE s FROM @s; \
         DROP TABLE a",
        &["drop-table CRITICAL"],
    ),
    // Procedures
    ("CALL p()", &["unparsed-statement MEDIUM"]),
    (
        "DROP PROCEDURE IF EXISTS p; \
         CREATE PROCEDURE p() BEGIN DELETE FROM a; END; \
         CALL p(); CALL p(); DROP PROCEDURE p",
        &["unparsed-statement HIGH"],
    ),
    ("CREATE PROCEDURE p() BEGIN SELECT 1; END; CALL p()", &[]),
    ("DROP PROCEDURE p", &["drop-object MEDIUM"]),
];

const SQLITE: &[(&str, &[&str])] = &[
    ("ALTER TABLE a ADD COLUMN x INTEGER", &[]),
    ("ALTER TABLE a ADD COLUMN x INTEGER NOT NULL DEFAULT 0", &[]),
    (
        "ALTER TABLE a ADD COLUMN x INTEGER NOT NULL",
        &["add-not-null-column HIGH"],
    ),
    (
        "ALTER TABLE a ADD COLUMN x TEXT DEFAULT CURRENT_TIMESTAMP",
        &["unsupported-by-dialect HIGH"],
    ),
    (
        "ALTER TABLE a ADD COLUMN x TEXT UNIQUE",
        &["unsupported-by-dialect HIGH"],
    ),
    (
        "ALTER TABLE a ADD CONSTRAINT c UNIQUE (x)",
        &["unsupported-by-dialect HIGH"],
    ),
    (
        "ALTER TABLE a DROP CONSTRAINT c",
        &["unsupported-by-dialect HIGH"],
    ),
    (
        "ALTER TABLE a ALTER COLUMN x SET NOT NULL",
        &["unsupported-by-dialect HIGH"],
    ),
    ("ALTER TABLE a DROP COLUMN x", &["drop-column CRITICAL"]),
    ("CREATE INDEX i ON a (x)", &[]),
    ("PRAGMA foreign_keys = OFF", &[]),
    ("VACUUM", &[]),
];

#[test]
fn postgresql_rules() {
    check(PostgreSQL, POSTGRES);
}

#[test]
fn mysql_rules() {
    check(MySQL, MYSQL);
    check(MariaDB, MYSQL);
}

#[test]
fn sqlite_rules() {
    check(SQLite, SQLITE);
}

/// Rules that need several statements or a special configuration.
const TESTED_ELSEWHERE: &[&str] = &["table-rebuild", "drop-without-if-exists"];

#[test]
fn every_rule_is_tested() {
    let tested: BTreeSet<&str> = [POSTGRES, MYSQL, SQLITE]
        .iter()
        .flat_map(|cases| cases.iter())
        .flat_map(|(_, expected)| expected.iter())
        .filter_map(|text| text.split(' ').next())
        .chain(TESTED_ELSEWHERE.iter().copied())
        .collect();
    let known: BTreeSet<&str> = altermath_core::RULES
        .iter()
        .map(|rule| rule.id)
        .filter(|id| !id.starts_with("diff-"))
        .collect();
    assert_eq!(tested, known);
}

#[test]
fn findings_are_complete() {
    for (database, cases) in [(PostgreSQL, POSTGRES), (MySQL, MYSQL), (SQLite, SQLITE)] {
        for (sql, _) in cases {
            for finding in analyze_with(RulesConfig::default(), database, sql) {
                assert_eq!(finding.file.as_deref(), Some("test.sql"));
                assert_eq!(finding.line, Some(1));
                assert_eq!(finding.database, database);
                assert!(!finding.sql_statement.is_empty());
                for text in [
                    &finding.title,
                    &finding.description,
                    &finding.technical_explanation,
                    &finding.operational_impact,
                    &finding.production_impact,
                    &finding.estimated_lock,
                    &finding.estimated_runtime,
                    &finding.recommendation,
                ] {
                    assert!(!text.is_empty(), "{}: {sql}", finding.rule_id);
                }
                assert!(finding.documentation_url.starts_with("https://"));
                assert!(finding.confidence > 0.0 && finding.probability > 0.0);
            }
        }
    }
}

#[test]
fn tables_created_in_the_same_file_are_exempt() {
    assert_eq!(
        found(
            PostgreSQL,
            "CREATE TABLE a (id INT);\n\
             ALTER TABLE a ADD COLUMN x INT NOT NULL;\n\
             ALTER TABLE a ADD COLUMN y INT DEFAULT 0 NOT NULL;\n\
             ALTER TABLE a ALTER COLUMN y DROP DEFAULT;\n\
             CREATE INDEX i ON a (id);\n\
             ALTER TABLE a ADD CONSTRAINT c CHECK (id > 0);\n\
             UPDATE a SET x = 1;\n\
             DROP TABLE a;"
        ),
        [""; 0]
    );
    assert_eq!(
        found(
            PostgreSQL,
            "CREATE TYPE t AS ENUM ('a'); ALTER TYPE t RENAME TO u;\n\
             CREATE VIEW v AS SELECT 1; DROP VIEW v;"
        ),
        [""; 0]
    );
    // Two different tables in PostgreSQL.
    assert_eq!(
        found(
            PostgreSQL,
            "CREATE TABLE \"Users\" (id INT); DROP TABLE users;"
        ),
        ["drop-table CRITICAL"]
    );
    // The table may already exist and be in use.
    assert_eq!(
        found(
            PostgreSQL,
            "CREATE TABLE IF NOT EXISTS a (id INT); CREATE INDEX i ON a (id);"
        ),
        ["create-index-not-concurrent MEDIUM"]
    );
}

#[test]
fn a_table_created_by_an_earlier_file_is_in_use() {
    let first = MigrationInput::from_sql("CREATE TABLE a (id INT)", PostgreSQL, "1.sql");
    let second = MigrationInput::from_sql("DROP TABLE a", PostgreSQL, "2.sql");
    let input = MigrationInput::merge(PostgreSQL, vec![first, second]);
    let findings = RiskEngine::new(PostgreSQL, relaxed()).analyze_statements(&input.statements);
    assert_eq!(describe(&findings), ["drop-table CRITICAL"]);
    assert_eq!(findings[0].file.as_deref(), Some("2.sql"));
    assert_eq!(findings[0].migration_step, 1);
}

#[test]
fn rebuilding_a_table_is_not_a_plain_drop() {
    assert_eq!(
        found(
            SQLite,
            "CREATE TABLE a_new (id INTEGER);\n\
             INSERT INTO a_new SELECT id FROM a;\n\
             DROP TABLE a;\n\
             ALTER TABLE a_new RENAME TO a;"
        ),
        ["table-rebuild MEDIUM"]
    );
}

#[test]
fn a_rebuild_needs_a_copy_of_the_rows() {
    // The old table is moved away first.
    let swap = "ALTER TABLE a RENAME TO a_old;\n\
                CREATE TABLE IF NOT EXISTS a (id INTEGER);\n\
                INSERT INTO a (id) SELECT id FROM a_old;\n\
                DROP TABLE a_old;";
    let findings = analyze_with(RulesConfig::default(), SQLite, swap);
    assert_eq!(describe(&findings), ["table-rebuild MEDIUM"]);
    assert_eq!(findings[0].title, "Rebuild of table a");

    // The rows wait in a temporary table.
    let restore = "CREATE TABLE IF NOT EXISTS t (id INTEGER);\n\
                   INSERT INTO t SELECT id FROM a;\n\
                   DROP TABLE a;\n\
                   CREATE TABLE a (id INTEGER);\n\
                   INSERT INTO a SELECT id FROM t;\n\
                   DROP TABLE t;";
    assert_eq!(found(SQLite, restore), ["table-rebuild MEDIUM"]);

    // Without a copy, or with one to another table, the rows are lost.
    for sql in [
        "CREATE TABLE b (id INTEGER); DROP TABLE a; ALTER TABLE b RENAME TO a;",
        "DROP TABLE a; CREATE TABLE a (id INTEGER);",
        "CREATE TABLE b (id INTEGER); INSERT INTO b SELECT id FROM a WHERE x;\n\
         DROP TABLE a; CREATE TABLE a (id INTEGER);",
    ] {
        assert_eq!(found(SQLite, sql), ["drop-table CRITICAL"], "{sql}");
    }
    // The backup is kept, so only the name is a problem.
    assert_eq!(
        found(
            SQLite,
            "ALTER TABLE a RENAME TO a_old; CREATE TABLE a (id INTEGER);"
        ),
        ["rename-table HIGH"]
    );
}

#[test]
fn filling_new_columns_loses_no_values() {
    for (database, sql, expected) in [
        (
            PostgreSQL,
            "ALTER TABLE a ADD COLUMN x INT; UPDATE a SET x = 1;",
            "update-without-where MEDIUM",
        ),
        (
            PostgreSQL,
            "ALTER TABLE a ADD COLUMN x INT; UPDATE a SET x = 1, y = 2;",
            "update-without-where HIGH",
        ),
        // The column may have been there before.
        (
            PostgreSQL,
            "ALTER TABLE a ADD COLUMN IF NOT EXISTS x INT; UPDATE a SET x = 1;",
            "update-without-where HIGH",
        ),
    ] {
        assert_eq!(found(database, sql), [expected], "{sql}");
    }
}

#[test]
fn objects_that_are_created_again_are_not_lost() {
    assert_eq!(
        found(SQLite, "DROP INDEX i; CREATE INDEX i ON a (x);"),
        [""; 0]
    );
    assert_eq!(
        found(PostgreSQL, "DROP VIEW v; CREATE VIEW v AS SELECT 1;"),
        [""; 0]
    );
    // CASCADE also removes objects that do not come back.
    assert_eq!(
        found(
            PostgreSQL,
            "DROP VIEW v CASCADE; CREATE VIEW v AS SELECT 1;"
        ),
        ["drop-view HIGH"]
    );
    // Functions can share a name.
    assert_eq!(
        found(
            PostgreSQL,
            "DROP FUNCTION f(int); CREATE FUNCTION f(text) RETURNS int AS 'SELECT 1' LANGUAGE sql;"
        ),
        ["drop-object MEDIUM"]
    );
}

#[test]
fn replacing_a_trigger_is_not_reported() {
    let create = "CREATE  TRIGGER tr AFTER UPDATE OF x ON a FOR EACH ROW EXECUTE FUNCTION f();";
    let drop = "DROP TRIGGER IF EXISTS tr ON a;";
    assert_eq!(found(PostgreSQL, &format!("{drop} {create}")), [""; 0]);
    // The trigger is gone in the end.
    assert_eq!(
        found(PostgreSQL, &format!("{drop} {create} {drop}")),
        ["drop-object MEDIUM"]
    );
    // Another table's trigger of the same name.
    assert_eq!(
        found(
            PostgreSQL,
            &format!("DROP TRIGGER IF EXISTS tr ON b; {create}")
        ),
        ["drop-object MEDIUM"]
    );
    assert_eq!(
        found(
            MySQL,
            "DROP TRIGGER tr; CREATE TRIGGER tr BEFORE INSERT ON a FOR EACH ROW SET NEW.x = 1;"
        ),
        [""; 0]
    );
}

#[test]
fn unique_column_with_one_default_for_all_rows() {
    let description = |sql| {
        analyze_with(relaxed(), PostgreSQL, sql)[0]
            .description
            .clone()
    };
    assert!(
        description("ALTER TABLE a ADD COLUMN x INT DEFAULT 1 UNIQUE")
            .contains("more than one row")
    );
    assert!(!description("ALTER TABLE a ADD COLUMN x INT UNIQUE").contains("more than one row"));
}

#[test]
fn validated_constraint_makes_set_not_null_cheap() {
    assert_eq!(
        found(
            PostgreSQL,
            "ALTER TABLE a ADD CONSTRAINT c CHECK (x IS NOT NULL) NOT VALID;\n\
             ALTER TABLE a VALIDATE CONSTRAINT c;\n\
             ALTER TABLE a ALTER COLUMN x SET NOT NULL;\n\
             ALTER TABLE b ALTER COLUMN x SET NOT NULL;"
        ),
        ["set-not-null LOW", "set-not-null HIGH"]
    );
}

#[test]
fn configuration_changes_severities() {
    let severity = |config, sql| analyze_with(config, PostgreSQL, sql)[0].severity;
    let config = || RulesConfig {
        disallow_drop_table: false,
        disallow_truncate: false,
        require_concurrent_index: true,
        ..RulesConfig::default()
    };
    assert_eq!(severity(config(), "DROP TABLE a"), Severity::High);
    assert_eq!(severity(config(), "TRUNCATE a"), Severity::High);
    assert_eq!(
        severity(config(), "CREATE INDEX i ON a (x)"),
        Severity::High
    );
}

#[test]
fn missing_if_exists_is_reported() {
    let ids = |database, sql| -> Vec<String> {
        analyze_with(RulesConfig::default(), database, sql)
            .into_iter()
            .map(|f| f.rule_id)
            .filter(|id| id == "drop-without-if-exists")
            .collect()
    };
    assert_eq!(ids(PostgreSQL, "DROP TABLE a, b").len(), 1);
    assert_eq!(ids(PostgreSQL, "DROP MATERIALIZED VIEW v").len(), 1);
    assert!(ids(PostgreSQL, "DROP TABLE IF EXISTS a").is_empty());
    assert!(ids(PostgreSQL, "DROP MATERIALIZED VIEW IF EXISTS v").is_empty());
    // MySQL has no DROP INDEX IF EXISTS.
    assert!(ids(MySQL, "DROP INDEX i ON a").is_empty());
}
