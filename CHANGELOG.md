# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/). [docs/output.md](docs/output.md) describes what is covered by it. The `altermath-*` crates are internal and are not covered.

## [Unreleased]

## [1.0.0-beta.8]

### Added

- [bench/comparison.md](bench/comparison.md), a personal comparison with Squawk, pgfence and MigrationPilot.

### Changed

- `alter-column-type` reports changes that leave the rows as they are but build an index again under the lock: `TIMESTAMP` to `TIMESTAMPTZ` in UTC, another collation, and indexes with an expression or a `WHERE` clause.

### Fixed

- `ADD COLUMN ... DEFAULT NULL REFERENCES` is reported, since PostgreSQL validates that foreign key.
- Tables created with `PARTITION OF`, `LIKE`, `INHERITS` or other syntax that is not parsed count as new, and so do those whose name is later written in another case.
- `ALTER COLUMN ... TYPE ... COLLATE` and `NOT NULL COLLATE` no longer end up as `unparsed-statement`.
- Functions in SQL with `extract(... FROM ...)` are no longer taken for queries, and those with `SECURITY DEFINER` or `SET` count as volatile.
- Indexes that were renamed, dropped with `CONCURRENTLY`, or whose column was renamed are followed.

## [1.0.0-beta.7]

### Added

- The GitHub Action finds the new migrations of a pull request or push by itself. The input `files: all` checks every file, as before.
- `--since <commit>` checks only files that are not in a commit or branch yet, and `--history <directory>` reads earlier migrations. Both tell the rules what the tables look like.
- `altermath:ignore` and `altermath:ignore-file` comments accept a finding in the SQL file. `unused-ignore` reports those that hide nothing. The JSON output counts hidden findings in `statistics.ignored_count`.
- `validate-under-lock`, for `VALIDATE CONSTRAINT` in the transaction that adds the constraint.
- `timeout-cancels-build`, for a timeout that can end a concurrent index build.
- `row-security-off` and `row-security-without-policy`.
- `foreign-key-without-index`, for foreign keys on PostgreSQL that change or delete rows.
- `json-column`, for a new column of the type `json`.
- The statements in `DO` blocks, functions and procedures are analyzed one by one, and so is dynamic SQL in which only names are missing.
- Transactions and undo parts of Flyway, golang-migrate, sqlx, goose, sql-migrate, dbmate, node-pg-migrate, Diesel, Drizzle and MyBatis are understood.

### Changed

- **The action checks fewer files by default**, see above.
- Changes that PostgreSQL makes without writing the table again are no longer reported when the type of the column is known.
- `TIMESTAMP` to `TIMESTAMPTZ` and back is Medium, and not reported when the file sets the time zone to UTC.
- Tables created with `IF NOT EXISTS` count as new, except for lost data.
- Dropping a constraint, index, policy, trigger or function that the same file creates again, or whose table it drops, is not reported.
- Files are read in natural order, so `V2` comes before `V10`, and by several threads. Large projects are analyzed up to 40 percent faster.

### Fixed

- `DELETE` and `UPDATE` inside `WITH` are judged.
- `EXECUTE` in a `DO` block is no longer taken for a prepared statement when its text is unknown.
- `ADD PRIMARY KEY USING INDEX` is reported when it makes columns required.
- `UNLOGGED` tables, `INCLUDE` columns and foreign keys without a column list no longer end up as `unparsed-statement`.

## [1.0.0-beta.6]

### Added

