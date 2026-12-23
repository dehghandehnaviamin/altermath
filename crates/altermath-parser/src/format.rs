//! What migration tools add to plain SQL: files with a part that undoes the
//! migration, and the transaction that the tool opens around the file.

use std::borrow::Cow;
use std::path::Path;

/// A comment that starts a part of a file or sets an option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marker {
    Up,
    Down,
    /// Sets an option for the whole file.
    NoTransaction,
}

/// The part of a file that runs when it is deployed.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct UpPart<'a> {
    /// The rest is blank, so that lines keep their numbers.
    pub sql: Cow<'a, str>,
    /// Whether the tool runs it in a transaction. `None` if that is not known.
    pub in_transaction: Option<bool>,
}

/// Finds the part of `content` that is not for undoing the migration.
pub(crate) fn up_part(content: &str) -> UpPart<'_> {
    let mut in_transaction = None;
    let mut skipping = false;
    // Byte ranges to blank out.
    let mut skipped: Vec<(usize, usize)> = Vec::new();
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        if let Some((marker, transaction)) = marker(line) {
            match marker {
                Marker::Up => skipping = false,
                Marker::Down => skipping = true,
                Marker::NoTransaction => {}
            }
            // Options of the part that undoes the migration do not count.
            if !skipping {
                if let Some(transaction) = transaction {
                    in_transaction = Some(in_transaction.unwrap_or(true) && transaction);
                }
            }
        } else if skipping {
            match skipped.last_mut() {
                Some(last) if last.1 == start => last.1 = offset,
                _ => skipped.push((start, offset)),
            }
        }
    }
    // Drizzle sends its statements one by one, in a transaction around all files.
    if in_transaction.is_none() && content.contains("--> statement-breakpoint") {
        in_transaction = Some(true);
    }
    if skipped.is_empty() {
        return UpPart {
            sql: Cow::Borrowed(content),
            in_transaction,
        };
    }
    let mut sql = String::with_capacity(content.len());
    let mut end = 0;
    for (from, to) in skipped {
        sql.push_str(&content[end..from]);
        sql.extend(content[from..to].chars().filter(|c| *c == '\n'));
        end = to;
    }
    sql.push_str(&content[end..]);
    UpPart {
        sql: Cow::Owned(sql),
        in_transaction,
    }
}

/// Reads a marker, and whether it asks for a transaction.
fn marker(line: &str) -> Option<(Marker, Option<bool>)> {
    let text = line.trim().strip_prefix("--")?.trim_start();
    let words = || text.split_whitespace().map(str::to_ascii_lowercase);
    let has = |word: &str| words().any(|w| w == word);
    let first = words().next()?;
    match first.as_str() {
        // goose and sql-migrate
        "+goose" | "+migrate" => match words().nth(1)?.as_str() {
            "up" => Some((Marker::Up, Some(!has("notransaction")))),
            "down" => Some((Marker::Down, None)),
            "no" if has("transaction") => Some((Marker::NoTransaction, Some(false))),
            _ => None,
        },
        // dbmate
        "migrate:up" => Some((Marker::Up, Some(!has("transaction:false")))),
        "migrate:down" => Some((Marker::Down, None)),
        // node-pg-migrate
        "up" | "down" if words().nth(1)? == "migration" && words().count() == 2 => {
            Some(if first == "up" {
                (Marker::Up, Some(true))
            } else {
                (Marker::Down, None)
            })
        }
        // MyBatis
        "//@undo" => Some((Marker::Down, None)),
        // sqlx
        "no-transaction" => Some((Marker::NoTransaction, Some(false))),
        _ => None,
    }
}

/// Whether a file undoes a migration, going by its name.
pub(crate) fn is_rollback(path: &Path) -> bool {
    let name = file_name(path);
    let flyway = name
        .strip_prefix('u')
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()) && rest.contains("__"));
    name == "down.sql" || name.ends_with(".down.sql") || flyway
}

/// Whether a tool that is known by the names of its files runs this one in a
/// transaction. `sql` has more than one statement if `several` is set.
pub(crate) fn named_transaction(path: &Path, sql: &str, several: bool) -> Option<bool> {
    let name = file_name(path);
    if name == "up.sql" {
        // Diesel, and sg of Sourcegraph
        let options = |name: &str| read_options(&path.with_file_name(name));
        return Some(
            !options("metadata.toml").contains("run_in_transaction=false")
                && !options("metadata.yaml").contains("createIndexConcurrently:true"),
        );
    }
    if name.ends_with(".up.sql") {
        // golang-migrate and sqlx. The first sends the whole file at once, and
        // PostgreSQL then runs several statements in one transaction.
        return several.then_some(true);
    }
    let version = name
        .strip_prefix('v')
        .or_else(|| name.strip_prefix("r__"))?;
    if name.contains("__") && (name.starts_with("r__") || starts_with_digit(version)) {
        // Flyway turns the transaction off by itself if a statement needs that.
        let mut options = path.as_os_str().to_owned();
        options.push(".conf");
        let options = read_options(Path::new(&options));
        let sql = sql.to_ascii_uppercase();
        let outside = ["CONCURRENTLY", "VACUUM", "ALTER SYSTEM"]
            .iter()
            .any(|word| sql.contains(word));
        return Some(!outside && !options.contains("executeInTransaction=false"));
    }
    None
}

