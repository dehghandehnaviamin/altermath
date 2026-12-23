//! Whether a column default differs from row to row, so that it has to be written
//! to each of them.

use altermath_parser::words::{literals, scan_words, Literals};
use indexmap::IndexMap;

/// Functions that return a different value for every row.
const VOLATILE: &[&str] = &[
    "clock_timestamp",
    "gen_random_bytes",
    "gen_random_uuid",
    "nextval",
    "rand",
    "random",
    "setval",
    "timeofday",
    "uuid_generate_v1",
    "uuid_generate_v1mc",
    "uuid_generate_v4",
    "uuidv4",
    "uuidv7",
];

/// Words that can stand in front of a parenthesis in a default and are not
/// volatile: functions of PostgreSQL, types with a length and operators.
const STABLE: &[&str] = &[
    "abs",
    "age",
    "all",
    "and",
    "any",
    "array",
    "array_append",
    "array_fill",
    "array_to_string",
    "as",
    "at",
    "bit",
    "bpchar",
    "btrim",
    "cast",
    "ceil",
    "ceiling",
    "char",
    "character",
    "chr",
    "coalesce",
    "concat",
    "concat_ws",
    "convert_from",
    "convert_to",
    "current_database",
    "current_date",
    "current_schema",
    "current_setting",
    "current_time",
    "current_timestamp",
    "current_user",
    "date",
    "date_part",
    "date_trunc",
    "decimal",
    "decode",
    "digest",
    "else",
    "encode",
    "extract",
    "float",
    "floor",
    "format",
    "greatest",
    "in",
    "initcap",
    "int4range",
    "int8range",
    "interval",
    "json_build_array",
    "json_build_object",
    "jsonb_build_array",
    "jsonb_build_object",
    "least",
    "left",
    "length",
    "localtime",
    "localtimestamp",
    "lower",
    "lpad",
    "ltrim",
    "make_date",
    "make_interval",
    "make_timestamptz",
    "md5",
    "mod",
    "not",
    "now",
    "nullif",
    "numeric",
    "numrange",
    "or",
    "overlay",
    "point",
    "position",
    "power",
    "regexp_replace",
    "repeat",
    "replace",
    "right",
    "round",
    "row",
    "rpad",
    "rtrim",
    "session_user",
    "sha256",
    "sha512",
    "split_part",
    "statement_timestamp",
    "string_to_array",
    "substr",
    "substring",
    "text2ltree",
    "then",
    "time",
    "timestamp",
    "timestamptz",
    "timezone",
    "to_char",
    "to_date",
    "to_json",
    "to_jsonb",
    "to_number",
    "to_timestamp",
    "to_tsvector",
    "transaction_timestamp",
    "trim",
    "trunc",
    "tsrange",
    "tstzrange",
    "txid_current",
    "upper",
    "user",
    "varbit",
    "varchar",
    "varying",
    "when",
    "zone",
];

/// `functions` are those of PostgreSQL that earlier statements create.
pub(crate) fn is_volatile(expression: &str, functions: Option<&IndexMap<String, String>>) -> bool {
    calls_volatile(expression, functions, 0)
}

fn calls_volatile(sql: &str, functions: Option<&IndexMap<String, String>>, level: usize) -> bool {
    scan_words(sql, Literals::Skip).iter().any(|word| {
        let name = word.text.rsplit('.').next().unwrap_or_default();
        let name = name.to_lowercase();
        let called = sql[word.end..].trim_start().starts_with('(');
        if VOLATILE.contains(&name.as_str()) {
            return true;
        }
        // UUID alone is a type, as in PostgreSQL's '...'::uuid.
        if name == "uuid" {
            return called;
        }
        let Some(functions) = functions.filter(|_| called) else {
            return false;
        };
        match functions.get(&name) {
            // PostgreSQL looks into functions in SQL that are this simple.
            Some(created) if level < 3 => is_volatile_function(created, functions, level),
            Some(_) => true,
            None => level == 0 && !STABLE.contains(&name.as_str()),
        }
    })
}

