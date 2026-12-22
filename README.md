# Migration Guard

**Professional database migration risk analyzer for CI/CD pipelines.**

migration_guard analyzes SQL migrations like a senior database engineer — detecting data loss, locking risks, rollback problems, and deployment blockers before they reach production.

## Features

- **Risk analysis** — Detects DROP COLUMN, TRUNCATE, unqualified DELETE/UPDATE, type changes, and more
- **Deployment recommendation** — SAFE, SAFE WITH CAUTION, MANUAL REVIEW, HIGH RISK, DO NOT DEPLOY
- **Risk scoring** — 0–100 score with safety, rollback, and confidence metrics
- **Zero-downtime analysis** — Expand/contract violations, concurrent index recommendations
- **Schema diff** — Compare before/after SQL files
- **Beautiful output** — Terminal UI (ratatui), HTML reports, JSON, Markdown, SARIF, CSV
- **CI integration** — `migration_guard ci` exits non-zero on configurable thresholds
- **Offline-first** — No telemetry, no cloud dependency

## Supported Databases

PostgreSQL · MySQL · MariaDB · SQLite

## Installation

From a local checkout, install the CLI into `~/.cargo/bin`:

```bash
cargo install --path crates/migration_guard
```

The repo root is a workspace-only `Cargo.toml`, so install from the binary crate path above — not from `.`.

Make sure `~/.cargo/bin` is on your `PATH`:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
```

Verify the install:

```bash
migration_guard doctor
```

## Quick Start

```bash
# Analyze a migration file
migration_guard analyze fixtures/unsafe/001_drop_column.sql

# Analyze a directory of migrations
migration_guard analyze fixtures/safe/

# Compare two schema files
migration_guard compare fixtures/schemas/before.sql fixtures/schemas/after.sql

# Interactive TUI
migration_guard analyze fixtures/unsafe/001_drop_column.sql --tui

# Generate HTML report
migration_guard analyze fixtures/unsafe/001_drop_column.sql --html report.html

# CI mode
migration_guard ci fixtures/

# Health check
migration_guard doctor
```

### Development (without installing)

```bash
cargo build --release
cargo run -p migration_guard -- analyze fixtures/unsafe/001_drop_column.sql
```

## Example Output

```
migration_guard  postgresql
────────────────────────────────────────

Deployment: DO NOT DEPLOY
Risk score is 45 with 1 critical findings. This migration should not reach production without redesign.

Risk Score: 45 / 100  (confidence: 90%)

Findings (2)

  ▲ CRITICAL DROP COLUMN users.email
    Removing column `email` from `users` permanently destroys stored data.
    → Follow expand/contract migration pattern.
    SQL: ALTER TABLE users DROP COLUMN email

  ▲ MEDIUM Rollback concern
    DROP COLUMN on `users` is irreversible without backup
    → Prepare rollback scripts and verify backup/recovery procedures before deploying.
```

## Architecture

```
migration_guard/
├── crates/
│   ├── migration_guard/   # CLI binary
│   ├── mg-core/           # Types, config, scoring
│   ├── mg-parser/         # SQL parsing
│   ├── mg-schema/         # Schema graph & diff
│   ├── mg-risk/           # Risk detection engine
│   ├── mg-analysis/       # Lock, rollback, compatibility
│   ├── mg-advisor/        # Deployment recommendations
│   ├── mg-engine/         # Analysis pipeline
│   ├── mg-report/         # Export formats
│   ├── mg-html/           # HTML reports
│   ├── mg-theme/          # Color themes
│   └── mg-terminal/       # TUI (ratatui)
├── fixtures/              # Test migrations
└── docs/                  # Documentation
```

## Configuration

Create `migration_guard.toml` in your project root:

```toml
[database]
dialect = "postgresql"

[rules]
disallow_drop_table = true
disallow_truncate = true
require_concurrent_index = false
require_if_exists = true
ignore_rules = ["rollback-concern"]

[rules.severity_overrides]
rename-column = "medium"

[ci]
fail_on = "high"
max_risk_score = 70 # fail when the score (100 = safest) drops below this

[theme]
name = "dark"
```

Command-line options such as `--dialect`, `--format` and `ci --fail-on` take precedence over the file. An invalid file is an error, not a fallback to defaults.

`ignore_rules` and `severity_overrides` take rule IDs. Each finding in the JSON output carries its ID in `rule_id`; the full list is in [`rule_ids.rs`](crates/mg-core/src/rule_ids.rs).

## CLI Commands

| Command | Description |
|---------|-------------|
| `analyze` | Analyze migration files or directories |
| `compare` | Compare two SQL schema files |
| `report` | Generate report from JSON analysis |
| `explain` | Detailed explanation of migration risks |
| `ci` | CI mode with exit codes |
| `doctor` | Check installation and configuration |
| `risk` | Quick risk summary |

## Development

```bash
cargo build
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
```

## License

MIT License — see [LICENSE](LICENSE).

## Roadmap

See [ROADMAP.md](ROADMAP.md) for planned milestones.
