use std::path::{Path, PathBuf};

use altermath_core::text::escape_control;
use altermath_core::{DatabaseKind, Error, Result};
use walkdir::WalkDir;

use crate::extractor::{extract_statements, ParsedStatement};

#[derive(Debug, Clone)]
pub struct MigrationInput {
    pub database: DatabaseKind,
    pub statements: Vec<ParsedStatement>,
    pub source: String,
}

impl MigrationInput {
    /// Parses SQL held in memory; `source` is used as its file name.
    pub fn from_sql(sql: &str, database: DatabaseKind, source: impl Into<String>) -> Self {
        let source = source.into();
        let mut statements = extract_statements(sql, database);
        for statement in &mut statements {
            statement.file = Some(source.clone());
        }
        Self {
            database,
            statements,
            source,
        }
    }

    /// Joins several inputs into one, in order.
    pub fn merge(database: DatabaseKind, inputs: Vec<Self>) -> Self {
        let mut statements = Vec::new();
        let mut sources = Vec::new();
        for input in inputs {
            sources.push(input.source);
            statements.extend(input.statements);
        }
        for (index, statement) in statements.iter_mut().enumerate() {
            statement.index = index;
        }
        Self {
            database,
            statements,
            source: sources.join(", "),
        }
    }
}

pub fn load_migration(path: &Path, database: DatabaseKind) -> Result<MigrationInput> {
    let content = std::fs::read_to_string(path).map_err(|e| Error::Read(path.to_path_buf(), e))?;
    // Some editors save a byte order mark, which is not part of the SQL.
    let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
    Ok(MigrationInput::from_sql(
        content,
        database,
        path.display().to_string(),
    ))
}

/// Loads every `.sql` file under `dir`, ordered by path.
pub fn load_migrations_from_dir(dir: &Path, database: DatabaseKind) -> Result<MigrationInput> {
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in WalkDir::new(dir) {
        let entry = entry.map_err(|e| Error::Other(escape_control(&e.to_string())))?;
        let is_sql = entry
            .path()
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("sql"));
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
    let inputs = files
        .iter()
        .map(|path| load_migration(path, database))
        .collect::<Result<Vec<_>>>()?;
    Ok(MigrationInput::merge(database, inputs))
}
