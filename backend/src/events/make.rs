//! An event from a film: everything about it read from the title and from
//! TMDB.

use chrono::{NaiveDate, Utc};
use serde_json::Value;

use super::records::{self, NewEvent};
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

/// Make an event for a film TMDB lists in or coming to cinemas, and draw
/// its badge if the poster is at hand (the worker does it otherwise).
/// Nothing when it already has one, or had one an administrator took away,
/// or no day is known for it here. Answers the new event's address.
pub async fn automatic(
    state: &AppState,
    title_id: i64,
    popularity: f64,
    in_cinemas: bool,
) -> AppResult<Option<String>> {
    let pool = &state.pool;
    let title = catalog::get_title(pool, title_id).await?;
    if title.kind != "movie" || records::for_title(pool, title.id, None).await?.is_some() {
        return Ok(None);
    }
    let found = opening(state, title.id, None).await?;
    let Some(day) = found.day else {
        return Ok(None);
    };
    let seen = in_cinemas.then(Utc::now);
    // Not in cinemas here yet: a countdown, so only for a day to come.
    if super::over(day, None, seen, Utc::now()) || (!in_cinemas && day <= Utc::now().date_naive()) {
        return Ok(None);
    }
    let name = title.name.clone();
    let base = super::slug_of(&name);
    let mut slug = base.clone();
    let mut n = 2;
    while records::slug_taken(pool, &slug).await? {
        slug = format!("{base}-{n}");
        n += 1;
    }
    let opens = super::opens(&title.kind, found.release_type, None);
    records::create(
        pool,
        &NewEvent {
            slug: &slug,
            title_id: title.id,
            name: &name,
            season: None,
            opens,
            day,
            popularity,
            in_cinemas,
        },
    )
    .await?;
    let row = records::by_slug(pool, &slug)
        .await?
        .ok_or_else(|| AppError::NotFound("no such event".into()))?;
    if let Err(e) = super::badge::ensure(state, &row, title.id).await {
        tracing::warn!(event = %slug, error = %e, "its badge waits for the worker");
    }
    Ok(Some(slug))
}
