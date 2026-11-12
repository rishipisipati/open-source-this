//! Storage. Uses sqlx's `Any` driver so the same binary runs on SQLite
//! (default, zero-setup) or PostgreSQL (e.g. Amazon RDS) — chosen by
//! `DATABASE_URL`. Documents are stored as JSON text; the columns we query on
//! are broken out.

use sqlx::any::{AnyPoolOptions, AnyRow};
use sqlx::{AnyPool, Row};

use crate::model::{Instance, Process};

pub type Db = AnyPool;

const SCHEMA: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS definitions (
        process_id TEXT NOT NULL,
        version BIGINT NOT NULL,
        name TEXT NOT NULL,
        body TEXT NOT NULL,
        created_at TEXT NOT NULL,
        PRIMARY KEY (process_id, version)
    )",
    "CREATE TABLE IF NOT EXISTS instances (
        id TEXT PRIMARY KEY,
        process_id TEXT NOT NULL,
        version BIGINT NOT NULL,
        status TEXT NOT NULL,
        body TEXT NOT NULL,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    )",
    "CREATE INDEX IF NOT EXISTS instances_status ON instances (status, updated_at)",
];

pub async fn connect(url: &str) -> Result<Db, sqlx::Error> {
    sqlx::any::install_default_drivers();
    let max = if url.starts_with("sqlite") { 1 } else { 10 };
    let pool = AnyPoolOptions::new()
        .max_connections(max)
        .connect(url)
        .await?;
    if url.starts_with("sqlite") {
        sqlx::query("PRAGMA journal_mode = WAL")
            .execute(&pool)
            .await?;
    }
    for stmt in SCHEMA {
        sqlx::query(stmt).execute(&pool).await?;
    }
    Ok(pool)
}

fn decode<T: serde::de::DeserializeOwned>(row: &AnyRow) -> Result<T, sqlx::Error> {
    let body: String = row.try_get("body")?;
    serde_json::from_str(&body).map_err(|e| sqlx::Error::Decode(Box::new(e)))
}

fn encode<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).expect("serializable")
}

pub async fn latest_version(db: &Db, process_id: &str) -> Result<i64, sqlx::Error> {
    let row = sqlx::query("SELECT MAX(version) AS v FROM definitions WHERE process_id = $1")
        .bind(process_id)
        .fetch_one(db)
        .await?;
    Ok(row.try_get::<Option<i64>, _>("v")?.unwrap_or(0))
}

pub async fn insert_definition(db: &Db, p: &Process) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO definitions (process_id, version, name, body, created_at) VALUES ($1, $2, $3, $4, $5)")
        .bind(&p.id)
        .bind(p.version)
        .bind(&p.name)
        .bind(encode(p))
        .bind(&p.updated_at)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn definition(
    db: &Db,
    process_id: &str,
    version: i64,
) -> Result<Option<Process>, sqlx::Error> {
    sqlx::query("SELECT body FROM definitions WHERE process_id = $1 AND version = $2")
        .bind(process_id)
        .bind(version)
        .fetch_optional(db)
        .await?
        .map(|r| decode(&r))
        .transpose()
}

pub async fn latest_definition(db: &Db, process_id: &str) -> Result<Option<Process>, sqlx::Error> {
    let v = latest_version(db, process_id).await?;
    if v == 0 {
        return Ok(None);
    }
    definition(db, process_id, v).await
}

pub async fn all_definitions(db: &Db) -> Result<Vec<Process>, sqlx::Error> {
    sqlx::query("SELECT body FROM definitions ORDER BY process_id, version")
        .fetch_all(db)
        .await?
        .iter()
        .map(decode)
        .collect()
}

pub async fn latest_definitions(db: &Db) -> Result<Vec<Process>, sqlx::Error> {
    sqlx::query(
        "SELECT d.body FROM definitions d
         JOIN (SELECT process_id, MAX(version) AS v FROM definitions GROUP BY process_id) m
           ON m.process_id = d.process_id AND m.v = d.version
         ORDER BY d.name",
    )
    .fetch_all(db)
    .await?
    .iter()
    .map(decode)
    .collect()
}

pub async fn insert_instance(db: &Db, i: &Instance) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO instances (id, process_id, version, status, body, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(&i.id)
    .bind(&i.process_id)
    .bind(i.process_version)
    .bind(i.status.as_str())
    .bind(encode(i))
    .bind(&i.created_at)
    .bind(&i.updated_at)
    .execute(db)
    .await?;
    Ok(())
}

/// Optimistic update: only succeeds if nobody changed the row since `prev_updated_at`.
pub async fn update_instance(
    db: &Db,
    i: &Instance,
    prev_updated_at: &str,
) -> Result<bool, sqlx::Error> {
    let res = sqlx::query("UPDATE instances SET status = $1, body = $2, updated_at = $3 WHERE id = $4 AND updated_at = $5")
        .bind(i.status.as_str())
        .bind(encode(i))
        .bind(&i.updated_at)
        .bind(&i.id)
        .bind(prev_updated_at)
        .execute(db)
        .await?;
    Ok(res.rows_affected() == 1)
}

pub async fn instance(db: &Db, id: &str) -> Result<Option<Instance>, sqlx::Error> {
    sqlx::query("SELECT body FROM instances WHERE id = $1")
        .bind(id)
        .fetch_optional(db)
        .await?
        .map(|r| decode(&r))
        .transpose()
}

pub async fn instances(
    db: &Db,
    status: Option<&str>,
    limit: i64,
) -> Result<Vec<Instance>, sqlx::Error> {
    let rows =
        match status {
            Some(s) => sqlx::query(
                "SELECT body FROM instances WHERE status = $1 ORDER BY created_at DESC LIMIT $2",
            )
            .bind(s)
            .bind(limit)
            .fetch_all(db)
            .await?,
            None => {
                sqlx::query("SELECT body FROM instances ORDER BY created_at DESC LIMIT $1")
                    .bind(limit)
                    .fetch_all(db)
                    .await?
            }
        };
    rows.iter().map(decode).collect()
}
