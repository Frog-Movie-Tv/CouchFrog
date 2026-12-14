//! Keeping watch orders: one row per franchise, one per title in it.

use chrono::{DateTime, Duration, Utc};
use sqlx::SqlitePool;

use super::decide::{entry_refs, Outcome, Override, RelatedWork};
use super::Franchise;
use crate::clock::Stamp;
use crate::error::AppResult;

/// An order is worked out again after a week; a title with none after a
/// month.
pub const FRESH_DAYS: i64 = 7;
pub const NONE_FRESH_DAYS: i64 = 30;

/// What is kept for a title.
#[derive(Debug, Clone)]
pub struct Kept {
    pub franchise: Option<Franchise>,
    /// Its Related links; `None` until worked out from this title.
    pub related: Option<Vec<RelatedWork>>,
    /// When the order, or for a title with none the title, was worked out.
    pub at: Option<DateTime<Utc>>,
}

impl Kept {
    pub fn is_stale(&self, now: DateTime<Utc>) -> bool {
        let days = if self.franchise.is_some() {
            FRESH_DAYS
        } else {
            NONE_FRESH_DAYS
        };
        self.at.is_none_or(|at| now - at > Duration::days(days))
    }
}

type MemberRow = (Option<i64>, Option<String>, String);

/// What is kept for any of a title's refs, an order first.
pub async fn find(pool: &SqlitePool, refs: &[String]) -> AppResult<Option<Kept>> {
    let mut best: Option<Kept> = None;
    for r in refs {
        let row: Option<MemberRow> = sqlx::query_as(
            "SELECT order_id, related, checked_at FROM watch_order_member WHERE title_ref = ?",
        )
        .bind(r)
        .fetch_optional(pool)
        .await?;
        let Some((order_id, related, checked_at)) = row else {
            continue;
        };
        let related = related.and_then(|j| serde_json::from_str(&j).ok());
        let mut kept = Kept {
            franchise: None,
            related,
            at: crate::clock::parse(&checked_at),
        };
        if let Some(id) = order_id {
            let order: Option<(String, String)> =
                sqlx::query_as("SELECT body, updated_at FROM watch_order WHERE id = ?")
                    .bind(id)
                    .fetch_optional(pool)
                    .await?;
            if let Some((body, updated_at)) = order {
                kept.franchise = serde_json::from_str(&body).ok();
                kept.at = crate::clock::parse(&updated_at);
            }
        }
        match &mut best {
            None => best = Some(kept),
            Some(b) => {
                if b.franchise.is_none() && kept.franchise.is_some() {
                    b.franchise = kept.franchise;
                    b.at = kept.at;
                }
                if b.related.is_none() {
                    b.related = kept.related;
                }
            }
        }
        if best
            .as_ref()
            .is_some_and(|b| b.franchise.is_some() && b.related.is_some())
        {
            break;
        }
    }
    Ok(best)
}

/// What an order is known by: its universe, its first AniList anime, or its
/// first title on TMDB.
fn slug_of(f: &Franchise, universe_key: Option<&str>) -> String {
    if let Some(k) = universe_key {
        return format!("universe:{k}");
    }
    let mut mains: Vec<&super::Entry> = f.entries.iter().filter(|e| e.role.is_main()).collect();
    if mains.is_empty() {
        mains = f.entries.iter().collect();
    }
    mains.sort_by_key(|e| e.release);
    match mains.first() {
        Some(e) if e.anilist_id.is_some() => format!("anilist:{}", e.anilist_id.unwrap_or(0)),
        Some(e) => e.tmdb_key().unwrap_or_else(|| f.name.clone()),
        None => f.name.clone(),
    }
}

