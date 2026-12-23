//! One table of statements per topic, with the findings each must produce.

use std::collections::BTreeSet;

use altermath_core::DatabaseKind::{self, *};
use altermath_core::{Finding, RulesConfig, Severity};
use altermath_parser::MigrationInput;
use altermath_risk::RiskEngine;
use altermath_schema::Schema;

fn analyze_with(config: RulesConfig, database: DatabaseKind, sql: &str) -> Vec<Finding> {
    let input = MigrationInput::from_sql(sql, database, "test.sql");
    RiskEngine::new(database, config).analyze_statements(&input.statements)
}

fn relaxed() -> RulesConfig {
    RulesConfig {
        require_if_exists: false,
        require_lock_timeout: false,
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
    ("DROP INDEX CONCURRENTLY i", &["drop-index LOW"]),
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
        &["add-foreign-key HIGH"],
    ),
    (
        "ALTER TABLE a ADD COLUMN x INT DEFAULT NULL REFERENCES b (id)",
        &["add-foreign-key HIGH"],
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
        &["add-foreign-key HIGH"],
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
        &["create-index-not-concurrent HIGH"],
    ),
    ("CREATE INDEX CONCURRENTLY i ON a (x)", &[]),
    (
        "CREATE INDEX CONCURRENTLY IF NOT EXISTS i ON a (x)",
        &["invalid-index-kept MEDIUM"],
    ),
    // The broken index is gone.
    (
        "DROP INDEX CONCURRENTLY IF EXISTS i; CREATE INDEX CONCURRENTLY IF NOT EXISTS i ON a (x)",
        &[],
    ),
    (
        "DROP INDEX CONCURRENTLY IF EXISTS s.i; CREATE INDEX CONCURRENTLY i ON s.a (x)",
        &[],
    ),
    (
        "CREATE INDEX i ON a USING gin (x gin_trgm_ops)",
        &["create-index-not-concurrent HIGH"],
    ),
    (
        "CREATE UNIQUE INDEX CONCURRENTLY i ON a (x)",
        &["create-unique-index LOW"],
    ),
    (
        "CREATE UNIQUE INDEX i ON a (x)",
        &[
            "create-index-not-concurrent HIGH",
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
    (
        "ALTER TABLE a ENABLE ROW LEVEL SECURITY",
        &["row-security-without-policy MEDIUM"],
    ),
    (
        "ALTER TABLE a ENABLE ROW LEVEL SECURITY; CREATE POLICY p ON public.a USING (true)",
        &[],
    ),
    (
        "CREATE TABLE a (id INT); ALTER TABLE a ENABLE ROW LEVEL SECURITY",
        &[],
    ),
    (
        "ALTER TABLE a DISABLE ROW LEVEL SECURITY",
        &["row-security-off HIGH"],
    ),
    (
        "DROP POLICY p ON a; CREATE POLICY p ON a USING (x > 0)",
        &[],
    ),
    (
        "DROP POLICY p ON a; CREATE POLICY p ON b USING (x > 0)",
        &["drop-object MEDIUM"],
    ),
    ("DROP POLICY p ON a; DROP TABLE a", &["drop-table CRITICAL"]),
    (
        "CREATE FUNCTION f() RETURNS INT LANGUAGE sql AS 'SELECT 1'; DROP FUNCTION f()",
        &[],
    ),
    (
        "BEGIN; ALTER TABLE a ADD CONSTRAINT c CHECK (x > 0) NOT VALID; \
         ALTER TABLE a VALIDATE CONSTRAINT c; COMMIT",
        &["validate-under-lock HIGH"],
    ),
    (
        "ALTER TABLE a ADD CONSTRAINT c CHECK (x > 0) NOT VALID; \
         ALTER TABLE a VALIDATE CONSTRAINT c",
        &[],
    ),
    (
        "BEGIN; ALTER TABLE a ADD CONSTRAINT c CHECK (x > 0) NOT VALID; COMMIT; \
         BEGIN; ALTER TABLE a VALIDATE CONSTRAINT c; COMMIT",
        &[],
    ),
    (
        "SET statement_timeout = '5min'; CREATE INDEX CONCURRENTLY i ON a (x)",
        &["timeout-cancels-build MEDIUM"],
    ),
    (
        "SET lock_timeout = '5s'; CREATE INDEX CONCURRENTLY i ON a (x)",
        &["timeout-cancels-build LOW"],
    ),
    (
        "SET lock_timeout = '5s'; SET lock_timeout = 0; CREATE INDEX CONCURRENTLY i ON a (x)",
        &[],
    ),
    (
        "SET statement_timeout = '2h'; CREATE INDEX CONCURRENTLY i ON a (x)",
        &[],
    ),
    (
        "SET lock_timeout = '5s'; DROP INDEX CONCURRENTLY IF EXISTS i; \
         CREATE INDEX CONCURRENTLY i ON a (x)",
        &[],
    ),
    ("ALTER TABLE a ADD COLUMN x JSON", &["json-column LOW"]),
    ("ALTER TABLE a ADD COLUMN x JSONB", &[]),
    (
        "DO $$ DECLARE q TEXT; BEGIN SELECT x INTO q FROM a; EXECUTE q; END $$",
        &["unparsed-statement MEDIUM"],
    ),
    (
        "DO $$ DECLARE r RECORD; BEGIN FOR r IN SELECT x FROM a LOOP EXECUTE r.x; END LOOP; END $$",
        &["unparsed-statement MEDIUM"],
    ),
    ("PREPARE p AS SELECT 1; EXECUTE p", &[]),
    (
        "CREATE TABLE a (id INT PRIMARY KEY, b_id INT REFERENCES b (id) ON DELETE CASCADE)",
        &["foreign-key-without-index LOW"],
    ),
    (
        "CREATE TABLE a (id INT PRIMARY KEY, b_id INT REFERENCES b (id))",
        &[],
    ),
    (
        "CREATE TABLE a (id INT PRIMARY KEY, b_id INT REFERENCES b (id) ON DELETE CASCADE); \
         CREATE INDEX i ON a (b_id)",
        &[],
    ),
    (
        "CREATE TABLE a (b_id INT REFERENCES b (id) ON DELETE CASCADE, c_id INT, PRIMARY KEY (b_id, c_id))",
        &[],
    ),
    (
        "CREATE TABLE a (id INT PRIMARY KEY, b_id INT REFERENCES b (id) ON DELETE CASCADE); \
         CREATE INDEX i ON a (b_id) WHERE (b_id IS NOT NULL)",
        &[],
    ),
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
    (
        "BEGIN; ALTER TYPE t ADD VALUE 'x'; UPDATE a SET s = 'x' WHERE id = 1; COMMIT",
        &["enum-value-added LOW", "enum-value-in-transaction HIGH"],
    ),
    (
        "ALTER TYPE t ADD VALUE 'x'; UPDATE a SET s = 'x' WHERE id = 1",
        &["enum-value-added LOW"],
    ),
    (
        "BEGIN; ALTER TYPE t ADD VALUE 'x'; COMMIT; UPDATE a SET s = 'x' WHERE id = 1",
        &["enum-value-added LOW"],
    ),
    (
        "BEGIN; ALTER TYPE t ADD VALUE 'x'; ALTER TYPE t ADD VALUE 'y' AFTER 'x'; \
         COMMENT ON TYPE t IS 'x'; COMMIT",
        &["enum-value-added LOW", "enum-value-added LOW"],
    ),
    // Integrity
    (
        "ALTER TABLE a DISABLE TRIGGER ALL",
        &["integrity-checks-off HIGH"],
    ),
    (
        "ALTER TABLE a DISABLE TRIGGER USER",
        &["integrity-checks-off MEDIUM"],
    ),
    ("ALTER TABLE a ENABLE TRIGGER ALL", &[]),
    (
        "SET session_replication_role = replica; INSERT INTO a SELECT 1; \
         SET session_replication_role = DEFAULT",
        &["integrity-checks-off HIGH"],
    ),
    // PostgreSQL 18
    ("ALTER TABLE a ADD CONSTRAINT c NOT NULL x NOT VALID", &[]),
    (
        "ALTER TABLE a ADD CONSTRAINT c NOT NULL x",
        &["set-not-null HIGH"],
    ),
    // Transactions
    (
        "BEGIN; ALTER TABLE a ADD COLUMN x INT; UPDATE a SET y = 1 WHERE y IS NULL; COMMIT",
        &["backfill-under-lock MEDIUM"],
    ),
    (
        "BEGIN; ALTER TABLE a ADD COLUMN x INT; UPDATE a SET y = 1; COMMIT",
        &["update-without-where HIGH", "backfill-under-lock HIGH"],
    ),
    (
        "BEGIN; ALTER TABLE a ADD COLUMN x INT; INSERT INTO b (x) SELECT x FROM a; COMMIT",
        &["backfill-under-lock HIGH"],
    ),
    (
        "BEGIN; ALTER TABLE a ADD COLUMN x INT; COMMIT; UPDATE a SET y = 1 WHERE y IS NULL",
        &[],
    ),
    (
        "BEGIN; ALTER TABLE a ADD COLUMN x INT; UPDATE a SET y = 1 WHERE id = 7; COMMIT",
        &[],
    ),
    // Nothing is locked yet, or only a new table.
    (
        "BEGIN; UPDATE a SET y = 1 WHERE y IS NULL; ALTER TABLE a ADD COLUMN x INT; COMMIT",
        &[],
    ),
    (
        "BEGIN; CREATE TABLE c (x INT); UPDATE a SET y = 1 WHERE y IS NULL; COMMIT",
        &[],
    ),
    (
        "BEGIN; ALTER TABLE a ADD COLUMN x INT; ALTER TABLE b ADD COLUMN x INT; \
         ALTER TABLE c ADD COLUMN x INT; ALTER TABLE d ADD COLUMN x INT; COMMIT",
        &["many-tables-locked MEDIUM"],
    ),
    (
        "BEGIN; ALTER TABLE a ADD COLUMN x INT; ALTER TABLE a ADD COLUMN y INT; \
         ALTER TABLE b ADD COLUMN x INT; ALTER TABLE c VALIDATE CONSTRAINT k; COMMIT",
        &[],
    ),
    (
        "ALTER TABLE a ADD COLUMN x INT; ALTER TABLE b ADD COLUMN x INT; \
         ALTER TABLE c ADD COLUMN x INT",
        &[],
    ),
    ("ALTER TYPE t RENAME VALUE 'x' TO 'y'", &["alter-type HIGH"]),
    // The table or the constraint has a successor, or nothing is left to protect.
    (
        "ALTER TABLE a DROP CONSTRAINT f; ALTER TABLE a ADD CONSTRAINT f CHECK (x > 0) NOT VALID",
        &[],
    ),
    (
        "ALTER TABLE a DROP CONSTRAINT f, ADD CONSTRAINT f CHECK (x > 0) NOT VALID",
        &[],
    ),
    (
        "ALTER TABLE a DROP CONSTRAINT f; DROP TABLE a",
        &["drop-table CRITICAL"],
    ),
    (
        "ALTER TABLE a ADD CONSTRAINT g CHECK (x > 0) NOT VALID; ALTER TABLE a DROP CONSTRAINT f",
        &["drop-constraint MEDIUM"],
    ),
    // Prisma replaces a type to remove values.
    (
        "CREATE TYPE t_new AS ENUM ('x'); ALTER TYPE s.t RENAME TO t_old; \
         ALTER TYPE t_new RENAME TO t; DROP TYPE s.t_old",
        &[],
    ),
    (
        "ALTER TYPE t RENAME TO t_old; CREATE TYPE t AS ENUM ('x'); DROP TYPE t_old",
        &[],
    ),
    (
        "ALTER TYPE t RENAME TO t_old; DROP TYPE t_old",
        &["alter-type HIGH", "drop-object MEDIUM"],
    ),
    // WITH in front of a change
    (
        "WITH b AS (SELECT id FROM c WHERE x = 1) DELETE FROM a WHERE id IN (SELECT id FROM b)",
        &[],
    ),
    (
        "WITH b AS (SELECT id FROM c WHERE x = 1) DELETE FROM a",
        &["delete-without-where CRITICAL"],
    ),
    (
        "WITH b AS (DELETE FROM a RETURNING *) INSERT INTO c SELECT * FROM b",
        &["delete-without-where CRITICAL"],
    ),
    (
        "WITH b AS MATERIALIZED (SELECT 1) UPDATE a SET x = (SELECT y FROM c WHERE z = 1)",
        &["update-without-where HIGH"],
    ),
    (
        "BEGIN; ALTER TABLE a ADD x INT; WITH b AS (SELECT 1) UPDATE a SET y = 1 WHERE z = 2",
        &["backfill-under-lock MEDIUM"],
    ),
    (
        "ALTER TABLE a ALTER CONSTRAINT f DEFERRABLE INITIALLY DEFERRED",
        &[],
    ),
    (
        "ALTER TABLE a ALTER CONSTRAINT f ENFORCED",
        &["unparsed-statement MEDIUM"],
    ),
    (
        "ALTER TABLE a ADD CONSTRAINT f FOREIGN KEY (b_id) REFERENCES b NOT ENFORCED",
        &[],
    ),
    (
        "ALTER TABLE a ADD CONSTRAINT f FOREIGN KEY (b_id) REFERENCES b",
        &["add-foreign-key HIGH"],
    ),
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
    // Blocks
    ("DO $$ BEGIN PERFORM 1; END $$", &[]),
    (
        "DO $$ BEGIN EXECUTE 'DROP TABLE a'; END $$",
        &["drop-table CRITICAL"],
    ),
    (
        "DO $$ BEGIN IF x THEN CREATE TABLE a (x INT); END IF; END $$; CREATE INDEX i ON a (x)",
        &[],
    ),
    // A block is a transaction of its own.
    (
        "DO $$ BEGIN CREATE INDEX CONCURRENTLY i ON a (x); END $$; \
         CREATE INDEX CONCURRENTLY i ON a (x)",
        &["concurrently-in-transaction HIGH"],
    ),
    (
        "DO $$ BEGIN ALTER TABLE a ADD x INT; UPDATE a SET y = 1 WHERE z = 1; END $$",
        &["backfill-under-lock MEDIUM"],
    ),
    (
        "DO $$ BEGIN ALTER TABLE a ADD x INT; END $$; UPDATE a SET y = 1 WHERE z = 1",
        &[],
    ),
    // Not understood
    (
        "DO $$ BEGIN EXECUTE 'DROP TABLE ' || f(x); END $$",
        &["unparsed-statement HIGH"],
    ),
    (
        "DO $$ BEGIN PERFORM 1; END $$ LANGUAGE plpython3u",
        &["unparsed-statement MEDIUM"],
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
        &["add-not-null-column MEDIUM"],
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
        &["create-index-not-concurrent HIGH"],
    ),
    (
        "CREATE FULLTEXT INDEX k ON a (x)",
        &["create-index-not-concurrent HIGH"],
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
        &["add-foreign-key HIGH"],
    ),
    (
        "ALTER TABLE a ADD CONSTRAINT c CHECK (x > 0)",
        &["add-check-constraint HIGH"],
    ),
    // Rebuilt while the table stays in use
    ("ALTER TABLE a ENGINE=InnoDB", &["table-rewrite MEDIUM"]),
    ("ALTER TABLE a FORCE", &["table-rewrite MEDIUM"]),
    (
        "ALTER TABLE a ROW_FORMAT=DYNAMIC",
        &["table-rewrite MEDIUM"],
    ),
    ("OPTIMIZE TABLE a", &["table-rewrite MEDIUM"]),
    ("ALTER TABLE a ENGINE=MyISAM", &["table-rewrite HIGH"]),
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
    (
        "ALTER TABLE a PARTITION BY HASH (id) PARTITIONS 4",
        &["table-rewrite HIGH"],
    ),
    ("ALTER TABLE a REMOVE PARTITIONING", &["table-rewrite HIGH"]),
    (
        "ALTER TABLE a ADD PARTITION (PARTITION p3 VALUES LESS THAN (30))",
        &[],
    ),
    (
        "ALTER TABLE a REORGANIZE PARTITION p1 INTO (PARTITION p0 VALUES LESS THAN (5))",
        &["partition-change HIGH"],
    ),
    (
        "ALTER TABLE a EXCHANGE PARTITION p1 WITH TABLE b",
        &["partition-change MEDIUM"],
    ),
    // The statement fails instead of blocking the table.
    (
        "ALTER TABLE a MODIFY x BIGINT, ALGORITHM=INPLACE, LOCK=NONE",
        &[],
    ),
    (
        "ALTER TABLE a ALGORITHM=INPLACE, LOCK=NONE, ADD COLUMN x INT",
        &[],
    ),
    (
        "ALTER TABLE a DROP COLUMN x, LOCK=NONE",
        &["drop-column CRITICAL"],
    ),
    (
        "ALTER TABLE a ADD FULLTEXT INDEX k (x), ALGORITHM=INPLACE",
        &["create-index-not-concurrent HIGH"],
    ),
    // It blocks although it might not have to.
    (
        "ALTER TABLE a ADD COLUMN x INT, ALGORITHM=COPY",
        &["table-rewrite HIGH"],
    ),
    (
        "ALTER TABLE a CONVERT TO CHARACTER SET utf8mb4, ALGORITHM=COPY",
        &["table-rewrite HIGH"],
    ),
    (
        "CREATE INDEX i ON a (x) LOCK=SHARED",
        &["blocking-maintenance HIGH"],
    ),
    ("ALTER TABLE a ALTER INDEX i INVISIBLE", &[]),
    ("ALTER TABLE a DEFAULT CHARACTER SET utf8mb4", &[]),
    ("ALTER TABLE a ADD COLUMN x INT INVISIBLE", &[]),
    ("ALTER TABLE a ADD INDEX i ((lower(x)))", &[]),
    ("LOAD DATA INFILE 'x' INTO TABLE a", &[]),
    // Integrity
    (
        "SET FOREIGN_KEY_CHECKS = 0; ALTER TABLE a ADD FOREIGN KEY (x) REFERENCES b (id); \
         SET FOREIGN_KEY_CHECKS = 1",
        &["integrity-checks-off MEDIUM"],
    ),
    (
        "SET @old = @@FOREIGN_KEY_CHECKS, FOREIGN_KEY_CHECKS = 0; INSERT INTO a VALUES (1)",
        &["integrity-checks-off MEDIUM"],
    ),
    (
        "SET FOREIGN_KEY_CHECKS = 0; CREATE TABLE a (x INT); SET FOREIGN_KEY_CHECKS = 1",
        &[],
    ),
    ("SET FOREIGN_KEY_CHECKS = 1; INSERT INTO a VALUES (1)", &[]),
    // Transactions
    (
        "START TRANSACTION; INSERT INTO a VALUES (1); ALTER TABLE a ADD COLUMN x INT; \
         ALTER TABLE a ADD COLUMN y INT; COMMIT",
        &["implicit-commit MEDIUM"],
    ),
    ("BEGIN; ALTER TABLE a ADD COLUMN x INT; COMMIT", &[]),
    (
        "START TRANSACTION; INSERT INTO a VALUES (1); COMMIT; ALTER TABLE a ADD COLUMN x INT",
        &[],
    ),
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
        &["delete-without-where CRITICAL"],
    ),
    ("CREATE PROCEDURE p() BEGIN SELECT 1; END; CALL p()", &[]),
    ("DROP PROCEDURE p", &["drop-object MEDIUM"]),
];

/// Where the two differ: MySQL, then MariaDB.
const MYSQL_OR_MARIADB: &[(&str, &[&str], &[&str])] = &[
    (
        "ALTER TABLE a ADD COLUMN x INT CHECK (x > 0)",
        &["add-check-constraint HIGH"],
        &[],
    ),
    // MySQL ignores the reference.
    (
        "ALTER TABLE a ADD COLUMN x INT REFERENCES b (id)",
        &[],
        &["add-foreign-key HIGH"],
    ),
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
    for (sql, mysql, mariadb) in MYSQL_OR_MARIADB {
        check(MySQL, &[(sql, mysql)]);
        check(MariaDB, &[(sql, mariadb)]);
    }
}

#[test]
fn sqlite_rules() {
    check(SQLite, SQLITE);
}

/// Rules that need several statements or a special configuration.
const TESTED_ELSEWHERE: &[&str] = &[
    "table-rebuild",
    "drop-without-if-exists",
    "missing-lock-timeout",
    // In the engine, which applies the comments.
    "unused-ignore",
];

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
    assert_eq!(
        found(
            PostgreSQL,
            "CREATE TABLE a (id INT); DROP TABLE public.a; CREATE VIEW public.v AS SELECT 1; \
             DROP VIEW v;"
        ),
        [""; 0]
    );
    // The table can only exist if the file runs again. That is no reason to
    // delete data.
    let create = "CREATE TABLE IF NOT EXISTS a (id INT); CREATE INDEX i ON a (id); \
                  ALTER TABLE public.a ALTER id SET NOT NULL, DROP x; DELETE FROM a;";
    let lost = ["drop-column CRITICAL", "delete-without-where CRITICAL"];
    assert_eq!(found(PostgreSQL, create), lost);
    let block =
        "DO $$ BEGIN IF NOT EXISTS (SELECT 1) THEN CREATE TABLE a (id INT); END IF; END $$; \
                 CREATE INDEX i ON a (id);";
    assert_eq!(found(PostgreSQL, block), [""; 0]);
    // An earlier migration creates it.
    let index = "CREATE TABLE IF NOT EXISTS a (id INT); CREATE INDEX i ON a (id);";
    assert_eq!(
        after(PostgreSQL, "CREATE TABLE a (id INT);", index),
        ["create-index-not-concurrent HIGH"]
    );
}

