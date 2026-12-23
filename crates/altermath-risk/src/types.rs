//! What a change of a column type costs, once the current type is known.

use altermath_parser::words::{upper_words, Literals};
use altermath_schema::model::{Column, ConstraintKind, Table};

/// How a database gets from one type to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypeChange {
    /// Nothing about the type changes.
    Same,
    /// Every value fits as it is stored, so only the catalogue changes.
    Cheap,
    /// The table is written again.
    Rewrite,
    /// Between `timestamp` and `timestamptz`: only cheap if the time zone of
    /// the session is UTC.
    TimeZone,
    /// It depends on something that is not in the files.
    Unclear,
}

/// A type in parts, such as `numeric`, `10` and `2`.
struct Type {
    name: String,
    arguments: Vec<String>,
}

impl Type {
    /// Reads the spelling of [`altermath_schema::canonical_type`].
    fn of(canonical: &str) -> Self {
        let (before, rest) = canonical.split_once('(').unwrap_or((canonical, ""));
        let (arguments, after) = rest.rsplit_once(')').unwrap_or(("", ""));
        // TIMESTAMP(3) WITH TIME ZONE
        let name = format!("{} {}", before.trim(), after.trim());
        let name = match name.trim() {
            "timestamp without time zone" => "timestamp",
            "time without time zone" => "time",
            "timetz" => "time with time zone",
            "bit varying" => "varbit",
            name => name,
        };
        Self {
            name: name.to_string(),
            arguments: split_arguments(arguments),
        }
    }

    fn number(&self, at: usize) -> Option<u32> {
        self.arguments.get(at)?.parse().ok()
    }
}

/// Splits at commas outside of quotes.
fn split_arguments(text: &str) -> Vec<String> {
    let mut arguments = vec![String::new()];
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '\'' => quoted = !quoted,
            ',' if !quoted => {
                arguments.push(String::new());
                continue;
            }
            _ => {}
        }
        if let Some(last) = arguments.last_mut() {
            last.push(c);
        }
    }
    arguments.retain(|a| !a.trim().is_empty());
    arguments.iter().map(|a| a.trim().to_string()).collect()
}

/// PostgreSQL's `ALTER COLUMN ... TYPE`. `converts` is set if `USING` does more
/// than a cast.
pub(crate) fn postgres(table: &Table, column: &str, new: &str, converts: bool) -> TypeChange {
    let Some(known) = table.columns.get(column) else {
        return TypeChange::Unclear;
    };
    if converts {
        return TypeChange::Rewrite;
    }
    // Checks on the column are run for every row again.
    let checked = table.constraints.iter().any(|constraint| {
        constraint.kind == ConstraintKind::Check
            && upper_words(&constraint.details, Literals::Skip).contains(&column.to_uppercase())
    });
    let change = compare_postgres(&known.data_type, new);
    if checked && change == TypeChange::Cheap {
        TypeChange::Unclear
    } else {
        change
    }
}

fn compare_postgres(old: &str, new: &str) -> TypeChange {
    if old == new {
        return TypeChange::Same;
    }
    let (from, to) = (Type::of(old), Type::of(new));
    // Without a limit, or with one that is not lower.
    let widens = |at: usize| match (from.number(at), to.number(at)) {
        (_, None) => true,
        (Some(from), Some(to)) => to >= from,
        (None, Some(_)) => false,
    };
    let cheap = match (from.name.as_str(), to.name.as_str()) {
        ("character varying", "text") | ("cidr", "inet") => true,
        ("text", "character varying") => to.arguments.is_empty(),
        ("character varying", "character varying") | ("varbit", "varbit") => widens(0),
        ("numeric", "numeric") => {
            let scale = |t: &Type| t.number(1).unwrap_or(0);
            to.arguments.is_empty()
                || (!from.arguments.is_empty() && widens(0) && scale(&from) == scale(&to))
        }
        // Six digits are the default.
        (a, b) if a == b && (a.starts_with("timestamp") || a.starts_with("time")) => {
            to.number(0).unwrap_or(6) >= from.number(0).unwrap_or(6)
        }
        ("timestamp", "timestamp with time zone") | ("timestamp with time zone", "timestamp") => {
            return if to.number(0).unwrap_or(6) >= from.number(0).unwrap_or(6) {
                TypeChange::TimeZone
            } else {
                TypeChange::Rewrite
            }
        }
        (a, b) => {
            return if BUILT_IN.contains(&a) && BUILT_IN.contains(&b) {
                TypeChange::Rewrite
            } else {
                TypeChange::Unclear
            }
        }
    };
    if cheap {
        TypeChange::Cheap
    } else {
        TypeChange::Rewrite
    }
}

