//! Personas CRUD. Validation mirrors the contract and the schema CHECKs, so the DB never has to
//! reject a request (422 with field messages instead of a 500).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;

use super::auth::CurrentUser;
use super::{path_id, ApiJson, AppState};
use crate::domain::round2;
use crate::error::{AppError, AppResult, FieldErrors};
use crate::model::{Items, Persona, PersonaCreate, PersonaPatch};
use crate::store::personas::{self, NewPersona, PersonaChanges, PersonaRow};
use crate::store::voices;

fn to_dto(r: PersonaRow) -> Persona {
    Persona {
        id: r.id,
        name: r.name,
        tagline: r.tagline,
        greeting: r.greeting,
        system_prompt: r.system_prompt,
        model: r.model,
        temperature: r.temperature,
        expressiveness: r.expressiveness,
        voice_id: r.voice_id,
        voice_name: r.voice_name,
        created_at: r.created_at,
        updated_at: r.updated_at,
    }
}

/// Trimmed text with a char-length range; records a field error otherwise.
fn text<'a>(fe: &mut FieldErrors, field: &str, v: &'a str, min: usize, max: usize) -> &'a str {
    let t = v.trim();
    let n = t.chars().count();
    if t.contains('\0') {
        fe.add(field, "Remove the NUL character.");
    } else if n < min || n > max {
        fe.add(
            field,
            if min == 0 { format!("Use at most {max} characters.") } else { format!("Use {min}-{max} characters.") },
        );
    }
    t
}

fn number(fe: &mut FieldErrors, field: &str, v: f64, max: f64) -> f64 {
    if !v.is_finite() || !(0.0..=max).contains(&v) {
        fe.add(field, format!("Use a number from 0 to {max}."));
    }
    round2(v)
}

async fn check_voice(st: &AppState, owner: i64, voice_id: i64, fe: &mut FieldErrors) -> AppResult<()> {
    if voice_id < 1 || !voices::visible(&st.pool, owner, voice_id).await? {
        fe.add("voice_id", "Pick a preset or one of your cloned voices.");
    }
    Ok(())
}

pub async fn list(State(st): State<AppState>, me: CurrentUser) -> AppResult<Json<Items<Persona>>> {
    let rows = personas::list(&st.pool, me.user.id).await?;
    Ok(Json(Items { items: rows.into_iter().map(to_dto).collect() }))
}

pub async fn create(
    State(st): State<AppState>,
    me: CurrentUser,
    ApiJson(b): ApiJson<PersonaCreate>,
) -> AppResult<(StatusCode, Json<Persona>)> {
    let mut fe = FieldErrors::new();
    let name = text(&mut fe, "name", &b.name, 1, 60);
    let tagline = text(&mut fe, "tagline", b.tagline.as_deref().unwrap_or(""), 0, 120);
    let greeting = text(&mut fe, "greeting", b.greeting.as_deref().unwrap_or(""), 0, 300);
    let system_prompt = text(&mut fe, "system_prompt", &b.system_prompt, 1, 8000);
    let model = text(&mut fe, "model", &b.model, 1, 200);
    let temperature = number(&mut fe, "temperature", b.temperature.unwrap_or(0.8), 2.0);
    let expressiveness = number(&mut fe, "expressiveness", b.expressiveness.unwrap_or(0.5), 1.0);
    check_voice(&st, me.user.id, b.voice_id, &mut fe).await?;
    fe.check()?;
    if personas::count(&st.pool, me.user.id).await? >= personas::MAX_PER_USER {
        return Err(AppError::conflict(
            "limit-reached",
            "Persona limit reached",
            format!("You can keep up to {} personas. Delete one first.", personas::MAX_PER_USER),
        ));
    }
    let np = NewPersona { name, tagline, greeting, system_prompt, model, temperature, expressiveness, voice_id: b.voice_id };
    let id = personas::insert(&st.pool, me.user.id, &np).await?;
    tracing::info!("persona_created");
    crate::prewarm::kick(st.clone());
    let row = personas::get(&st.pool, me.user.id, id).await?.ok_or_else(|| AppError::internal("persona vanished"))?;
    Ok((StatusCode::CREATED, Json(to_dto(row))))
}

pub async fn update(
    State(st): State<AppState>,
    me: CurrentUser,
    Path(raw): Path<String>,
    ApiJson(b): ApiJson<PersonaPatch>,
) -> AppResult<Json<Persona>> {
    let id = path_id(&raw, "Persona")?;
    let mut fe = FieldErrors::new();
    let given = [
        b.name.is_some(),
        b.tagline.is_some(),
        b.greeting.is_some(),
        b.system_prompt.is_some(),
        b.model.is_some(),
        b.temperature.is_some(),
        b.expressiveness.is_some(),
        b.voice_id.is_some(),
    ];
    if !given.contains(&true) {
        fe.add("body", "Change at least one field.");
    }
    let c = PersonaChanges {
        name: b.name.as_deref().map(|v| text(&mut fe, "name", v, 1, 60)),
        tagline: b.tagline.as_deref().map(|v| text(&mut fe, "tagline", v, 0, 120)),
        greeting: b.greeting.as_deref().map(|v| text(&mut fe, "greeting", v, 0, 300)),
        system_prompt: b.system_prompt.as_deref().map(|v| text(&mut fe, "system_prompt", v, 1, 8000)),
        model: b.model.as_deref().map(|v| text(&mut fe, "model", v, 1, 200)),
        temperature: b.temperature.map(|v| number(&mut fe, "temperature", v, 2.0)),
        expressiveness: b.expressiveness.map(|v| number(&mut fe, "expressiveness", v, 1.0)),
        voice_id: b.voice_id,
    };
    if personas::get(&st.pool, me.user.id, id).await?.is_none() {
        return Err(AppError::NotFound(format!("Persona {id} does not exist.")));
    }
    if let Some(v) = b.voice_id {
        check_voice(&st, me.user.id, v, &mut fe).await?;
    }
    fe.check()?;
    if !personas::update(&st.pool, me.user.id, id, &c).await? {
        return Err(AppError::NotFound(format!("Persona {id} does not exist.")));
    }
    if b.greeting.is_some() || b.voice_id.is_some() || b.expressiveness.is_some() {
        crate::prewarm::kick(st.clone());
    }
    let row = personas::get(&st.pool, me.user.id, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Persona {id} does not exist.")))?;
    Ok(Json(to_dto(row)))
}

pub async fn delete(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>) -> AppResult<StatusCode> {
    let id = path_id(&raw, "Persona")?;
    if !personas::delete(&st.pool, me.user.id, id).await? {
        return Err(AppError::NotFound(format!("Persona {id} does not exist.")));
    }
    tracing::info!("persona_deleted");
    Ok(StatusCode::NO_CONTENT)
}
