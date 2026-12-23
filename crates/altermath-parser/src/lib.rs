//! SQL parsing and migration file extraction.

mod blocks;
pub mod dialect;
pub mod extractor;
mod format;
mod ignore;
pub mod migration;
mod prepared;
pub mod splitter;
pub mod words;

pub use dialect::dialect_for;
pub use extractor::{extract_statements, is_missing_sql, ParsedStatement};
pub use ignore::Ignore;
pub use migration::{
    is_migration, load_files, load_migration, load_migrations_from_dir, sql_files, FileIgnore,
    MigrationInput,
};
pub use splitter::{split_sql_statements, RawStatement};
