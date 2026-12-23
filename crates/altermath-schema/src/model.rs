use altermath_parser::words::{scan_words, Literals};
use indexmap::{IndexMap, IndexSet};

/// Tables, indexes and views, keyed by name.
#[derive(Debug, Clone, Default)]
pub struct Schema {
    pub tables: IndexMap<String, Table>,
    pub indexes: IndexMap<String, IndexDef>,
    pub views: IndexMap<String, ViewDef>,
    /// Tables with a policy for row level security.
    pub policies: IndexSet<String>,
    /// The statements that create functions, by name without schema.
    pub functions: IndexMap<String, String>,
    /// The statements that create domains, by name without schema.
    pub domains: IndexMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct Table {
    pub columns: IndexMap<String, Column>,
    pub constraints: Vec<Constraint>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// Canonical spelling, so `INT` and `integer` compare as equal.
    pub data_type: String,
    pub nullable: bool,
    pub default: Option<String>,
    /// `None` for the one of the database.
    pub collation: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Constraint {
    pub name: Option<String>,
    pub kind: ConstraintKind,
    pub columns: Vec<String>,
    /// Referenced table and columns, or the checked expression.
    pub details: String,
    /// Checked for the rows that existed when it was added.
    pub valid: bool,
}

impl Constraint {
    /// Whether both enforce the same thing, whatever their names.
    pub fn is_equivalent(&self, other: &Self) -> bool {
        self.kind == other.kind && self.columns == other.columns && self.details == other.details
    }

    /// Text such as `UNIQUE (email)`.
    pub fn describe(&self) -> String {
        let mut text = self.kind.as_str().to_string();
        if !self.columns.is_empty() {
            text.push_str(&format!(" ({})", self.columns.join(", ")));
        }
        if !self.details.is_empty() {
            text.push(' ');
            text.push_str(&self.details);
        }
        text
    }

    /// The given name, or the one PostgreSQL generates.
    pub fn effective_name(&self, table: &str) -> String {
        if let Some(name) = &self.name {
            return name.clone();
        }
        let table = table.rsplit('.').next().unwrap_or(table);
        let suffix = match self.kind {
            ConstraintKind::PrimaryKey => return format!("{table}_pkey"),
            ConstraintKind::ForeignKey => "fkey",
            ConstraintKind::Unique => "key",
            ConstraintKind::Check => "check",
        };
        let mut parts = vec![table];
        parts.extend(self.columns.iter().map(String::as_str));
        parts.push(suffix);
        parts.join("_")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstraintKind {
    PrimaryKey,
    ForeignKey,
    Unique,
    Check,
}

impl ConstraintKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PrimaryKey => "PRIMARY KEY",
            Self::ForeignKey => "FOREIGN KEY",
            Self::Unique => "UNIQUE",
            Self::Check => "CHECK",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexDef {
    pub table: String,
    pub columns: Vec<String>,
    pub unique: bool,
    pub method: Option<String>,
    pub filter: Option<String>,
}

/// How an index depends on a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexUse {
    /// The column is one of its keys.
    Key,
    /// The index has an expression or a filter, and depends on the column in
    /// one way or another. PostgreSQL then builds it again whenever the type of
    /// the column is set.
    Computed,
}

impl IndexDef {
    pub fn uses(&self, column: &str) -> Option<IndexUse> {
        let mentioned = |text: &str| {
            let words = scan_words(text, Literals::Skip);
            words.iter().any(|w| w.text.eq_ignore_ascii_case(column))
        };
        let filtered = self.filter.as_deref().is_some_and(mentioned);
        if !filtered && !self.columns.iter().any(|key| mentioned(key)) {
            return None;
        }
        let computed = self.filter.is_some() || self.columns.iter().any(|key| key.contains('('));
        Some(if computed {
            IndexUse::Computed
        } else {
            IndexUse::Key
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewDef {
    pub definition: String,
    pub materialized: bool,
}
