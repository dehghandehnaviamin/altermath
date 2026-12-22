pub mod analyze;
pub mod ci;
pub mod compare;
pub mod explain;
pub mod report;
pub mod risk;

use std::path::Path;

use anyhow::Context;
use mg_core::DatabaseKind;
use mg_parser::{load_migration, load_migrations_from_dir, MigrationInput};

/// Loads a migration file, or every `.sql` file under a directory.
fn load_path(path: &Path, database: DatabaseKind) -> anyhow::Result<MigrationInput> {
    let input = if path.is_dir() {
        load_migrations_from_dir(path, database)
    } else {
        load_migration(path, database)
    };
    input.with_context(|| format!("cannot analyze {}", path.display()))
}
