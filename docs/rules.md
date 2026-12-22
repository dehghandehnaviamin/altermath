# Rules

Every finding carries the ID of the rule that produced it. Use the IDs in `ignore_rules` and `severity_overrides`. IDs are stable: they are not renamed or reused within a major version.

Tables created earlier in the same file are empty and unused, so changing them is not reported.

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

**Severity:** Medium

On PostgreSQL, `DROP INDEX CONCURRENTLY` avoids blocking the table. On SQLite, an index that is created again later in the file is not reported.

### drop-constraint

A constraint that protects data is removed.

**Severity:** Medium, High for a primary key

Includes MySQL's `DROP FOREIGN KEY` and `DROP CHECK`. A primary key that the same statement replaces is not reported.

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

**Severity:** High, Medium on MySQL and MariaDB for a column added earlier in the file with the same type

PostgreSQL's `ALTER COLUMN ... TYPE` and MySQL's `MODIFY` and `CHANGE`. The current type is not known, so changes that are in fact cheap, such as `VARCHAR(50)` to `VARCHAR(100)`, are reported too.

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

**Severity:** High, Low on MySQL and MariaDB

MySQL and MariaDB fill existing rows with an implicit default; the other databases reject the statement when the table has rows.

### drop-default

A new required column loses its default again.

**Severity:** Medium

Reported when the file adds a `NOT NULL` column with a default and then drops that default. Application versions that do not know the column can no longer insert rows, which matters while old and new versions run side by side. Django does this for every required field with a `default`; `db_default` (Django 5 or newer) keeps the default in the database.

### set-not-null

An existing column becomes required.

**Severity:** High, Low after `VALIDATE CONSTRAINT` on the same table

Add a `CHECK (column IS NOT NULL) NOT VALID` constraint and validate it first.

### add-foreign-key

A foreign key is validated while writes are blocked.

**Severity:** Medium

Not reported with `NOT VALID`, nor on PostgreSQL for a new column without a default: it is `NULL` in every row, so nothing is checked.

### add-check-constraint

A check constraint is validated while the table is locked.

**Severity:** High. Medium for a new column, whose rows all hold the same value, and on MySQL and MariaDB

Not reported with `NOT VALID`.

### add-unique-constraint

A unique or primary key constraint builds its index under a lock.

**Severity:** High on PostgreSQL. On MySQL and MariaDB, Medium for a primary key and Low otherwise

Not reported with `USING INDEX`. A new unique column with a constant default fails as soon as the table has two rows.

### create-index-not-concurrent

An index build blocks writes.

**Severity:** Medium, or High when `require_concurrent_index = true`

On MySQL and MariaDB only `FULLTEXT` and `SPATIAL` indexes are reported, as Medium.

### create-unique-index

A unique index fails on duplicate rows.

**Severity:** Low

Check for duplicates before the migration.

### concurrently-in-transaction

CONCURRENTLY is used inside a transaction.

**Severity:** High

PostgreSQL rejects the statement. Only a `BEGIN` in the file is seen, not a transaction opened by the migration tool.

### table-rewrite

The whole table is rewritten under a lock.

**Severity:** High

Adding a column with a volatile default, `SERIAL`, `IDENTITY` or a stored generated value; `SET TABLESPACE`, `SET LOGGED`, `VACUUM FULL`, `CLUSTER`; MySQL's `ENGINE`, `CONVERT TO`, `FORCE` and `ROW_FORMAT`.

### blocking-maintenance

A maintenance command blocks queries.

**Severity:** High for `REINDEX`, otherwise Medium

`REINDEX` and `REFRESH MATERIALIZED VIEW` without `CONCURRENTLY`, and `LOCK TABLE`.

### partition-change

Attaching or detaching a partition locks.

**Severity:** Medium

`ATTACH PARTITION`, and `DETACH PARTITION` without `CONCURRENTLY`.

### unsupported-by-dialect

The statement fails on the selected database.

**Severity:** High

For example `ADD CONSTRAINT` on SQLite. Often a sign of the wrong `--dialect`.

### unparsed-statement

The statement could not be analyzed and needs a manual review.

**Severity:** Medium, High if the text contains a command that removes data

Statements that are neither parsed nor recognised, such as `DO` blocks. They are never skipped in silence.

The body of a procedure is not analyzed, so the first `CALL` of a procedure is reported, unless the file creates it and it changes nothing.

On MySQL and MariaDB, the SQL that `PREPARE` runs is analyzed when it is written out in the file, also as one of the choices of `IF(...)`. SQL that is put together with `CONCAT` or read from a table is reported here.

## Schema diff rules

Reported by `migration_guard compare` only.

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
