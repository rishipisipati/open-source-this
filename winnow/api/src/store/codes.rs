//! Coding writes: one transaction for codes (UNNEST upsert) + code_events + privilege-log
//! auto-line + validation items + the matter's retrain counter. Used by PUT codes, the demo
//! reviewer and the seed.

use sqlx::PgConnection;

use crate::domain::bates::default_description;
use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct CodeValues {
    pub responsive: Option<bool>,
    pub privileged: Option<String>,
    pub hot: bool,
    pub note: String,
    pub tags: Vec<String>,
}

pub struct Target {
    pub doc_id: i64,
    pub via_family_of: Option<i64>,
}

/// Write the same values to every target (primary ids). Returns the matter's codes_since_train.
pub async fn write(
    conn: &mut PgConnection,
    matter_id: i64,
    user_id: Option<i64>,
    demo: bool,
    targets: &[Target],
    v: &CodeValues,
    batch_id: Option<i64>,
) -> AppResult<i32> {
    let ids: Vec<i64> = targets.iter().map(|t| t.doc_id).collect();
    let via: Vec<Option<i64>> = targets.iter().map(|t| t.via_family_of).collect();
    sqlx::query(
        "INSERT INTO codes (document_id, matter_id, responsive, privileged, hot, note, tags, coded_by, coded_by_demo, coded_at) \
         SELECT u.id, $2, $3, $4, $5, $6, $7, $8, $9, now() FROM UNNEST($1::int8[]) AS u(id) \
         ON CONFLICT (document_id) DO UPDATE SET responsive = EXCLUDED.responsive, privileged = EXCLUDED.privileged, hot = EXCLUDED.hot, \
           note = EXCLUDED.note, tags = EXCLUDED.tags, coded_by = EXCLUDED.coded_by, coded_by_demo = EXCLUDED.coded_by_demo, \
           coded_at = now(), version = codes.version + 1",
    )
    .bind(&ids)
    .bind(matter_id)
    .bind(v.responsive)
    .bind(&v.privileged)
    .bind(v.hot)
    .bind(&v.note)
    .bind(&v.tags)
    .bind(user_id)
    .bind(demo)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO code_events (document_id, matter_id, user_id, actor, responsive, privileged, hot, note, tags, via_family_of, batch_id) \
         SELECT u.id, $3, $4, $5, $6, $7, $8, $9, $10, u.via, $11 FROM UNNEST($1::int8[], $2::int8[]) AS u(id, via)",
    )
    .bind(&ids)
    .bind(&via)
    .bind(matter_id)
    .bind(user_id)
    .bind(if demo { "demo-reviewer" } else { "user" })
    .bind(v.responsive)
    .bind(&v.privileged)
    .bind(v.hot)
    .bind(&v.note)
    .bind(&v.tags)
    .bind(batch_id)
    .execute(&mut *conn)
    .await?;
    if let Some(basis) = &v.privileged {
        sqlx::query(
            "INSERT INTO privilege_log (matter_id, document_id, basis, description, created_by) \
             SELECT $2, u.id, $3, $4, $5 FROM UNNEST($1::int8[]) AS u(id) ON CONFLICT (matter_id, document_id) DO NOTHING",
        )
        .bind(&ids)
        .bind(matter_id)
        .bind(basis)
        .bind(default_description(basis))
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    }
    if let Some(r) = v.responsive {
        let touched: Vec<i64> = sqlx::query_scalar(
            "UPDATE validation_items vi SET responsive = $3, recorded_by = $4, recorded_at = now() FROM validations v \
             WHERE vi.validation_id = v.id AND v.matter_id = $2 AND v.status = 'sampling' AND vi.document_id = ANY($1) RETURNING v.id",
        )
        .bind(&ids)
        .bind(matter_id)
        .bind(r)
        .bind(user_id)
        .fetch_all(&mut *conn)
        .await?;
        for vid in touched {
            maybe_complete_validation(conn, matter_id, vid, user_id).await?;
        }
    }
    let n = i32::try_from(ids.len()).unwrap_or(i32::MAX);
    Ok(sqlx::query_scalar("UPDATE matters SET codes_since_train = codes_since_train + $2 WHERE id = $1 RETURNING codes_since_train")
        .bind(matter_id)
        .bind(n)
        .fetch_one(&mut *conn)
        .await?)
}

/// Complete a validation once every sample item is recorded.
pub async fn maybe_complete_validation(
    conn: &mut PgConnection,
    matter_id: i64,
    vid: i64,
    user_id: Option<i64>,
) -> AppResult<()> {
    let done: Option<i64> = sqlx::query_scalar(
        "UPDATE validations v SET status = 'complete', completed_at = now(), \
           hits = (SELECT COUNT(*) FROM validation_items i WHERE i.validation_id = v.id AND i.responsive) \
         WHERE v.id = $1 AND v.status = 'sampling' \
           AND NOT EXISTS (SELECT 1 FROM validation_items i WHERE i.validation_id = v.id AND i.responsive IS NULL) RETURNING v.hits::int8",
    )
    .bind(vid)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(hits) = done {
        crate::http::common::audit(
            &mut *conn,
            matter_id,
            user_id,
            "user",
            "validation_complete",
            Some("validation"),
            Some(vid),
            serde_json::json!({"hits": hits}),
        )
        .await?;
    }
    Ok(())
}
