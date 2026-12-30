//! `/v1`: the API for people's own scripts and players, with a personal
//! token (`TokenAuth`) and nothing else. Versioned, so the app's own `/api`
//! may change under it; `routes/openapi.json` describes it, written from the
//! router by `scripts/api-guide.mjs`. The watch routes are the extension's
//! own handlers (`ext`), which stay at `/api/ext` for it.

use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::IntoResponse;
use axum::Json;
use serde_json::{json, Value};

use crate::error::AppResult;
use crate::routes::library::ListQuery;
use crate::state::AppState;
use crate::store::{self, Page};
use crate::tokens::TokenAuth;

/// The most titles one page of the library answers.
const PAGE_MOST: i64 = 500;

/// The token owner's library, a page at a time (`limit`, at most 500, and
/// `offset`), narrowed and sorted as the Library page is: `status`, `shelf`
/// (watch or read), `kind`, `genre`, `q`, `favourite`, `sort`, `order`.
pub async fn library(
    auth: TokenAuth,
    State(state): State<AppState>,
    Query(q): Query<ListQuery>,
) -> AppResult<Json<Value>> {
    let filter = q.filter()?;
    let limit = q.limit.unwrap_or(100).clamp(1, PAGE_MOST);
    let offset = q.offset.unwrap_or(0).max(0);
    let page = Page {
        sort: q.sort.as_deref(),
        order: q.order.as_deref(),
        limit,
        offset,
    };
    let rows = store::library_titles(&state.pool, auth.user_id(), &filter, &page).await?;
    let items = store::build_items(&state.pool, auth.user_id(), rows).await?;
    let counts = store::library_counts(&state.pool, auth.user_id(), &filter).await?;
    // Each status is counted without the status filter, so a chosen status
    // is its own count and no status is all of them.
    let total: i64 = counts
        .iter()
        .filter(|(status, _)| filter.status.as_ref().is_none_or(|s| s == status))
        .map(|(_, n)| *n)
        .sum();
    let next = (offset + limit < total).then_some(offset + limit);
    Ok(Json(json!({
        "items": items,
        "total": total,
        "next_offset": next,
    })))
}

/// One title, as its page shows it, with where the token owner is in it.
pub async fn title(
    auth: TokenAuth,
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Path(title_id): Path<i64>,
) -> AppResult<Json<Value>> {
    crate::routes::titles::detail_for(&state, auth.user_id(), title_id, &headers).await
}

/// This API's OpenAPI 3.1 description. No token needed.
pub async fn openapi() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/json")],
        include_str!("openapi.json"),
    )
}