/// A file with options, without white space. Empty if there is none.
fn read_options(path: &Path) -> String {
    let options = std::fs::read_to_string(path).unwrap_or_default();
    options.chars().filter(|c| !c.is_whitespace()).collect()
}

fn starts_with_digit(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_digit())
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().to_lowercase()
}

/// Orders names by the numbers in them, so that `V2` comes before `V10`.
pub fn natural_key(path: &Path) -> impl Ord {
    let parts: Vec<Vec<Chunk>> = path
        .components()
        .map(|part| chunks(&part.as_os_str().to_string_lossy()))
        .collect();
    (parts, path.to_path_buf())
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Chunk {
    /// Digits without leading zeros, compared by length first.
    Number(usize, String),
    Text(String),
}

fn chunks(name: &str) -> Vec<Chunk> {
    let mut chunks = Vec::new();
    let mut rest = name;
    while let Some(first) = rest.chars().next() {
        let digits = first.is_ascii_digit();
        let end = rest
            .find(|c: char| c.is_ascii_digit() != digits)
            .unwrap_or(rest.len());
        let (part, others) = rest.split_at(end);
        chunks.push(if digits {
            let number = part.trim_start_matches('0');
            Chunk::Number(number.len(), number.to_string())
        } else {
            Chunk::Text(part.to_string())
        });
        rest = others;
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_out_what_undoes_the_migration() {
        for (up, down, transaction) in [
            ("-- +goose Up", "-- +goose Down", Some(true)),
            (
                "-- +goose NO TRANSACTION\n-- +goose Up",
                "-- +goose Down",
                Some(false),
            ),
            ("-- +migrate Up", "-- +migrate Down", Some(true)),
            (
                "-- +migrate Up notransaction",
                "-- +migrate Down",
                Some(false),
            ),
            ("-- migrate:up", "-- migrate:down", Some(true)),
            (
                "-- migrate:up transaction:false",
                "-- migrate:down",
                Some(false),
            ),
            ("-- Up Migration", "-- Down Migration", Some(true)),
            ("-- // add a", "-- //@UNDO", None),
        ] {
            let sql = format!("{up}\nCREATE TABLE a (x INT);\n{down}\nDROP TABLE\n a;\n");
            let part = up_part(&sql);
            assert_eq!(part.in_transaction, transaction, "{up}");
            assert_eq!(
                part.sql,
                format!("{up}\nCREATE TABLE a (x INT);\n{down}\n\n\n"),
                "{up}"
            );
        }
        // The part to undo comes first.
        let sql = "-- migrate:down\nDROP TABLE a;\n-- migrate:up\nCREATE TABLE a (x INT);";
        assert_eq!(
            up_part(sql).sql,
            "-- migrate:down\n\n-- migrate:up\nCREATE TABLE a (x INT);"
        );
        let drizzle = "DROP TABLE a;--> statement-breakpoint\nDROP TABLE b;";
        assert_eq!(up_part(drizzle).in_transaction, Some(true));
        let plain = "-- Up\nDROP TABLE a; -- down migration of 3\n-- Down the road\nSELECT 1;";
        assert_eq!(
            up_part(plain),
            UpPart {
                sql: Cow::Borrowed(plain),
                in_transaction: None
            }
        );
    }

    #[test]
    fn knows_files_by_their_names() {
        for (path, rollback) in [
            ("m/001_a.down.sql", true),
            ("m/2024_a/down.sql", true),
            ("m/U2__a.sql", true),
            ("m/001_a.up.sql", false),
            ("m/001_breakdown.sql", false),
            ("m/users__a.sql", false),
        ] {
            assert_eq!(is_rollback(Path::new(path)), rollback, "{path}");
        }
        let known = |path: &str, sql: &str| named_transaction(Path::new(path), sql, true);
        assert_eq!(known("m/1_a.up.sql", ""), Some(true));
        assert_eq!(known("m/1_a/up.sql", ""), Some(true));
        assert_eq!(known("m/V1_2__a.sql", "SELECT 1"), Some(true));
        assert_eq!(
            known("m/V1__a.sql", "create index concurrently i on a (x)"),
            Some(false)
        );
        // That depends on the version of Prisma.
        assert_eq!(known("m/1_a/migration.sql", ""), None);
        assert_eq!(known("m/1_a.sql", ""), None);
        assert_eq!(known("m/views__a.sql", ""), None);
        assert_eq!(named_transaction(Path::new("1_a.up.sql"), "", false), None);
    }

    #[test]
    fn orders_numbers_by_value() {
        let mut paths = [
            "V10__a.sql",
            "V9__b.sql",
            "V002__c.sql",
            "V1.10__d.sql",
            "V1.9__e.sql",
        ]
        .map(Path::new);
        paths.sort_by_cached_key(|path| natural_key(path));
        assert_eq!(
            paths.map(|path| path.to_str().unwrap()),
            [
                "V1.9__e.sql",
                "V1.10__d.sql",
                "V002__c.sql",
                "V9__b.sql",
                "V10__a.sql"
            ]
        );
        // The directory comes first.
        let (a, b) = (Path::new("a/2.sql"), Path::new("b/1.sql"));
        assert!(natural_key(a) < natural_key(b));
    }
}
