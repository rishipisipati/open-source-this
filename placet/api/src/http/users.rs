//! Staff directory (endpoint 4).

use axum::extract::State;
use axum::Json;

use super::auth::CurrentUser;
use super::AppState;
use crate::error::AppResult;
use crate::model::UserRef;
use crate::store::users;

pub async fn list(State(st): State<AppState>, _me: CurrentUser) -> AppResult<Json<Vec<UserRef>>> {
    Ok(Json(users::list(&st.pool).await?))
}
