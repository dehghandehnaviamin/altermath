# Migration Guard

**Finds risky statements in SQL migrations before they reach production.**

migration_guard reads migration files and reports data loss, long locks, statements that break the running application, and changes that are hard to undo. It explains each problem and suggests a safer way. It works offline and never connects to a database.

- **Databases:** PostgreSQL, MySQL, MariaDB and SQLite
- **Rules:** [about 30](https://dehghandehnaviamin.github.io/migration_guard/#rules), each with an example and a safer way
- **CI:** exit codes, a GitHub Action, SARIF, and annotations on the lines with findings
- **Reports:** terminal, interactive TUI, HTML, Markdown, JSON, CSV and SARIF
- **More:** rollback SQL, zero-downtime analysis and schema comparison

## Installation

The current version is a beta. To build it, with Rust 1.88 or newer:

```bash
cargo install --locked --git https://github.com/dehghandehnaviamin/migration_guard --tag v1.0.0-beta.4 migration_guard
```

Binaries for Linux, macOS and Windows are attached to each [release](https://github.com/dehghandehnaviamin/migration_guard/releases). Unpack the archive for your system and put `migration_guard` on your `PATH`.

The macOS binaries are not notarized by Apple, so macOS may block one that was downloaded with a browser. After checking the file against its `.sha256`, remove the download mark in the unpacked folder:

```bash
xattr -d com.apple.quarantine migration_guard
```

## Quick Start

```bash
# Analyze files or directories
migration_guard analyze migrations/

# Fail when a file is riskier than allowed
migration_guard ci migrations/

# Another database
migration_guard --dialect mysql analyze migrations/
```

```
$ migration_guard analyze fixtures/unsafe/001_drop_column.sql

migration_guard  postgresql
────────────────────────────────────────────────────────────

Deployment: DO NOT DEPLOY
Safety score 45 with 1 critical and 0 high finding(s). Redesign the migration before it reaches production.

Safety Score: 45 / 100  (100 = safest, confidence: 96%)

Findings (2)

  ▲ CRITICAL DROP COLUMN users.email
    fixtures/unsafe/001_drop_column.sql:2 · drop-column
    Dropping `users.email` permanently removes the data in the column.
    → Drop the column only after no deployed version uses it.
    SQL: ALTER TABLE users DROP COLUMN email

  ▲ MEDIUM CREATE INDEX without CONCURRENTLY on users
    fixtures/unsafe/001_drop_column.sql:5 · create-index-not-concurrent
    Writes to `users` are blocked until the index is built.
    → Use CREATE INDEX CONCURRENTLY for tables with traffic.
    SQL: CREATE INDEX idx_users_name ON users (name)
```

## CI

### GitHub Actions

```yaml
- uses: actions/checkout@v7
- uses: dehghandehnaviamin/migration_guard@v1.0.0-beta.4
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
  uses: dehghandehnaviamin/migration_guard@v1.0.0-beta.4
  with:
    paths: ${{ steps.new.outputs.files }}
```

### pre-commit

The hook uses the `migration_guard` on your `PATH`:

```yaml
- repo: https://github.com/dehghandehnaviamin/migration_guard
  rev: v1.0.0-beta.4
  hooks:
    - id: migration_guard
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

Create `migration_guard.toml` in the directory you run the tool from. All settings are optional. `ignore_rules`, `severity_overrides` and `min_safety_score` are not set by default; the other values below are the defaults:

```toml
[database]
dialect = "postgresql"

[rules]
disallow_drop_table = true
disallow_truncate = true
require_concurrent_index = false
require_if_exists = true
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

## Architecture

```
migration_guard/
├── action.yml             # GitHub Action
├── crates/
│   ├── migration_guard/   # CLI binary
│   ├── mg-core/           # Types, config, scoring
│   ├── mg-parser/         # SQL parsing
│   ├── mg-schema/         # Schema model & diff
│   ├── mg-risk/           # Risk detection engine
│   ├── mg-analysis/       # Rollback, zero-downtime
│   ├── mg-advisor/        # Deployment recommendations
│   ├── mg-engine/         # Analysis pipeline
│   ├── mg-report/         # Export formats
│   ├── mg-html/           # HTML reports
│   ├── mg-theme/          # Color themes
│   └── mg-terminal/       # TUI (ratatui)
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