#[test]
fn python_steps_of_django_are_reported() {
    let sql = "BEGIN;\n--\n-- Raw Python operation\n--\n\
               -- THIS OPERATION CANNOT BE WRITTEN AS SQL\nCOMMIT;";
    let findings = analyze_with(relaxed(), PostgreSQL, sql);
    assert_eq!(describe(&findings), ["unparsed-statement MEDIUM"]);
    assert_eq!(findings[0].line, Some(5));
    assert!(findings[0].description.contains("Python"));

    // The code may have filled the column with duplicates.
    let sql = "ALTER TABLE a ADD COLUMN x TEXT;\n\
               -- THIS OPERATION CANNOT BE WRITTEN AS SQL\n\
               CREATE UNIQUE INDEX CONCURRENTLY i ON a (x);";
    assert_eq!(
        found(PostgreSQL, sql),
        ["unparsed-statement MEDIUM", "create-unique-index LOW"]
    );
}

#[test]
fn a_partition_filled_before_it_is_attached_is_scanned() {
    let attach = "ALTER TABLE a ATTACH PARTITION p FOR VALUES FROM (1) TO (2);";
    let create = "CREATE TABLE p (LIKE a);";
    assert_eq!(found(PostgreSQL, &format!("{create} {attach}")), [""; 0]);
    assert_eq!(
        found(
            PostgreSQL,
            &format!("{create} INSERT INTO p SELECT * FROM b; {attach}")
        ),
        ["partition-change MEDIUM"]
    );
}

