//! Profiles (search, detail, live trace), event ingest and the catalog.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, Duration, Utc};
use serde_json::{Map, Value};
use std::collections::HashMap;

use super::auth::CurrentUser;
use super::{path_id, ApiJson, AppState, Params};
use crate::domain::graph::{Graph, Port};
use crate::domain::guardrails::{parse_tz, Reason};
use crate::domain::valid_event_name;
use crate::error::{AppError, AppResult, FieldErrors};
use crate::model::{AttributeInfo, Catalog, EventBatch, IngestResult, ProfileDetail, ProfilePage, Trace, TraceStepDto};
use crate::store::live::{self, EventInsert, ProfileUpsert};
use crate::store::{catalog, profiles};

pub const MAX_BATCH: usize = 1000;

pub async fn list(State(st): State<AppState>, _me: CurrentUser, Params(q): Params) -> AppResult<Json<ProfilePage>> {
    let mut fe = FieldErrors::new();
    let int = |k: &str, d: i64| q.get(k).map_or(Some(d), |v| v.parse::<i64>().ok());
    let page = int("page", 1).filter(|p| (1..=100_000).contains(p));
    let size = int("page_size", 50).filter(|p| (1..=100).contains(p));
    if page.is_none() {
        fe.add("page", "Page must be a positive number.");
    }
    if size.is_none() {
        fe.add("page_size", "Page size must be 1 to 100.");
    }
    let term = q.get("q").map(|s| s.trim()).filter(|s| !s.is_empty());
    if term.is_some_and(|t| t.chars().count() > 100) {
        fe.add("q", "Search is at most 100 characters.");
    }
    fe.check()?;
    let (page, size) = (page.unwrap_or(1), size.unwrap_or(50));
    let pattern = term.map(profiles::like_pattern);
    let items = profiles::search(&st.pool, pattern.as_deref(), size, (page - 1) * size).await?;
    let total = profiles::count(&st.pool, pattern.as_deref()).await?;
    Ok(Json(ProfilePage { items, total, page, page_size: size }))
}

