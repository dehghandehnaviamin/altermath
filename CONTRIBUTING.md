# Contributing to Altermath

Thank you for your interest in contributing! This project aims to be production-grade open source.

## Getting Started

```bash
git clone https://github.com/dehghandehnaviamin/altermath.git
cd altermath
cargo install --path crates/altermath
cargo test --workspace
```

## Development Workflow

1. Create a feature branch from `main`
2. Make your changes with tests
3. Run quality checks:
   ```bash
   cargo fmt --all
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```
4. Submit a pull request

## Coding Standards

- Follow idiomatic Rust
- No `unwrap()` in production code paths
- Every bug fix should include a regression test
- Document public APIs with rustdoc

## Architecture

The project is split into small crates, listed in the [README](README.md#architecture). `altermath-core` holds the shared types, `altermath-engine` runs the analysis, and `altermath` is the command line tool.

`docs/agents/` holds the original design briefs. They include ideas that were never built, so rely on the code, [docs/rules.md](docs/rules.md) and [docs/output.md](docs/output.md) for the current behaviour.

## Adding a Rule

1. Add its ID and summary to `crates/altermath-core/src/rules.rs`
2. Report it from `crates/altermath-risk/src/rules.rs`, or from `fallback.rs` when the SQL parser does not support the statement
3. Add statements that trigger it, and similar ones that must not, to `crates/altermath-risk/tests/rules.rs`
4. Describe it in `docs/rules.md`
5. Add its page to `site/rules.toml`, with a risky example and a safer way

Tests fail when a rule is not tested or not documented, and the site is not built without the page.

## The MySQL Corpus

`bench/mysql` holds labelled migrations for MySQL and MariaDB, described in its [README](bench/README.md). A test lists every risk that is missed and every false alarm. Update that list when a rule changes, then write the table again:

```bash
cargo build --release
python3 bench/run.py
```

A new or changed file needs a check on real servers, with Docker: `python3 bench/verify.py NAME`.

## The Website

`site/build.py` builds it from `docs/rules.md`, `site/rules.toml` and `site/django.html`, and runs `altermath` on every example. It needs Python 3.11 or newer:

```bash
cargo build --release
python3 site/build.py
python3 -m http.server --directory target/site
```

## Releasing

1. Set the version in `Cargo.toml`, both for the workspace and the `altermath-*` dependencies, then run `cargo update --workspace`
2. Update `CHANGELOG.md`, and the versions in `README.md`
3. Merge to `main` and wait for CI, then push the tag, for example `git tag v1.0.0 && git push origin v1.0.0`
4. Test a binary from the draft release that the workflow creates, then publish the draft
5. Run `cargo publish --workspace`. A published version cannot be deleted

## Commit Conventions

Use clear, descriptive commit messages:

- `feat: add MySQL online DDL detection`
- `fix: parse dollar-quoted PostgreSQL strings`
- `docs: update CI integration guide`

## Reporting Issues

Use GitHub Issues with the appropriate template. Include:

- Altermath version
- Database dialect
- SQL that reproduces the issue
- Expected vs actual behavior