#[test]
fn new_columns_have_no_duplicates() {
    let add = "ALTER TABLE a ADD COLUMN x TEXT;";
    let index = "CREATE UNIQUE INDEX CONCURRENTLY i ON a (x);";
    assert_eq!(found(PostgreSQL, &format!("{add} {index}")), [""; 0]);
    for sql in [
        format!("{add} UPDATE a SET x = y WHERE id < 9; {index}"),
        format!("{add} WITH b AS (SELECT 1) UPDATE a SET x = y WHERE id < 9; {index}"),
        format!("ALTER TABLE a ADD COLUMN x TEXT DEFAULT 'a'; {index}"),
        format!("ALTER TABLE b ADD COLUMN x TEXT; {index}"),
        format!("ALTER TABLE a ADD COLUMN IF NOT EXISTS x TEXT; {index}"),
        format!("{add} CREATE UNIQUE INDEX CONCURRENTLY i ON a (x) NULLS NOT DISTINCT"),
    ] {
        assert_eq!(
            found(PostgreSQL, &sql),
            ["create-unique-index LOW"],
            "{sql}"
        );
    }
}

#[test]
fn constraints_of_the_same_file_protected_nothing_yet() {
    let add = "ALTER TABLE a ADD CONSTRAINT c CHECK (x > 0) NOT VALID;";
    assert_eq!(
        found(
            PostgreSQL,
            &format!("{add} ALTER TABLE a DROP CONSTRAINT c;")
        ),
        [""; 0]
    );
    assert_eq!(
        found(
            PostgreSQL,
            &format!("{add} ALTER TABLE b DROP CONSTRAINT c;")
        ),
        ["drop-constraint MEDIUM"]
    );
}

