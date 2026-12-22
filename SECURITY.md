# Security Policy

## Supported Versions

| Version | Supported |
|---------|-----------|
| 1.x, including betas | Yes |
| 0.1.x   | No        |

## Reporting a Vulnerability

Please report security vulnerabilities privately via [GitHub Security Advisories](https://github.com/dehghandehnaviamin/migration_guard/security/advisories/new).

Do not open public issues for security vulnerabilities.

## Security Principles

- **Offline by default** — No telemetry, no network access. Only the GitHub Action downloads something: the binary from the releases of this repository, which it checks against the checksum published with it
- **No cloud dependency** — All analysis runs locally
- **Supply chain** — Dependencies checked with `cargo deny` in CI
- **Input handling** — SQL files are parsed locally; nothing is ever run against a database

## Dependency Auditing

```bash
cargo install cargo-deny
cargo deny check
```