/// Functions are volatile unless they say otherwise.
fn is_volatile_function(created: &str, functions: &IndexMap<String, String>, level: usize) -> bool {
    let words = scan_words(created, Literals::Skip);
    let has = |text: &str| words.iter().any(|w| w.text.eq_ignore_ascii_case(text));
    if has("IMMUTABLE") || has("STABLE") {
        return false;
    }
    let in_sql = words.windows(2).any(|w| {
        w[0].text.eq_ignore_ascii_case("LANGUAGE") && w[1].text.eq_ignore_ascii_case("sql")
    });
    // Both keep PostgreSQL from putting the body in place of the call.
    if !in_sql || has("DEFINER") || has("SET") {
        return true;
    }
    // AS $$ ... $$, AS '...', RETURN ... or BEGIN ATOMIC ...
    let inline = words.iter().find(|w| {
        ["RETURN", "ATOMIC"]
            .iter()
            .any(|k| w.text.eq_ignore_ascii_case(k))
    });
    let body = match (inline, created.find('$')) {
        (Some(word), _) => created[word.end..].to_string(),
        (None, Some(at)) => created[at..].to_string(),
        (None, None) => literals(created).join(" "),
    };
    let body = body.replace('$', " ");
    let words = scan_words(&body, Literals::Skip);
    let is = |i: usize, text: &str| words[i].text.eq_ignore_ascii_case(text);
    let mut selects = 0;
    let simple = !(0..words.len()).any(|i| {
        selects += usize::from(is(i, "SELECT"));
        // The FROM of extract(epoch FROM x) and x IS DISTINCT FROM y reads no
        // table, and a query in parentheses has a SELECT of its own.
        let reads = is(i, "FROM") && words[i].depth == 0 && !(i > 0 && is(i - 1, "DISTINCT"));
        let changes = ["INSERT", "UPDATE", "DELETE"].iter().any(|w| is(i, w));
        reads || changes || selects > 1 || (is(i, "SELECT") && words[i].depth > 0)
    });
    !simple || calls_volatile(&body, Some(functions), level + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn functions_are_volatile_unless_known_otherwise() {
        let functions: IndexMap<String, String> = [
            (
                "one",
                "CREATE FUNCTION one() RETURNS int LANGUAGE sql AS 'SELECT 1'",
            ),
            (
                "code",
                "CREATE FUNCTION code() RETURNS int LANGUAGE sql AS $$ SELECT random() $$",
            ),
            (
                "short",
                "CREATE FUNCTION short() RETURNS int LANGUAGE sql VOLATILE RETURN trunc(random())",
            ),
            (
                "seen",
                "CREATE FUNCTION seen() RETURNS int LANGUAGE sql AS $$ SELECT max(x) FROM a $$",
            ),
            (
                "made",
                "CREATE FUNCTION made() RETURNS int LANGUAGE plpgsql AS $$ BEGIN RETURN 1; END $$",
            ),
            (
                "same",
                "CREATE FUNCTION same() RETURNS int LANGUAGE plpgsql STABLE AS $$ BEGIN END $$",
            ),
            (
                "epoch",
                "CREATE FUNCTION epoch() RETURNS bigint LANGUAGE sql AS $$ SELECT \
                 CAST(extract(EPOCH FROM now() AT TIME ZONE 'utc') * 1000 AS bigint); $$",
            ),
            (
                "clock",
                "CREATE FUNCTION clock() RETURNS numeric LANGUAGE sql AS $$ SELECT \
                 extract(EPOCH FROM clock_timestamp()) $$",
            ),
            (
                "inner",
                "CREATE FUNCTION inner() RETURNS int LANGUAGE sql AS $$ SELECT (SELECT 1) $$",
            ),
            (
                "owner",
                "CREATE FUNCTION owner() RETURNS int LANGUAGE sql SECURITY DEFINER AS 'SELECT 1'",
            ),
        ]
        .map(|(name, sql)| (name.to_string(), sql.to_string()))
        .into_iter()
        .collect();
        for (expression, expected) in [
            ("now() + INTERVAL '1 day'", false),
            ("CAST(10 AS NUMERIC(10,2))", false),
            ("(now() AT TIME ZONE 'utc')", false),
            ("'x'::character varying(20)", false),
            ("'00000000-0000-0000-0000-000000000000'::uuid", false),
            ("concat('a', gen_random_uuid())", true),
            ("nextval('a_id_seq'::regclass)", true),
            ("one()", false),
            ("public.code()", true),
            ("short()", true),
            ("seen()", true),
            ("made()", true),
            ("same()", false),
            ("epoch()", false),
            ("clock()", true),
            ("inner()", true),
            ("owner()", true),
            ("create_id()", true),
        ] {
            assert_eq!(
                is_volatile(expression, Some(&functions)),
                expected,
                "{expression}"
            );
        }
        assert!(is_volatile("(UUID())", None));
        assert!(!is_volatile("(some_function(1))", None));
    }
}
