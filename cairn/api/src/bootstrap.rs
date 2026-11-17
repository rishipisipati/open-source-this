//! Startup housekeeping: item templates upsert, default windows, session purge.

use chrono::Datelike;
use sqlx::PgPool;

use crate::engine::items::TEMPLATES;
use crate::error::ApiResult;

/// Upsert the code-defined item templates (items FK them).
pub async fn upsert_templates(pool: &PgPool) -> ApiResult<()> {
    let ids: Vec<String> = TEMPLATES.iter().map(|t| t.id.to_string()).collect();
    let prefixes: Vec<String> = TEMPLATES.iter().map(|t| t.code_prefix.to_string()).collect();
    let names: Vec<String> = TEMPLATES.iter().map(|t| t.name.to_string()).collect();
    let domains: Vec<String> = TEMPLATES.iter().map(|t| t.domain.as_str().to_string()).collect();
    let gmin: Vec<i16> = TEMPLATES.iter().map(|t| t.grade_min).collect();
    let gmax: Vec<i16> = TEMPLATES.iter().map(|t| t.grade_max).collect();
    let desc: Vec<String> = TEMPLATES.iter().map(|t| t.description.to_string()).collect();
    let model: Vec<String> = TEMPLATES.iter().map(|t| t.difficulty_model.to_string()).collect();
    sqlx::query!(
        r#"INSERT INTO item_templates (id, code_prefix, name, domain, grade_min, grade_max, description, difficulty_model)
           SELECT * FROM UNNEST($1::text[], $2::text[], $3::text[], $4::text[], $5::int2[], $6::int2[], $7::text[], $8::text[])
           ON CONFLICT (id) DO UPDATE SET code_prefix = EXCLUDED.code_prefix, name = EXCLUDED.name, domain = EXCLUDED.domain,
               grade_min = EXCLUDED.grade_min, grade_max = EXCLUDED.grade_max, description = EXCLUDED.description,
               difficulty_model = EXCLUDED.difficulty_model"#,
        &ids,
        &prefixes,
        &names,
        &domains,
        &gmin,
        &gmax,
        &desc,
        &model
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// If no screening windows exist, create the current school year's default windows.
pub async fn ensure_windows(pool: &PgPool) -> ApiResult<()> {
    let n = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM windows"#).fetch_one(pool).await?;
    if n > 0 {
        return Ok(());
    }
    let today = crate::db::today(pool).await?;
    let y = if today.month() >= 7 { today.year() } else { today.year() - 1 };
    let d = |yy: i32, m: u32, dd: u32| chrono::NaiveDate::from_ymd_opt(yy, m, dd);
    let (Some(f0), Some(f1), Some(w0), Some(w1), Some(s0), Some(s1)) =
        (d(y, 8, 25), d(y, 9, 19), d(y + 1, 1, 5), d(y + 1, 1, 30), d(y + 1, 4, 20), d(y + 1, 5, 15))
    else {
        return Ok(());
    };
    let year = format!("{}-{:02}", y, (y + 1) % 100);
    sqlx::query!(
        r#"INSERT INTO windows (school_year, season, name, start_date, end_date) VALUES
           ($1, 'fall', 'Fall', $2, $3), ($1, 'winter', 'Winter', $4, $5), ($1, 'spring', 'Spring', $6, $7)"#,
        year,
        f0,
        f1,
        w0,
        w1,
        s0,
        s1
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn purge_expired_sessions(pool: &PgPool) -> ApiResult<u64> {
    let r = sqlx::query!("DELETE FROM auth_sessions WHERE expires_at < now() OR absolute_expires_at < now()")
        .execute(pool)
        .await?;
    Ok(r.rows_affected())
}