/// How often the rule reports, with the default configuration.
fn timeouts(database: DatabaseKind, sql: &str) -> usize {
    analyze_with(RulesConfig::default(), database, sql)
        .iter()
        .filter(|f| f.rule_id == "missing-lock-timeout")
        .count()
}

#[test]
fn waiting_without_a_limit_is_reported_once() {
    let alter = "ALTER TABLE a ADD COLUMN x INT;";
    for sql in [
        alter.to_string(),
        format!("{alter} ALTER TABLE b ADD COLUMN x INT;"),
        format!("{alter} SET lock_timeout = '5s';"),
        format!("SET lock_timeout = 0; {alter}"),
        format!("SET lock_timeout = '0s'; {alter}"),
        format!("SET lock_timeout = '5s'; RESET lock_timeout; {alter}"),
        format!("SET lock_timeout = '5s'; SET lock_timeout TO DEFAULT; {alter}"),
        format!("BEGIN; SET LOCAL lock_timeout = '5s'; COMMIT; {alter}"),
        "CREATE TABLE b (x INT REFERENCES a (id)); DROP INDEX i;".to_string(),
        "DROP TABLE a".to_string(),
        "CREATE INDEX i ON a (x)".to_string(),
    ] {
        assert_eq!(timeouts(PostgreSQL, &sql), 1, "{sql}");
    }
    for sql in [
        format!("SET lock_timeout = '5s'; {alter}"),
        format!("SET lock_timeout TO 500; {alter}"),
        format!("SET SESSION statement_timeout = '1min'; {alter}"),
        format!("BEGIN; SET LOCAL lock_timeout = '5s'; {alter} COMMIT;"),
        format!("SELECT set_config('lock_timeout', '5s', false); {alter}"),
        format!("SELECT pg_catalog.set_config('lock_timeout', '5s', false); {alter}"),
        format!("CREATE TABLE a (y INT); {alter}"),
        "ALTER TABLE a VALIDATE CONSTRAINT c".to_string(),
        "ALTER TABLE a SET (fillfactor = 70)".to_string(),
        "ALTER TABLE a ALTER COLUMN x SET STATISTICS 500".to_string(),
        "ALTER TABLE a DETACH PARTITION p CONCURRENTLY".to_string(),
        "CREATE INDEX CONCURRENTLY i ON a (x)".to_string(),
        "UPDATE a SET x = 1 WHERE y = 2".to_string(),
    ] {
        assert_eq!(timeouts(PostgreSQL, &sql), 0, "{sql}");
    }

    assert_eq!(timeouts(MySQL, alter), 1);
    for sql in [
        format!("SET SESSION lock_wait_timeout = 5; {alter}"),
        format!("SET @@session.lock_wait_timeout = 5; {alter}"),
    ] {
        assert_eq!(timeouts(MySQL, &sql), 0, "{sql}");
    }
    assert_eq!(
        timeouts(MariaDB, "ALTER TABLE a WAIT 5 ADD COLUMN x INT"),
        0
    );
    // SQLite has one writer at a time and no queue.
    assert_eq!(timeouts(SQLite, alter), 0);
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
        ["set-not-null HIGH"]
    );
    let set = "ALTER TABLE a ALTER COLUMN x SET NOT NULL;";
    // The definition is in an earlier file.
    assert_eq!(
        found(
            PostgreSQL,
            &format!("ALTER TABLE a VALIDATE CONSTRAINT c; {set}")
        ),
        ["set-not-null LOW"]
    );
    for sql in [
        // Another column
        format!("ALTER TABLE a ADD CONSTRAINT c CHECK (y IS NOT NULL); {set}"),
        // Not checked, or gone again
        format!("ALTER TABLE a ADD CONSTRAINT c CHECK (x IS NOT NULL) NOT VALID; {set}"),
        format!(
            "ALTER TABLE a ADD CONSTRAINT c CHECK (x IS NOT NULL) NOT VALID; \
             ALTER TABLE a VALIDATE CONSTRAINT c; ALTER TABLE a DROP CONSTRAINT c; {set}"
        ),
    ] {
        let found = found(PostgreSQL, &sql);
        assert_eq!(found.last().unwrap(), "set-not-null HIGH", "{sql}");
    }
}