/// Types that are stored in different ways.
const BUILT_IN: &[&str] = &[
    "bigint",
    "boolean",
    "bytea",
    "character",
    "character varying",
    "date",
    "double precision",
    "integer",
    "json",
    "jsonb",
    "numeric",
    "real",
    "smallint",
    "text",
    "time",
    "timestamp",
    "timestamp with time zone",
    "uuid",
];

/// MySQL's `MODIFY` and `CHANGE`, which repeat the whole definition. `new` is
/// that definition. Whether NULL is allowed is left to the caller.
pub(crate) fn mysql(old: &Column, new: &Column) -> TypeChange {
    let (from, to) = (Type::of(&old.data_type), Type::of(&new.data_type));
    if from.name != to.name {
        return TypeChange::Unclear;
    }
    if from.arguments == to.arguments || is_integer(&from.name) {
        return TypeChange::Same;
    }
    let cheap = match from.name.as_str() {
        // The length takes one byte up to 255 bytes, and two above. A character
        // takes up to four bytes.
        "character varying" => match (from.number(0), to.number(0)) {
            (Some(from), Some(to)) => to >= from && (to * 4 <= 255 || from > 255),
            _ => false,
        },
        // New values at the end. Above 255 values, two bytes are needed.
        "enum" => {
            to.arguments.starts_with(&from.arguments)
                && (to.arguments.len() <= 255 || from.arguments.len() > 255)
        }
        _ => false,
    };
    if cheap {
        TypeChange::Cheap
    } else {
        TypeChange::Unclear
    }
}

/// The number in `INT(11)` is only a hint for output.
fn is_integer(name: &str) -> bool {
    let first = name.split(' ').next().unwrap_or_default();
    ["tinyint", "smallint", "mediumint", "integer", "bigint"].contains(&first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn postgres_rewrites_what_is_stored_in_another_way() {
        use TypeChange::{Cheap, Rewrite, Same, TimeZone, Unclear};
        for (old, new, expected) in [
            ("integer", "integer", Same),
            ("character varying(20)", "character varying(50)", Cheap),
            ("character varying(20)", "character varying", Cheap),
            ("character varying(20)", "text", Cheap),
            ("character varying(50)", "character varying(20)", Rewrite),
            ("character varying", "character varying(20)", Rewrite),
            ("text", "character varying", Cheap),
            ("text", "character varying(20)", Rewrite),
            ("character(20)", "character(30)", Rewrite),
            ("integer", "bigint", Rewrite),
            ("numeric(10,2)", "numeric(12,2)", Cheap),
            ("numeric(10,2)", "numeric", Cheap),
            ("numeric(10,2)", "numeric(12,4)", Rewrite),
            ("numeric", "numeric(12,4)", Rewrite),
            ("timestamp(3)", "timestamp", Cheap),
            ("timestamp", "timestamp(3)", Rewrite),
            (
                "timestamp(3) with time zone",
                "timestamp with time zone(6)",
                Cheap,
            ),
            ("timestamp(3)", "timestamp with time zone", TimeZone),
            ("timestamp", "timestamp(3) with time zone", Rewrite),
            ("date", "timestamp with time zone", Rewrite),
            ("json", "jsonb", Rewrite),
            ("text", "status", Unclear),
        ] {
            assert_eq!(compare_postgres(old, new), expected, "{old} to {new}");
        }
    }

    #[test]
    fn mysql_keeps_longer_text_and_added_values_in_place() {
        use TypeChange::{Cheap, Same, Unclear};
        let column = |data_type: &str| Column {
            data_type: data_type.to_string(),
            nullable: true,
            default: None,
            collation: None,
        };
        for (old, new, expected) in [
            ("integer(11)", "integer", Same),
            ("integer", "integer unsigned", Unclear),
            ("character varying(20)", "character varying(60)", Cheap),
            // Depends on the character set
            ("character varying(20)", "character varying(100)", Unclear),
            ("character varying(300)", "character varying(400)", Cheap),
            ("character varying(60)", "character varying(20)", Unclear),
            ("enum('a', 'b')", "enum('a', 'b', 'c,d')", Cheap),
            ("enum('a', 'b')", "enum('a', 'c', 'b')", Unclear),
            ("integer", "bigint", Unclear),
        ] {
            assert_eq!(
                mysql(&column(old), &column(new)),
                expected,
                "{old} to {new}"
            );
        }
    }
}
