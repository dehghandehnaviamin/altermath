use std::path::Path;

pub fn run(config_path: Option<&Path>) -> anyhow::Result<()> {
    println!("migration_guard doctor\n");

    let checks = [
        check_rust_version(),
        check_config(config_path),
        check_parser(),
    ];

    let mut all_ok = true;
    for (name, ok, detail) in checks {
        let status = if ok { "✔" } else { "✖" };
        println!("  {status} {name}: {detail}");
        if !ok {
            all_ok = false;
        }
    }

    println!();
    if all_ok {
        println!("All checks passed. migration_guard is ready.");
    } else {
        println!("Some checks failed. Review the issues above.");
        std::process::exit(1);
    }

    Ok(())
}

fn check_rust_version() -> (&'static str, bool, String) {
    ("Rust toolchain", true, format!("rustc {}", rustc_version()))
}

fn check_config(path: Option<&Path>) -> (&'static str, bool, String) {
    match crate::cli::load_config(path) {
        Ok(Some(c)) => (
            "Configuration",
            true,
            format!("configuration file OK (dialect: {})", c.database.dialect),
        ),
        Err(e) => ("Configuration", false, e.to_string()),
        Ok(None) => (
            "Configuration",
            true,
            "no config file (using defaults)".into(),
        ),
    }
}

fn check_parser() -> (&'static str, bool, String) {
    match mg_parser::dialect::parse_sql("SELECT 1;", mg_core::DatabaseKind::PostgreSQL) {
        Ok(_) => ("SQL parser", true, "PostgreSQL dialect OK".into()),
        Err(e) => ("SQL parser", false, e.to_string()),
    }
}

fn rustc_version() -> String {
    std::process::Command::new("rustc")
        .arg("--version")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .unwrap_or_else(|| "unknown".into())
        .trim()
        .to_string()
}
