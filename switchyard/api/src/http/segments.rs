//! Segments (rule builder), live audience preview, templates (+ server preview) and guardrails.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, Duration, NaiveTime, Utc};
use sqlx::PgConnection;

use super::auth::CurrentUser;
use super::{path_id, ApiJson, AppState, Params};
use crate::domain::guardrails::parse_tz;
use crate::domain::rules::{self, RuleGroup};
use crate::domain::{template, Channel, History};
use crate::error::{AppError, AppResult, FieldErrors};
use crate::model::{
    FrequencyCap, Guardrails, GuardrailsInput, PreviewError, QuietHours, Segment, SegmentInput, SegmentPreview, SegmentPreviewRequest,
    Template, TemplateInput, TemplatePreview, TemplatePreviewRequest,
};
use crate::store::catalog::{self, GuardrailsRow, SegmentRow, TemplateRow};
use crate::store::profiles::{self, Population};

/// Profiles + only the events the rules reference (plus session_start for sample rows).
async fn population_for(conn: &mut PgConnection, groups: &[&RuleGroup], now: DateTime<Utc>) -> AppResult<Population> {
    let mut refs = Vec::new();
    let mut days = 7;
    for g in groups {
        rules::referenced_events(g, &mut refs);
        days = days.max(rules::max_window_days(g));
    }
    let mut names: Vec<String> = refs.into_iter().map(|r| r.0).collect();
    names.push("session_start".into());
    names.sort_unstable();
    names.dedup();
    let mut pop = Population::from_profiles(profiles::load_profiles(&mut *conn, None).await?);
    profiles::load_events(&mut *conn, &mut pop, now - Duration::days(days), now, Some(&names)).await?;
    Ok(pop)
}

fn count_matching(pop: &Population, g: &RuleGroup, now: DateTime<Utc>) -> i64 {
    let n = (0..pop.profiles.len())
        .filter(|i| rules::eval(g, &pop.profiles[*i], &History::new(&pop.events[*i], &pop.names), now, None))
        .count();
    i64::try_from(n).unwrap_or(i64::MAX)
}

fn check_segment(body: &SegmentInput) -> AppResult<()> {
    let mut fe = FieldErrors::new();
    let n = body.name.trim().chars().count();
    if n == 0 || n > 80 {
        fe.add("name", "Name must be 1 to 80 characters.");
    }
    if body.description.as_ref().is_some_and(|d| d.chars().count() > 200) {
        fe.add("description", "Description is at most 200 characters.");
    }
    for (k, m) in rules::validate(&body.rules, "rules") {
        fe.add(k, m);
    }
    fe.check()
}

fn segment_dto(r: SegmentRow, profile_count: i64) -> Segment {
    Segment { id: r.id, name: r.name, description: r.description, rules: r.rules, profile_count, updated_at: r.updated_at }
}

pub async fn list(State(st): State<AppState>, _me: CurrentUser) -> AppResult<Json<Vec<Segment>>> {
    let mut conn = st.pool.acquire().await?;
    let rows = catalog::segments(&mut *conn).await?;
    let parsed: Vec<Option<RuleGroup>> = rows.iter().map(|r| serde_json::from_value(r.rules.clone()).ok()).collect();
    let groups: Vec<&RuleGroup> = parsed.iter().flatten().collect();
    let now = Utc::now();
    let pop = population_for(&mut conn, &groups, now).await?;
    Ok(Json(
        rows.into_iter()
            .zip(parsed.iter())
            .map(|(r, g)| {
                let c = g.as_ref().map_or(0, |g| count_matching(&pop, g, now));
                segment_dto(r, c)
            })
            .collect(),
    ))
}

async fn count_one(conn: &mut PgConnection, g: &RuleGroup) -> AppResult<i64> {
    let now = Utc::now();
    let pop = population_for(conn, &[g], now).await?;
    Ok(count_matching(&pop, g, now))
}

pub async fn create(State(st): State<AppState>, _me: CurrentUser, ApiJson(body): ApiJson<SegmentInput>) -> AppResult<Response> {
    check_segment(&body)?;
    let rules = serde_json::to_value(&body.rules).map_err(AppError::internal)?;
    let mut conn = st.pool.acquire().await?;
    let row = catalog::insert_segment(&mut *conn, body.name.trim(), body.description.as_deref(), &rules).await?;
    let c = count_one(&mut conn, &body.rules).await?;
    Ok((StatusCode::CREATED, Json(segment_dto(row, c))).into_response())
}

pub async fn update(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, ApiJson(body): ApiJson<SegmentInput>) -> AppResult<Json<Segment>> {
    let id = path_id(&raw, "Segment")?;
    check_segment(&body)?;
    let rules = serde_json::to_value(&body.rules).map_err(AppError::internal)?;
    let mut conn = st.pool.acquire().await?;
    let row = catalog::update_segment(&mut *conn, id, body.name.trim(), body.description.as_deref(), &rules)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Segment {id} does not exist.")))?;
    let c = count_one(&mut conn, &body.rules).await?;
    Ok(Json(segment_dto(row, c)))
}

