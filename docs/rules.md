# Rules

Every finding carries the ID of the rule that produced it. Use the IDs in `ignore_rules` and `severity_overrides`. IDs are stable: they are not renamed or reused within a major version.

Tables created earlier in the same file are empty and unused, so changing them is not reported. The same is true for `CREATE TABLE IF NOT EXISTS`, except that lost data is still reported.

Some rules depend on what a table looks like. That is known when the file with its `CREATE TABLE` is part of the run, or is read with `--since` or `--history`.

## Statement rules

### drop-table

A table and its data are removed.

**Severity:** Critical, or High when `disallow_drop_table = false`

Also covers MariaDB's `CREATE OR REPLACE TABLE`. Temporary tables are not reported.

### drop-schema

A whole schema or database is removed.

**Severity:** Critical

`DROP SCHEMA`, `DROP DATABASE` and `DROP OWNED`.

### drop-partition

A partition and its data are removed.

**Severity:** Critical

`ALTER TABLE ... DROP PARTITION` and `TRUNCATE PARTITION`.

### drop-column

A column and its data are removed.

**Severity:** Critical

Remove every use of the column from the application first, then drop it in a later release.

### drop-view

A view that queries may depend on is removed.

**Severity:** Medium, High with `CASCADE`

Views and materialized views. A view that is created again later in the file is not reported, unless it is dropped with `CASCADE`.

### drop-index

An index is removed.

**Severity:** Medium, Low with `CONCURRENTLY`

On PostgreSQL, `DROP INDEX CONCURRENTLY` avoids blocking the table. With `IF EXISTS`, it is not reported when `CREATE INDEX CONCURRENTLY` builds the index again later in the file, which is how a failed build is repeated. On SQLite, an index that is created again later in the file is not reported.

### drop-constraint

A constraint that protects data is removed.

**Severity:** Medium, High for a primary key

Includes MySQL's `DROP FOREIGN KEY` and `DROP CHECK`. A primary key that the same statement replaces is not reported, nor is a constraint that the same file added.

### drop-object

A function, type, sequence or similar object is removed.

**Severity:** Medium, High with `CASCADE`

Types, functions, triggers, sequences, extensions, roles and so on. A trigger that is created again later in the file is not reported, nor is a procedure or function on MySQL that the file creates itself.

### drop-without-if-exists

DROP fails when the object is already gone.

**Severity:** Low

Turned off with `require_if_exists = false`. MySQL's `DROP INDEX` has no such clause and is not reported.

### truncate-table

All rows of a table are removed.

**Severity:** Critical, or High when `disallow_truncate = false`

### delete-without-where

DELETE affects every row of a table.

**Severity:** Critical

A condition that is always true, such as `WHERE 1 = 1`, counts as missing.

### update-without-where

UPDATE affects every row of a table.

**Severity:** High, Medium when only columns added earlier in the file are filled

A condition that is always true, such as `WHERE true`, counts as missing.

### table-rebuild

A table is replaced by a new copy of itself.

**Severity:** Medium

Reported instead of `drop-table` when the file copies the rows with `INSERT ... SELECT` to a table that takes the name of the dropped one. Without such a copy it is a `drop-table`.

### rename-table

A table or other named object is renamed.

**Severity:** High

Includes `SET SCHEMA`, and renames of views, sequences, functions and schemas.

### rename-column

A column is renamed.

**Severity:** High

Includes MySQL's `CHANGE COLUMN` with a new name.

### alter-column-type

A column definition is changed.

**Severity:** High, Medium between `TIMESTAMP` and `TIMESTAMPTZ`, and on MySQL and MariaDB for a column added earlier in the file with the same type

PostgreSQL's `ALTER COLUMN ... TYPE` and MySQL's `MODIFY` and `CHANGE`. When the current type is known, a change that PostgreSQL makes without writing the table again, such as `VARCHAR(50)` to `VARCHAR(100)`, is not reported. Otherwise it is.

Even then, PostgreSQL builds some indexes again while the table is locked: those with an expression or a `WHERE` clause that depend on the column, and all of its indexes if the collation changes. This is reported when the indexes are known from earlier statements.

From `TIMESTAMP` to `TIMESTAMPTZ` or back is Medium: it is only cheap when the session uses UTC, so put `SET timezone = 'UTC'` before it. The indexes on the column are still built again, which is High when they are known.

### alter-type

A user-defined type is changed incompatibly.

**Severity:** High

Renaming a type or one of its values, or changing its attributes.

### enum-value-added

A value is added to an enum type.

**Severity:** Low

`ALTER TYPE ... ADD VALUE` cannot be undone.

### add-not-null-column

A required column is added without a default.

**Severity:** High, Medium on MySQL and MariaDB

PostgreSQL and SQLite reject the statement when the table has rows. MySQL and MariaDB fill existing rows with an implicit default, but then reject every `INSERT` that does not name the column.

### drop-default

A new required column loses its default again.

**Severity:** Medium

