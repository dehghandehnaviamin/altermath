# Contributing to migration_guard

Thank you for your interest in contributing! This project aims to be production-grade open source.

## Getting Started

```bash
git clone https://github.com/dehghandehnaviamin/migration_guard.git
cd migration_guard
cargo install --path crates/migration_guard
cargo test --workspace
```

## Development Workflow

1. Create a feature branch from `main`
2. Make your changes with tests
3. Run quality checks:
   ```bash
   cargo fmt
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

The project uses Clean Architecture with independent crates. See `docs/agents/` for design specifications.

## Adding a Rule

1. Add its ID and summary to `crates/mg-core/src/rules.rs`
2. Report it from `crates/mg-risk/src/rules.rs`, or from `fallback.rs` when the SQL parser does not support the statement
3. Add statements that trigger it, and similar ones that must not, to `crates/mg-risk/tests/rules.rs`
4. Describe it in `docs/rules.md`

Tests fail when a rule is not tested or not documented.

## Releasing

1. Set the version in `Cargo.toml`, both for the workspace and the `mg-*` dependencies, and update `CHANGELOG.md`
2. Merge to `main`, then push the tag, for example `git tag v1.0.0 && git push origin v1.0.0`
3. Review and publish the draft release that the workflow creates
4. Run `cargo publish --workspace`

## Commit Conventions

Use clear, descriptive commit messages:

- `feat: add MySQL online DDL detection`
- `fix: parse dollar-quoted PostgreSQL strings`
- `docs: update CI integration guide`

## Reporting Issues

Use GitHub Issues with the appropriate template. Include:

- migration_guard version
- Database dialect
- SQL that reproduces the issue
- Expected vs actual behavior
