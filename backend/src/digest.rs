//! The weekly digest: one notification on Monday morning in the account's
//! zone, saying what it watched and read over the week before: episodes,
//! films, chapters, the time it took and the title watched most.
//!
//! Written once per account per week (`ref_key` `digest:{user}:{monday}`),
//! and not at all for a week with nothing in it. Only dated watches count,
//! like the diary. It is about the account alone: other people's watching
//! is Activity's, and what airs is the Calendar's.

use std::collections::HashSet;
use std::sync::Mutex;

use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Timelike, Utc, Weekday};
use chrono_tz::Tz;
use serde_json::json;
use sqlx::SqlitePool;

use crate::catalog::PAGES_EACH;
use crate::clock::Stamp;
use crate::error::AppResult;
use crate::inbox;
use crate::state::AppState;

/// The hour on Monday, in the account's zone, the digest goes out.
pub const HOUR: u32 = 9;

/// Weeks already settled for an account since this process started, so a
/// Monday's every minute is one look, not a week's worth of counting.
static SETTLED: Mutex<Option<HashSet<(i64, NaiveDate)>>> = Mutex::new(None);

/// What one account watched and read over a week.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Week {
    pub episodes: i64,
    pub films: i64,
    pub chapters: i64,
    /// Pages read in books.
    pub pages: i64,
    /// Runtime of what was watched, where it is known.
    pub minutes: i64,
    /// The title watched most, by watches: its id, name and poster.
    pub top: Option<(i64, String, Option<String>)>,
}

impl Week {
    fn is_empty(&self) -> bool {
        self.episodes == 0 && self.films == 0 && self.chapters == 0 && self.pages == 0
    }
}

/// The Monday a digest is for, when one is due at `now` in `zone`: from
/// `HOUR` on Monday until the week turns over.
pub fn due_monday(now: DateTime<Utc>, zone: Tz) -> Option<NaiveDate> {
    let local = now.with_timezone(&zone);
    let monday = local.date_naive() - Duration::days(local.weekday().num_days_from_monday() as i64);
    (local.weekday() != Weekday::Mon || local.hour() >= HOUR).then_some(monday)
}

fn count(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// "6h 20m", "45m", "3h".
pub fn duration(minutes: i64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

/// The week's figures in one short line, or nothing for an empty week:
/// "9 episodes · 1 film · 6h 20m".
pub fn words(w: &Week) -> Option<String> {
    if w.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    if w.episodes > 0 {
        parts.push(count(w.episodes, "episode", "episodes"));
    }
    if w.films > 0 {
        parts.push(count(w.films, "film", "films"));
    }
    if w.chapters > 0 {
        parts.push(count(w.chapters, "chapter", "chapters"));
    }
    if w.pages > 0 {
        parts.push(count(w.pages, "page", "pages"));
    }
    if w.minutes > 0 {
        parts.push(duration(w.minutes));
    }
    Some(parts.join(" · "))
}

/// The moment a day in `zone` starts, as Frog stores moments.
fn start_of(day: NaiveDate, zone: Tz) -> String {
    let midnight = day.and_hms_opt(0, 0, 0).expect("midnight");
    zone.from_local_datetime(&midnight)
        .earliest()
        .map(|t| t.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.from_utc_datetime(&midnight))
        .stamp()
}

/// Everything the digest for the week before `monday` says.
pub async fn gather(
    pool: &SqlitePool,
    user_id: i64,
    monday: NaiveDate,
    zone: Tz,
) -> AppResult<Week> {
    let (from, to) = (
        start_of(monday - Duration::days(7), zone),
        start_of(monday, zone),
    );
    let (episodes, films, minutes): (i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(w.episode_id),
                COUNT(CASE WHEN w.episode_id IS NULL AND t.kind = 'movie' THEN 1 END),
                COALESCE(SUM(CASE WHEN w.episode_id IS NOT NULL THEN COALESCE(e.runtime, 0)
                                  WHEN t.kind = 'movie' THEN COALESCE(t.runtime, 0)
                                  ELSE 0 END), 0)
           FROM watch_event w
           JOIN title t ON t.id = w.title_id
           LEFT JOIN episode e ON e.id = w.episode_id
          WHERE w.user_id = ? AND w.undated = 0 AND w.watched_at >= ? AND w.watched_at < ?",
    )
    .bind(user_id)
    .bind(&from)
    .bind(&to)
    .fetch_one(pool)
    .await?;
    let (chapters, pages): (i64, i64) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT COALESCE(SUM(CASE WHEN t.kind <> 'book' THEN r.span ELSE 0 END), 0),
                    CAST(COALESCE(ROUND(SUM(CASE WHEN t.kind = 'book'
                                                 THEN r.span * {PAGES_EACH} END)), 0) AS INTEGER)
               FROM chapter_read r JOIN title t ON t.id = r.title_id
              WHERE r.user_id = ? AND r.read_at >= ? AND r.read_at < ?"
    )))
    .bind(user_id)
    .bind(&from)
    .bind(&to)
    .fetch_one(pool)
    .await?;
    let top: Option<(i64, String, Option<String>)> = sqlx::query_as(
        "SELECT t.id, t.name, t.poster_path
           FROM watch_event w JOIN title t ON t.id = w.title_id
          WHERE w.user_id = ? AND w.undated = 0 AND w.watched_at >= ? AND w.watched_at < ?
          GROUP BY t.id
          ORDER BY COUNT(*) DESC, MAX(w.watched_at) DESC, t.name
          LIMIT 1",
    )
    .bind(user_id)
    .bind(&from)
    .bind(&to)
    .fetch_optional(pool)
    .await?;
    Ok(Week {
        episodes,
        films,
        chapters,
        pages,
        minutes,
        top,
    })
}