Reported when the file adds a `NOT NULL` column with a default and then drops that default. Application versions that do not know the column can no longer insert rows, which matters while old and new versions run side by side. Django does this for every required field with a `default`; `db_default` (Django 5 or newer) keeps the default in the database.

### set-not-null

An existing column becomes required.

**Severity:** High, Low after `VALIDATE CONSTRAINT` for a constraint from an earlier file

Add a `CHECK (column IS NOT NULL) NOT VALID` constraint and validate it first. When the file does both, `SET NOT NULL` is not reported. PostgreSQL 18 can also add `NOT NULL` itself as `NOT VALID`.

### add-foreign-key

A foreign key is validated while writes are blocked.

**Severity:** High

Not reported with `NOT VALID`, nor on PostgreSQL for a new column without a default: it is `NULL` in every row, so nothing is checked. With `DEFAULT NULL` PostgreSQL does check, so leave that out. On MySQL and MariaDB, not reported while `FOREIGN_KEY_CHECKS` is off, see `integrity-checks-off`. MySQL ignores `REFERENCES` in the definition of a column, MariaDB does not.

### add-check-constraint

A check constraint is validated while the table is locked.

**Severity:** High. Medium on PostgreSQL for a new column, whose rows all hold the same value

Not reported with `NOT VALID`. MySQL and MariaDB copy the table for a new check. MariaDB does not if it comes with a new column.

### add-unique-constraint

A unique or primary key constraint builds its index under a lock.

**Severity:** High on PostgreSQL. On MySQL and MariaDB, Medium for a primary key and Low otherwise

Not reported with `USING INDEX`. A new unique column with a constant default fails as soon as the table has two rows.

### create-index-not-concurrent

An index build blocks writes.

**Severity:** High, or Medium when `require_concurrent_index = false`

On MySQL and MariaDB only `FULLTEXT` and `SPATIAL` indexes are reported.

### create-unique-index

A unique index fails on duplicate rows.

**Severity:** Low

Check for duplicates before the migration. Not reported when the index has a column that the file adds and leaves empty.

### concurrently-in-transaction

CONCURRENTLY is used inside a transaction.

**Severity:** High