- `missing-lock-timeout`, once per file, when a statement can wait for a lock without a limit. `require_lock_timeout = false` turns it off.
- `backfill-under-lock` and `many-tables-locked` for transactions on PostgreSQL that hold locks for too long.
- `enum-value-in-transaction`, for a new enum value that PostgreSQL does not accept yet.
- `invalid-index-kept`, for `CREATE INDEX CONCURRENTLY IF NOT EXISTS`, which accepts the broken index of a failed build.
- `integrity-checks-off`, for `DISABLE TRIGGER`, `session_replication_role` and `FOREIGN_KEY_CHECKS = 0`.
- `implicit-commit`, for schema changes in a transaction on MySQL and MariaDB.
- Steps that Django's `sqlmigrate` cannot write as SQL, such as `RunPython`, are reported as `unparsed-statement`. The website has a guide for Django.
- MySQL's `ALGORITHM` and `LOCK` clauses count: a statement with `LOCK=NONE` is not reported for its lock, one with `ALGORITHM=COPY` or `LOCK=SHARED` is.
- Partitioning, `OPTIMIZE TABLE`, `LOAD DATA`, invisible columns and indexes, and indexes on expressions are understood on MySQL and MariaDB.
- `bench/`, 77 labelled migrations for MySQL and MariaDB that were checked on real servers.

### Changed

- **`ci` rejects more files by default.** `create-index-not-concurrent` and `add-foreign-key` are High instead of Medium, since both block writes for as long as the table is large. `require_concurrent_index` is now `true` by default; `false` makes the first one Medium again. For the second, use `severity_overrides`.
- `add-check-constraint` is High on MySQL and MariaDB, which copy the table, and is not reported on MariaDB for a new column.
- `add-not-null-column` is Medium instead of Low on MySQL and MariaDB, since inserts without the column fail.
- `drop-index` is Low with `CONCURRENTLY`.
- `table-rewrite` is Medium for `ENGINE=InnoDB`, `FORCE` and `ROW_FORMAT`, which do not block writes.
- `set-not-null` stays High when the validated constraint is about another column.

### Fixed

- Reported without need: dropping a constraint that the same file added, `SET NOT NULL` after a check in the same file, `DROP INDEX CONCURRENTLY IF EXISTS` before the index is built again, a unique index on a new empty column, and `ATTACH PARTITION` for a new empty table.
- MariaDB's `REFERENCES` in the definition of a new column was not reported.

## [1.0.0-beta.5]

### Changed

- **The project is now called Altermath.** It was migration_guard until 1.0.0-beta.4. Replace the name of the command, the action, the pre-commit hook and the downloaded files. GitHub does not redirect actions of renamed repositories, so workflows need `dehghandehnaviamin/altermath`.
- The configuration file is `altermath.toml`. `migration_guard.toml` is still read when there is no such file.
- SARIF names the tool `Altermath`, so findings under code scanning are opened anew.

## [1.0.0-beta.4]

### Added

- SQL that MySQL runs with `PREPARE` is analyzed, as in `SET @sql = IF(..., 'ALTER TABLE ...', 'SELECT 1')`.
- MariaDB's `IF EXISTS` in `MODIFY` and `CHANGE`, `ALTER IGNORE TABLE` and `CREATE OR REPLACE INDEX` are understood, as are MySQL's `RENAME` without `TO` and columns with a character set.

### Changed

- `CALL` is reported as `unparsed-statement`, since the body of the procedure is not analyzed. It was passed over in silence.
- `table-rebuild` needs a copy of the rows with `INSERT ... SELECT`. Without one the finding is `drop-table`, which is Critical.
- `update-without-where` is Medium instead of High when it only fills columns added in the same file.
- `alter-column-type` is Medium instead of High on MySQL when a column added in the same file keeps its type.

### Fixed

- Rebuilds that first rename the old table, or keep the rows in a temporary one, were reported as `drop-table` and `rename-table`.
- `drop-index` on SQLite, `drop-view`, and `drop-object` for procedures on MySQL were reported for objects that the same file creates again.
- `drop-constraint` was reported for a primary key that the same statement replaces.
- A new `AUTO_INCREMENT` key on MySQL was reported as a risk of duplicates instead of a `table-rewrite`.

## [1.0.0-beta.3]

### Added

- `drop-default`, for a new required column whose default is dropped in the same file, as Django does.

### Changed

