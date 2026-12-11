use serde::{Deserialize, Serialize};

use crate::model::{ConstraintKind, Schema};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SchemaGraph {
    pub nodes: indexmap::IndexSet<String>,
    pub edges: Vec<(String, String, String)>,
}

impl SchemaGraph {
    pub fn from_schema(schema: &Schema) -> Self {
        let mut graph = Self::default();

        for (table_name, table) in &schema.tables {
            graph.nodes.insert(format!("table:{table_name}"));
            for (col_name, _) in &table.columns {
                let col_node = format!("column:{table_name}.{col_name}");
                graph.nodes.insert(col_node.clone());
                graph.edges.push((
                    format!("table:{table_name}"),
                    col_node,
                    "has_column".into(),
                ));
            }
            for constraint in &table.constraints {
                if let ConstraintKind::ForeignKey = constraint.kind {
                    if let Some(ref ref_table) = constraint.reference_table {
                        graph.edges.push((
                            format!("table:{table_name}"),
                            format!("table:{ref_table}"),
                            "foreign_key".into(),
                        ));
                    }
                }
            }
        }

        for (idx_name, idx) in &schema.indexes {
            graph.nodes.insert(format!("index:{idx_name}"));
            graph.edges.push((
                format!("index:{idx_name}"),
                format!("table:{}", idx.table),
                "indexes".into(),
            ));
        }

        graph
    }

    pub fn dependents_of(&self, node: &str) -> Vec<String> {
        self.edges
            .iter()
            .filter(|(_, to, kind)| *to == node && kind == "foreign_key")
            .map(|(from, _, _)| from.clone())
            .collect()
    }
}
