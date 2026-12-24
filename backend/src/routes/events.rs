//! Events over HTTP. Reading, hiding and the confetti played are the
//! account's own, behind `Auth`; making, removing, switching off and pinning
//! an event sit behind `AdminAuth`.

use axum::extract::{Path, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::admin_log::{self, Action};
use crate::auth::{AdminAuth, Auth};
use crate::error::{AppError, AppResult};
use crate::events::{records, view};
use crate::state::AppState;

fn missing() -> AppError {
    AppError::NotFound("no such event".into())
}

/// Now, scheduled and past. Administrators also see events switched off.
pub async fn list(auth: Auth, State(state): State<AppState>) -> AppResult<Json<Value>> {
    view::list(&state.pool, auth.user_id(), auth.is_admin())
        .await
        .map(Json)
}

/// One event's whole page. An administrator may open one switched off, to
/// preview it.
pub async fn page(
    auth: Auth,
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> AppResult<Json<Value>> {
    let k = view::one(&state.pool, &slug, auth.is_admin())
        .await?
        .ok_or_else(missing)?;
    view::page(&state.pool, auth.user_id(), &k).await.map(Json)
}

async fn set_hidden(auth: &Auth, state: &AppState, slug: &str, hidden: bool) -> AppResult<()> {
    let k = view::one(&state.pool, slug, false)
        .await?
        .ok_or_else(missing)?;
    records::set_hidden(&state.pool, auth.user_id(), k.row.id, hidden).await
}

/// Off Home, and no reminders. The page stays.
pub async fn hide(
    auth: Auth,
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> AppResult<Json<Value>> {
    set_hidden(&auth, &state, &slug, true).await?;
    Ok(Json(json!({ "hidden": true })))
}

pub async fn show(
    auth: Auth,
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> AppResult<Json<Value>> {
    set_hidden(&auth, &state, &slug, false).await?;
    Ok(Json(json!({ "hidden": false })))
}

/// Every event, now and to come: off Home and quiet, or back.
pub async fn hide_all(auth: Auth, State(state): State<AppState>) -> AppResult<Json<Value>> {
    records::set_all_hidden(&state.pool, auth.user_id(), true).await?;
    Ok(Json(json!({ "all_hidden": true })))
}

pub async fn show_all(auth: Auth, State(state): State<AppState>) -> AppResult<Json<Value>> {
    records::set_all_hidden(&state.pool, auth.user_id(), false).await?;
    Ok(Json(json!({ "all_hidden": false })))
}

/// The confetti has played on this device. `first` is false when another
/// device of the account already played it.
pub async fn seen(
    auth: Auth,
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> AppResult<Json<Value>> {
    let k = view::one(&state.pool, &slug, false)
        .await?
        .ok_or_else(missing)?;
    let first = records::mark_seen(&state.pool, auth.user_id(), k.row.id).await?;
    Ok(Json(json!({ "first": first })))
}

/// Every event, with its switch, its moment and its badge.
pub async fn admin_list(
    AdminAuth(auth): AdminAuth,
    State(state): State<AppState>,
) -> AppResult<Json<Value>> {
    view::list(&state.pool, auth.user_id(), true)
        .await
        .map(Json)
}

#[derive(Deserialize)]
pub struct StateBody {
    pub on: bool,
}

pub async fn set_state(
    AdminAuth(me): AdminAuth,
    State(state): State<AppState>,
    Path(slug): Path<String>,
    Json(body): Json<StateBody>,
) -> AppResult<Json<Value>> {
    let row = records::by_slug(&state.pool, &slug)
        .await?
        .ok_or_else(missing)?;
    records::set_state(&state.pool, row.id, body.on).await?;
    let action = if body.on {
        Action::EventOn
    } else {
        Action::EventOff
    };
    admin_log::note(&state.pool, me.user_id(), action, None, Some(&slug)).await;
    Ok(Json(json!({ "on": body.on })))
}

#[derive(Deserialize)]
pub struct PinBody {
    /// A moment (YYYY-MM-DDTHH:MM:SSZ), or none to follow the day again.
    pub at: Option<String>,
}

pub async fn set_pin(
    AdminAuth(me): AdminAuth,
    State(state): State<AppState>,
    Path(slug): Path<String>,
    Json(body): Json<PinBody>,
) -> AppResult<Json<Value>> {
    let row = records::by_slug(&state.pool, &slug)
        .await?
        .ok_or_else(missing)?;
    let at = match body.at.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
        None => None,
        Some(a) => Some(
            crate::awards::eligible::parse(a)
                .ok_or_else(|| AppError::BadRequest("That moment could not be read.".into()))?,
        ),
    };
    records::set_pinned(&state.pool, row.id, at).await?;
    let action = Action::EventPinned;
    admin_log::note(&state.pool, me.user_id(), action, None, Some(&slug)).await;
    Ok(Json(json!({ "pinned": at.is_some() })))
}

/// Gone at once, for everyone, and not made again while TMDB still lists
/// the film. Its badge is left as it is, so taking Remove back gives back
/// an edited badge too; the worker takes an unheld one away when the
/// event itself is over.
pub async fn remove(
    AdminAuth(me): AdminAuth,
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> AppResult<Json<Value>> {
    let row = records::by_slug(&state.pool, &slug)
        .await?
        .ok_or_else(missing)?;
    records::mark_removed(&state.pool, row.id).await?;
    let action = Action::EventRemoved;
    admin_log::note(&state.pool, me.user_id(), action, None, Some(&slug)).await;
    Ok(Json(json!({ "removed": true })))
}

/// Remove taken back. A badge it lacks is drawn again, here or by the
/// worker.
pub async fn restore(
    AdminAuth(me): AdminAuth,
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> AppResult<Json<Value>> {
    let row = records::by_slug(&state.pool, &slug)
        .await?
        .ok_or_else(missing)?;
    records::restore(&state.pool, row.id).await?;
    let action = Action::EventRestored;
    admin_log::note(&state.pool, me.user_id(), action, None, Some(&slug)).await;
    if let Some(title_id) = row.title_id {
        if let Err(e) = crate::events::badge::ensure(&state, &row, title_id).await {
            tracing::warn!(event = %slug, error = %e, "its badge waits for the worker");
        }
    }
    Ok(Json(json!({ "removed": false })))
}