/// Findings of the second file, which runs after the first.
fn after(database: DatabaseKind, earlier: &str, sql: &str) -> Vec<String> {
    let earlier = MigrationInput::from_sql(earlier, database, "1.sql");
    let input = MigrationInput::from_sql(sql, database, "2.sql");
    let mut known = Schema::default();
    for statement in &earlier.statements {
        known.replay(statement);
    }
    let engine = RiskEngine::new(database, relaxed());
    describe(&engine.analyze_after(&mut known, &input.statements))
}

#[test]
fn time_zones_decide_what_a_change_costs() {
    let create = "CREATE TABLE a (x TIMESTAMP(3), y TIMESTAMPTZ, z DATE);";
    let (nothing, unknown, rewrite) = (
        &[][..],
        &["alter-column-type MEDIUM"][..],
        &["alter-column-type HIGH"][..],
    );
    let change = "ALTER TABLE a ALTER x TYPE TIMESTAMPTZ;";
    for (sql, expected) in [
        (change.to_string(), unknown),
        (format!("SET timezone = 'UTC'; {change}"), nothing),
        (format!("SET TIME ZONE 'UTC'; {change}"), nothing),
        (
            format!("SET timezone TO 'Europe/Berlin'; {change}"),
            unknown,
        ),
        (
            format!("SET timezone = 'UTC'; RESET timezone; {change}"),
            unknown,
        ),
        (
            format!("BEGIN; SET LOCAL timezone = 'UTC'; {change} COMMIT;"),
            nothing,
        ),
        (
            format!("BEGIN; SET LOCAL timezone = 'UTC'; COMMIT; {change}"),
            unknown,
        ),
        (
            "SET timezone = 'UTC'; ALTER TABLE a ALTER z TYPE TIMESTAMP".into(),
            rewrite,
        ),
        ("ALTER TABLE a ALTER y TYPE TIMESTAMP(3)".into(), rewrite),
        (
            "ALTER TABLE a ALTER x TYPE TIMESTAMPTZ USING x AT TIME ZONE 'UTC'".into(),
            rewrite,
        ),
        (
            "ALTER TABLE unknown ALTER x TYPE TIMESTAMPTZ".into(),
            unknown,
        ),
    ] {
        assert_eq!(after(PostgreSQL, create, &sql), expected, "{sql}");
    }
}

