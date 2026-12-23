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
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_altermath"))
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
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("no .sql files found"));
}

#[test]
fn unreadable_files_are_named_once_with_the_cause() {
    let dir = workdir("unreadable");
    std::fs::create_dir(dir.join("sql")).unwrap();
    write(&dir, "sql/1.sql", "SELECT 1;");
    std::fs::write(dir.join("sql/2.sql"), b"SELECT '\xff';").unwrap();

    for (args, file) in [
        (vec!["analyze", "missing.sql"], Path::new("missing.sql")),
        (vec!["ci", "missing.sql"], Path::new("missing.sql")),
        (
            vec!["-c", "missing.toml", "ci", "sql/1.sql"],
            Path::new("missing.toml"),
        ),
        (vec!["ci", "sql"], &Path::new("sql").join("2.sql")),
    ] {
        let output = run(&dir, &args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");

        let cause = std::fs::read_to_string(dir.join(file)).unwrap_err();
        assert_eq!(
            stderr(&output),
            format!("error: cannot read {}: {cause}\n", file.display())
        );
    }
}

/// A line that starts with `::` is a command for GitHub Actions.
fn assert_not_forged(dir: &Path, path: &str) {
    for command in ["ci", "analyze", "risk"] {
        let output = Command::new(env!("CARGO_BIN_EXE_altermath"))
            .args([command, path])
            .current_dir(dir)
            .env("GITHUB_ACTIONS", "true")
            .output()
            .unwrap();
        let text = stdout(&output) + &stderr(&output);
        assert!(text.contains(r"\n::error::forged\u{1b}[31m"), "{text}");
        assert!(!text.contains("\n::error::forged"), "{text}");
        assert!(!text.contains('\x1b'), "{text}");
    }
}

#[test]
fn names_in_sql_cannot_forge_log_lines() {
    let dir = workdir("forged_sql");
    write(&dir, "1.sql", "DROP TABLE \"a\n::error::forged\x1b[31m\";");
    assert_not_forged(&dir, "1.sql");
}

/// Windows does not allow such file names.
#[cfg(unix)]
#[test]
fn file_names_cannot_forge_log_lines() {
    let dir = workdir("forged_file");
    let name = "a\n::error::forged\x1b[31m.sql";

    std::fs::create_dir(dir.join("unreadable")).unwrap();
    std::fs::write(dir.join("unreadable").join(name), b"SELECT '\xff';").unwrap();
    assert_not_forged(&dir, "unreadable");

    std::fs::create_dir(dir.join("readable")).unwrap();
    write(&dir.join("readable"), name, "DROP TABLE users;");
    let output = run(&dir, &["ci", "readable"]);
    assert!(!stdout(&output).contains("\n::error::forged"));
    let output = run(&dir, &["analyze", "readable"]);
    assert!(!stdout(&output).contains("\n::error::forged"));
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
    write(&dir, "altermath.toml", "[database]\ndialect = \"mysql\"\n");

    let report = json(&dir, &["analyze", "m.sql", "--format", "json"]);
    assert_eq!(report["database"], "mysql");

    let args = [
        "--dialect",
        "sqlite",
        "analyze",
        "m.sql",
        "--format",
        "json",
    ];
    assert_eq!(json(&dir, &args)["database"], "sqlite");
}

#[test]
fn config_with_the_former_name_is_still_read() {
    let dir = workdir("former_name");
    write(&dir, "m.sql", "ALTER TABLE users ADD COLUMN a INT;");
    let dialect = |name: &str| format!("[database]\ndialect = \"{name}\"\n");
    let args = ["analyze", "m.sql", "--format", "json"];

    write(&dir, "migration_guard.toml", &dialect("mysql"));
    assert_eq!(json(&dir, &args)["database"], "mysql");

    write(&dir, "altermath.toml", &dialect("sqlite"));
    assert_eq!(json(&dir, &args)["database"], "sqlite");
}

#[test]
fn fail_on_comes_from_config_unless_given_on_the_command_line() {
    let dir = workdir("fail_on");
    write(&dir, "m.sql", "ALTER TABLE users RENAME COLUMN a TO b;");
    write(&dir, "altermath.toml", "[ci]\nfail_on = \"critical\"\n");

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
        "altermath.toml",
        "[ci]\nfail_on = \"critical\"\nmin_safety_score = 80\n",
    );

    let output = run(&dir, &["ci", "m.sql"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("score 70 is below the required 80"));

    // The name used before 1.0 still works.
    write(
        &dir,
        "altermath.toml",
        "[ci]\nfail_on = \"critical\"\nmax_risk_score = 80\n",
    );
    assert_eq!(run(&dir, &["ci", "m.sql"]).status.code(), Some(1));
}

#[test]
fn output_format_comes_from_config() {
    let dir = workdir("format");
    write(&dir, "m.sql", "CREATE TABLE a (id INT);");
    write(&dir, "altermath.toml", "[output]\nformat = \"json\"\n");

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
        ("[ci]\nfail_onn = \"high\"", "unknown field"),
    ] {
        write(&dir, "altermath.toml", config);
        let output = run(&dir, &["analyze", "m.sql"]);
        assert_eq!(output.status.code(), Some(2), "accepted: {config}");
        assert!(stderr(&output).contains(message), "{}", stderr(&output));
    }
}

