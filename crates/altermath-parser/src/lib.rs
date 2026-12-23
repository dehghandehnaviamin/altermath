//! SQL parsing and migration file extraction.

pub mod dialect;
pub mod extractor;
pub mod migration;
mod prepared;
pub mod splitter;
pub mod words;

pub use dialect::dialect_for;
pub use extractor::{extract_statements, is_missing_sql, ParsedStatement};
pub use migration::{load_migration, load_migrations_from_dir, MigrationInput};
pub use splitter::{split_sql_statements, RawStatement};
