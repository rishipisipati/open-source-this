pub mod db;
pub mod error;
pub mod ical;
pub mod models;

use axum::{
    extract::{Path, State},
    http::{header, StatusCode},
    response::IntoResponse,
    routing::{get, patch, post},
    Json, Router,
};
use chrono::{NaiveDate, Utc};
use serde::Deserialize;
use serde_json::json;
use sqlx::SqlitePool;
use tower_http::{cors::CorsLayer, trace::TraceLayer};

use error::{ApiError, ApiResult};
use models::{Message, Property, Reservation, Template, ThreadSummary, CHANNELS};

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/health", get(|| async { Json(json!({ "ok": true })) }))
        .route("/api/bootstrap", get(bootstrap))
        .route("/api/reservations", post(create_reservation))
        .route(
            "/api/reservations/{id}",
            patch(update_reservation).delete(delete_reservation),
        )
        .route(
            "/api/reservations/{id}/messages",
            get(list_messages).post(post_message),
        )
        .route("/api/reservations/{id}/read", post(mark_read))
        .route("/api/threads", get(threads))
        .route("/api/properties/{id}/ical-import", post(import_ical))
        .route("/ical/{token}", get(export_ical))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

// ---------- queries ----------

async fn properties(pool: &SqlitePool) -> ApiResult<Vec<Property>> {
    Ok(sqlx::query_as::<_, Property>(
        "SELECT id,name,short,city,color,nightly_rate,max_guests,wifi,checkin_time,checkout_time,ical_token FROM properties ORDER BY position",
    )
    .fetch_all(pool)
    .await?)
}

