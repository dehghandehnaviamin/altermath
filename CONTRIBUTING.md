# Contributing to migration_guard

Thank you for your interest in contributing! This project aims to be production-grade open source.

## Getting Started

```bash
git clone https://github.com/migration-guard/migration_guard.git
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
