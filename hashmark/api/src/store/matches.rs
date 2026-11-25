//! Matches (UI: sessions) and their footage metadata.

use sqlx::{PgConnection, PgExecutor};

use crate::domain::sim::{self, Variant};
use crate::error::AppResult;
use crate::model::{Match, Period};

#[derive(Debug, Clone)]
pub struct MatchRow {
    pub id: i64,
    pub name: String,
    pub opponent: String,
    pub played_on: chrono::NaiveDate,
    pub kind: String,
    pub sim_variant: Option<String>,
    pub seed: Option<i64>,
    pub code_window_id: Option<i64>,
    pub duration_ms: Option<i64>,
    pub video_file: Option<String>,
    pub video_mime: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub instance_count: i64,
}

impl MatchRow {
    pub fn is_sim(&self) -> bool {
        self.kind == "sim"
    }

    /// (seed, variant) of a simulated match.
    pub fn sim(&self) -> Option<(u32, Variant)> {
        let seed = u32::try_from(self.seed?).ok()?;
        Some((seed, Variant::parse(self.sim_variant.as_deref()?)?))
    }

    /// Sim: the simulator's periods. Video: two equal halves once the duration is known.
    pub fn periods(&self) -> Vec<sim::Period> {
        if let Some((seed, v)) = self.sim() {
            return sim::periods(seed, v);
        }
        match self.duration_ms {
            Some(d) if d >= 2 => {
                vec![sim::Period { period: 1, start_ms: 0, end_ms: d / 2 }, sim::Period { period: 2, start_ms: d / 2, end_ms: d }]
            }
            _ => Vec::new(),
        }
    }

    pub fn display_name(&self) -> String {
        if self.opponent.is_empty() {
            self.name.clone()
        } else {
            format!("{} v {}", self.name, self.opponent)
        }
    }

    pub fn to_dto(&self) -> Match {
        Match {
            id: self.id,
            name: self.name.clone(),
            opponent: self.opponent.clone(),
            played_on: self.played_on,
            kind: self.kind.clone(),
            sim_variant: self.sim_variant.clone(),
            seed: self.seed,
            code_window_id: self.code_window_id,
            duration_ms: self.duration_ms,
            has_video: self.video_file.is_some(),
            instance_count: self.instance_count,
            periods: self.periods().into_iter().map(|p| Period { period: p.period, start_ms: p.start_ms, end_ms: p.end_ms }).collect(),
            created_at: self.created_at,
        }
    }
}

/// Escape LIKE wildcards in user input, then wrap for a substring match.
pub fn like_pattern(q: &str) -> String {
    let mut s = String::with_capacity(q.len() + 2);
    s.push('%');
    for c in q.chars() {
        if matches!(c, '%' | '_' | '\\') {
            s.push('\\');
        }
        s.push(c);
    }
    s.push('%');
    s
}

pub async fn list(db: impl PgExecutor<'_>, q: Option<&str>, kind: Option<&str>) -> AppResult<Vec<MatchRow>> {
    let pattern = q.map(like_pattern);
    Ok(sqlx::query_as!(
        MatchRow,
        r#"SELECT m.id, m.name, m.opponent, m.played_on, m.kind, m.sim_variant, m.seed, m.code_window_id,
                  m.duration_ms, m.video_file, m.video_mime, m.created_at,
                  (SELECT COUNT(*) FROM instances i WHERE i.match_id = m.id) AS "instance_count!"
           FROM matches m
           WHERE ($1::text IS NULL OR m.name ILIKE $1 OR m.opponent ILIKE $1)
             AND ($2::text IS NULL OR m.kind = $2)
           ORDER BY m.played_on DESC, m.id DESC"#,
        pattern,
        kind
    )
    .fetch_all(db)
    .await?)
}

pub async fn get(db: impl PgExecutor<'_>, id: i64) -> AppResult<Option<MatchRow>> {
    Ok(sqlx::query_as!(
        MatchRow,
        r#"SELECT m.id, m.name, m.opponent, m.played_on, m.kind, m.sim_variant, m.seed, m.code_window_id,
                  m.duration_ms, m.video_file, m.video_mime, m.created_at,
                  (SELECT COUNT(*) FROM instances i WHERE i.match_id = m.id) AS "instance_count!"
           FROM matches m WHERE m.id = $1"#,
        id
    )
    .fetch_optional(db)
    .await?)
}

/// Lock the match row for a press/trim/upload transaction (serialises writers per match).
pub async fn lock(conn: &mut PgConnection, id: i64) -> AppResult<Option<MatchRow>> {
    let found = sqlx::query_scalar!("SELECT id FROM matches WHERE id = $1 FOR UPDATE", id)
        .fetch_optional(&mut *conn)
        .await?;
    match found {
        Some(_) => get(&mut *conn, id).await,
        None => Ok(None),
    }
}

pub struct NewMatch<'a> {
    pub name: &'a str,
    pub opponent: &'a str,
    pub played_on: Option<chrono::NaiveDate>,
    pub kind: &'a str,
    pub sim_variant: Option<&'a str>,
    pub seed: Option<i64>,
    pub code_window_id: Option<i64>,
    pub duration_ms: Option<i64>,
    pub created_by: Option<i64>,
}

pub async fn insert(db: impl PgExecutor<'_>, m: &NewMatch<'_>) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        r#"INSERT INTO matches (name, opponent, played_on, kind, sim_variant, seed, code_window_id, duration_ms, created_by)
           VALUES ($1, $2, COALESCE($3, current_date), $4, $5, $6, $7, $8, $9) RETURNING id"#,
        m.name,
        m.opponent,
        m.played_on,
        m.kind,
        m.sim_variant,
        m.seed,
        m.code_window_id,
        m.duration_ms,
        m.created_by
    )
    .fetch_one(db)
    .await?)
}

pub struct MatchUpdate<'a> {
    pub name: Option<&'a str>,
    pub opponent: Option<&'a str>,
    pub played_on: Option<chrono::NaiveDate>,
    pub code_window_id: Option<i64>,
    pub duration_ms: Option<i64>,
}

pub async fn update(db: impl PgExecutor<'_>, id: i64, u: &MatchUpdate<'_>) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE matches SET name = COALESCE($2, name), opponent = COALESCE($3, opponent),
                  played_on = COALESCE($4, played_on), code_window_id = COALESCE($5, code_window_id),
                  duration_ms = COALESCE($6, duration_ms)
           WHERE id = $1"#,
        id,
        u.name,
        u.opponent,
        u.played_on,
        u.code_window_id,
        u.duration_ms
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn set_video(db: impl PgExecutor<'_>, id: i64, file: &str, mime: &str, bytes: i64) -> AppResult<()> {
    sqlx::query!(
        "UPDATE matches SET video_file = $2, video_mime = $3, video_bytes = $4 WHERE id = $1 AND kind = 'video'",
        id,
        file,
        mime,
        bytes
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Delete; returns the footage file name (removed by the caller after commit).
pub async fn delete(db: impl PgExecutor<'_>, id: i64) -> AppResult<Option<Option<String>>> {
    Ok(sqlx::query_scalar!("DELETE FROM matches WHERE id = $1 RETURNING video_file", id)
        .fetch_optional(db)
        .await?)
}
