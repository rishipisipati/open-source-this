//! Live schema introspection for The Vow and the G1 privacy test (same query as schema.sql states).

use sqlx::PgExecutor;

use crate::error::AppResult;

pub struct Relation {
    pub schema: String,
    pub name: String,
}

pub struct Column {
    pub schema: String,
    pub table: String,
    pub column: String,
}

pub async fn relations(db: impl PgExecutor<'_>) -> AppResult<Vec<Relation>> {
    Ok(sqlx::query_as!(
        Relation,
        r#"SELECT table_schema::text AS "schema!", table_name::text AS "name!"
           FROM information_schema.tables
           WHERE table_schema NOT IN ('pg_catalog', 'information_schema')"#
    )
    .fetch_all(db)
    .await?)
}

pub async fn columns(db: impl PgExecutor<'_>) -> AppResult<Vec<Column>> {
    Ok(sqlx::query_as!(
        Column,
        r#"SELECT table_schema::text AS "schema!", table_name::text AS "table!", column_name::text AS "column!"
           FROM information_schema.columns
           WHERE table_schema NOT IN ('pg_catalog', 'information_schema')"#
    )
    .fetch_all(db)
    .await?)
}
