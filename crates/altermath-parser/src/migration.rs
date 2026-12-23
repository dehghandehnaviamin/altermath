use std::path::{Path, PathBuf};

use altermath_core::text::escape_control;
use altermath_core::{DatabaseKind, Error, Result};
use walkdir::WalkDir;

use crate::extractor::{extract, ParsedStatement};
use crate::format;
use crate::ignore::Ignore;

#[derive(Debug, Clone)]
pub struct MigrationInput {
    pub database: DatabaseKind,
    pub statements: Vec<ParsedStatement>,
    pub source: String,
    /// Rules that comments turn off outside of a single statement.
    pub ignores: Vec<FileIgnore>,
    /// Files that undo a migration, which were left out.
    pub rollback_files: usize,
}

/// A rule that a comment turns off in a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileIgnore {
    pub file: String,
    pub ignore: Ignore,
    /// Not for the whole file, but for a statement that is missing.
    pub dangling: bool,
}

impl MigrationInput {
    /// Parses SQL held in memory; `source` is used as its file name.
    pub fn from_sql(sql: &str, database: DatabaseKind, source: impl Into<String>) -> Self {
        let source = source.into();
        let part = format::up_part(sql);
        let (mut statements, ignores) = extract(&part.sql, database);
        let several = statements.len() > 1;
        let in_transaction = part
            .in_transaction
            .or_else(|| format::named_transaction(Path::new(&source), &part.sql, several));
        for statement in &mut statements {
            statement.file = Some(source.clone());
            statement.in_tool_transaction = in_transaction == Some(true);
        }
        let ignore = |dangling: bool| {
            let file = source.clone();
            move |ignore: Ignore| FileIgnore {
                file: file.clone(),
                ignore,
                dangling,
            }
        };
        let ignores = (ignores.file.into_iter().map(ignore(false)))
            .chain(ignores.dangling.into_iter().map(ignore(true)))
            .collect();
        Self {
            database,
            statements,
            source,
            ignores,
            rollback_files: 0,
        }
    }

    /// Joins several inputs into one, in order.
    pub fn merge(database: DatabaseKind, inputs: Vec<Self>) -> Self {
        let mut merged = Self {
            database,
            statements: Vec::new(),
            source: String::new(),
            ignores: Vec::new(),
            rollback_files: 0,
        };
        let mut sources = Vec::new();
        for input in inputs {
            sources.push(input.source);
            merged.statements.extend(input.statements);
            merged.ignores.extend(input.ignores);
            merged.rollback_files += input.rollback_files;
        }
        for (index, statement) in merged.statements.iter_mut().enumerate() {
            statement.index = index;
        }
        merged.source = sources.join(", ");
        merged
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

/// Every `.sql` file under `dir` in the order they run, and the number of files
/// that were left out because they undo a migration.
pub fn sql_files(dir: &Path) -> Result<(Vec<PathBuf>, usize)> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut rollback_files = 0;
    for entry in WalkDir::new(dir) {
        let entry = entry.map_err(|e| Error::Other(escape_control(&e.to_string())))?;
        if !entry.file_type().is_file() || !is_sql(entry.path()) {
            continue;
        }
        if format::is_rollback(entry.path()) {
            rollback_files += 1;
        } else {
            files.push(entry.into_path());
        }
    }
    files.sort_by_cached_key(|file| format::natural_key(file));
    Ok((files, rollback_files))
}

/// Whether a path names a migration, not one that undoes another.
pub fn is_migration(path: &Path) -> bool {
    is_sql(path) && !format::is_rollback(path)
}

fn is_sql(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("sql"))
}

/// Loads every migration under `dir`, see [`sql_files`].
pub fn load_migrations_from_dir(dir: &Path, database: DatabaseKind) -> Result<MigrationInput> {
    let (files, rollback_files) = sql_files(dir)?;
    if files.is_empty() {
        let reason = match rollback_files {
            0 => String::new(),
            n => format!(", apart from {n} that undo a migration"),
        };
        return Err(Error::Other(format!(
            "no .sql files found in {}{reason}",
            dir.display()
        )));
    }

    let mut input = MigrationInput::merge(database, load_files(&files, database)?);
    input.rollback_files = rollback_files;
    Ok(input)
}

/// Loads files on all processors. They keep their order.
pub fn load_files(files: &[PathBuf], database: DatabaseKind) -> Result<Vec<MigrationInput>> {
    // Starting threads takes longer than reading a few files.
    const FILES_PER_THREAD: usize = 32;
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let size = files.len().div_ceil(threads).max(FILES_PER_THREAD);
    if files.len() <= size {
        return files.iter().map(|f| load_migration(f, database)).collect();
    }
    let parts: Vec<Result<Vec<MigrationInput>>> = std::thread::scope(|scope| {
        let handles: Vec<_> = files
            .chunks(size)
            .map(|files| {
                scope.spawn(move || files.iter().map(|f| load_migration(f, database)).collect())
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    let mut inputs = Vec::with_capacity(files.len());
    for part in parts {
        inputs.extend(part?);
    }
    Ok(inputs)
}