#[test]
fn indexes_are_built_again_if_the_values_compare_in_another_way() {
    let create = "CREATE TABLE a (t TIMESTAMP, free TIMESTAMP, u TIMESTAMP UNIQUE, x VARCHAR(20), \
                  y TEXT NOT NULL COLLATE pg_catalog.\"C\", part VARCHAR(20), code VARCHAR(20), \
                  gone TIMESTAMP, old TIMESTAMP); \
                  CREATE INDEX i1 ON a (id, t DESC); CREATE INDEX i2 ON public.a (x); \
                  CREATE INDEX i3 ON a (y); CREATE INDEX i4 ON a (id) WHERE part IS NOT NULL; \
                  CREATE INDEX i5 ON a (lower(code)); CREATE INDEX i6 ON a (gone); \
                  CREATE INDEX i7 ON a (old); \
                  DROP INDEX CONCURRENTLY public.i6; ALTER TABLE a RENAME old TO new;";
    let (nothing, built) = (&[][..], &["alter-column-type HIGH"][..]);
    for (change, expected) in [
        ("t TYPE TIMESTAMPTZ", built),
        ("u TYPE TIMESTAMPTZ", built),
        ("new TYPE TIMESTAMPTZ", built),
        ("free TYPE TIMESTAMPTZ", nothing),
        ("gone TYPE TIMESTAMPTZ", nothing),
        ("x TYPE TEXT", nothing),
        ("x TYPE TEXT COLLATE \"C\"", built),
        ("x SET DATA TYPE TEXT COLLATE pg_catalog.\"C\"", built),
        ("x TYPE TEXT COLLATE \"default\"", nothing),
        ("y TYPE VARCHAR COLLATE \"C\"", nothing),
        ("y TYPE VARCHAR", built),
        // A filter or an expression is enough.
        ("part TYPE VARCHAR(50)", built),
        ("code TYPE VARCHAR(50)", built),
        ("code TYPE VARCHAR(20)", built),
    ] {
        let sql = format!("SET timezone = 'UTC'; ALTER TABLE a ALTER COLUMN {change}");
        assert_eq!(after(PostgreSQL, create, &sql), expected, "{sql}");
    }
}