#[test]
fn doctor_reports_a_broken_configuration() {
    let dir = workdir("doctor");
    assert!(run(&dir, &["doctor"]).status.success());

    write(&dir, "altermath.toml", "[ci\nbroken");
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
        assert_eq!(run(&dir, args).status.code(), Some(2), "accepted: {args:?}");
    }
}

#[test]
fn ignored_rules_and_severity_overrides_apply() {
    let dir = workdir("rules");
    write(&dir, "m.sql", "DROP TABLE users;");
    write(
        &dir,
        "altermath.toml",
        "[rules]\nignore_rules = [\"drop-without-if-exists\", \"missing-lock-timeout\"]\n\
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
        "altermath.toml",
        "[rules]\nrequire_if_exists = false\n",
    );
    assert!(!flagged("without.sql"));
}

#[test]
fn require_lock_timeout_can_be_turned_off() {
    let dir = workdir("lock_timeout");
    write(&dir, "m.sql", "ALTER TABLE users ADD COLUMN age INT;");
    let args = ["analyze", "m.sql", "--format", "json"];
    assert_eq!(rule_ids(&json(&dir, &args)), ["missing-lock-timeout"]);

    write(
        &dir,
        "altermath.toml",
        "[rules]\nrequire_lock_timeout = false\n",
    );
    assert!(rule_ids(&json(&dir, &args)).is_empty());
}

/// The labels in `bench/mysql` were checked on real servers. Every risk that is
/// missed and every false alarm of Medium or higher is listed here.
#[test]
fn mysql_corpus_is_judged_as_before() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/mysql");
    let mut missed = Vec::new();
    let mut false_alarms = Vec::new();
    let mut names: Vec<String> = std::fs::read_dir(&corpus)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != "schema.sql")
        .collect();
    names.sort();
    assert!(names.len() > 70);

    for name in &names {
        let sql = std::fs::read_to_string(corpus.join(name)).unwrap();
        for dialect in ["mysql", "mariadb"] {
            let label = format!("-- {dialect}: ");
            let Some(label) = sql.lines().find_map(|line| line.strip_prefix(&label)) else {
                continue;
            };
            let args = ["--dialect", dialect, "analyze", name, "--format", "json"];
            let report = json(&corpus, &args);
            let findings = report["findings"].as_array().unwrap();
            let serious = findings.iter().any(|f| f["severity"] != "LOW");
            let case = format!("{} {dialect}", name.trim_end_matches(".sql"));
            match label {
                "safe" if serious => false_alarms.push(case),
                "safe" => {}
                _ if findings.is_empty() => missed.push(case),
                _ => {}
            }
        }
    }
    assert_eq!(
        missed,
        [
            "drop-default mysql",
            "drop-default mariadb",
            "update-most-rows mysql",
            "update-most-rows mariadb",
        ]
    );
    assert_eq!(
        false_alarms,
        [
            "enum-append mysql",
            "enum-append mariadb",
            "rebuild-table mysql",
            "rebuild-table mariadb",
            "varchar-longer mysql",
            "varchar-longer mariadb",
            "varchar-past-255 mariadb",
        ]
    );
}

