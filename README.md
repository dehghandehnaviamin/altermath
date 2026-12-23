# Altermath

**See the aftermath of your `ALTER` before you run it.** Altermath finds risky statements in SQL migrations before they reach production.

It reads migration files and reports data loss, long locks, statements that break the running application, and changes that are hard to undo. It explains each problem, suggests a safer way, works offline and never connects to a database.

- **Databases:** PostgreSQL, MySQL, MariaDB and SQLite
- **Rules:** [more than 40](https://altermath.bitcave.cloud/#rules), each with an example and a safer way
- **CI:** exit codes, a GitHub Action, SARIF, and annotations on the lines with findings
- **Reports:** terminal, interactive TUI, HTML, Markdown, JSON, CSV and SARIF
- **More:** rollback SQL, zero-downtime analysis and schema comparison

## Installation

The current version is a beta. To build it, with Rust 1.88 or newer:

```bash
cargo install --locked --git https://github.com/dehghandehnaviamin/altermath --tag v1.0.0-beta.7 altermath
```

Binaries for Linux, macOS and Windows are attached to each [release](https://github.com/dehghandehnaviamin/altermath/releases). Unpack the archive for your system and put `altermath` on your `PATH`.

The macOS binaries are not notarized by Apple, so macOS may block one that was downloaded with a browser. After checking the file against its `.sha256`, remove the download mark in the unpacked folder:

```bash
xattr -d com.apple.quarantine altermath
```

## Quick Start

```bash
# Analyze files or directories
altermath analyze migrations/

# Fail when a file is riskier than allowed
altermath ci migrations/

# Another database
altermath --dialect mysql analyze migrations/
```

```
$ altermath analyze fixtures/unsafe/001_drop_column.sql

altermath  postgresql
────────────────────────────────────────────────────────────

Deployment: DO NOT DEPLOY
Safety score 30 with 1 critical and 1 high finding(s). Redesign the migration before it reaches production.

Safety Score: 30 / 100  (100 = safest, confidence: 87%)

Findings (3)

  ▲ CRITICAL DROP COLUMN users.email
    fixtures/unsafe/001_drop_column.sql:2 · drop-column
    Dropping `users.email` permanently removes the data in the column.
    → Drop the column only after no deployed version uses it.
    SQL: ALTER TABLE users DROP COLUMN email

  ▲ LOW No lock_timeout is set
    fixtures/unsafe/001_drop_column.sql:2 · missing-lock-timeout
    If a long query is using the table, the statement waits for it, and every later query waits behind the statement.
    → Set a timeout of a few seconds at the top of the file. If your migration tool sets one, use require_lock_timeout = false.
    SQL: ALTER TABLE users DROP COLUMN email

  ▲ HIGH CREATE INDEX without CONCURRENTLY on users
    fixtures/unsafe/001_drop_column.sql:5 · create-index-not-concurrent
    Writes to `users` are blocked until the index is built.
    → Use CREATE INDEX CONCURRENTLY for tables with traffic.
    SQL: CREATE INDEX idx_users_name ON users (name)
```

## CI

### GitHub Actions

```yaml
- uses: actions/checkout@v7
- uses: dehghandehnaviamin/altermath@v1.0.0-beta.7
  with:
    paths: migrations
    dialect: postgresql
    fail-on: high
```

In a pull request or push, only the migrations that it adds are checked, since old ones cannot be changed any more. The older files under `paths` are read to learn what the tables look like. `files: all` checks everything.

Set `sarif-file` and upload the file with `github/codeql-action/upload-sarif` to see the findings under code scanning. [action.yml](action.yml) lists all inputs. Name a full version as above: betas do not count as the latest release.

### Other CI systems

`--since` takes the branch or commit to compare with, and needs its history in the checkout:

```bash
altermath ci --since origin/main migrations/
```

### Django

Django writes migrations in Python. [The guide](https://altermath.bitcave.cloud/guides/django/) has a workflow that turns the new ones into SQL with `sqlmigrate` and checks them.

### pre-commit

The hook uses the `altermath` on your `PATH`:

```yaml
- repo: https://github.com/dehghandehnaviamin/altermath
  rev: v1.0.0-beta.7
  hooks:
    - id: altermath
      files: ^migrations/
      args: [--history=migrations]
```

`--history` names the directory with the earlier migrations, so that the types of columns are known.

## Ignoring a finding

A comment before a statement, or at the end of its line, accepts a risk that you have checked:

```sql
-- altermath:ignore drop-column -- unused since version 4.2
ALTER TABLE users DROP COLUMN nickname;
```

Name several [rules](docs/rules.md) with commas between them. The reason after the second `--` is optional. `altermath:ignore-file` does the same for the whole file. A comment that hides nothing is reported as `unused-ignore`, so none is left behind. To turn a rule off everywhere, use `ignore_rules` in the configuration.

## Migration tools

Altermath reads plain SQL files, and knows what these tools add to them:

| Tool | What is understood |
|------|--------------------|
| Flyway | Transactions, `.conf` files. Undo files are left out |
| golang-migrate, sqlx | Transactions, `-- no-transaction`. `.down.sql` files are left out |
| goose, sql-migrate, dbmate, node-pg-migrate | Transactions and their options. The down part is left out |
| Diesel | Transactions, `metadata.toml`. `down.sql` files are left out |
| Drizzle | Transactions |
| MyBatis | The undo part is left out |
| Django | The output of `sqlmigrate`, see [above](#django) |

With other tools, such as Prisma, only a `BEGIN` in the file counts as a transaction.

## Commands

| Command | Description |
|---------|-------------|
| `analyze` | Analyze migration files or directories. `--tui` opens an interactive view, `--html` and `--json` write files |
| `ci` | Check each path and exit with 1 if one fails |
| `compare` | Compare two SQL schema files |
| `explain` | Explain each risk in detail, with rollback SQL |
| `risk` | Short summary |
| `report` | Convert a JSON report to another format |
| `doctor` | Check installation and configuration |

[docs/output.md](docs/output.md) describes exit codes, the safety score, and the JSON and SARIF output.

## Configuration

Create `altermath.toml` in the directory you run the tool from. All settings are optional. `ignore_rules`, `severity_overrides` and `min_safety_score` are not set by default; the other values below are the defaults:

```toml
[database]
dialect = "postgresql"

[rules]
disallow_drop_table = true
disallow_truncate = true
require_concurrent_index = true
require_if_exists = true
require_lock_timeout = true
ignore_rules = ["create-unique-index"]

[rules.severity_overrides]
rename-column = "medium"

[ci]
fail_on = "high"
min_safety_score = 70 # 100 = safest

[output]
format = "terminal" # terminal, json, markdown, html, sarif or csv
color = true # also turned off by the NO_COLOR variable
verbose = false # true shows locks, impact and safer alternatives

[theme]
name = "dark" # for HTML: dark, light, nord, dracula, tokyo-night, gruvbox or catppuccin
```

Command-line options take precedence over the file. An invalid file is an error, not a fallback to defaults. `ignore_rules` and `severity_overrides` take [rule IDs](docs/rules.md).

## Limits

- Only the files are read. Table sizes are not known, and column types only if the file that creates the table is part of the run, so a rule may report a change that is harmless in your case.
- SQL that is put together while the migration runs, for example in a `DO` block, is reported as `unparsed-statement` for a manual review.
- The version of the database is not known. MariaDB 11.2 and newer copy tables without blocking writes, but Altermath reports the lock of earlier versions.

[bench/README.md](bench/README.md) shows what this means in practice: 77 labelled MySQL and MariaDB migrations, checked on real servers, with everything Altermath misses or reports without need.

For PostgreSQL, the migrations of 19 open source projects, 21,595 statements, were run on version 17 and compared with the findings. 2,920 of them rewrite, scan or index a table in use while it is locked. All of these are found, and 97 percent of the findings about them were confirmed. The rules were corrected with the same files, so expect a little less for yours: on 12 other projects, the first run found 99.7 percent, and 96 percent of the findings were right.

## Other tools

[Squawk](https://github.com/sbdchd/squawk), [pgfence](https://github.com/flvmnt/pgfence) and [MigrationPilot](https://github.com/mickelsamuel/migrationpilot) are good open source linters for PostgreSQL, and one of them may suit you better. This is how all four did on the 12 projects above, for statements that rewrite, scan or index a table in use:

| Tool | Statements found | Findings that were right | 3,768 files |
|---|---|---|---|
| Altermath 1.0.0-beta.7 | 99.7% | 96.2% | 0.52 s |
| pgfence 0.10.0 | 99.2% | 81.5% | 1.9 s |
| Squawk 2.75.0 | 95.8% | 96.8% | 0.15 s |
| MigrationPilot 1.6.4 | 92.0% | 49.5% | 8.4 s |

**This is a personal benchmark by the author of Altermath**, made once in December 2026 on one machine: an Apple M1 with 8 GB of memory, macOS 27.2 and PostgreSQL 17.7. It covers only this one question, and other files and machines give other numbers. [bench/comparison.md](bench/comparison.md) has the method, its limits, and what the other tools do better.

## Architecture

```
altermath/
├── action.yml             # GitHub Action
├── crates/
│   ├── altermath/              # CLI binary
│   ├── altermath-core/         # Types, config, scoring
│   ├── altermath-parser/       # SQL parsing
│   ├── altermath-schema/       # Schema model & diff
│   ├── altermath-risk/         # Risk detection engine
│   ├── altermath-analysis/     # Rollback, zero-downtime
│   ├── altermath-advisor/      # Deployment recommendations
│   ├── altermath-engine/       # Analysis pipeline
│   ├── altermath-report/       # Export formats
│   ├── altermath-html/         # HTML reports
│   ├── altermath-theme/        # Color themes
│   └── altermath-terminal/     # TUI (ratatui)
├── bench/                 # Labelled MySQL and MariaDB migrations, comparison with other tools
├── fixtures/              # Test migrations
└── docs/                  # Documentation
```

## Development

```bash
cargo build
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

## License

MIT License — see [LICENSE](LICENSE).

## Roadmap

See [ROADMAP.md](ROADMAP.md). Changes are listed in [CHANGELOG.md](CHANGELOG.md).