PostgreSQL rejects the statement. A transaction counts when the file opens it, or when [the migration tool](../README.md#migration-tools) does.

### invalid-index-kept

IF NOT EXISTS accepts the broken index of a failed build.

**Severity:** Medium

`CREATE INDEX CONCURRENTLY IF NOT EXISTS` on PostgreSQL. A build that fails leaves an invalid index with the same name, and the next attempt does nothing. Not reported when the file drops the index first.

### timeout-cancels-build

A timeout can cancel a concurrent index build.

**Severity:** Medium for `statement_timeout`, Low for `lock_timeout`

`CREATE INDEX CONCURRENTLY` or `REINDEX ... CONCURRENTLY` on PostgreSQL while a timeout below an hour is set in the file. The build waits for every older transaction, and one that is cancelled leaves an invalid index. A `lock_timeout` is not reported when the file drops the index first.

### foreign-key-without-index

The columns of a foreign key have no index.

**Severity:** Low

Reported on PostgreSQL for `ON DELETE CASCADE`, `SET NULL` and `SET DEFAULT`, when the table is known and no index that starts with a column of the key exists at the end of the file. MySQL and MariaDB create the index themselves.

### json-column

A json column cannot be compared.

**Severity:** Low

Adding a `json` column to an existing table on PostgreSQL. `jsonb` is not reported.

### table-rewrite

The whole table is written again.

**Severity:** High, Medium when MySQL or MariaDB rebuild the table while it stays in use

Adding a column with a volatile default, `SERIAL`, `IDENTITY` or a stored generated value; `SET TABLESPACE`, `SET LOGGED`, `VACUUM FULL`, `CLUSTER`; MySQL's `CONVERT TO`, `PARTITION BY`, `REMOVE PARTITIONING`, `ALGORITHM=COPY` and a change of the `ENGINE`. `ENGINE=InnoDB`, `FORCE`, `ROW_FORMAT` and `OPTIMIZE TABLE` are Medium.

On MySQL and MariaDB, rules about locks do not report a statement with `LOCK=NONE` or `ALGORITHM=INSTANT`: it fails at once instead of blocking the table.

### backfill-under-lock

Rows are changed while the transaction still locks a table.

**Severity:** High, Medium when the statement has a condition

An `UPDATE`, `DELETE` or `INSERT ... SELECT` after a schema change in the same transaction, on PostgreSQL. Locks are held until `COMMIT`. A transaction counts when the file opens it, or when [the migration tool](../README.md#migration-tools) does. Statements with a `LIMIT` or for a single `id` are not reported.

### validate-under-lock

A constraint is validated while the transaction still locks the table.

**Severity:** High

`VALIDATE CONSTRAINT` on PostgreSQL after another statement of the same transaction has locked the table, most often the `ADD CONSTRAINT ... NOT VALID` itself.

### many-tables-locked

One transaction locks three or more tables.

**Severity:** Medium

Reported on PostgreSQL, once per transaction. The table that a new foreign key refers to counts too. New tables do not.

### missing-lock-timeout

A statement can wait for a lock without a limit.

**Severity:** Low

Turned off with `require_lock_timeout = false`, for example when the connection of your migration tool sets a timeout. Reported once per file, for the first statement that needs a strong lock on an existing table.

On PostgreSQL, `lock_timeout` or `statement_timeout` must be set before it. On MySQL and MariaDB, `lock_wait_timeout`, whose default is a year or a day. MariaDB's `WAIT` and `NOWAIT` count as well.

### blocking-maintenance

A maintenance command blocks queries.

**Severity:** High for `REINDEX` and MySQL's `LOCK=SHARED` or `LOCK=EXCLUSIVE`, otherwise Medium

`REINDEX` and `REFRESH MATERIALIZED VIEW` without `CONCURRENTLY`, and `LOCK TABLE`.

### partition-change

Attaching, detaching or reorganizing a partition locks.

**Severity:** Medium, High when MySQL or MariaDB move rows between partitions

`ATTACH PARTITION`, unless the file creates the partition and leaves it empty, and `DETACH PARTITION` without `CONCURRENTLY`. On MySQL and MariaDB `EXCHANGE`, and as High `REORGANIZE`, `REBUILD` and `COALESCE PARTITION`.

### integrity-checks-off

Foreign keys or triggers are turned off.

**Severity:** High for `DISABLE TRIGGER ALL` and `session_replication_role`, otherwise Medium

Rows written meanwhile are not checked later, when the checks are on again. MySQL's `FOREIGN_KEY_CHECKS = 0` is reported when a later statement changes rows or an existing table.

### row-security-off

Row level security is turned off for a table.

**Severity:** High

`DISABLE ROW LEVEL SECURITY` on an existing table.

### row-security-without-policy

Row level security hides every row until there is a policy.

**Severity:** Medium

`ENABLE ROW LEVEL SECURITY` on an existing table, when neither the file nor a known earlier one creates a policy for it.

### enum-value-in-transaction

A new enum value is used before it is committed.

**Severity:** High

PostgreSQL rejects the statement that uses the value. A transaction counts when the file opens it, or when [the migration tool](../README.md#migration-tools) does.

### implicit-commit

A schema change ends the open transaction on MySQL.

**Severity:** Medium

Reported on MySQL and MariaDB, once per transaction, when the transaction holds another change. A failure then leaves the migration half done, and `ROLLBACK` does not help.

### unsupported-by-dialect

The statement fails on the selected database.

**Severity:** High

For example `ADD CONSTRAINT` on SQLite. Often a sign of the wrong `--dialect`.

### unparsed-statement

The statement could not be analyzed and needs a manual review.

**Severity:** Medium, High if the text contains a command that removes data

Statements that are neither parsed nor recognised. They are never skipped in silence.

The statements in `DO` blocks, and in functions and procedures that the file creates and calls, are analyzed one by one. SQL that a block puts together is analyzed too if only names are missing, as in `EXECUTE format('ALTER TABLE %I ...', name)`. Other dynamic SQL is reported here, and so are blocks in other languages and calls of routines that the file does not create.

The comment that Django's `sqlmigrate` prints for `RunPython`, `THIS OPERATION CANNOT BE WRITTEN AS SQL`, is reported here too: the file does not show what the step does.

On MySQL and MariaDB, the SQL that `PREPARE` runs is analyzed when it is written out in the file, also as one of the choices of `IF(...)`. SQL that is put together with `CONCAT` or read from a table is reported here.

### unused-ignore

A comment that ignores a rule has no effect.

**Severity:** Low

The rule in an [`altermath:ignore`](../README.md#ignoring-a-finding) comment does not exist, is missing, or reports nothing where the comment is. The statement may have been changed, or the comment is in the wrong place.

## Schema diff rules

Reported by `altermath compare` only.

### diff-table-added

Table added.

**Severity:** Info

### diff-table-removed

Table removed.

**Severity:** Critical

### diff-column-added

Column added.

**Severity:** Low

### diff-column-removed

Column removed.

**Severity:** Critical

### diff-column-type-changed

Column type changed.

**Severity:** High

### diff-column-nullable-changed

Column nullability changed.

**Severity:** Medium

### diff-column-default-changed

Column default changed.

**Severity:** Low

### diff-index-added

Index added.

**Severity:** Info

### diff-index-removed

Index removed.

**Severity:** Medium

### diff-index-changed

Index definition changed.

**Severity:** Medium

### diff-constraint-added

Constraint added.

**Severity:** Medium

### diff-constraint-removed

Constraint removed.

**Severity:** Medium

### diff-view-added

View added.

**Severity:** Info

### diff-view-removed

View removed.

**Severity:** Medium

### diff-view-changed

View definition changed.

**Severity:** Medium
