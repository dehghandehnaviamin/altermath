//! Schema model and diff.

mod builder;
mod diff;
pub mod model;

pub use builder::{
    build_schema_from_statements, canonical_type, column_key, new_collation, table_key,
};
pub use diff::{diff_schemas, SchemaChange, SchemaChangeKind};
pub use model::Schema;