pub async fn preview(State(st): State<AppState>, _me: CurrentUser, ApiJson(body): ApiJson<SegmentPreviewRequest>) -> AppResult<Json<SegmentPreview>> {
    let mut fe = FieldErrors::new();
    for (k, m) in rules::validate(&body.rules, "rules") {
        fe.add(k, m);
    }
    fe.check()?;
    let now = Utc::now();
    let mut conn = st.pool.acquire().await?;
    let pop = population_for(&mut conn, &[&body.rules], now).await?;
    let mut count = 0i64;
    let mut sample = Vec::new();
    for i in 0..pop.profiles.len() {
        if rules::eval(&body.rules, &pop.profiles[i], &History::new(&pop.events[i], &pop.names), now, None) {
            count += 1;
            if sample.len() < 10 {
                sample.push(profiles::summary(&pop, i, now));
            }
        }
    }
    Ok(Json(SegmentPreview { count, total_profiles: i64::try_from(pop.profiles.len()).unwrap_or(0), sample }))
}

// ------------------------------------------------------------------ templates

fn template_dto(r: TemplateRow) -> Template {
    Template { id: r.id, name: r.name, channel: r.channel, subject: r.subject, body: r.body, updated_at: r.updated_at }
}

fn fmt_errors(errs: &[template::TplError]) -> String {
    errs.iter().map(|e| format!("Line {}, column {}: {}", e.line, e.column, e.message)).collect::<Vec<_>>().join("; ")
}

fn check_template(body: &TemplateInput) -> AppResult<Channel> {
    let mut fe = FieldErrors::new();
    let n = body.name.trim().chars().count();
    if n == 0 || n > 80 {
        fe.add("name", "Name must be 1 to 80 characters.");
    }
    let channel = Channel::parse(&body.channel);
    match channel {
        None => fe.add("channel", "Channel must be email, sms or push."),
        Some(Channel::Sms) if body.subject.is_some() => fe.add("subject", "SMS templates have no subject; send null."),
        Some(Channel::Email | Channel::Push) if body.subject.as_deref().is_none_or(|s| s.trim().is_empty()) => {
            fe.add("subject", "Add a subject (email) or title (push).");
        }
        _ => {}
    }
    if let Some(s) = &body.subject {
        if s.chars().count() > 200 {
            fe.add("subject", "Subject is at most 200 characters.");
        } else if let Err(e) = template::parse(s) {
            fe.add("subject", fmt_errors(&e));
        }
    }
    let bl = body.body.chars().count();
    if bl == 0 || bl > 10_000 {
        fe.add("body", "Body must be 1 to 10000 characters.");
    } else if let Err(e) = template::parse(&body.body) {
        fe.add("body", fmt_errors(&e));
    }
    fe.check()?;
    channel.ok_or_else(|| AppError::field("channel", "Channel must be email, sms or push."))
}

pub async fn list_templates(State(st): State<AppState>, _me: CurrentUser, Params(q): Params) -> AppResult<Json<Vec<Template>>> {
    // The contract has no 422 here: an unknown channel simply matches nothing.
    let channel = q.get("channel").map(String::as_str);
    if channel.is_some_and(|c| Channel::parse(c).is_none()) {
        return Ok(Json(Vec::new()));
    }
    let rows = catalog::templates(&st.pool, channel).await?;
    Ok(Json(rows.into_iter().map(template_dto).collect()))
}

pub async fn create_template(State(st): State<AppState>, _me: CurrentUser, ApiJson(body): ApiJson<TemplateInput>) -> AppResult<Response> {
    let ch = check_template(&body)?;
    let row = catalog::insert_template(&st.pool, body.name.trim(), ch.as_str(), body.subject.as_deref(), &body.body).await?;
    Ok((StatusCode::CREATED, Json(template_dto(row))).into_response())
}

