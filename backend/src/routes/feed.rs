//! The private calendar feed: read by a calendar app with the code in its
//! address, and made, renewed or switched off by its owner in Settings.

use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::auth::{Auth, Viewer};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// The address a code opens, on this site.
fn address(headers: &HeaderMap, code: &str) -> String {
    format!("{}/api/feed/{code}.ics", crate::seo::origin(headers))
}

/// The calendar feed itself, as iCalendar. A calendar app asks without
/// signing in, so the code in the address is the only key, and wrong codes
/// count against the caller's limit like any visitor's request.
pub async fn read(
    _viewer: Viewer,
    State(state): State<AppState>,
    Path(code): Path<String>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let code = code.trim_end_matches(".ics");
    let Some(user_id) = crate::feed::owner(&state.pool, code).await? else {
        return Err(AppError::NotFound("no such calendar".into()));
    };
    let body = crate::feed::read(&state.pool, user_id, &crate::seo::origin(&headers)).await?;
    // Read in a calendar, so held to the site's rule: no long dash.
    let body = crate::text::plain_dashes(&body).into_owned();
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/calendar; charset=utf-8"),
            (header::CACHE_CONTROL, "private, max-age=900"),
            (
                header::CONTENT_DISPOSITION,
                "inline; filename=\"calendar.ics\"",
            ),
        ],
        body,
    )
        .into_response())
}

/// Whether the account has a feed, since when, and when a calendar last read it.
pub async fn status(auth: Auth, State(state): State<AppState>) -> AppResult<Json<Value>> {
    let found = crate::feed::status(&state.pool, auth.user_id()).await?;
    Ok(Json(match found {
        Some((created_at, last_read_at)) => {
            json!({ "on": true, "created_at": created_at, "last_read_at": last_read_at })
        }
        None => json!({ "on": false }),
    }))
}

/// A new feed address; the old one stops working. The only time it is shown.
pub async fn renew(
    auth: Auth,
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<Value>> {
    let code = crate::feed::renew(&state.pool, auth.user_id()).await?;
    Ok(Json(json!({ "on": true, "url": address(&headers, &code) })))
}

/// Turn the feed off: its address stops working.
pub async fn remove(auth: Auth, State(state): State<AppState>) -> AppResult<Json<Value>> {
    crate::feed::remove(&state.pool, auth.user_id()).await?;
    Ok(Json(json!({ "on": false })))
}
