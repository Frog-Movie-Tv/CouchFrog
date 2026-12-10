//! An event from a title: everything an administrator would otherwise have
//! to say, read from the title and from TMDB.

use chrono::{NaiveDate, Utc};
use serde_json::Value;

use super::records::{self, EventRow, NewEvent};
use crate::catalog;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// When and how a title opens here: the day, TMDB's release type for a
/// film, and for a show the season it is about.
pub struct Opening {
    pub day: Option<NaiveDate>,
    pub release_type: Option<i64>,
    pub season: Option<i64>,
}

fn day_of(v: &Value) -> Option<NaiveDate> {
    v.as_str()
        .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
}

/// The day a title opens in `FROG_REGION`. A film follows TMDB's release
/// dates there; a show, the season asked for, else the one TMDB says airs
/// next, else its latest. A title TMDB does not have keeps its own date.
pub async fn opening(state: &AppState, title_id: i64, season: Option<i64>) -> AppResult<Opening> {
    let title = catalog::get_title(&state.pool, title_id).await?;
    let own = title
        .release_date
        .as_deref()
        .and_then(|d| NaiveDate::parse_from_str(d.get(..10).unwrap_or(d), "%Y-%m-%d").ok());
    let tmdb = catalog::externals(&state.pool, title_id).await?.tmdb;
    let Some(t) = tmdb.filter(|_| state.tmdb.is_configured()) else {
        return Ok(Opening {
            day: own,
            release_type: None,
            season,
        });
    };
    if t.kind == "movie" {
        let detail = state
            .tmdb
            .fetch(
                &format!("/movie/{}", t.id),
                &[("append_to_response", "release_dates".into())],
            )
            .await?;
        let region = state.tmdb.region().to_string();
        let found = crate::airing::film_opens(&detail, &region);
        return Ok(Opening {
            day: found.map(|(d, _)| d).or(own),
            release_type: found.map(|(_, kind)| kind),
            season: None,
        });
    }
    let season = match season {
        Some(s) => s,
        None => {
            let detail = state.tmdb.fetch(&format!("/tv/{}", t.id), &[]).await?;
            detail["next_episode_to_air"]["season_number"]
                .as_i64()
                .or_else(|| detail["number_of_seasons"].as_i64())
                .unwrap_or(1)
        }
    };
    let s = state.tmdb.season(t.id, season).await?;
    // A season whose first episode has a day says it better than the
    // season's own, which TMDB often leaves empty until close to the time.
    let first = s["episodes"]
        .as_array()
        .and_then(|eps| eps.first())
        .and_then(|e| day_of(&e["air_date"]));
    Ok(Opening {
        day: first.or_else(|| day_of(&s["air_date"])),
        release_type: None,
        season: Some(season),
    })
}

/// The title an administrator picked: Frog's own id, or a search result's
/// TMDB or AniList id, made Frog's here.
pub async fn title_for(
    state: &AppState,
    title_id: Option<i64>,
    kind: Option<&str>,
    tmdb_id: Option<i64>,
    anilist_id: Option<i64>,
) -> AppResult<i64> {
    if let Some(id) = title_id {
        return Ok(catalog::get_title(&state.pool, id).await?.id);
    }
    let id = match (kind, tmdb_id, anilist_id) {
        (Some(k @ ("movie" | "tv")), Some(t), _) => catalog::ExternalId::tmdb(k, t),
        (_, _, Some(a)) => catalog::ExternalId::AniList(a),
        _ => return Err(AppError::BadRequest("Pick a film or a show.".into())),
    };
    if let Some(found) = catalog::find(&state.pool, &id).await? {
        return Ok(found);
    }
    Ok(catalog::ensure(state, &id).await?.0)
}

/// What an administrator gives: the title, and optionally a shorter name,
/// a day of their own and, for a show, which season.
pub struct Ask {
    pub title_id: i64,
    pub name: Option<String>,
    pub day: Option<NaiveDate>,
    pub season: Option<i64>,
}

/// Make the event, and draw its badge if the poster is at hand (the worker
/// does it otherwise).
pub async fn make(state: &AppState, ask: Ask) -> AppResult<EventRow> {
    let pool = &state.pool;
    let title = catalog::get_title(pool, ask.title_id).await?;
    if !matches!(title.kind.as_str(), "movie" | "tv") {
        return Err(AppError::BadRequest(
            "An event is for a film or a show.".into(),
        ));
    }
    let found = opening(state, title.id, ask.season)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(title = title.id, error = %e, "could not ask TMDB when it opens");
            Opening {
                day: None,
                release_type: None,
                season: ask.season,
            }
        });
    let season = if title.kind == "tv" {
        found.season
    } else {
        None
    };
    let Some(day) = ask.day.or(found.day) else {
        return Err(AppError::BadRequest(
            "No release day is known for it yet. Give it a day.".into(),
        ));
    };
    if super::over(day, None, Utc::now()) {
        return Err(AppError::BadRequest(
            "That opened more than a week ago.".into(),
        ));
    }
    if records::for_title(pool, title.id, season).await?.is_some() {
        return Err(AppError::Conflict("It already has an event.".into()));
    }
    let name = ask
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(&title.name)
        .to_string();
    if name.chars().count() > 80 {
        return Err(AppError::BadRequest("That name is too long.".into()));
    }
    let base = super::slug_of(&match season {
        Some(s) if s > 1 => format!("{name} season {s}"),
        _ => name.clone(),
    });
    let mut slug = base.clone();
    let mut n = 2;
    while records::slug_taken(pool, &slug).await? {
        slug = format!("{base}-{n}");
        n += 1;
    }
    let opens = super::opens(&title.kind, found.release_type, season);
    let id = records::create(
        pool,
        &NewEvent {
            slug: &slug,
            title_id: title.id,
            name: &name,
            season,
            opens,
            day,
        },
    )
    .await?;
    tracing::info!(event = %slug, id, "an event was made");
    let row = records::by_slug(pool, &slug)
        .await?
        .ok_or_else(|| AppError::NotFound("no such event".into()))?;
    if let Err(e) = super::badge::ensure(state, &row, title.id).await {
        tracing::warn!(event = %slug, error = %e, "its badge waits for the worker");
    }
    Ok(row)
}
