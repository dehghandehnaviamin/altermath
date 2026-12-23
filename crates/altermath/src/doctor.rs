use std::path::Path;

/// Checks the installation and returns whether everything is in order.
pub fn run(config_path: Option<&Path>) -> anyhow::Result<bool> {
    println!("altermath doctor\n");

    let checks = [
        (
            "Version",
            true,
            format!("altermath {}", env!("CARGO_PKG_VERSION")),
        ),
        check_config(config_path),
        check_parser(),
    ];

    for (name, ok, detail) in &checks {
        let status = if *ok { "✔" } else { "✖" };
        println!("  {status} {name}: {detail}");
    }

    let all_ok = checks.iter().all(|(_, ok, _)| *ok);
    println!();
    if all_ok {
        println!("All checks passed. Altermath is ready.");
    } else {
        println!("Some checks failed. Review the issues above.");
    }
    Ok(all_ok)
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
    match altermath_parser::dialect::parse_sql(
        "SELECT 1;",
        altermath_core::DatabaseKind::PostgreSQL,
    ) {
        Ok(_) => ("SQL parser", true, "PostgreSQL dialect OK".into()),
        Err(e) => ("SQL parser", false, e.to_string()),
    }
}
