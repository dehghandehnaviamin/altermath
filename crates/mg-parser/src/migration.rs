use std::path::{Path, PathBuf};

use mg_core::{DatabaseKind, Error, Result};
use walkdir::WalkDir;

use crate::extractor::{extract_statements, split_sql_statements, ParsedStatement};

#[derive(Debug, Clone)]
pub struct MigrationInput {
    pub database: DatabaseKind,
    pub statements: Vec<ParsedStatement>,
    pub source: String,
}

pub fn load_migration(path: &Path, database: DatabaseKind) -> Result<MigrationInput> {
    let content = std::fs::read_to_string(path).map_err(Error::Io)?;
    let source = path.display().to_string();
    let raw = split_sql_statements(&content);
    let mut statements = Vec::new();

    for (index, sql) in raw.into_iter().enumerate() {
        let mut parsed = extract_statements(&sql, database).map_err(|e| match e {
            Error::Parse(message) => Error::Parse(format!("{source}: {message}")),
            other => other,
        })?;
        for stmt in parsed.iter_mut() {
            stmt.index = index;
            stmt.file = Some(source.clone());
        }
        statements.extend(parsed);
    }

    Ok(MigrationInput {
        database,
        statements,
        source,
    })
}

pub fn load_migrations_from_dir(dir: &Path, database: DatabaseKind) -> Result<MigrationInput> {
    let mut all_statements = Vec::new();
    let mut sources = Vec::new();

    let mut files: Vec<PathBuf> = Vec::new();
    for entry in WalkDir::new(dir) {
        let entry = entry.map_err(|e| Error::Other(e.to_string()))?;
        let is_sql = matches!(
            entry.path().extension().and_then(|s| s.to_str()),
            Some("sql") | Some("SQL")
        );
        if is_sql && entry.file_type().is_file() {
            files.push(entry.into_path());
        }
    }

    if files.is_empty() {
        return Err(Error::Other(format!(
            "no .sql files found in {}",
            dir.display()
        )));
    }

    files.sort();

    for path in files {
        let input = load_migration(&path, database)?;
        sources.push(input.source.clone());
        all_statements.extend(input.statements);
    }

    Ok(MigrationInput {
        database,
        statements: all_statements,
        source: sources.join(", "),
    })
}

pub fn load_from_strings(
    before: &str,
    after: &str,
    database: DatabaseKind,
) -> Result<(MigrationInput, MigrationInput)> {
    let before_input = load_from_string(before, database, "before.sql")?;
    let after_input = load_from_string(after, database, "after.sql")?;
    Ok((before_input, after_input))
}

fn load_from_string(content: &str, database: DatabaseKind, name: &str) -> Result<MigrationInput> {
    let raw = split_sql_statements(content);
    let mut statements = Vec::new();
    for (index, sql) in raw.into_iter().enumerate() {
        let mut parsed = extract_statements(&sql, database)?;
        for stmt in parsed.iter_mut() {
            stmt.index = index;
            stmt.file = Some(name.to_string());
        }
        statements.extend(parsed);
    }
    Ok(MigrationInput {
        database,
        statements,
        source: name.to_string(),
    })
}
