//! Every statement on `event`, `event_hidden` and `event_seen`, and the
//! account's switch that hides every event (`app_setting` `events_hidden`). `event` is
//! shared, like a title; hiding and the confetti played are each account's
//! own and always name it. `event_title`, the watch-first list events once
//! had, is read by nothing and goes in a later release.

use crate::clock::Stamp;
use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{FromRow, SqlitePool};
use std::collections::HashSet;

use crate::awards::eligible::parse;
use crate::error::AppResult;

#[derive(Debug, Clone, FromRow)]
pub struct EventRow {
    pub id: i64,
    pub slug: String,
    pub title_id: Option<i64>,
    pub release_day: Option<String>,
    pub released_checked_at: Option<String>,
    pub state: String,
    pub pinned_at: Option<String>,
    /// What it is called in a sentence ("Doomsday"), else the title's name.
    pub name: Option<String>,
    /// A show's season, when the event is a season premiere.
    pub season: Option<i64>,
    /// cinemas, streaming or season.
    pub opens: Option<String>,
    /// A colour of its own, else the backdrop's.
    pub accent: Option<String>,
    /// "movie/1003596": TMDB's title, for an event set up before its title
    /// was Frog's. The worker makes it Frog's and fills `title_id`.
    pub tmdb_ref: Option<String>,
}

impl EventRow {
    pub fn on(&self) -> bool {
        self.state == "on"
    }
    pub fn pinned(&self) -> Option<DateTime<Utc>> {
        self.pinned_at.as_deref().and_then(parse)
    }
    pub fn day(&self) -> Option<NaiveDate> {
        self.release_day
            .as_deref()
            .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
    }
    pub fn opens(&self) -> &str {
        self.opens.as_deref().unwrap_or("cinemas")
    }
}

const EVENT_COLUMNS: &str = "id, slug, title_id, release_day, released_checked_at, state,
    pinned_at, name, season, opens, accent, tmdb_ref";

pub async fn all(pool: &SqlitePool) -> AppResult<Vec<EventRow>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {EVENT_COLUMNS} FROM event ORDER BY id"
    )))
    .fetch_all(pool)
    .await?)
}

pub async fn by_slug(pool: &SqlitePool, slug: &str) -> AppResult<Option<EventRow>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {EVENT_COLUMNS} FROM event WHERE slug = ?"
    )))
    .bind(slug)
    .fetch_optional(pool)
    .await?)
}

/// The event already made for a title (and season), if there is one.
pub async fn for_title(
    pool: &SqlitePool,
    title_id: i64,
    season: Option<i64>,
) -> AppResult<Option<EventRow>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {EVENT_COLUMNS} FROM event WHERE title_id = ? AND season IS ?"
    )))
    .bind(title_id)
    .bind(season)
    .fetch_optional(pool)
    .await?)
}

pub async fn slug_taken(pool: &SqlitePool, slug: &str) -> AppResult<bool> {
    let (taken,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM event WHERE slug = ?)")
        .bind(slug)
        .fetch_one(pool)
        .await?;
    Ok(taken)
}

/// What an administrator's Make event writes.
pub struct NewEvent<'a> {
    pub slug: &'a str,
    pub title_id: i64,
    pub name: &'a str,
    pub season: Option<i64>,
    pub opens: &'a str,
    pub day: NaiveDate,
}

pub async fn create(pool: &SqlitePool, e: &NewEvent<'_>) -> AppResult<i64> {
    let now = Utc::now().stamp();
    let (id,): (i64,) = sqlx::query_as(
        "INSERT INTO event (slug, title_id, release_day, released_checked_at, name, season,
                            opens, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?4, ?4) RETURNING id",
    )
    .bind(e.slug)
    .bind(e.title_id)
    .bind(e.day.format("%Y-%m-%d").to_string())
    .bind(&now)
    .bind(e.name)
    .bind(e.season)
    .bind(e.opens)
    .fetch_one(pool)
    .await?;
    Ok(id)
}