pub async fn update_template(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, ApiJson(body): ApiJson<TemplateInput>) -> AppResult<Json<Template>> {
    let id = path_id(&raw, "Template")?;
    let ch = check_template(&body)?;
    let mut tx = st.pool.begin().await?;
    let current = catalog::template_channel(&mut *tx, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Template {id} does not exist.")))?;
    if current != ch.as_str() && catalog::template_in_use(&mut *tx, id).await? {
        return Err(AppError::conflict("template-in-use", "Channel is fixed", "This template is used by a journey; its channel cannot change."));
    }
    let row = catalog::update_template(&mut *tx, id, body.name.trim(), ch.as_str(), body.subject.as_deref(), &body.body)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Template {id} does not exist.")))?;
    tx.commit().await?;
    Ok(Json(template_dto(row)))
}

pub async fn preview_template(State(st): State<AppState>, _me: CurrentUser, ApiJson(body): ApiJson<TemplatePreviewRequest>) -> AppResult<Json<TemplatePreview>> {
    let mut fe = FieldErrors::new();
    let ch = Channel::parse(&body.channel);
    if ch.is_none() {
        fe.add("channel", "Channel must be email, sms or push.");
    }
    if body.body.chars().count() > 10_000 || body.subject.as_ref().is_some_and(|s| s.chars().count() > 200) {
        fe.add("body", "Template is too long.");
    }
    if body.profile_id < 1 {
        fe.add("profile_id", "Pick a profile.");
    }
    fe.check()?;
    let profile = profiles::one(&st.pool, body.profile_id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Profile {} does not exist.", body.profile_id)))?;
    let mut errors = Vec::new();
    let mut render = |field: &'static str, src: &str| -> Option<String> {
        let res = template::parse(src).and_then(|t| template::render(&t, &profile));
        match res {
            Ok(s) => Some(s),
            Err(es) => {
                errors.extend(es.into_iter().map(|e| PreviewError { field, line: e.line, column: e.column, message: e.message }));
                None
            }
        }
    };
    let subject = match (ch, body.subject.as_deref()) {
        (Some(Channel::Sms), _) | (_, None) => None,
        (_, Some(s)) => render("subject", s),
    };
    let rendered = render("body", &body.body);
    let ok = errors.is_empty();
    Ok(Json(TemplatePreview { ok, subject: if ok { subject } else { None }, body: if ok { rendered } else { None }, errors }))
}

// ------------------------------------------------------------------ guardrails

fn guardrails_dto(r: GuardrailsRow) -> Guardrails {
    Guardrails {
        frequency_cap: FrequencyCap { enabled: r.cap_enabled, max_messages: i64::from(r.cap_max_messages), window_hours: i64::from(r.cap_window_hours) },
        quiet_hours: QuietHours {
            enabled: r.quiet_enabled,
            start: r.quiet_start.format("%H:%M").to_string(),
            end: r.quiet_end.format("%H:%M").to_string(),
            channels: r.quiet_channels,
        },
        default_timezone: r.default_timezone,
        updated_at: r.updated_at,
    }
}

pub async fn get_guardrails(State(st): State<AppState>, _me: CurrentUser) -> AppResult<Json<Guardrails>> {
    Ok(Json(guardrails_dto(catalog::guardrails(&st.pool).await?)))
}

fn hhmm(s: &str) -> Option<NaiveTime> {
    (s.len() == 5).then(|| NaiveTime::parse_from_str(s, "%H:%M").ok()).flatten()
}

pub async fn put_guardrails(State(st): State<AppState>, me: CurrentUser, ApiJson(body): ApiJson<GuardrailsInput>) -> AppResult<Json<Guardrails>> {
    let mut fe = FieldErrors::new();
    let cap = &body.frequency_cap;
    if !(1..=50).contains(&cap.max_messages) {
        fe.add("frequency_cap.max_messages", "Allow 1 to 50 messages.");
    }
    if !(1..=168).contains(&cap.window_hours) {
        fe.add("frequency_cap.window_hours", "Window must be 1 to 168 hours.");
    }
    let q = &body.quiet_hours;
    let start = hhmm(&q.start);
    let end = hhmm(&q.end);
    if start.is_none() {
        fe.add("quiet_hours.start", "Use HH:MM (24 h).");
    }
    if end.is_none() {
        fe.add("quiet_hours.end", "Use HH:MM (24 h).");
    }
    let mut channels = Vec::new();
    for c in &q.channels {
        match Channel::parse(c) {
            Some(ch) if !channels.contains(&ch.as_str().to_string()) => channels.push(ch.as_str().to_string()),
            Some(_) => fe.add("quiet_hours.channels", "List each channel once."),
            None => fe.add("quiet_hours.channels", "Channels must be email, sms or push."),
        }
    }
    if parse_tz(&body.default_timezone).is_none() {
        fe.add("default_timezone", "Use an IANA timezone such as Europe/Berlin.");
    }
    fe.check()?;
    let row = GuardrailsRow {
        cap_enabled: cap.enabled,
        cap_max_messages: i32::try_from(cap.max_messages).unwrap_or(2),
        cap_window_hours: i32::try_from(cap.window_hours).unwrap_or(24),
        quiet_enabled: q.enabled,
        quiet_start: start.unwrap_or_default(),
        quiet_end: end.unwrap_or_default(),
        quiet_channels: channels,
        default_timezone: body.default_timezone.clone(),
        updated_at: Utc::now(),
    };
    Ok(Json(guardrails_dto(catalog::put_guardrails(&st.pool, &row, me.user.id).await?)))
}
