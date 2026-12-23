# Output and exit codes

This page describes what scripts and other tools may rely on. Within a major version, nothing here is removed or changes its meaning. New fields and new rules may appear in any minor version.

## Exit codes

| Code | Meaning |
|------|---------|
| 0 | The command succeeded. For `ci`, every path passed |
| 1 | `ci`: a path is riskier than allowed. `doctor`: a check failed |
| 2 | Error, such as an unreadable file, an invalid configuration or a wrong argument |

`analyze` exits with 0 whatever it finds. Use `ci` to fail a build.

`ci` fails a path when any of these is true:

- a finding is at or above `fail_on` (default: `high`)
- the safety score is below `min_safety_score`, if that is set
- the deployment recommendation is `DO_NOT_DEPLOY`

## Safety score

Scores run from 0 to 100, and **100 is the safest**. The overall score starts at 100 and loses points for each finding:

| Severity | Points |
|----------|--------|
| Critical | 40 |
| High | 25 |
| Medium | 15 |
| Low | 5 |
| Info | 1 |

| Recommendation | When |
|----------------|------|
| `DO_NOT_DEPLOY` | A critical finding, or a score below 40 |
| `HIGH_RISK` | A high finding, or a score below 60 |
| `MANUAL_REVIEW_REQUIRED` | A score below 75 |
| `SAFE_WITH_CAUTION` | A score below 90 |
| `SAFE` | Otherwise |

The first row that applies counts.

## JSON

`--format json` writes one object. `schema_version` is `1` and is raised when a field is removed or changes its meaning.

| Field | Content |
|-------|---------|
| `schema_version` | Version of this layout |
| `version`, `generated_at` | Tool version and time |
| `database`, `source` | Dialect and analyzed paths |
| `migration_steps` | Statements with `index`, `sql`, `file` and `line` |
| `findings` | See below |
| `score` | `overall`, `deployment`, `rollback`, `performance`, `complexity` (0 to 100), `confidence` (0 to 1), `risk_level`, `explanation` |
| `deployment_recommendation`, `deployment_reasoning` | See above |
| `zero_downtime` | Compatibility flags, `violations` and `suggestions` |
| `rollback` | `difficulty`, `rollback_sql` in the order to run it, and `warnings` for what needs manual work |
| `statistics` | Counts by severity and by kind of object. `ignored_count` is the number of findings that a comment in the SQL hides |

Fields of a finding that are useful to scripts:

| Field | Content |
|-------|---------|
| `id` | Fingerprint. Stays the same between runs, also when lines move |
| `rule_id` | One of the [rules](rules.md) |
| `severity` | `CRITICAL`, `HIGH`, `MEDIUM`, `LOW` or `INFO` |
| `category` | `BREAKING`, `DATA_LOSS`, `DOWNTIME`, `PERFORMANCE`, `COMPATIBILITY`, `INTEGRITY`, `LOCKING`, `SECURITY` or `INFORMATION` |
| `file`, `line` | Start of the statement, or `null` |
| `sql_statement`, `migration_step` | The statement and its index in `migration_steps` |
| `rollback_difficulty` | `AUTOMATIC`, `MANUAL`, `PARTIAL` or `IMPOSSIBLE` |

The remaining fields hold text for people, and their wording may change at any time.

The same is true for the terminal output, so scripts should read JSON or SARIF. Errors and the findings that `ci`, `analyze` and `risk` print show control characters in file and SQL names as escapes such as `\n`; the JSON keeps the original names.

## SARIF

`--format sarif` and `ci --sarif <file>` write SARIF 2.1.0. Critical and High become `error`, Medium becomes `warning`, and Low and Info become `note`. Paths are written as given on the command line, so run the tool from the repository root to have code scanning match them to files.
