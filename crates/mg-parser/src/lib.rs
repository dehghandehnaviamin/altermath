//! SQL parsing and migration file extraction.

pub mod dialect;
pub mod extractor;
pub mod migration;

pub use dialect::dialect_for;
pub use extractor::{extract_statements, split_sql_statements, ParsedStatement};
pub use migration::{load_migration, load_migrations_from_dir, MigrationInput};