/// Keep what was worked out from a title: its order for every title in it,
/// and the title's own Related links.
pub async fn store(
    pool: &SqlitePool,
    seed_title: i64,
    seed_refs: &[String],
    outcome: &Outcome,
    universe_key: Option<&str>,
    now: DateTime<Utc>,
) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    let order_id = match &outcome.franchise {
        Some(f) => {
            let slug = slug_of(f, universe_key);
            let before: Option<(String,)> =
                sqlx::query_as("SELECT body FROM watch_order WHERE slug = ?")
                    .bind(&slug)
                    .fetch_optional(&mut *tx)
                    .await?;
            // What the providers added since: someone may want to look.
            if let Some(before) = before.and_then(|(b,)| serde_json::from_str::<Franchise>(&b).ok())
            {
                let new: Vec<&str> = f
                    .entries
                    .iter()
                    .filter(|e| {
                        !before
                            .entries
                            .iter()
                            .any(|b| entry_refs(b) == entry_refs(e))
                    })
                    .map(|e| e.name.as_str())
                    .collect();
                if !new.is_empty() {
                    tracing::info!(%slug, added = ?new, "watch order grew");
                }
            }
            let (id,): (i64,) = sqlx::query_as(
                "INSERT INTO watch_order (slug, name, body, seed_title, updated_at)
                 VALUES (?, ?, ?, ?, ?)
                 ON CONFLICT (slug) DO UPDATE SET name = excluded.name, body = excluded.body,
                    seed_title = excluded.seed_title, updated_at = excluded.updated_at
                 RETURNING id",
            )
            .bind(&slug)
            .bind(&f.name)
            .bind(serde_json::to_string(f)?)
            .bind(seed_title)
            .bind(now.stamp())
            .fetch_one(&mut *tx)
            .await?;
            // Titles that have left it are titles with no order now, until
            // they are looked at again.
            sqlx::query("UPDATE watch_order_member SET order_id = NULL WHERE order_id = ?")
                .bind(id)
                .execute(&mut *tx)
                .await?;
            for e in &f.entries {
                for r in entry_refs(e) {
                    sqlx::query(
                        "INSERT INTO watch_order_member (title_ref, order_id, checked_at)
                         VALUES (?, ?, ?)
                         ON CONFLICT (title_ref) DO UPDATE SET order_id = excluded.order_id,
                            checked_at = excluded.checked_at",
                    )
                    .bind(&r)
                    .bind(id)
                    .bind(now.stamp())
                    .execute(&mut *tx)
                    .await?;
                }
            }
            Some(id)
        }
        None => None,
    };
    // A title an override left out of its order has none.
    let seed_in = outcome.franchise.as_ref().is_some_and(|f| {
        f.entries
            .iter()
            .any(|e| entry_refs(e).iter().any(|r| seed_refs.contains(r)))
    });
    let order_id = order_id.filter(|_| seed_in);
    let related = serde_json::to_string(&outcome.related)?;
    for r in seed_refs {
        sqlx::query(
            "INSERT INTO watch_order_member (title_ref, order_id, related, checked_at)
             VALUES (?, ?, ?, ?)
             ON CONFLICT (title_ref) DO UPDATE SET order_id = excluded.order_id,
                related = excluded.related, checked_at = excluded.checked_at",
        )
        .bind(r)
        .bind(order_id)
        .bind(&related)
        .bind(now.stamp())
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// The title an order was worked out from, for a title that is in one: a
/// member is worked out again from there, so one franchise is always seen
/// from the same side (Dune: Prophecy alone finds nothing of Dune).
pub async fn seed_of(pool: &SqlitePool, refs: &[String]) -> AppResult<Option<i64>> {
    for r in refs {
        let row: Option<(Option<i64>,)> = sqlx::query_as(
            "SELECT o.seed_title FROM watch_order_member m
               JOIN watch_order o ON o.id = m.order_id
              WHERE m.title_ref = ?",
        )
        .bind(r)
        .fetch_optional(pool)
        .await?;
        if let Some((Some(seed),)) = row {
            return Ok(Some(seed));
        }
    }
    Ok(None)
}

/// Ask the worker to work a title out.
pub async fn queue(pool: &SqlitePool, title_id: i64, now: DateTime<Utc>) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO watch_order_due (title_id, asked_at) VALUES (?, ?) ON CONFLICT DO NOTHING",
    )
    .bind(title_id)
    .bind(now.stamp())
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn is_queued(pool: &SqlitePool, title_id: i64) -> AppResult<bool> {
    let row: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM watch_order_due WHERE title_id = ?")
        .bind(title_id)
        .fetch_optional(pool)
        .await?;
    Ok(row.is_some())
}

/// The titles asked about longest ago.
pub async fn due(pool: &SqlitePool, most: i64) -> AppResult<Vec<i64>> {
    let rows: Vec<(i64,)> =
        sqlx::query_as("SELECT title_id FROM watch_order_due ORDER BY asked_at LIMIT ?")
            .bind(most)
            .fetch_all(pool)
            .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

pub async fn done(pool: &SqlitePool, title_id: i64) -> AppResult<()> {
    sqlx::query("DELETE FROM watch_order_due WHERE title_id = ?")
        .bind(title_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Orders past their week, by the title each was worked out from.
pub async fn stale(pool: &SqlitePool, now: DateTime<Utc>, most: i64) -> AppResult<Vec<i64>> {
    let rows: Vec<(i64,)> = sqlx::query_as(
        "SELECT seed_title FROM watch_order
          WHERE seed_title IS NOT NULL AND updated_at < ?
          ORDER BY updated_at LIMIT ?",
    )
    .bind((now - Duration::days(FRESH_DAYS)).stamp())
    .bind(most)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

/// A title whose order could not be worked out again: the order it led to
/// keeps what it had and is tried again in a day, not on every run.
pub async fn postpone(pool: &SqlitePool, seed_title: i64, now: DateTime<Utc>) -> AppResult<()> {
    sqlx::query("UPDATE watch_order SET updated_at = ? WHERE seed_title = ?")
        .bind((now - Duration::days(FRESH_DAYS - 1)).stamp())
        .bind(seed_title)
        .execute(pool)
        .await?;
    Ok(())
}

/// Every fix by hand that names any of `refs`.
/// title_ref, action, place, note, scope.
type OverrideRow = (String, String, Option<i64>, Option<String>, Option<String>);

pub async fn overrides(pool: &SqlitePool, refs: &[String]) -> AppResult<Vec<Override>> {
    let mut out = Vec::new();
    for r in refs {
        let rows: Vec<OverrideRow> = sqlx::query_as(
            "SELECT title_ref, action, place, note, scope FROM watch_order_override
              WHERE title_ref = ? ORDER BY id",
        )
        .bind(r)
        .fetch_all(pool)
        .await?;
        out.extend(
            rows.into_iter()
                .map(|(title_ref, action, place, note, scope)| Override {
                    title_ref,
                    action,
                    place,
                    note,
                    scope,
                }),
        );
    }
    Ok(out)
}