/// Gone for good: who hid it and who saw its confetti go with it. Its
/// badge stays, with whoever holds it.
pub async fn remove(pool: &SqlitePool, id: i64) -> AppResult<()> {
    sqlx::query("DELETE FROM event WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn set_title(pool: &SqlitePool, id: i64, title_id: i64) -> AppResult<()> {
    sqlx::query("UPDATE event SET title_id = ?, updated_at = ? WHERE id = ?")
        .bind(title_id)
        .bind(Utc::now().stamp())
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// The day it opens, as last checked. None keeps the day it had, and only
/// marks it checked.
pub async fn set_release_day(pool: &SqlitePool, id: i64, day: Option<NaiveDate>) -> AppResult<()> {
    let now = Utc::now().stamp();
    sqlx::query(
        "UPDATE event SET release_day = COALESCE(?, release_day), released_checked_at = ?,
                          updated_at = ?
          WHERE id = ?",
    )
    .bind(day.map(|d| d.format("%Y-%m-%d").to_string()))
    .bind(&now)
    .bind(&now)
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn set_state(pool: &SqlitePool, id: i64, on: bool) -> AppResult<()> {
    sqlx::query("UPDATE event SET state = ?, updated_at = ? WHERE id = ?")
        .bind(if on { "on" } else { "off" })
        .bind(Utc::now().stamp())
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn set_pinned(pool: &SqlitePool, id: i64, at: Option<DateTime<Utc>>) -> AppResult<()> {
    sqlx::query("UPDATE event SET pinned_at = ?, updated_at = ? WHERE id = ?")
        .bind(at.map(|a| a.stamp()))
        .bind(Utc::now().stamp())
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// `app_setting` key: every event off Home and quiet, this one's and those
/// to come.
const ALL_HIDDEN: &str = "events_hidden";

pub async fn all_hidden(pool: &SqlitePool, user_id: i64) -> AppResult<bool> {
    let (hidden,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM app_setting
                         WHERE user_id = ? AND key = ? AND value = 'true')",
    )
    .bind(user_id)
    .bind(ALL_HIDDEN)
    .fetch_one(pool)
    .await?;
    Ok(hidden)
}

pub async fn set_all_hidden(pool: &SqlitePool, user_id: i64, hidden: bool) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO app_setting (user_id, key, value, updated_at) VALUES (?, ?, ?, ?)
         ON CONFLICT (user_id, key) DO UPDATE SET
            value = excluded.value, updated_at = excluded.updated_at",
    )
    .bind(user_id)
    .bind(ALL_HIDDEN)
    .bind(if hidden { "true" } else { "false" })
    .bind(Utc::now().stamp())
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn hidden_ids(pool: &SqlitePool, user_id: i64) -> AppResult<HashSet<i64>> {
    let rows: Vec<(i64,)> = sqlx::query_as("SELECT event_id FROM event_hidden WHERE user_id = ?")
        .bind(user_id)
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

pub async fn set_hidden(
    pool: &SqlitePool,
    user_id: i64,
    event_id: i64,
    hidden: bool,
) -> AppResult<()> {
    if hidden {
        sqlx::query("INSERT OR IGNORE INTO event_hidden (user_id, event_id, at) VALUES (?, ?, ?)")
            .bind(user_id)
            .bind(event_id)
            .bind(Utc::now().stamp())
            .execute(pool)
            .await?;
    } else {
        sqlx::query("DELETE FROM event_hidden WHERE user_id = ? AND event_id = ?")
            .bind(user_id)
            .bind(event_id)
            .execute(pool)
            .await?;
    }
    Ok(())
}

pub async fn seen_ids(pool: &SqlitePool, user_id: i64) -> AppResult<HashSet<i64>> {
    let rows: Vec<(i64,)> = sqlx::query_as("SELECT event_id FROM event_seen WHERE user_id = ?")
        .bind(user_id)
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

/// The confetti played for this account. Says whether this was the first
/// time, so a second device stays still.
pub async fn mark_seen(pool: &SqlitePool, user_id: i64, event_id: i64) -> AppResult<bool> {
    let done =
        sqlx::query("INSERT OR IGNORE INTO event_seen (user_id, event_id, at) VALUES (?, ?, ?)")
            .bind(user_id)
            .bind(event_id)
            .bind(Utc::now().stamp())
            .execute(pool)
            .await?
            .rows_affected();
    Ok(done > 0)
}

/// Watches of the event's own title, or of an episode of its season.
pub async fn watches_of_target(
    pool: &SqlitePool,
    user_id: i64,
    title_id: i64,
    season: Option<i64>,
) -> AppResult<Vec<i64>> {
    let rows: Vec<(i64,)> = sqlx::query_as(
        "SELECT w.id FROM watch_event w
           LEFT JOIN episode e ON e.id = w.episode_id
          WHERE w.user_id = ? AND w.title_id = ?
            AND (?3 IS NULL OR e.season_number = ?3)
          ORDER BY w.watched_at, w.id",
    )
    .bind(user_id)
    .bind(title_id)
    .bind(season)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}
