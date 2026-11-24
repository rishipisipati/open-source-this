//! GET /api/vow: what the server holds right now (counts and bytes only), the live table and
//! column allowlist check, the log policy, and wipes since boot.

use axum::extract::State;
use axum::Json;

use super::auth::CurrentUser;
use super::AppState;
use crate::domain::vow::{self, qualified, LOG_POLICY};
use crate::error::AppResult;
use crate::model::{LogPolicy, ResidentCall, TableCheck, VowStatus};
use crate::store::vow as q;

pub async fn get(State(st): State<AppState>, me: CurrentUser) -> AppResult<Json<VowStatus>> {
    let (rels, cols) = tokio::try_join!(q::relations(&st.pool), q::columns(&st.pool))?;
    let tables: Vec<String> = rels.iter().map(|r| qualified(&r.schema, &r.name)).collect();
    let columns: Vec<(String, String)> = cols.into_iter().map(|c| (qualified(&c.schema, &c.table), c.column)).collect();
    let check = vow::check(&tables, &columns);
    let calls: Vec<ResidentCall> = st
        .hub
        .snapshot()
        .into_iter()
        .map(|c| ResidentCall {
            ref_: c.label,
            mine: c.user_id == me.user.id,
            elapsed_ms: c.elapsed_ms,
            audio_bytes: c.audio_bytes,
            context_bytes: c.context_bytes,
            total_bytes: c.audio_bytes + c.context_bytes,
        })
        .collect();
    let now = chrono::Utc::now();
    Ok(Json(VowStatus {
        booted_at: st.booted_at,
        mode: st.mode.get(),
        active_calls: calls.len(),
        calls,
        wipes_since_boot: st.hub.wipes_since_boot(),
        wipe_unloads_model: st.cfg.wipe_unloads_model,
        tables: TableCheck {
            allowlist: check.allowlist,
            found: check.found,
            unexpected: check.unexpected,
            missing: check.missing,
            columns_match: check.columns_match,
            matches: check.matches,
            checked_at: now,
        },
        logs: LogPolicy {
            policy: LOG_POLICY,
            level: crate::logging::effective_level(),
            request_bodies_logged: false,
            query_strings_logged: false,
            verified_at: st.booted_at,
        },
    }))
}
