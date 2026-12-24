//! The front page's rows, for anyone: what is trending this week, this
//! season's anime, the manga most people read, and the films everyone has
//! seen. Each row goes through the quality gate like every list, and a row
//! whose provider cannot answer is left out rather than failing the page.

use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

use crate::auth::Viewer;
use crate::error::AppResult;
use crate::routes::search::{collect, listed};
use crate::state::AppState;
use crate::tmdb::models::{self, SearchItem};

/// Cards a row shows.
const ROW: usize = 18;

pub async fn rows(viewer: Viewer, State(state): State<AppState>) -> AppResult<Json<Value>> {
    let out: Vec<Value> = build(&state, viewer.user_id())
        .await?
        .into_iter()
        .map(|(id, name, items)| json!({ "id": id, "name": name, "items": items }))
        .collect();
    Ok(Json(json!({ "rows": out })))
}

/// The rows as `user_id` may see them, also written into a visitor's front
/// page as HTML (`prerender`).
pub async fn build(
    state: &AppState,
    user_id: i64,
) -> AppResult<Vec<(&'static str, &'static str, Vec<SearchItem>)>> {
    let (films, shows, anime, manga, ever_films, ever_shows) = tokio::join!(
        state.tmdb.trending_of("movie"),
        state.tmdb.trending_of("tv"),
        crate::anilist::media::popular(state, true),
        crate::anilist::media::popular(state, false),
        state.tmdb.most_voted("movie"),
        state.tmdb.most_voted("tv"),
    );
    let tmdb = |raw: AppResult<Value>, kind: &str| {
        raw.map(|r| collect(&r, Some(kind))).unwrap_or_else(|e| {
            tracing::debug!(error = %e, "a front page row is missing");
            Vec::new()
        })
    };
    let mut anime = anime.unwrap_or_default();
    crate::routes::browse::as_tmdb_draws_it(state, &mut anime).await;
    let all_time = interleave(tmdb(ever_films, "movie"), tmdb(ever_shows, "tv"));
    let rows = [
        ("trending-films", "Trending films", tmdb(films, "movie")),
        ("trending-shows", "Trending shows", tmdb(shows, "tv")),
        ("season-anime", "Airing this season", anime),
        ("popular-manga", "Popular manga", manga.unwrap_or_default()),
        ("all-time", "All-time popular", all_time),
    ];
    let mut out = Vec::new();
    for (id, name, items) in rows {
        let mut items = models::unique_items(items);
        listed(state, user_id, &mut items, "").await?;
        crate::quality::one_each(&mut items);
        items.truncate(ROW);
        if !items.is_empty() {
            out.push((id, name, items));
        }
    }
    Ok(out)
}

/// One from each, in turn, so neither films nor shows take the whole row.
fn interleave(a: Vec<SearchItem>, b: Vec<SearchItem>) -> Vec<SearchItem> {
    let mut out = Vec::with_capacity(a.len() + b.len());
    let (mut a, mut b) = (a.into_iter(), b.into_iter());
    loop {
        match (a.next(), b.next()) {
            (None, None) => break,
            (x, y) => out.extend(x.into_iter().chain(y)),
        }
    }
    out
}