#[test]
fn new_tables_are_known_even_if_they_are_not_parsed() {
    for create in [
        "CREATE TABLE b () INHERITS (z)",
        "CREATE TABLE IF NOT EXISTS b (x INT) INHERITS (z)",
        "CREATE TABLE b PARTITION OF z FOR VALUES IN (1)",
        "CREATE TABLE public.b (LIKE z INCLUDING ALL)",
        "CREATE TABLE b (x TEXT COLLATE pg_catalog.\"C\", EXCLUDE USING gist (x WITH =))",
        "CREATE TABLE B (x INT)",
    ] {
        let sql = format!("{create}; CREATE INDEX i ON b (x); ALTER TABLE b ADD UNIQUE (x);");
        assert_eq!(found(PostgreSQL, &sql), [""; 0], "{sql}");
    }
    // The rows of a partition may come from a table in use.
    let sql = "CREATE TABLE b PARTITION OF z DEFAULT; CREATE INDEX i ON z (x);";
    assert_eq!(found(PostgreSQL, sql), ["create-index-not-concurrent HIGH"]);
    // What is known of the other table stays known.
    let create = "CREATE TABLE z (x VARCHAR(20)); CREATE TABLE b PARTITION OF z DEFAULT;";
    let sql = "ALTER TABLE z ALTER x TYPE TEXT";
    assert_eq!(after(PostgreSQL, create, sql), [""; 0]);
}

#[test]
fn functions_and_domains_decide_what_a_column_costs() {
    let create = "CREATE FUNCTION s.code() RETURNS text LANGUAGE plpgsql AS $$ BEGIN END $$; \
                  CREATE OR REPLACE FUNCTION one() RETURNS int LANGUAGE sql IMMUTABLE AS 'SELECT 1'; \
                  CREATE DOMAIN positive AS int CHECK (VALUE > 0); CREATE DOMAIN name AS text;";
    for (column, expected) in [
        ("x TEXT DEFAULT code()", &["table-rewrite HIGH"][..]),
        ("x TEXT DEFAULT s.code()", &["table-rewrite HIGH"]),
        ("x TEXT DEFAULT unknown_function()", &["table-rewrite HIGH"]),
        ("x INT DEFAULT one()", &[]),
        ("x TIMESTAMPTZ DEFAULT date_trunc('day', now())", &[]),
        ("x positive", &["table-rewrite HIGH"]),
        ("x name", &[]),
    ] {
        let sql = format!("ALTER TABLE a ADD COLUMN {column}");
        assert_eq!(after(PostgreSQL, create, &sql), expected, "{sql}");
    }
}

#[test]
fn what_belongs_to_a_dropped_column_goes_with_it() {
    let create = "CREATE TABLE a (id INT, x INT, y INT, CONSTRAINT u UNIQUE (x)); \
                  CREATE INDEX ix ON a (x); CREATE INDEX iy ON a (y);";
    let dropped = ["drop-column CRITICAL"];
    for (sql, expected) in [
        ("DROP INDEX ix; ALTER TABLE a DROP COLUMN x", &dropped[..]),
        ("ALTER TABLE a DROP CONSTRAINT u, DROP COLUMN x", &dropped),
        (
            "DROP INDEX iy; ALTER TABLE a DROP COLUMN x",
            &["drop-index MEDIUM", "drop-column CRITICAL"],
        ),
        ("DROP INDEX ix; DROP TABLE a", &["drop-table CRITICAL"]),
    ] {
        assert_eq!(after(PostgreSQL, create, sql), expected, "{sql}");
    }
}

#[test]
fn a_key_from_an_index_makes_its_columns_required() {
    let create = "CREATE TABLE a (x INT, y INT NOT NULL); CREATE UNIQUE INDEX ix ON a (x); \
                  CREATE UNIQUE INDEX iy ON a (y);";
    for (sql, expected) in [
        (
            "ALTER TABLE a ADD PRIMARY KEY USING INDEX ix",
            &["set-not-null HIGH"][..],
        ),
        (
            "ALTER TABLE a ADD CONSTRAINT k PRIMARY KEY USING INDEX iy",
            &[],
        ),
        ("ALTER TABLE a ADD CONSTRAINT k UNIQUE USING INDEX ix", &[]),
        (
            "ALTER TABLE b ADD CONSTRAINT k PRIMARY KEY USING INDEX ix",
            &[],
        ),
    ] {
        assert_eq!(after(PostgreSQL, create, sql), expected, "{sql}");
    }
}

