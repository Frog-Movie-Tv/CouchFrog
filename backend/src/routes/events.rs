//! Events over HTTP. Reading, hiding and the confetti played are the
//! account's own, behind `Auth`; making, removing, switching off and pinning
//! an event sit behind `AdminAuth`.

use axum::extract::{Path, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::{AdminAuth, Auth};
use crate::error::{AppError, AppResult};
use crate::events::{make, records, view};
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
    AdminAuth(_): AdminAuth,
    State(state): State<AppState>,
    Path(slug): Path<String>,
    Json(body): Json<StateBody>,
) -> AppResult<Json<Value>> {
    let row = records::by_slug(&state.pool, &slug)
        .await?
        .ok_or_else(missing)?;
    records::set_state(&state.pool, row.id, body.on).await?;
    Ok(Json(json!({ "on": body.on })))
}

#[derive(Deserialize)]
pub struct PinBody {
    /// A moment (YYYY-MM-DDTHH:MM:SSZ), or none to follow the day again.
    pub at: Option<String>,
}

pub async fn set_pin(
    AdminAuth(_): AdminAuth,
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
    Ok(Json(json!({ "pinned": at.is_some() })))
}

#[derive(Deserialize)]
pub struct MakeBody {
    /// Frog's title, or a search result's provider id.
    #[serde(default)]
    pub title_id: Option<i64>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub tmdb_id: Option<i64>,
    #[serde(default)]
    pub anilist_id: Option<i64>,
    /// What it is called in a sentence, when shorter than the title's name.
    #[serde(default)]
    pub name: Option<String>,
    /// YYYY-MM-DD, when the title's own day is not the one.
    #[serde(default)]
    pub day: Option<String>,
    #[serde(default)]
    pub season: Option<i64>,
}

/// An event from a title. Everything else is read from the title.
pub async fn create(
    AdminAuth(_): AdminAuth,
    State(state): State<AppState>,
    Json(body): Json<MakeBody>,
) -> AppResult<Json<Value>> {
    let day = match body.day.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
        None => None,
        Some(d) => Some(
            chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d")
                .map_err(|_| AppError::BadRequest("That day could not be read.".into()))?,
        ),
    };
    if body.season.is_some_and(|s| s < 1) {
        return Err(AppError::BadRequest("Seasons start at 1.".into()));
    }
    let title_id = make::title_for(
        &state,
        body.title_id,
        body.kind.as_deref(),
        body.tmdb_id,
        body.anilist_id,
    )
    .await?;
    let row = make::make(
        &state,
        make::Ask {
            title_id,
            name: body.name,
            day,
            season: body.season,
        },
    )
    .await?;
    Ok(Json(json!({ "slug": row.slug })))
}

/// Gone at once, for everyone. Its badge stays with whoever holds it.
pub async fn remove(
    AdminAuth(_): AdminAuth,
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> AppResult<Json<Value>> {
    let row = records::by_slug(&state.pool, &slug)
        .await?
        .ok_or_else(missing)?;
    records::remove(&state.pool, row.id).await?;
    Ok(Json(json!({ "removed": true })))
}