fn settled(user_id: i64, monday: NaiveDate) -> bool {
    let guard = SETTLED.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .as_ref()
        .is_some_and(|set| set.contains(&(user_id, monday)))
}

fn settle(user_id: i64, monday: NaiveDate) {
    let mut guard = SETTLED.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .get_or_insert_with(HashSet::new)
        .insert((user_id, monday));
}

/// Write this week's digest for every account it is due for.
pub async fn run(state: &AppState, now: DateTime<Utc>) -> AppResult<()> {
    let accounts: Vec<(i64,)> = sqlx::query_as("SELECT id FROM app_user WHERE disabled = 0")
        .fetch_all(&state.pool)
        .await?;
    for (user_id,) in accounts {
        let zone = crate::announce::time_zone(&state.pool, user_id).await;
        let Some(monday) = due_monday(now, zone) else {
            continue;
        };
        if settled(user_id, monday) {
            continue;
        }
        let key = format!("digest:{user_id}:{monday}");
        let (written,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM notification WHERE user_id = ? AND ref_key = ?")
                .bind(user_id)
                .bind(&key)
                .fetch_one(&state.pool)
                .await?;
        // A week that started before this account did says nothing.
        let (joined,): (Option<String>,) =
            sqlx::query_as("SELECT MIN(created_at) FROM app_user WHERE id = ?")
                .bind(user_id)
                .fetch_one(&state.pool)
                .await?;
        let new = joined.is_some_and(|j| j > start_of(monday - Duration::days(7), zone));
        if written > 0 || new {
            settle(user_id, monday);
            continue;
        }
        let week = gather(&state.pool, user_id, monday, zone).await?;
        if let Some(body) = words(&week) {
            let top = week
                .top
                .as_ref()
                .map(|(id, name, poster)| json!({ "id": id, "name": name, "poster_path": poster }));
            let event = inbox::Event {
                kind: inbox::DIGEST,
                payload: json!({
                    "body": body,
                    "episodes": week.episodes,
                    "films": week.films,
                    "chapters": week.chapters,
                    "pages": week.pages,
                    "minutes": week.minutes,
                    "top": top,
                }),
                ref_key: Some(key),
                ..Default::default()
            };
            let said = match &week.top {
                Some((_, name, _)) => format!("{body}\nMost watched: {name}"),
                None => body,
            };
            let push = json!({
                "title": "Your week",
                "body": said,
                "url": "/notifications",
                "tag": "frog-digest",
            });
            inbox::tell(state, user_id, &event, Some(push)).await?;
        }
        settle(user_id, monday);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }

    #[test]
    fn it_is_due_from_nine_on_monday_in_the_account_s_zone() {
        let brussels: Tz = "Europe/Brussels".parse().unwrap();
        let monday = NaiveDate::from_ymd_opt(2026, 11, 16).unwrap();
        // 08:30 in Brussels: not yet.
        assert_eq!(due_monday(at("2026-11-16T07:30:00Z"), brussels), None);
        // 09:00 in Brussels.
        assert_eq!(
            due_monday(at("2026-11-16T08:00:00Z"), brussels),
            Some(monday)
        );
        // Still owed on Wednesday, if the server was down on Monday.
        assert_eq!(
            due_monday(at("2026-11-18T12:00:00Z"), brussels),
            Some(monday)
        );
        // Sunday night in Brussels is still last week's.
        assert_eq!(
            due_monday(at("2026-11-15T22:30:00Z"), brussels),
            Some(NaiveDate::from_ymd_opt(2026, 11, 9).unwrap())
        );
    }

    #[test]
    fn a_week_is_its_figures_in_one_short_line() {
        let w = Week {
            episodes: 9,
            films: 1,
            chapters: 0,
            pages: 0,
            minutes: 380,
            top: None,
        };
        assert_eq!(words(&w).unwrap(), "9 episodes · 1 film · 6h 20m");
        let read = Week {
            chapters: 1,
            ..Default::default()
        };
        assert_eq!(words(&read).unwrap(), "1 chapter");
        assert_eq!(words(&Week::default()), None);
        assert_eq!(duration(45), "45m");
        assert_eq!(duration(120), "2h");
    }
}
