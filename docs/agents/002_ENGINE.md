You are designing the core analysis engine for the Rust application:

# migration_guard

The Engine is the heart of the project.

It must NOT simply parse SQL.

It must understand how schema changes behave in production databases.

The goal is to simulate the reasoning of an experienced Database Reliability Engineer (DBRE).

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
ENGINE GOALS
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

For every migration determine:

• Is it safe?
• Will it block production traffic?
• Can data be lost?
• How expensive is it?
• Can it be rolled back?
• Does it require downtime?
• Can it run online?
• Is there a safer strategy?

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
ANALYSIS PIPELINE
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Phase 1

Parse SQL

↓

Build AST

↓

Normalize statements

↓

Resolve dependencies

↓

Build Schema Graph

↓

Generate Migration Graph

↓

Risk Analysis

↓

Performance Analysis

↓

Lock Analysis

↓

Rollback Analysis

↓

Compatibility Analysis

↓

Deployment Strategy

↓

Recommendation Engine

↓

Report Generation

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
SQL PARSER
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Support

CREATE

ALTER

DROP

RENAME

COMMENT

TRUNCATE

INSERT

UPDATE

DELETE

CREATE INDEX

DROP INDEX

CREATE VIEW

CREATE MATERIALIZED VIEW

CREATE FUNCTION

CREATE TRIGGER

CREATE TYPE

ALTER TYPE

Sequences

Extensions

Constraints

Partitions

Common PostgreSQL syntax

Common MySQL syntax

SQLite syntax

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
SCHEMA GRAPH
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Represent the schema as a graph.

Nodes

Tables

Columns

Indexes

Views

Triggers

Functions

Sequences

Enums

Schemas

Edges

Foreign Keys

Dependencies

Views

Functions

Generated Columns

Inheritance

Partitions

This graph is used to detect cascading effects.

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
MIGRATION GRAPH
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Each migration step becomes a node.

Dependencies determine execution order.

Detect

Circular operations

Conflicting operations

Redundant operations

Dead operations

Unsafe ordering

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
RISK ENGINE
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Every SQL operation receives a risk analysis.

Example

DROP TABLE

Risk

CRITICAL

Data Loss

100%

Rollback

Impossible

Downtime

Likely

Recommendation

Archive table first.

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
COLUMN ANALYSIS
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Detect

Added column

Removed column

Renamed column

Nullable changes

Type changes

Precision changes

Length changes

Encoding changes

Generated columns

Identity columns

Collation changes

Default value changes

Computed columns

Analyze

Existing data

Compatibility

Application impact

Migration complexity

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
TABLE ANALYSIS
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Detect

New table

Dropped table

Rename

Partitioning

Inheritance

Storage changes

Fillfactor

Compression

Statistics

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
INDEX ANALYSIS
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Detect

Missing indexes

Dropped indexes

Duplicate indexes

Unused indexes

Partial indexes

Unique indexes

Expression indexes

Concurrent indexes

Recommend

CREATE INDEX CONCURRENTLY

Where appropriate.

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
LOCK ANALYSIS
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Estimate

Lock type

Lock scope

Lock duration

Blocking probability

Concurrent query impact

Queue buildup

Deadlock risk

Classify

No Lock

Light Lock

Moderate Lock

Heavy Lock

Exclusive Lock

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
PERFORMANCE ANALYSIS
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Estimate

Table rewrite

Index rebuild

Sequential scan

Disk IO

CPU impact

Memory usage

Replication lag

Transaction duration

Vacuum requirements

Analyze

Small tables

Medium tables

Huge tables

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
DATA LOSS ANALYSIS
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Detect

DROP TABLE

DROP COLUMN

TRUNCATE

DELETE

CASCADE

ALTER TYPE

ENUM removal

CHECK removal

Constraint removal

Estimate

Rows affected

Recoverability

Backup requirement

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
ROLLBACK ENGINE
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Classify

Automatic rollback

Manual rollback

Partial rollback

Impossible rollback

Generate

Rollback SQL

Rollback steps

Warnings

Prerequisites

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
COMPATIBILITY ENGINE
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Determine

Backward compatible

Forward compatible

Breaking

Expand/Contract compatible

Blue/Green compatible

Rolling deployment compatible

Canary compatible

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
ZERO-DOWNTIME ENGINE
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Determine whether migration follows

Expand

Backfill

Deploy

Switch Reads

Switch Writes

Cleanup

Detect violations.

Suggest safer rollout plans.

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
DEPENDENCY ENGINE
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Track dependencies between

Tables

Indexes

Views

Triggers

Functions

Constraints

Materialized Views

Warn before destructive changes.

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
RECOMMENDATION ENGINE
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Every issue must include a recommendation.

Instead of

"Column removed"

Generate

Why this is risky

Production impact

Alternative migration

Recommended deployment order

Rollback strategy

Estimated operational impact

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
ESTIMATION ENGINE
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Estimate

Migration duration

Rows affected

Disk growth

Index build time

Replication delay

Blocking probability

Operational risk

Confidence level

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
DATABASE-SPECIFIC RULES
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

PostgreSQL

Detect

CREATE INDEX CONCURRENTLY

VACUUM requirements

REINDEX

ALTER TYPE behavior

Table rewrite triggers

Lock modes

MySQL

Online DDL

InnoDB behavior

Metadata locks

Instant DDL

SQLite

Table recreation

Limited ALTER support

Copy-table migrations

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
LINTER RULES
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Detect

DROP without backup

ALTER without transaction

Large transaction

Unsafe default values

Redundant indexes

Missing indexes after FK creation

Long-running migrations

Unsafe cascades

Massive UPDATE

Massive DELETE

SELECT INTO production tables

Blocking DDL

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
CUSTOM RULE ENGINE
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Allow users to define rules.

Example

Disallow DROP TABLE

Disallow TRUNCATE

Require CREATE INDEX CONCURRENTLY

Require IF EXISTS

Maximum lock time

Maximum migration duration

Company naming conventions

Required comments

Required rollback scripts

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
SCORING ENGINE
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Calculate

Risk Score

Safety Score

Deployment Score

Rollback Score

Performance Score

Complexity Score

Confidence Score

Each score must explain how it was calculated.

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
OUTPUT MODEL
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Each finding must contain

Unique ID

Severity

Category

Database

SQL Statement

Affected Objects

Description

Technical Explanation

Operational Impact

Production Impact

Estimated Lock

Estimated Runtime

Rollback Difficulty

Safer Alternative

Documentation Reference

Confidence

━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
ENGINE DESIGN PRINCIPLES
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

Deterministic

Explainable

Fast

Extensible

Database-aware

Rule-driven

Testable

No hidden heuristics

Every conclusion must be reproducible and traceable to explicit analysis rules.

The engine should resemble a database query planner and migration reviewer combined, not a simple SQL linter.