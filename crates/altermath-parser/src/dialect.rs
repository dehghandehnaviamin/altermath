use altermath_core::DatabaseKind;
use sqlparser::dialect::Dialect;
use sqlparser::dialect::{GenericDialect, MySqlDialect, PostgreSqlDialect, SQLiteDialect};

pub fn dialect_for(kind: DatabaseKind) -> Box<dyn Dialect> {
    match kind {
        DatabaseKind::PostgreSQL => Box::new(PostgreSqlDialect {}),
        DatabaseKind::MySQL | DatabaseKind::MariaDB => Box::new(MySqlDialect {}),
        DatabaseKind::SQLite => Box::new(SQLiteDialect {}),
        DatabaseKind::Generic => Box::new(GenericDialect {}),
    }
}

pub fn parse_sql(
    sql: &str,
    kind: DatabaseKind,
) -> Result<Vec<sqlparser::ast::Statement>, sqlparser::parser::ParserError> {
    let dialect = dialect_for(kind);
    sqlparser::parser::Parser::parse_sql(&*dialect, sql)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_postgres_create_table() {
        let stmts = parse_sql(
            "CREATE TABLE users (id SERIAL PRIMARY KEY, email TEXT NOT NULL);",
            DatabaseKind::PostgreSQL,
        )
        .unwrap();
        assert_eq!(stmts.len(), 1);
    }
}
