# Security Policy

## Supported Versions

| Version | Supported |
|---------|-----------|
| 0.1.x   | Yes       |

## Reporting a Vulnerability

Please report security vulnerabilities privately via GitHub Security Advisories or by emailing the maintainers.

Do not open public issues for security vulnerabilities.

## Security Principles

- **Offline by default** — No telemetry, no hidden network access
- **No cloud dependency** — All analysis runs locally
- **Supply chain** — Dependencies audited via `cargo audit` in CI
- **Input handling** — SQL files are parsed locally; no execution against databases unless explicitly configured

## Dependency Auditing

```bash
cargo install cargo-audit
cargo audit
```
