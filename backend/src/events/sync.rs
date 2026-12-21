//! The worker's minute for events: new ones made from TMDB's lists
//! (`auto`), each title made Frog's, the day it opens checked against
//! TMDB, its badge drawn, people told as zero comes, and an event taken
//! away once it is over, with its badge when nobody earned it.

use chrono::{DateTime, Duration, Utc};
use serde_json::json;

use super::records::{self, EventRow};
use super::view;
use super::{milestone, Milestone, Phase};
use crate::catalog::{self, ExternalId};
use crate::error::AppResult;
use crate::state::AppState;

/// How often TMDB is asked again for the day a title opens.
const RELEASE_HOURS: i64 = 6;
/// An event over is kept this long before it goes: a badge earned on its
/// last day is given only once that day is over, and an award whose event
/// is gone within its first day would be taken back.
const KEEP_AFTER_DAYS: i64 = 2;

/// The title of an event set up by TMDB's id alone, made Frog's.
async fn title_of(state: &AppState, row: &EventRow) -> Option<i64> {
    if let Some(id) = row.title_id {
        return Some(id);
    }
    let (provider, key) = ("tmdb", row.tmdb_ref.as_deref()?);
    let id = ExternalId::parse(provider, key)?;
    let found = match catalog::find(&state.pool, &id).await {
        Ok(Some(found)) => Some(found),
        _ if state.tmdb.is_configured() => catalog::ensure(state, &id).await.ok().map(|t| t.0),
        _ => None,
    };
    if let Some(title_id) = found {
        if let Err(e) = records::set_title(&state.pool, row.id, title_id).await {
            tracing::warn!(event = %row.slug, error = %e, "could not keep its title");
        }
    }
    found
}

/// The worker's minute.
pub async fn tick(state: &AppState) -> AppResult<()> {
    if let Err(e) = super::auto::refresh_if_due(state).await {
        tracing::warn!(error = %e, "TMDB's lists for events could not be read");
    }
    let now = Utc::now();
    for row in records::all(&state.pool).await? {
        if row.day().is_some_and(|d| {
            let kept = now - Duration::days(KEEP_AFTER_DAYS);
            super::over(d, row.pinned(), row.in_cinemas(), kept)
        }) {
            records::remove(&state.pool, row.id).await?;
            let badge_gone = records::drop_unheld_badge(&state.pool, &row.slug).await?;
            tracing::info!(event = %row.slug, badge_gone, "an event ended and was taken away");
            continue;
        }
        let Some(title_id) = title_of(state, &row).await else {
            continue;
        };
        let checked = row
            .released_checked_at
            .as_deref()
            .and_then(crate::awards::eligible::parse);
        if row.release_day.is_none()
            || checked.is_none_or(|c| now - c >= Duration::hours(RELEASE_HOURS))
        {
            let day = match super::make::opening(state, title_id, row.season).await {
                Ok(o) => o.day,
                Err(e) => {
                    tracing::debug!(event = %row.slug, error = %e, "its day could not be checked");
                    None
                }
            };
            if day.is_some() && row.day() != day {
                tracing::info!(event = %row.slug, ?day, "an event opens on a new day");
            }
            records::set_release_day(&state.pool, row.id, day).await?;
        }
        // One taken away still follows its day: with the old day it was
        // over a week later, deleted, and made again while TMDB still
        // listed the film for its new day. It gets no badge drawn.
        if row.removed {
            continue;
        }
        if let Err(e) = super::badge::ensure(state, &row, title_id).await {
            tracing::warn!(event = %row.slug, error = %e, "its badge could not be made");
        }
    }
    tell(state, now).await
}

/// What each account is told: a week to go, the day before, and zero.
pub async fn tell(state: &AppState, now: DateTime<Utc>) -> AppResult<()> {
    let pool = &state.pool;
    let events = view::known(pool, false).await?;
    if events.is_empty() {
        return Ok(());
    }
    let accounts: Vec<(i64,)> = sqlx::query_as("SELECT id FROM app_user WHERE disabled = 0")
        .fetch_all(pool)
        .await?;
    for (user_id,) in accounts {
        let tz = crate::announce::time_zone(pool, user_id).await;
        if records::all_hidden(pool, user_id).await? {
            continue;
        }
        let hidden = records::hidden_ids(pool, user_id).await?;
        for k in &events {
            if hidden.contains(&k.row.id) {
                continue;
            }
            let z = k.zero_for(tz);
            let Some(m) = milestone(now, z) else {
                continue;
            };
            if m != Milestone::Out && k.phase_for(tz, now) != Phase::Live {
                continue;
            }
            let title = catalog::get_title(pool, k.title_id).await?;
            let name = k.name(&title);
            let text = match m {
                Milestone::Week => format!("A week to {name}"),
                Milestone::Tomorrow => format!("{name} is tomorrow"),
                Milestone::Out => format!("{name} is out"),
            };
            let body = match (m, k.row.opens()) {
                (Milestone::Out, "streaming") => "Streaming from today",
                (Milestone::Out, "season") => "The new season starts today",
                (Milestone::Out, _) => "In cinemas from today",
                _ => "Open the countdown",
            };
            let event = crate::inbox::Event {
                kind: crate::inbox::EVENT,
                title_id: Some(k.title_id),
                actor_id: None,
                payload: json!({
                    "slug": k.row.slug,
                    "text": text,
                    "body": body,
                    "milestone": m.key(),
                }),
                ref_key: Some(format!("event:{}:{}:{user_id}", k.row.slug, m.key())),
            };
            let push = json!({
                "title": text,
                "body": body,
                "url": format!("/events/{}", k.row.slug),
                "tag": format!("frog-event-{}", k.row.slug),
                "image": crate::inbox::picture(title.backdrop_path.as_deref(), title.poster_path.as_deref()),
            });
            crate::inbox::tell(state, user_id, &event, Some(push)).await?;
        }
    }
    Ok(())
}
