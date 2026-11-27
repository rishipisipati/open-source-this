//! City geometry (districts + map_features) for GET /map.

use sqlx::PgExecutor;

use crate::error::AppResult;

pub struct DistrictRow {
    pub id: i64,
    pub name: String,
    pub polygon: serde_json::Value,
    pub label_x: i32,
    pub label_y: i32,
}

pub struct FeatureRow {
    pub id: i64,
    pub kind: String,
    pub class: Option<String>,
    pub name: Option<String>,
    pub geometry: serde_json::Value,
}

pub async fn districts(db: impl PgExecutor<'_>) -> AppResult<Vec<DistrictRow>> {
    Ok(sqlx::query_as!(DistrictRow, "SELECT id, name, polygon, label_x, label_y FROM districts ORDER BY id")
        .fetch_all(db)
        .await?)
}

pub async fn features(db: impl PgExecutor<'_>) -> AppResult<Vec<FeatureRow>> {
    Ok(sqlx::query_as!(FeatureRow, "SELECT id, kind, class, name, geometry FROM map_features ORDER BY id")
        .fetch_all(db)
        .await?)
}

pub async fn district_exists(db: impl PgExecutor<'_>, id: i64) -> AppResult<bool> {
    Ok(sqlx::query_scalar!("SELECT EXISTS (SELECT 1 FROM districts WHERE id = $1) AS \"e!\"", id)
        .fetch_one(db)
        .await?)
}
