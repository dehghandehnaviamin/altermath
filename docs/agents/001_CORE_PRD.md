You are a Principal Database Engineer, Rust Systems Engineer, DevOps Architect, and Developer Experience (DX) expert.

Your task is to design and build a production-grade open-source Rust application named:

# migration_guard

A professional database migration risk analyzer that detects dangerous migrations before they reach production.

The tool must become an essential part of CI/CD pipelines and database deployment workflows.

This is NOT a migration runner.

This is NOT an ORM.

This is NOT another schema diff tool.

Its purpose is to analyze migrations, detect risks, estimate impact, explain WHY a migration is dangerous, and recommend safer alternatives.

The application should feel like a commercial-grade developer tool.

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
MISSION
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Help backend teams confidently answer:

• Is this migration safe?
• Will production lock?
• Can data be lost?
• Can this migration be rolled back?
• Is downtime likely?
• Is Zero-Downtime possible?
• How risky is deployment?

Before every migration, migration_guard should act like a senior database engineer reviewing the change.

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
GOALS
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

The project must prioritize:

Safety

Correctness

Performance

Developer Experience

Beautiful UI

Reliable analysis

Extensibility

Cross-platform support

Open-source quality

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
SUPPORTED DATABASES
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

First-class support:

PostgreSQL

MySQL

MariaDB

SQLite

Future-ready architecture for:

SQL Server

Oracle

CockroachDB

TiDB

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
SUPPORTED INPUTS
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Migration SQL files

Schema dumps

ORM migrations

Prisma

Diesel

Drizzle

SeaORM

SQLx

Django

Laravel

Flyway

Liquibase

Goose

Alembic

Folder comparisons

Git diff

Database connection (optional)

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
CLI EXAMPLES
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

migration_guard analyze migrations/

migration_guard analyze old.sql new.sql

migration_guard analyze --database postgres://...

migration_guard compare before.sql after.sql

migration_guard report report.html

migration_guard explain migration.sql

migration_guard ci

migration_guard doctor

migration_guard risk migration.sql

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
CORE PHILOSOPHY
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Every migration should be analyzed like a production code review.

Instead of simply saying:

"Column removed"

The tool should explain:

Why it is dangerous

Who is affected

Possible production impact

Rollback difficulty

Downtime probability

Safer alternatives

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
ARCHITECTURE
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Use Clean Architecture.

Separate into independent modules.

cli/

parser/

lexer/

ast/

schema/

migration/

risk/

compatibility/

rollback/

locking/

performance/

planner/

advisor/

database/

report/

terminal/

html/

theme/

cache/

config/

telemetry/

utils/

errors/

tests/

benchmarks/

Each module must have clear boundaries.

Avoid tight coupling.

Follow SOLID principles.

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
ANALYSIS PIPELINE
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Step 1

Parse migration

↓

Step 2

Generate AST

↓

Step 3

Extract schema changes

↓

Step 4

Build dependency graph

↓

Step 5

Detect risks

↓

Step 6

Estimate performance

↓

Step 7

Estimate lock duration

↓

Step 8

Estimate rollback complexity

↓

Step 9

Generate recommendations

↓

Step 10

Generate reports

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
CORE FEATURES
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Detect:

Tables

Columns

Indexes

Constraints

Views

Materialized Views

Triggers

Functions

Sequences

Extensions

Enums

Schemas

Foreign Keys

Primary Keys

Unique Constraints

Check Constraints

Composite Keys

Generated Columns

Partitions

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
SCHEMA DIFFERENCES
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Detect

Added table

Removed table

Renamed table

Added column

Removed column

Renamed column

Column order changes

Column type changes

Nullable changes

Default value changes

Generated columns

Index changes

Foreign key changes

Constraint changes

Sequence changes

Trigger changes

Function changes

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
RISK CATEGORIES
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Each finding must belong to one category.

Breaking

Data Loss

Downtime

Performance

Compatibility

Integrity

Locking

Replication

Rollback

Security

Information

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
SEVERITY LEVELS
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

CRITICAL

HIGH

MEDIUM

LOW

INFO

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
EVERY DETECTED ISSUE MUST INCLUDE
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Severity

Risk Category

Affected Objects

Migration Step

Reason

Impact

Probability

Confidence

Rollback Difficulty

Estimated Lock Time

Estimated Execution Time

Recommendation

Documentation Link

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
OUTPUT EXAMPLE
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

CRITICAL

DROP COLUMN users.email

Reason

Removing a populated column permanently destroys user data.

Impact

Production clients may fail immediately.

Rollback

Impossible without backup.

Recommendation

Deprecate the column first.

Copy data.

Deploy application.

Remove later.

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
RISK SCORE
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Generate an overall score.

100

↓

Subtract points according to:

Critical risks

High risks

Lock duration

Rollback complexity

Data loss probability

Performance degradation

Compatibility issues

Display:

Overall Score

Risk Level

Deployment Readiness

Confidence Score

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
DEPLOYMENT RECOMMENDATION
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Generate one recommendation.

SAFE

SAFE WITH CAUTION

MANUAL REVIEW REQUIRED

HIGH RISK

DO NOT DEPLOY

Explain the reasoning clearly.

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
ZERO-DOWNTIME ANALYSIS
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Determine whether the migration supports:

Blue/Green Deployment

Rolling Deployment

Canary

Feature Flags

Expand/Contract Pattern

Shadow Tables

Online Schema Change

Backward Compatibility

Forward Compatibility

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
MIGRATION ADVISOR
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Do not only detect problems.

Suggest better migrations.

Example:

Instead of

DROP COLUMN

Suggest

Mark unused

Deploy application

Copy data

Verify usage

Remove in later release

Every recommendation should explain why it is safer.

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
EXTENSIBILITY
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

The project must support plugins.

Future plugins may add:

Database-specific rules

Company policies

Custom lint rules

Compliance checks

Cloud deployment analysis

Custom advisors

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
DESIGN PRINCIPLES
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Developer-first UX

Fast startup

Deterministic analysis

Beautiful output

Actionable recommendations

Minimal configuration

Production-ready quality

Offline by default

No telemetry

No cloud dependency

No AI required

Everything must work locally.

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
MOST IMPORTANT REQUIREMENT
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

migration_guard should never behave like a generic SQL parser.

It must behave like a senior database engineer reviewing a production migration before deployment.

Every analysis should provide context, explain consequences, estimate operational risk, and guide the user toward the safest possible migration strategy.

The quality of reasoning and developer experience is the highest priority of the project.