async fn property(pool: &SqlitePool, id: &str) -> ApiResult<Property> {
    sqlx::query_as::<_, Property>(
        "SELECT id,name,short,city,color,nightly_rate,max_guests,wifi,checkin_time,checkout_time,ical_token FROM properties WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or(ApiError::NotFound)
}

const RES_COLS: &str =
    "id,property_id,guest_name,channel,start_date,end_date,guests,total,notes,external_uid";

async fn reservation(pool: &SqlitePool, id: &str) -> ApiResult<Reservation> {
    sqlx::query_as::<_, Reservation>(&format!("SELECT {RES_COLS} FROM reservations WHERE id = ?"))
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or(ApiError::NotFound)
}

/// Returns the first reservation on the same property whose nights overlap
/// `[start, end)`. Same-day turnovers (one checks out, the next checks in) are fine.
async fn find_overlap(
    pool: &SqlitePool,
    property_id: &str,
    start: &str,
    end: &str,
    exclude: Option<&str>,
) -> ApiResult<Option<Reservation>> {
    Ok(sqlx::query_as::<_, Reservation>(&format!(
        "SELECT {RES_COLS} FROM reservations WHERE property_id = ? AND start_date < ? AND ? < end_date AND id != ? ORDER BY start_date LIMIT 1"
    ))
    .bind(property_id)
    .bind(end)
    .bind(start)
    .bind(exclude.unwrap_or(""))
    .fetch_optional(pool)
    .await?)
}

// ---------- handlers ----------

async fn bootstrap(State(s): State<AppState>) -> ApiResult<Json<serde_json::Value>> {
    let props = properties(&s.pool).await?;
    let res = sqlx::query_as::<_, Reservation>(&format!(
        "SELECT {RES_COLS} FROM reservations ORDER BY start_date"
    ))
    .fetch_all(&s.pool)
    .await?;
    let templates =
        sqlx::query_as::<_, Template>("SELECT id,name,body FROM templates ORDER BY position")
            .fetch_all(&s.pool)
            .await?;
    let threads = thread_summaries(&s.pool).await?;
    Ok(Json(json!({
        "today": Utc::now().date_naive().to_string(),
        "properties": props,
        "reservations": res,
        "templates": templates,
        "threads": threads,
    })))
}

async fn thread_summaries(pool: &SqlitePool) -> ApiResult<Vec<ThreadSummary>> {
    Ok(sqlx::query_as::<_, ThreadSummary>(
        r#"SELECT m.reservation_id AS reservation_id,
                  m.body AS last_body, m.direction AS last_direction, m.sent_at AS last_at,
                  (SELECT COUNT(*) FROM messages u WHERE u.reservation_id = m.reservation_id AND u.read = 0) AS unread,
                  (SELECT COUNT(*) FROM messages c WHERE c.reservation_id = m.reservation_id) AS count
           FROM messages m
           WHERE m.sent_at = (SELECT MAX(sent_at) FROM messages x WHERE x.reservation_id = m.reservation_id)
           GROUP BY m.reservation_id
           ORDER BY m.sent_at DESC"#,
    )
    .fetch_all(pool)
    .await?)
}

async fn threads(State(s): State<AppState>) -> ApiResult<Json<Vec<ThreadSummary>>> {
    Ok(Json(thread_summaries(&s.pool).await?))
}

#[derive(Debug, Deserialize, Default)]
pub struct ReservationInput {
    pub property_id: Option<String>,
    pub guest_name: Option<String>,
    pub channel: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub guests: Option<i64>,
    pub total: Option<i64>,
    pub notes: Option<String>,
}

fn parse_day(field: &'static str, v: &str) -> ApiResult<NaiveDate> {
    NaiveDate::parse_from_str(v, "%Y-%m-%d")
        .map_err(|_| ApiError::invalid(field, "Use a date like 2026-12-24"))
}

/// Validates a fully-merged reservation and fills derived fields.
async fn validate(pool: &SqlitePool, r: &mut Reservation) -> ApiResult<()> {
    if !CHANNELS.contains(&r.channel.as_str()) {
        return Err(ApiError::invalid(
            "channel",
            format!("Channel must be one of: {}", CHANNELS.join(", ")),
        ));
    }
    let prop = property(pool, &r.property_id)
        .await
        .map_err(|_| ApiError::invalid("property_id", "Pick a property"))?;
    let start = parse_day("start_date", &r.start_date)?;
    let end = parse_day("end_date", &r.end_date)?;
    if end <= start {
        return Err(ApiError::invalid(
            "end_date",
            "Check-out must be at least one night after check-in",
        ));
    }
    if (end - start).num_days() > 365 {
        return Err(ApiError::invalid(
            "end_date",
            "Stays are limited to 365 nights",
        ));
    }
    r.guest_name = r.guest_name.trim().to_string();
    if r.channel == "block" {
        r.guests = 0;
    } else {
        if r.guest_name.is_empty() {
            return Err(ApiError::invalid("guest_name", "Add the guest's name"));
        }
        if r.guests < 1 || r.guests > prop.max_guests {
            return Err(ApiError::invalid(
                "guests",
                format!("{} sleeps 1–{} guests", prop.name, prop.max_guests),
            ));
        }
    }
    if r.total < 0 {
        return Err(ApiError::invalid("total", "Total can't be negative"));
    }
    if let Some(other) = find_overlap(
        pool,
        &r.property_id,
        &r.start_date,
        &r.end_date,
        Some(&r.id),
    )
    .await?
    {
        return Err(ApiError::Conflict(Box::new(other)));
    }
    Ok(())
}

async fn create_reservation(
    State(s): State<AppState>,
    Json(input): Json<ReservationInput>,
) -> ApiResult<impl IntoResponse> {
    let mut r = Reservation {
        id: format!("res_{}", uuid::Uuid::new_v4().simple()),
        property_id: input.property_id.unwrap_or_default(),
        guest_name: input.guest_name.unwrap_or_default(),
        channel: input.channel.unwrap_or_else(|| "direct".into()),
        start_date: input.start_date.unwrap_or_default(),
        end_date: input.end_date.unwrap_or_default(),
        guests: input.guests.unwrap_or(2),
        total: input.total.unwrap_or(-1),
        notes: input.notes.unwrap_or_default(),
        external_uid: None,
    };
    if r.total < 0 {
        // Default the total from the nightly rate when the caller didn't set one.
        if let (Ok(p), Ok(a), Ok(b)) = (
            property(&s.pool, &r.property_id).await,
            parse_day("start_date", &r.start_date),
            parse_day("end_date", &r.end_date),
        ) {
            r.total = if r.channel == "block" {
                0
            } else {
                p.nightly_rate * (b - a).num_days().max(0)
            };
        } else {
            r.total = 0;
        }
    }
    validate(&s.pool, &mut r).await?;
    sqlx::query(
        "INSERT INTO reservations (id,property_id,guest_name,channel,start_date,end_date,guests,total,notes,external_uid,created_at) VALUES (?,?,?,?,?,?,?,?,?,NULL,?)",
    )
    .bind(&r.id)
    .bind(&r.property_id)
    .bind(&r.guest_name)
    .bind(&r.channel)
    .bind(&r.start_date)
    .bind(&r.end_date)
    .bind(r.guests)
    .bind(r.total)
    .bind(&r.notes)
    .bind(Utc::now().to_rfc3339())
    .execute(&s.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn update_reservation(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(input): Json<ReservationInput>,
) -> ApiResult<Json<Reservation>> {
    let mut r = reservation(&s.pool, &id).await?;
    if let Some(v) = input.property_id {
        r.property_id = v;
    }
    if let Some(v) = input.guest_name {
        r.guest_name = v;
    }
    if let Some(v) = input.channel {
        r.channel = v;
    }
    if let Some(v) = input.start_date {
        r.start_date = v;
    }
    if let Some(v) = input.end_date {
        r.end_date = v;
    }
    if let Some(v) = input.guests {
        r.guests = v;
    }
    if let Some(v) = input.total {
        r.total = v;
    }
    if let Some(v) = input.notes {
        r.notes = v;
    }
    validate(&s.pool, &mut r).await?;
    sqlx::query(
        "UPDATE reservations SET property_id=?,guest_name=?,channel=?,start_date=?,end_date=?,guests=?,total=?,notes=? WHERE id=?",
    )
    .bind(&r.property_id)
    .bind(&r.guest_name)
    .bind(&r.channel)
    .bind(&r.start_date)
    .bind(&r.end_date)
    .bind(r.guests)
    .bind(r.total)
    .bind(&r.notes)
    .bind(&r.id)
    .execute(&s.pool)
    .await?;
    Ok(Json(r))
}

async fn delete_reservation(
    State(s): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let done = sqlx::query("DELETE FROM reservations WHERE id = ?")
        .bind(&id)
        .execute(&s.pool)
        .await?;
    if done.rows_affected() == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn list_messages(
    State(s): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Json<Vec<Message>>> {
    reservation(&s.pool, &id).await?;
    Ok(Json(
        sqlx::query_as::<_, Message>(
            "SELECT id,reservation_id,direction,body,sent_at,read FROM messages WHERE reservation_id = ? ORDER BY sent_at",
        )
        .bind(&id)
        .fetch_all(&s.pool)
        .await?,
    ))
}

#[derive(Deserialize)]
pub struct MessageInput {
    pub body: String,
    #[serde(default = "default_direction")]
    pub direction: String,
}
fn default_direction() -> String {
    "out".into()
}

async fn post_message(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(input): Json<MessageInput>,
) -> ApiResult<impl IntoResponse> {
    reservation(&s.pool, &id).await?;
    let body = input.body.trim();
    if body.is_empty() {
        return Err(ApiError::invalid("body", "Write a message first"));
    }
    if body.len() > 5000 {
        return Err(ApiError::invalid(
            "body",
            "Messages are limited to 5,000 characters",
        ));
    }
    if !["in", "out", "note"].contains(&input.direction.as_str()) {
        return Err(ApiError::invalid(
            "direction",
            "Direction must be in, out or note",
        ));
    }
    let m = Message {
        id: format!("msg_{}", uuid::Uuid::new_v4().simple()),
        reservation_id: id,
        direction: input.direction,
        body: body.to_string(),
        sent_at: Utc::now().to_rfc3339(),
        read: true,
    };
    sqlx::query(
        "INSERT INTO messages (id,reservation_id,direction,body,sent_at,read) VALUES (?,?,?,?,?,1)",
    )
    .bind(&m.id)
    .bind(&m.reservation_id)
    .bind(&m.direction)
    .bind(&m.body)
    .bind(&m.sent_at)
    .execute(&s.pool)
    .await?;
    Ok((StatusCode::CREATED, Json(m)))
}

async fn mark_read(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<StatusCode> {
    sqlx::query("UPDATE messages SET read = 1 WHERE reservation_id = ?")
        .bind(&id)
        .execute(&s.pool)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct ImportInput {
    pub ics: String,
    #[serde(default = "default_import_channel")]
    pub channel: String,
}
fn default_import_channel() -> String {
    "airbnb".into()
}

async fn import_ical(
    State(s): State<AppState>,
    Path(id): Path<String>,
    Json(input): Json<ImportInput>,
) -> ApiResult<Json<serde_json::Value>> {
    let prop = property(&s.pool, &id).await?;
    if !CHANNELS.contains(&input.channel.as_str()) {
        return Err(ApiError::invalid("channel", "Unknown channel"));
    }
    let events = ical::parse(&input.ics);
    if events.is_empty() {
        return Err(ApiError::invalid(
            "ics",
            "No events found — paste the full calendar starting with BEGIN:VCALENDAR",
        ));
    }
    let (mut imported, mut updated) = (0, 0);
    let mut conflicts = Vec::new();
    for e in events {
        let start = e.start.to_string();
        let end = e.end.to_string();
        let existing: Option<(String,)> = sqlx::query_as(
            "SELECT id FROM reservations WHERE property_id = ? AND external_uid = ?",
        )
        .bind(&prop.id)
        .bind(&e.uid)
        .fetch_optional(&s.pool)
        .await?;
        let self_id = existing.as_ref().map(|x| x.0.as_str());
        if let Some(other) = find_overlap(&s.pool, &prop.id, &start, &end, self_id).await? {
            conflicts.push(
                json!({ "uid": e.uid, "start_date": start, "end_date": end, "overlaps": other.id }),
            );
            continue;
        }
        let label = if e.summary.is_empty() {
            "Imported stay".to_string()
        } else {
            e.summary.clone()
        };
        if let Some((rid,)) = existing {
            sqlx::query("UPDATE reservations SET start_date=?, end_date=?, notes=? WHERE id=?")
                .bind(&start)
                .bind(&end)
                .bind(&label)
                .bind(&rid)
                .execute(&s.pool)
                .await?;
            updated += 1;
        } else {
            sqlx::query(
                "INSERT INTO reservations (id,property_id,guest_name,channel,start_date,end_date,guests,total,notes,external_uid,created_at) VALUES (?,?,'',?,?,?,0,0,?,?,?)",
            )
            .bind(format!("res_{}", uuid::Uuid::new_v4().simple()))
            .bind(&prop.id)
            .bind(&input.channel)
            .bind(&start)
            .bind(&end)
            .bind(&label)
            .bind(&e.uid)
            .bind(Utc::now().to_rfc3339())
            .execute(&s.pool)
            .await?;
            imported += 1;
        }
    }
    Ok(Json(
        json!({ "imported": imported, "updated": updated, "conflicts": conflicts }),
    ))
}

async fn export_ical(
    State(s): State<AppState>,
    Path(token): Path<String>,
) -> ApiResult<impl IntoResponse> {
    let token = token.trim_end_matches(".ics");
    let prop = sqlx::query_as::<_, Property>(
        "SELECT id,name,short,city,color,nightly_rate,max_guests,wifi,checkin_time,checkout_time,ical_token FROM properties WHERE ical_token = ?",
    )
    .bind(token)
    .fetch_optional(&s.pool)
    .await?
    .ok_or(ApiError::NotFound)?;
    let res = sqlx::query_as::<_, Reservation>(&format!(
        "SELECT {RES_COLS} FROM reservations WHERE property_id = ? ORDER BY start_date"
    ))
    .bind(&prop.id)
    .fetch_all(&s.pool)
    .await?;
    let stamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    Ok((
        [(header::CONTENT_TYPE, "text/calendar; charset=utf-8")],
        ical::export(&prop, &res, &stamp),
    ))
}
