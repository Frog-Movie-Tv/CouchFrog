//! The signed-in account's bookshelf: whether it is shown, and hiding it.
//! What is on it is `/api/library?shelf=read`.

use axum::extract::State;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::Auth;
use crate::bookshelf;
use crate::error::AppResult;
use crate::state::AppState;

async fn summary(state: &AppState, user_id: i64) -> AppResult<Value> {
    let count = bookshelf::count(&state.pool, user_id).await?;
    let hidden = bookshelf::hidden(&state.pool, user_id).await?;
    Ok(json!({ "count": count, "hidden": hidden, "shown": count > 0 && !hidden }))
}

/// How many manga and books, and whether the bookshelf is hidden.
pub async fn get(auth: Auth, State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(Json(summary(&state, auth.user_id()).await?))
}

#[derive(Deserialize)]
pub struct HideBody {
    pub hidden: bool,
}

/// Hide the bookshelf from the menu and the profile, or show it again.
pub async fn put(
    auth: Auth,
    State(state): State<AppState>,
    Json(body): Json<HideBody>,
) -> AppResult<Json<Value>> {
    bookshelf::set_hidden(&state.pool, auth.user_id(), body.hidden).await?;
    Ok(Json(summary(&state, auth.user_id()).await?))
}
