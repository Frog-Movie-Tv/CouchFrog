//! The badge every event gives (`crate::events`).
//!
//! Opening Night is a moment: the event's own title (or an episode of its
//! season) watched after zero, while a film is in cinemas or in a season's
//! first days (`events::badge_until`), through `eligible`, on a day that
//! is over, so marking it in bulk later earns nothing. An event switched off
//! gives nothing; what was given stays, also once the event is taken away.
//! An event an administrator removed still counts the watches from before
//! that moment: an award is worked out again from scratch for its first
//! day, and one whose event no longer answered was taken back.

use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use sqlx::SqlitePool;
use std::collections::{HashMap, HashSet};

use super::facts::Facts;
use super::rules::{Earned, Evidence};
use crate::error::AppResult;
use crate::events::{self, records, view};

/// What an account's badges depend on in events: which have reached zero
/// and which can no longer be earned, so a pinned moment that is not a
/// midnight still starts a run.
pub async fn mark(pool: &SqlitePool, tz: Tz, now: DateTime<Utc>) -> AppResult<String> {
    let mut out = String::new();
    for k in view::earning(pool).await? {
        let z = k.zero_for(tz);
        out.push_str(&format!(
            "{}:{}:{}:{};",
            k.row.slug,
            now >= z,
            now >= k.badge_until(tz),
            k.row.removed
        ));
    }
    Ok(out)
}

/// What one account has earned from events. Events count nothing in steps,
/// so the second half, progress, is always empty.
pub async fn earned(
    pool: &SqlitePool,
    user_id: i64,
    f: &Facts,
    eligible: &HashSet<i64>,
) -> AppResult<(Vec<Earned>, HashMap<String, (f64, f64)>)> {
    let mut out = Vec::new();
    for k in view::earning(pool).await? {
        let Some(counts_until) = k.row.counts_until() else {
            continue;
        };
        let z = k.zero_for(f.tz);
        let own = records::watches_of_target(pool, user_id, k.title_id, k.row.season).await?;
        let first = f
            .watches
            .iter()
            .filter(|w| own.contains(&w.id) && eligible.contains(&w.id))
            .filter(|w| events::on_opening(w.watched_at, z, k.badge_until(f.tz)))
            .filter(|w| w.watched_at < counts_until)
            .filter(|w| f.day(w.watched_at) < f.today())
            .min_by_key(|w| (w.watched_at, w.id));
        if let Some(w) = first {
            out.push(Earned {
                key: events::badge_key(&k.row.slug),
                on: f.day(w.watched_at),
                evidence: Evidence {
                    title: Some(k.title_id),
                    watches: vec![w.id],
                },
            });
        }
    }
    Ok((out, HashMap::new()))
}