#[test]
fn settings_without_effect_print_a_warning() {
    let dir = workdir("unsupported");
    write(&dir, "m.sql", "CREATE TABLE a (id INT);");
    write(&dir, "altermath.toml", "[rules]\nmax_lock_seconds = 1\n");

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
fn a_statement_that_cannot_be_parsed_does_not_hide_the_others() {
    let dir = workdir("unparsed");
    write(&dir, "m.sql", "ALTR TABLE users;\n\nDROP TABLE users;");

    let report = json(&dir, &["analyze", "m.sql", "--format", "json"]);

    assert_eq!(
        rule_ids(&report),
        [
            "unparsed-statement",
            "drop-table",
            "drop-without-if-exists",
            "missing-lock-timeout"
        ]
    );
    assert_eq!(report["findings"][1]["file"], "m.sql");
    assert_eq!(report["findings"][1]["line"], 3);
}

/// The JSON layout is a public contract. A change here that removes or renames
/// a key needs a new `SCHEMA_VERSION`.
#[test]
fn json_layout_is_stable() {
    let dir = workdir("json_layout");
    write(&dir, "m.sql", "DROP TABLE IF EXISTS users;");
    let report = json(&dir, &["analyze", "m.sql", "--format", "json"]);
    let keys = |value: &serde_json::Value| -> Vec<String> {
        value.as_object().unwrap().keys().cloned().collect()
    };

    assert_eq!(report["schema_version"], 1);
    assert_eq!(
        keys(&report),
        [
            "database",
            "deployment_reasoning",
            "deployment_recommendation",
            "findings",
            "generated_at",
            "migration_steps",
            "rollback",
            "schema_version",
            "score",
            "source",
            "statistics",
            "version",
            "zero_downtime",
        ]
    );
    assert_eq!(
        keys(&report["findings"][0]),
        [
            "affected_objects",
            "category",
            "confidence",
            "database",
            "description",
            "documentation_url",
            "estimated_lock",
            "estimated_runtime",
            "file",
            "id",
            "line",
            "migration_step",
            "operational_impact",
            "probability",
            "production_impact",
            "recommendation",
            "rollback_difficulty",
            "rule_id",
            "safer_alternative",
            "severity",
            "sql_statement",
            "technical_explanation",
            "title",
        ]
    );
    assert_eq!(
        keys(&report["score"]),
        [
            "complexity",
            "confidence",
            "deployment",
            "explanation",
            "overall",
            "performance",
            "risk_level",
            "rollback",
        ]
    );
    assert_eq!(
        keys(&report["rollback"]),
        ["difficulty", "rollback_sql", "warnings"]
    );
    assert_eq!(report["findings"][0]["severity"], "CRITICAL");
    assert_eq!(report["findings"][0]["category"], "DATA_LOSS");
    assert_eq!(report["deployment_recommendation"], "DO_NOT_DEPLOY");
    assert_eq!(report["rollback"]["difficulty"], "IMPOSSIBLE");
}

#[test]
fn finding_ids_do_not_change_when_lines_move() {
    let dir = workdir("finding_ids");
    let id = |sql: &str| {
        write(&dir, "m.sql", sql);
        let report = json(&dir, &["analyze", "m.sql", "--format", "json"]);
        report["findings"][0]["id"].as_str().unwrap().to_string()
    };
    assert_eq!(
        id("DROP TABLE a;"),
        id("-- why\n\nSET x = 1;\nDROP TABLE a;")
    );
    assert_ne!(id("DROP TABLE a;"), id("DROP TABLE b;"));
}

#[test]
fn json_report_can_be_rendered_in_every_format() {
    let dir = workdir("report");
    write(&dir, "m.sql", "DROP TABLE users;");
    let output = run(&dir, &["analyze", "m.sql", "--json", "r.json"]);
    assert!(output.status.success());

    for format in ["terminal", "json", "markdown", "html", "sarif", "csv"] {
        let output = run(&dir, &["report", "r.json", "--format", format]);
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(stdout(&output).contains("users"), "{format}");
        assert!(!stdout(&output).contains('\x1b'), "{format}");
    }

    write(&dir, "old.json", "{\"version\": \"0.1.0\"}");
    let output = run(&dir, &["report", "old.json"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("unsupported schema_version"));
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(status.status.success(), "git {args:?}: {}", stderr(&status));
}

#[test]
fn since_checks_only_new_migrations() {
    let dir = workdir("since");
    git(&dir, &["init", "-q"]);
    write(
        &dir,
        "db/1.sql",
        "CREATE TABLE a (x VARCHAR(20)); DROP TABLE b;",
    );
    write(&dir, "db/2.sql", "DROP TABLE c;");
    write(&dir, "db/2.down.sql", "DROP TABLE a;");
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-qm", "one"]);

    let ci = |args: &[&str]| run(&dir, &[&["ci", "--since", "HEAD"], args].concat());
    let output = ci(&["db", "--sarif", "out.sarif"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("No new migrations since HEAD"));
    assert!(dir.join("out.sarif").exists());

    // Old files tell the type, a moved one is not new, and git does not have
    // to know a file yet.
    git(&dir, &["mv", "db/2.sql", "db/3.sql"]);
    write(&dir, "db/10.sql", "ALTER TABLE a ALTER COLUMN x TYPE TEXT;");
    write(&dir, "db/سلام 4.sql", "SELECT 1;");
    write(&dir, "db/10.down.sql", "DROP TABLE a;");
    let output = ci(&["db"]);
    let text = stdout(&output);
    assert!(output.status.success(), "{text}");
    assert!(!text.contains("alter-column-type"), "{text}");
    assert!(text.contains("10.sql: ") && text.contains("سلام 4.sql: "));
    assert!(!text.contains("3.sql"), "{text}");
    assert!(stderr(&output).contains("1 file(s) that undo a migration"));

    // New files run one after the other.
    write(
        &dir,
        "db/11.sql",
        "ALTER TABLE a ALTER COLUMN x TYPE VARCHAR(9);",
    );
    let output = ci(&["db"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("11.sql"), "{}", stderr(&output));

    write(&dir, "db/1.sql", "SELECT 2;");
    assert!(stderr(&ci(&["db"])).contains("1 migration(s) from before HEAD were changed"));

    // From a directory below the root
    let sub = dir.join("db");
    let output = run(&sub, &["ci", "--since", "HEAD", "."]);
    assert_eq!(output.status.code(), Some(1));

    for args in [
        ["ci", "--since", "HEAD", "typo"],
        ["ci", "--since", "no-commit", "db"],
        ["ci", "--since", "--output=x", "db"],
    ] {
        assert_eq!(run(&dir, &args).status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn history_tells_what_tables_look_like() {
    let dir = workdir("history");
    write(&dir, "db/1.sql", "CREATE TABLE a (x VARCHAR(20));");
    write(&dir, "db/2.sql", "ALTER TABLE a ALTER COLUMN x TYPE TEXT;");
    let code = |args: &[&str]| run(&dir, args).status.code();
    assert_eq!(code(&["ci", "db/2.sql"]), Some(1));
    assert_eq!(code(&["ci", "--history", "db", "db/2.sql"]), Some(0));
    assert_eq!(code(&["ci", "db"]), Some(0));
}

#[test]
fn comments_ignore_findings() {
    let dir = workdir("ignore");
    write(
        &dir,
        "1.sql",
        "-- altermath:ignore-file missing-lock-timeout, drop-without-if-exists\n\
         -- altermath:ignore drop-table -- unused since May\n\
         DROP TABLE a;\n\
         DROP TABLE b; -- altermath:ignore drop-tabel\n\
         DROP TABLE c; -- altermath:ignore drop-table, drop-column\n\
         -- altermath:ignore\n",
    );
    let report = json(&dir, &["analyze", "--format", "json", "1.sql"]);
    let found: Vec<_> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["rule_id"].as_str().unwrap(), f["line"].as_u64().unwrap()))
        .collect();
    assert_eq!(
        found,
        [
            ("drop-table", 4),
            ("unused-ignore", 4),
            ("unused-ignore", 5),
            ("unused-ignore", 6)
        ]
    );
    // Three DROPs without IF EXISTS, two tables and the timeout
    assert_eq!(report["statistics"]["ignored_count"], 6);

    // A rule that is off for all files needs no comment.
    write(&dir, "2.sql", "SELECT 1; -- altermath:ignore drop-table");
    write(&dir, "c.toml", "[rules]\nignore_rules = [\"drop-table\"]");
    let args = ["analyze", "--format", "json", "2.sql"];
    assert_eq!(rule_ids(&json(&dir, &args)), ["unused-ignore"]);
    let with_config = [&["--config", "c.toml"], &args[..]].concat();
    assert!(rule_ids(&json(&dir, &with_config)).is_empty());

    let output = run(&dir, &["ci", "1.sql"]);
    assert!(stdout(&output).contains("4 finding(s), 6 ignored by comments"));
}

#[test]
fn ci_writes_one_sarif_file_for_all_paths() {
    let dir = workdir("sarif");
    std::fs::create_dir(dir.join("db")).unwrap();
    write(&dir, "db/1.sql", "\nDROP TABLE a;");
    write(&dir, "2.sql", "DROP TABLE b;");

    let output = run(&dir, &["ci", "db", "2.sql", "--sarif", "out.sarif"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).contains("db/1.sql:2") || stdout(&output).contains("db\\1.sql:2"));
    let content = std::fs::read_to_string(dir.join("out.sarif")).unwrap();
    let sarif: serde_json::Value = serde_json::from_str(&content).unwrap();
    let locations: Vec<_> = sarif["runs"][0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["ruleId"] == "drop-table")
        .map(|r| {
            let location = &r["locations"][0]["physicalLocation"];
            (
                location["artifactLocation"]["uri"].as_str().unwrap(),
                location["region"]["startLine"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(locations, [("db/1.sql", 2), ("2.sql", 1)]);
}

#[test]
fn ci_annotates_lines_on_github() {
    let dir = workdir("annotations");
    write(&dir, "m.sql", "DROP TABLE a;");
    let output = Command::new(env!("CARGO_BIN_EXE_altermath"))
        .args(["ci", "m.sql"])
        .env("GITHUB_ACTIONS", "true")
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(stdout(&output).contains("::error file=m.sql,line=1,title=DROP TABLE a::"));
}

#[test]
fn every_rule_is_documented() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/rules.md");
    let docs = std::fs::read_to_string(path).unwrap();
    let documented: Vec<&str> = docs
        .lines()
        .filter_map(|line| line.strip_prefix("### "))
        .collect();
    let known: Vec<&str> = altermath_core::RULES.iter().map(|rule| rule.id).collect();
    assert_eq!(documented, known);
}
