//! Stats over HTTP; `crate::stats` counts.

use axum::extract::{Query, State};
use axum::Json;
use serde_json::Value;

use crate::auth::Auth;
use crate::error::AppResult;
use crate::state::AppState;
use crate::stats::{self, NarrowQuery, RewindQuery, StatsQuery};

pub async fn stats(
    auth: Auth,
    State(state): State<AppState>,
    Query(q): Query<StatsQuery>,
) -> AppResult<Json<Value>> {
    stats::stats(&state, auth.user_id(), &q).await.map(Json)
}

/// The manga half of Stats.
pub async fn manga(
    auth: Auth,
    State(state): State<AppState>,
    Query(q): Query<StatsQuery>,
) -> AppResult<Json<Value>> {
    stats::manga(&state, auth.user_id(), &q).await.map(Json)
}

/// The books half of Stats.
pub async fn books(
    auth: Auth,
    State(state): State<AppState>,
    Query(q): Query<StatsQuery>,
) -> AppResult<Json<Value>> {
    stats::books(&state, auth.user_id(), &q).await.map(Json)
}

/// The comics half of Stats.
pub async fn comics(
    auth: Auth,
    State(state): State<AppState>,
    Query(q): Query<StatsQuery>,
) -> AppResult<Json<Value>> {
    stats::comics(&state, auth.user_id(), &q).await.map(Json)
}

/// Days, streaks and people for the titles a pick keeps.
pub async fn narrow(
    auth: Auth,
    State(state): State<AppState>,
    Query(q): Query<NarrowQuery>,
) -> AppResult<Json<Value>> {
    stats::narrow(&state, auth.user_id(), &q).await.map(Json)
}

/// Rewind: all time, a year or one of its months at a glance.
pub async fn rewind(
    auth: Auth,
    State(state): State<AppState>,
    Query(q): Query<RewindQuery>,
) -> AppResult<Json<Value>> {
    let found = stats::rewind(&state, auth.user_id(), q.year, q.month).await?;
    Ok(Json(serde_json::json!(found)))
}
