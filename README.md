# Altermath

**See the aftermath of your `ALTER` before you run it.** Altermath finds risky statements in SQL migrations before they reach production.

It reads migration files and reports data loss, long locks, statements that break the running application, and changes that are hard to undo. It explains each problem, suggests a safer way, works offline and never connects to a database.

- **Databases:** PostgreSQL, MySQL, MariaDB and SQLite
- **Rules:** [about 40](https://altermath.bitcave.cloud/#rules), each with an example and a safer way
- **CI:** exit codes, a GitHub Action, SARIF, and annotations on the lines with findings
- **Reports:** terminal, interactive TUI, HTML, Markdown, JSON, CSV and SARIF
- **More:** rollback SQL, zero-downtime analysis and schema comparison

## Installation

The current version is a beta. To build it, with Rust 1.88 or newer:

```bash
cargo install --locked --git https://github.com/dehghandehnaviamin/altermath --tag v1.0.0-beta.6 altermath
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
- uses: dehghandehnaviamin/altermath@v1.0.0-beta.6
  with:
    paths: migrations
    dialect: postgresql
    fail-on: high
```

Set `sarif-file` and upload the file with `github/codeql-action/upload-sarif` to see the findings under code scanning. [action.yml](action.yml) lists all inputs. Name a full version as above: betas do not count as the latest release.

In a project with existing migrations, pass only the new files, since old ones cannot be changed any more. In a pull request:

```yaml
- uses: actions/checkout@v7
  with:
    fetch-depth: 0
- id: new
  shell: bash
  run: |
    {
      echo "files<<END_OF_FILES"
      git -c core.quotePath=false diff --name-only --diff-filter=A \
        "origin/$GITHUB_BASE_REF...HEAD" -- 'migrations/*.sql'
      echo "END_OF_FILES"
    } >> "$GITHUB_OUTPUT"
- if: steps.new.outputs.files != ''
  uses: dehghandehnaviamin/altermath@v1.0.0-beta.6
  with:
    paths: ${{ steps.new.outputs.files }}
```

### Django

Django writes migrations in Python. [The guide](https://altermath.bitcave.cloud/guides/django/) has a workflow that turns the new ones into SQL with `sqlmigrate` and checks them.

### pre-commit

The hook uses the `altermath` on your `PATH`:

```yaml
- repo: https://github.com/dehghandehnaviamin/altermath
  rev: v1.0.0-beta.6
  hooks:
    - id: altermath
      files: ^migrations/
```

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

- Only the files are read. Table sizes, column types and existing objects are not known, so a rule may report a change that is harmless in your case.
- A transaction that your migration tool opens around the file is not seen.
- Statements that cannot be understood, such as `DO` blocks, are reported as `unparsed-statement` for a manual review.
- The version of the database is not known. MariaDB 11.2 and newer copy tables without blocking writes, but Altermath reports the lock of earlier versions.

[bench/README.md](bench/README.md) shows what this means in practice: 77 labelled MySQL and MariaDB migrations, checked on real servers, with everything Altermath misses or reports without need.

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
├── bench/                 # Labelled MySQL and MariaDB migrations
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
