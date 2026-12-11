//! Schema representation, graph, and diff.

pub mod builder;
pub mod diff;
pub mod graph;
pub mod model;

pub use builder::build_schema_from_statements;
pub use diff::{diff_schemas, SchemaChange, SchemaChangeKind};
pub use graph::SchemaGraph;
pub use model::Schema;
