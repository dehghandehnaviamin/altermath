# Roadmap

## v1.0 — Stable command line tool

- [x] Rules for PostgreSQL, MySQL, MariaDB and SQLite, each with a test
- [x] Statements that cannot be parsed are reported instead of stopping the analysis
- [x] Stable rule IDs, JSON layout, SARIF output and exit codes
- [x] GitHub Action and pre-commit hook
- [x] Binaries for Linux, macOS and Windows
- [ ] Feedback from the beta

## Later

- Ignoring a finding with a comment in the SQL file
- Transactions opened by the migration tool (Prisma, Alembic, Flyway)
- Table sizes from a live database, for estimates of lock times
- User-defined rules
- VS Code extension