pub async fn get(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>) -> AppResult<Json<ProfileDetail>> {
    let id = path_id(&raw, "Profile")?;
    let profile = profiles::full(&st.pool, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Profile {id} does not exist.")))?;
    Ok(Json(ProfileDetail {
        profile,
        recent_events: profiles::recent_events(&st.pool, id).await?,
        memberships: profiles::memberships(&st.pool, id).await?,
        outbox: profiles::outbox(&st.pool, id).await?,
    }))
}

pub async fn trace(State(st): State<AppState>, _me: CurrentUser, Path(raw): Path<String>, Params(q): Params) -> AppResult<Json<Trace>> {
    let id = path_id(&raw, "Profile")?;
    let jid = path_id(q.get("journey_id").map_or("", String::as_str), "Journey")?;
    let p = profiles::one(&st.pool, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Profile {id} does not exist.")))?;
    let head = profiles::latest_enrollment(&st.pool, id, jid)
        .await?
        .ok_or_else(|| AppError::NotFound("This profile has not entered this journey.".into()))?;
    let graph: Graph = serde_json::from_value(head.graph).unwrap_or_default();
    let nodes: HashMap<&str, (&str, &str)> = graph.nodes.iter().map(|n| (n.id.as_str(), (n.node_type.as_str(), n.title.as_str()))).collect();
    let steps = profiles::steps(&st.pool, head.enrollment_id)
        .await?
        .into_iter()
        .map(|s| {
            let (ty, title) = nodes.get(s.node_id.as_str()).copied().unwrap_or(("exit", s.node_id.as_str()));
            let d = &s.detail;
            TraceStepDto {
                at: s.at,
                node_type: ty.into(),
                node_title: title.into(),
                outcome: s.outcome.clone(),
                port: s.port.as_deref().and_then(Port::parse),
                text: d.get("text").and_then(Value::as_str).unwrap_or("").into(),
                predicates: d.get("predicates").cloned().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default(),
                reason: d.get("reason").and_then(Value::as_str).and_then(Reason::parse),
                caused_by_outbox_id: d.get("caused_by_outbox_id").and_then(Value::as_i64),
                deferred_until: d
                    .get("deferred_until")
                    .and_then(Value::as_str)
                    .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
                    .map(|t| t.with_timezone(&Utc)),
                node_id: s.node_id,
            }
        })
        .collect();
    Ok(Json(Trace { source: "live", profile_id: id, profile_name: p.display_name(), journey_id: jid, version: Some(head.version), steps }))
}

const HOT: [&str; 6] = ["email", "phone", "first_name", "last_name", "timezone", "signed_up_at"];

pub async fn ingest(State(st): State<AppState>, _me: CurrentUser, ApiJson(body): ApiJson<EventBatch>) -> AppResult<Response> {
    let mut fe = FieldErrors::new();
    if body.events.is_empty() || body.events.len() > MAX_BATCH {
        return Err(AppError::field("events", format!("Send 1 to {MAX_BATCH} events per batch.")));
    }
    let now = Utc::now();
    let mut upserts: Vec<ProfileUpsert> = Vec::new();
    let mut slot: HashMap<String, usize> = HashMap::new();
    for (i, e) in body.events.iter().enumerate() {
        let p = format!("events.{i}");
        let ext = e.profile.trim();
        if ext.is_empty() || ext.chars().count() > 128 {
            fe.add(format!("{p}.profile"), "Profile id must be 1 to 128 characters.");
        }
        if !valid_event_name(&e.name) {
            fe.add(format!("{p}.name"), "Event names are lowercase letters, digits and '_' (max 64).");
        }
        let ts = e.ts.unwrap_or(now);
        if ts < now - Duration::days(90) || ts > now + Duration::minutes(5) {
            fe.add(format!("{p}.ts"), "Timestamp must be within the last 90 days (and not in the future).");
        }
        if e.props.as_ref().is_some_and(|v| !v.is_object()) {
            fe.add(format!("{p}.props"), "props must be an object.");
        }
        if e.client_id.as_ref().is_some_and(|c| c.is_empty() || c.chars().count() > 64) {
            fe.add(format!("{p}.client_id"), "client_id must be 1 to 64 characters.");
        }
        let traits = match &e.traits {
            None => Map::new(),
            Some(Value::Object(m)) => m.clone(),
            Some(_) => {
                fe.add(format!("{p}.traits"), "traits must be an object.");
                Map::new()
            }
        };
        let k = *slot.entry(ext.to_string()).or_insert_with(|| {
            upserts.push(ProfileUpsert { external_id: ext.to_string(), attributes: Value::Object(Map::new()), ..Default::default() });
            upserts.len() - 1
        });
        let u = &mut upserts[k];
        u.last_event_at = Some(u.last_event_at.map_or(ts, |l| l.max(ts)));
        for (key, v) in traits {
            let text = v.as_str().map(str::to_string);
            match key.as_str() {
                "email" => match &text {
                    Some(s) if s.len() <= 254 && s.find('@').is_some_and(|i| i > 0) => u.email = text,
                    _ => fe.add(format!("{p}.traits.email"), "Enter a valid email address."),
                },
                "timezone" => match &text {
                    Some(s) if parse_tz(s).is_some() => u.timezone = text,
                    _ => fe.add(format!("{p}.traits.timezone"), "Use an IANA timezone such as Europe/Berlin."),
                },
                "signed_up_at" => match text.as_deref().and_then(|s| DateTime::parse_from_rfc3339(s).ok()) {
                    Some(t) => u.signed_up_at = Some(t.with_timezone(&Utc)),
                    None => fe.add(format!("{p}.traits.signed_up_at"), "Use an RFC3339 timestamp."),
                },
                k if HOT.contains(&k) => match text {
                    Some(s) if s.chars().count() <= 200 => match k {
                        "phone" => u.phone = Some(s),
                        "first_name" => u.first_name = Some(s),
                        _ => u.last_name = Some(s),
                    },
                    _ => fe.add(format!("{p}.traits.{k}"), "Must be text (max 200 characters)."),
                },
                _ => {
                    if key.is_empty() || key.chars().count() > 64 {
                        fe.add(format!("{p}.traits"), "Trait keys are 1 to 64 characters.");
                    } else if let Value::Object(m) = &mut u.attributes {
                        m.insert(key, v);
                    }
                }
            }
        }
    }
    fe.check()?;
    let mut tx = st.pool.begin().await?;
    let (ids, created) = live::upsert_profiles(&mut tx, &upserts).await?;
    let rows: Vec<EventInsert> = body
        .events
        .into_iter()
        .filter_map(|e| {
            let pid = *ids.get(e.profile.trim())?;
            Some(EventInsert {
                profile_id: pid,
                name: e.name,
                ts: e.ts.unwrap_or(now),
                props: e.props.unwrap_or_else(|| Value::Object(Map::new())),
                client_id: e.client_id,
            })
        })
        .collect();
    let total = i64::try_from(rows.len()).unwrap_or(0);
    let accepted = live::insert_events(&mut tx, &rows, false).await?;
    tx.commit().await?;
    Ok((StatusCode::ACCEPTED, Json(IngestResult { accepted, duplicates: total - accepted, profiles_created: created })).into_response())
}

pub async fn get_catalog(State(st): State<AppState>, _me: CurrentUser) -> AppResult<Json<Catalog>> {
    let events = catalog::event_names(&st.pool).await?;
    let mut attributes: Vec<AttributeInfo> = HOT
        .iter()
        .map(|k| AttributeInfo { key: (*k).into(), type_: if *k == "signed_up_at" { "timestamp".into() } else { "string".into() } })
        .collect();
    for (key, t) in catalog::attribute_types(&st.pool).await? {
        if !HOT.contains(&key.as_str()) {
            attributes.push(AttributeInfo { key, type_: t });
        }
    }
    Ok(Json(Catalog { events, attributes }))
}
