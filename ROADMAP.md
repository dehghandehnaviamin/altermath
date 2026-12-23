# Roadmap

## v1.0 — Stable command line tool

- [x] Rules for PostgreSQL, MySQL, MariaDB and SQLite, each with a test
- [x] Statements that cannot be parsed are reported instead of stopping the analysis
- [x] Stable rule IDs, JSON layout, SARIF output and exit codes
- [x] GitHub Action and pre-commit hook
- [x] Binaries for Linux, macOS and Windows
- [x] A corpus of MySQL and MariaDB migrations, checked on real servers
- [ ] Feedback from the beta

## Later

- Transactions opened by Prisma and Alembic
- The version of the database, since MariaDB 11.2 and newer block less
- Table sizes from a live database, for estimates of lock times
- User-defined rules
- VS Code extension