- `add-check-constraint` is Medium instead of High for a new column, since its rows all hold the same value.
- `add-unique-constraint` says that a constant default on a new unique column fails with more than one row.

### Fixed

- A default such as `'...'::uuid` was reported as `table-rewrite`.
- `add-foreign-key` was reported on PostgreSQL for new columns without a default, which are not checked.
- `drop-object` was reported for triggers that the same file creates again.

## [1.0.0-beta.2]

### Fixed

- Errors about files that cannot be read name the file, also for `--config` and for files in a directory, and give the cause only once.
- Control characters in file names and quoted SQL names are escaped in errors and in the findings that `ci`, `analyze` and `risk` print, so they cannot fake lines in a CI log.

## [1.0.0-beta.1]

### Added

- Rules for constraints, `SET NOT NULL`, renames, partitions, types, table rewrites, maintenance commands, and removed schemas, views and other objects. [docs/rules.md](docs/rules.md) lists all rules.
- Rules that follow the behaviour of MySQL, MariaDB and SQLite.
- File and line for every finding, a stable `rule_id` and a stable `id`.
- `rollback` in the JSON report, with the SQL that undoes the migration.
- `schema_version` in the JSON report.
- `ci --sarif`, a GitHub Action, and a pre-commit hook.
- Annotations on the lines with findings when `ci` runs in GitHub Actions.
- `compare` finds changed defaults, constraints, views and index definitions.
- `--verbose` shows locks, impact and safer alternatives.
- Binaries for Linux, macOS and Windows.

### Changed

- A statement that cannot be parsed is reported as `unparsed-statement`. It used to stop the analysis.
- Tables created in the same file are no longer reported.
- The score is called safety score, since 100 is the safest. `ci.max_risk_score` is now `ci.min_safety_score`; the old name still works.
- Errors exit with 2, and failed checks with 1.
- Unknown keys in the configuration file are errors.
- `--dialect`, `--format` and `--fail-on` take precedence over the configuration file only when they are given.
- The JSON report no longer has `score.safety` and `zero_downtime.forward_compatible`.
- SARIF results use the rule ID as `ruleId`.
- The minimum Rust version is 1.88.

### Removed

- `--database`, which had no effect.
- The `rollback-concern` finding. Its content is now in `rollback`.

### Fixed

- The configuration file was ignored in large parts.
- `analyze` and `ci` ignored all but the first path or stopped at the first failure.
- Long SQL with non-ASCII text crashed the terminal output.
- Findings were counted twice by `compare`.

## [0.1.0]

First version, not published.

[Unreleased]: https://github.com/dehghandehnaviamin/altermath/compare/v1.0.0-beta.8...HEAD
[1.0.0-beta.8]: https://github.com/dehghandehnaviamin/altermath/compare/v1.0.0-beta.7...v1.0.0-beta.8
[1.0.0-beta.7]: https://github.com/dehghandehnaviamin/altermath/compare/v1.0.0-beta.6...v1.0.0-beta.7
[1.0.0-beta.6]: https://github.com/dehghandehnaviamin/altermath/compare/v1.0.0-beta.5...v1.0.0-beta.6
[1.0.0-beta.5]: https://github.com/dehghandehnaviamin/altermath/compare/v1.0.0-beta.4...v1.0.0-beta.5
[1.0.0-beta.4]: https://github.com/dehghandehnaviamin/altermath/compare/v1.0.0-beta.3...v1.0.0-beta.4
[1.0.0-beta.3]: https://github.com/dehghandehnaviamin/altermath/compare/v1.0.0-beta.2...v1.0.0-beta.3
[1.0.0-beta.2]: https://github.com/dehghandehnaviamin/altermath/compare/v1.0.0-beta.1...v1.0.0-beta.2
[1.0.0-beta.1]: https://github.com/dehghandehnaviamin/altermath/releases/tag/v1.0.0-beta.1
[0.1.0]: https://github.com/dehghandehnaviamin/altermath/commits/main
