//! Pictures through Frog's own origin. The cache and its budget are
//! `crate::images`.

use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::IntoResponse;

use crate::auth::Glance;
use crate::error::AppResult;
use crate::state::AppState;

pub async fn proxy(
    _: Glance,
    State(state): State<AppState>,
    Path((size, path)): Path<(String, String)>,
) -> AppResult<impl IntoResponse> {
    let (content_type, bytes) = crate::images::cached_image(&state, &size, &path).await?;

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&content_type)
            .unwrap_or_else(|_| HeaderValue::from_static("image/jpeg")),
    );
    // TMDB image paths are content-addressed, so these never change.
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    );

    // A logo can be an SVG, and an SVG can carry script. Inside <img> it
    // never runs; opened as a page of its own it would run as Frog, with the
    // session. So opened that way it downloads, and is boxed in besides.
    let plain = [
        "image/jpeg",
        "image/png",
        "image/webp",
        "image/gif",
        "image/avif",
    ]
    .iter()
    .any(|kind| content_type.starts_with(kind));
    if !plain {
        headers.insert(
            header::CONTENT_DISPOSITION,
            HeaderValue::from_static("attachment"),
        );
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'; sandbox"),
        );
    }

    Ok((StatusCode::OK, headers, bytes))
}
