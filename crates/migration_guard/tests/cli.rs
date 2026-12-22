//! End-to-end tests that run the compiled binary.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Empty working directory for one test, so no outside configuration is found.
fn workdir(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, name: &str, content: &str) {
    std::fs::write(dir.join(name), content).unwrap();
}

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_migration_guard"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

fn json(dir: &Path, args: &[&str]) -> serde_json::Value {
    let output = run(dir, args);
    assert!(output.status.success(), "{}", stderr(&output));
    serde_json::from_slice(&output.stdout).unwrap()
}

fn rule_ids(report: &serde_json::Value) -> Vec<&str> {
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["rule_id"].as_str().unwrap())
        .collect()
}

#[test]
fn analyze_reads_every_file_when_given_two() {
    let dir = workdir("two_files");
    write(&dir, "1.sql", "DROP TABLE users;");
    write(&dir, "2.sql", "CREATE TABLE a (id INT);");

    let report = json(&dir, &["analyze", "1.sql", "2.sql", "--format", "json"]);

    assert_eq!(report["statistics"]["total_statements"], 2);
    assert!(rule_ids(&report).contains(&"drop-table"));
}

#[test]
fn ci_rejects_missing_paths_and_empty_directories() {
    let dir = workdir("ci_empty");
    std::fs::create_dir(dir.join("empty")).unwrap();

    assert!(!run(&dir, &["ci"]).status.success());

    let output = run(&dir, &["ci", "empty"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("no .sql files found"));
}

#[test]
fn ci_reports_every_failing_path() {
    let dir = workdir("ci_all_paths");
    write(&dir, "1.sql", "DROP TABLE a;");
    write(&dir, "2.sql", "DROP TABLE b;");
    write(&dir, "3.sql", "CREATE TABLE c (id INT);");

    let output = run(&dir, &["ci", "1.sql", "2.sql", "3.sql"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("failed for 1.sql"));
    assert!(stderr(&output).contains("failed for 2.sql"));
    assert!(!stderr(&output).contains("failed for 3.sql"));
}

#[test]
fn dialect_comes_from_config_unless_given_on_the_command_line() {
    let dir = workdir("dialect");
    write(&dir, "m.sql", "ALTER TABLE `users` DROP COLUMN `email`;");
    write(
        &dir,
        "migration_guard.toml",
        "[database]\ndialect = \"mysql\"\n",
    );

    let report = json(&dir, &["analyze", "m.sql", "--format", "json"]);
    assert_eq!(report["database"], "mysql");

    let output = run(&dir, &["--dialect", "postgresql", "analyze", "m.sql"]);
    assert!(!output.status.success());
}

#[test]
fn fail_on_comes_from_config_unless_given_on_the_command_line() {
    let dir = workdir("fail_on");
    write(&dir, "m.sql", "ALTER TABLE users RENAME COLUMN a TO b;");
    write(
        &dir,
        "migration_guard.toml",
        "[ci]\nfail_on = \"critical\"\n",
    );

    assert_eq!(run(&dir, &["ci", "m.sql"]).status.code(), Some(0));
    let output = run(&dir, &["ci", "m.sql", "--fail-on", "high"]);
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn ci_enforces_the_configured_score() {
    let dir = workdir("score");
    write(&dir, "m.sql", "ALTER TABLE users RENAME COLUMN a TO b;");
    write(
        &dir,
        "migration_guard.toml",
        "[ci]\nfail_on = \"critical\"\nmax_risk_score = 80\n",
    );

    let output = run(&dir, &["ci", "m.sql"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("score 75 is below the required 80"));
}

#[test]
fn output_format_comes_from_config() {
    let dir = workdir("format");
    write(&dir, "m.sql", "CREATE TABLE a (id INT);");
    write(
        &dir,
        "migration_guard.toml",
        "[output]\nformat = \"json\"\n",
    );

    let report = json(&dir, &["analyze", "m.sql"]);
    assert_eq!(report["score"]["overall"], 100);
}

#[test]
fn invalid_configuration_is_an_error() {
    let dir = workdir("bad_config");
    write(&dir, "m.sql", "CREATE TABLE a (id INT);");

    for (config, message) in [
        ("[ci\nbroken", "failed to parse"),
        ("[database]\ndialect = \"orcale\"", "unknown dialect"),
        ("[ci]\nfail_on = \"banana\"", "unknown severity"),
        ("[rules]\nignore_rules = [\"nope\"]", "unknown rule"),
        ("[output]\nformat = \"docx\"", "unknown output.format"),
    ] {
        write(&dir, "migration_guard.toml", config);
        let output = run(&dir, &["analyze", "m.sql"]);
        assert!(!output.status.success(), "accepted: {config}");
        assert!(stderr(&output).contains(message), "{}", stderr(&output));
    }
}

#[test]
fn doctor_reports_a_broken_configuration() {
    let dir = workdir("doctor");
    assert!(run(&dir, &["doctor"]).status.success());

    write(&dir, "migration_guard.toml", "[ci\nbroken");
    let output = run(&dir, &["doctor"]);
    assert!(!output.status.success());
    assert!(stdout(&output).contains("✖ Configuration"));
}

#[test]
fn invalid_command_line_values_are_errors() {
    let dir = workdir("bad_args");
    write(&dir, "m.sql", "CREATE TABLE a (id INT);");

    for args in [
        &["--dialect", "orcale", "analyze", "m.sql"][..],
        &["ci", "m.sql", "--fail-on", "banana"],
        &["analyze", "m.sql", "--database", "postgres://localhost/x"],
    ] {
        assert!(!run(&dir, args).status.success(), "accepted: {args:?}");
    }
}

#[test]
fn ignored_rules_and_severity_overrides_apply() {
    let dir = workdir("rules");
    write(&dir, "m.sql", "DROP TABLE users;");
    write(
        &dir,
        "migration_guard.toml",
        "[rules]\nignore_rules = [\"rollback-concern\", \"drop-without-if-exists\"]\n\
         [rules.severity_overrides]\ndrop-table = \"low\"\n",
    );

    let report = json(&dir, &["analyze", "m.sql", "--format", "json"]);

    assert_eq!(rule_ids(&report), ["drop-table"]);
    assert_eq!(report["findings"][0]["severity"], "LOW");
    assert_eq!(report["score"]["overall"], 95);
}

#[test]
fn require_if_exists_can_be_turned_off() {
    let dir = workdir("if_exists");
    write(&dir, "with.sql", "DROP INDEX IF EXISTS i;");
    write(&dir, "without.sql", "DROP INDEX i;");
    let flagged = |file: &str| {
        let report = json(&dir, &["analyze", file, "--format", "json"]);
        rule_ids(&report).contains(&"drop-without-if-exists")
    };

    assert!(flagged("without.sql"));
    assert!(!flagged("with.sql"));

    write(
        &dir,
        "migration_guard.toml",
        "[rules]\nrequire_if_exists = false\n",
    );
    assert!(!flagged("without.sql"));
}

#[test]
fn settings_without_effect_print_a_warning() {
    let dir = workdir("unsupported");
    write(&dir, "m.sql", "CREATE TABLE a (id INT);");
    write(
        &dir,
        "migration_guard.toml",
        "[rules]\nmax_lock_seconds = 1\n",
    );

    let output = run(&dir, &["analyze", "m.sql"]);
    assert!(output.status.success());
    assert!(stderr(&output).contains("rules.max_lock_seconds"));
}

#[test]
fn long_non_ascii_sql_does_not_crash() {
    let dir = workdir("non_ascii");
    // Two table names of different length, so one of them cuts mid-character
    // if the output is ever truncated by bytes again.
    for table in ["t", "tt"] {
        let text = "سلام ".repeat(40);
        write(
            &dir,
            "m.sql",
            &format!("DROP TABLE \"{table}{text}\"; UPDATE {table} SET name = '{text}';"),
        );
        let output = run(&dir, &["analyze", "m.sql"]);
        assert!(output.status.success(), "{}", stderr(&output));
    }
}

#[test]
fn compare_counts_each_finding_once() {
    let dir = workdir("compare");
    write(&dir, "before.sql", "CREATE TABLE a (id INT, b INT);");
    write(
        &dir,
        "after.sql",
        "CREATE TABLE a (id INT); DROP TABLE other;",
    );

    let report = json(
        &dir,
        &["compare", "before.sql", "after.sql", "--format", "json"],
    );

    let critical = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["severity"] == "CRITICAL")
        .count();
    assert_eq!(critical, 2);
    assert_eq!(report["statistics"]["critical_count"], 2);
}

#[test]
fn every_finding_has_a_known_rule_id() {
    let dir = workdir("rule_ids");
    write(
        &dir,
        "migration_guard.toml",
        "[rules]\nrequire_concurrent_index = true\n",
    );
    write(
        &dir,
        "before.sql",
        "CREATE TABLE gone (id INT);\n\
         CREATE TABLE a (id INT, removed INT, typed INT, nullable INT);\n\
         CREATE INDEX old_index ON a (id);",
    );
    write(
        &dir,
        "after.sql",
        "CREATE TABLE a (id INT, typed TEXT, nullable INT NOT NULL, added INT);\n\
         CREATE TABLE fresh (id INT);\n\
         CREATE INDEX new_index ON a (id);\n\
         CREATE UNIQUE INDEX CONCURRENTLY u ON a (id);\n\
         DROP TABLE x;\nDROP INDEX i;\nTRUNCATE x;\nDELETE FROM x;\nUPDATE x SET a = 1;\n\
         ALTER TABLE x DROP COLUMN a;\nALTER TABLE x ALTER COLUMN a TYPE TEXT;\n\
         ALTER TABLE x ADD COLUMN b INT NOT NULL;\nALTER TABLE x RENAME COLUMN c TO d;",
    );

    let mut seen: Vec<String> = Vec::new();
    let report = json(
        &dir,
        &["compare", "before.sql", "after.sql", "--format", "json"],
    );
    seen.extend(rule_ids(&report).iter().map(|id| id.to_string()));

    // Only reported when require_concurrent_index is off.
    std::fs::remove_file(dir.join("migration_guard.toml")).unwrap();
    write(&dir, "unique.sql", "CREATE UNIQUE INDEX u ON a (id);");
    let report = json(&dir, &["analyze", "unique.sql", "--format", "json"]);
    seen.extend(rule_ids(&report).iter().map(|id| id.to_string()));

    seen.sort();
    seen.dedup();
    let mut known: Vec<&str> = mg_core::RULE_IDS.to_vec();
    known.sort();
    assert_eq!(seen, known);
}