#[test]
fn earlier_migrations_tell_what_a_change_costs() {
    let create = "CREATE TABLE public.a (id INT PRIMARY KEY, x VARCHAR(20) NOT NULL, y INT, \
                  z VARCHAR(20) CHECK (z <> ''));";
    let (cheap, rewrite) = ([""; 0], ["alter-column-type HIGH"]);
    for (sql, expected) in [
        ("ALTER TABLE a ALTER x TYPE VARCHAR(50)", &cheap[..]),
        ("ALTER TABLE a ALTER x TYPE TEXT USING x::text", &cheap),
        ("ALTER TABLE a ALTER x TYPE TEXT USING lower(x)", &rewrite),
        ("ALTER TABLE a ALTER x TYPE VARCHAR(10)", &rewrite),
        ("ALTER TABLE a ALTER y TYPE BIGINT", &rewrite),
        // The check runs again for every row.
        ("ALTER TABLE a ALTER z TYPE TEXT", &rewrite),
        ("ALTER TABLE b ALTER x TYPE TEXT", &rewrite),
        ("ALTER TABLE a ALTER x SET NOT NULL", &cheap),
        ("ALTER TABLE a ALTER y SET NOT NULL", &["set-not-null HIGH"]),
        (
            "ALTER TABLE a ALTER x DROP NOT NULL; ALTER TABLE a ALTER x SET NOT NULL",
            &["set-not-null HIGH"],
        ),
    ] {
        assert_eq!(after(PostgreSQL, create, sql), expected, "{sql}");
    }

    let check = "ALTER TABLE a ADD CONSTRAINT c CHECK (y IS NOT NULL) NOT VALID;";
    let set = "ALTER TABLE a ALTER COLUMN y SET NOT NULL";
    let valid = format!("{create} {check} ALTER TABLE a VALIDATE CONSTRAINT c;");
    assert_eq!(after(PostgreSQL, &valid, set), cheap);
    let not_valid = format!("{create} {check}");
    assert_eq!(after(PostgreSQL, &not_valid, set), ["set-not-null HIGH"]);

    // A primary key with a name of its own.
    let named = "CREATE TABLE a (x INT, CONSTRAINT k PRIMARY KEY (x));";
    let drop = "ALTER TABLE a DROP CONSTRAINT k";
    assert_eq!(after(PostgreSQL, named, drop), ["drop-constraint HIGH"]);

    // What may have changed is not relied on.
    for unclear in [
        "DO $$ BEGIN IF f() THEN ALTER TABLE a ALTER x TYPE CHAR(9); END IF; END $$;",
        "DO $$ BEGIN EXECUTE 'ALTER TABLE a ' || f(x); END $$;",
        "ALTER TABLE a SPLIT x;",
    ] {
        let earlier = format!("{create} {unclear}");
        let sql = "ALTER TABLE a ALTER x TYPE TEXT";
        assert_eq!(after(PostgreSQL, &earlier, sql), rewrite, "{unclear}");
    }
}

#[test]
fn earlier_migrations_tell_what_mysql_does_in_place() {
    let create = "CREATE TABLE a (x VARCHAR(20) NOT NULL, y ENUM('a','b'), z INT);";
    let (none, same) = ([""; 0], ["alter-column-type MEDIUM"]);
    let copies = ["alter-column-type HIGH"];
    for (sql, expected) in [
        ("ALTER TABLE a MODIFY x VARCHAR(50) NOT NULL", &none[..]),
        ("ALTER TABLE a MODIFY x VARCHAR(500) NOT NULL", &copies),
        ("ALTER TABLE a MODIFY y ENUM('a','b','c')", &none),
        ("ALTER TABLE a MODIFY y ENUM('b','a')", &copies),
        ("ALTER TABLE a MODIFY z INT DEFAULT 1", &none),
        ("ALTER TABLE a MODIFY z INT NOT NULL", &same),
        ("ALTER TABLE a MODIFY z BIGINT", &copies),
        ("ALTER TABLE a MODIFY x VARCHAR(50)", &copies),
        (
            "ALTER TABLE a MODIFY x VARCHAR(20) CHARACTER SET utf8mb4 NOT NULL",
            &copies,
        ),
    ] {
        assert_eq!(after(MySQL, create, sql), expected, "{sql}");
    }
}

#[test]
fn migration_tools_open_a_transaction() {
    let index = "CREATE INDEX CONCURRENTLY i ON a (x);";
    let named = |file: &str, sql: &str| {
        let input = MigrationInput::from_sql(sql, PostgreSQL, file);
        describe(&RiskEngine::new(PostgreSQL, relaxed()).analyze_statements(&input.statements))
    };
    let fails = ["concurrently-in-transaction HIGH"];
    let goose = format!("-- +goose Up\n{index}\n-- +goose Down\nDROP TABLE a;");
    assert_eq!(named("1.sql", &goose), fails);
    assert_eq!(
        named("1.sql", &format!("-- +goose NO TRANSACTION\n{goose}")),
        [""; 0]
    );
    assert_eq!(named("1_a.up.sql", &format!("SELECT 1; {index}")), fails);
    assert_eq!(named("1_a.up.sql", index), [""; 0]);
    // It ends the transaction of the tool.
    assert_eq!(
        named("1.sql", &format!("-- migrate:up\nCOMMIT; {index}")),
        [""; 0]
    );
    // MySQL has no transactions for changes of the schema.
    assert_eq!(
        found(
            MySQL,
            "-- +goose Up\nINSERT INTO a VALUES (1); ALTER TABLE a ADD x INT;"
        ),
        [""; 0]
    );
}

#[test]
fn configuration_changes_severities() {
    let severity = |config, sql| analyze_with(config, PostgreSQL, sql)[0].severity;
    let config = || RulesConfig {
        disallow_drop_table: false,
        disallow_truncate: false,
        require_concurrent_index: false,
        ..RulesConfig::default()
    };
    assert_eq!(severity(config(), "DROP TABLE a"), Severity::High);
    assert_eq!(severity(config(), "TRUNCATE a"), Severity::High);
    assert_eq!(
        severity(config(), "CREATE INDEX i ON a (x)"),
        Severity::Medium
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
