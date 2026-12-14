//! A private calendar feed: what an account follows, as iCalendar, for
//! Outlook, Google Calendar or Apple's to subscribe to.
//!
//! The address carries a code that only its owner has; the table keeps its
//! hash (`auth::hash_code`), as with reset and confirmation links, so a copy
//! of the database opens no one's calendar. One feed per account: a new link
//! replaces the old one, which stops working at once.
//!
//! What is in it is the Calendar's own reading (`timeline::calendar`): every
//! episode of a show followed by `release::FOLLOWED` and films on the
//! watchlist, from two weeks back to three months ahead. `render` is pure.

use chrono::{Duration, NaiveDate, Utc};
use sqlx::SqlitePool;

use crate::error::AppResult;
use crate::timeline::CalendarEntry;

/// How far back and ahead the feed reaches, in days.
pub const BACK_DAYS: i64 = 14;
pub const AHEAD_DAYS: i64 = 90;

/// How long an episode with a time is drawn for, when nothing says.
const EPISODE_MINUTES: i64 = 30;

/// A new link for the account, replacing any it had. Answers the code, which
/// is shown once and kept nowhere but in the address.
pub async fn renew(pool: &SqlitePool, user_id: i64) -> AppResult<String> {
    let code = crate::auth::new_code();
    sqlx::query(
        "INSERT INTO calendar_feed (user_id, code_hash, created_at) VALUES (?, ?, ?)
         ON CONFLICT (user_id) DO UPDATE SET code_hash = excluded.code_hash,
             created_at = excluded.created_at, last_read_at = NULL",
    )
    .bind(user_id)
    .bind(crate::auth::hash_code(&code))
    .bind(crate::clock::now())
    .execute(pool)
    .await?;
    Ok(code)
}

/// (made at, last read at), when the account has a feed.
pub async fn status(
    pool: &SqlitePool,
    user_id: i64,
) -> AppResult<Option<(String, Option<String>)>> {
    Ok(
        sqlx::query_as("SELECT created_at, last_read_at FROM calendar_feed WHERE user_id = ?")
            .bind(user_id)
            .fetch_optional(pool)
            .await?,
    )
}

pub async fn remove(pool: &SqlitePool, user_id: i64) -> AppResult<()> {
    sqlx::query("DELETE FROM calendar_feed WHERE user_id = ?")
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Whose feed a code opens, noting that it was read.
pub async fn owner(pool: &SqlitePool, code: &str) -> AppResult<Option<i64>> {
    let found: Option<(i64,)> =
        sqlx::query_as("SELECT user_id FROM calendar_feed WHERE code_hash = ?")
            .bind(crate::auth::hash_code(code))
            .fetch_optional(pool)
            .await?;
    if let Some((user_id,)) = found {
        sqlx::query("UPDATE calendar_feed SET last_read_at = ? WHERE user_id = ?")
            .bind(crate::clock::now())
            .bind(user_id)
            .execute(pool)
            .await?;
    }
    Ok(found.map(|(id,)| id))
}

/// The account's feed, read now.
pub async fn read(pool: &SqlitePool, user_id: i64, app: &str) -> AppResult<String> {
    let today = Utc::now().date_naive();
    let from = (today - Duration::days(BACK_DAYS)).to_string();
    let to = (today + Duration::days(AHEAD_DAYS)).to_string();
    let entries = crate::timeline::calendar(pool, user_id, &from, &to).await?;
    Ok(render(&entries, app, &crate::clock::now()))
}

/// The entries as one iCalendar document. `app` is the site's address, for
/// each event's link and its id; `now` is when it was made, as Frog stores
/// moments.
pub fn render(entries: &[CalendarEntry], app: &str, now: &str) -> String {
    let name = crate::brand::NAME;
    let host = app
        .trim_end_matches('/')
        .rsplit("//")
        .next()
        .unwrap_or("localhost");
    let stamp = compact(now);
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".to_string(),
        format!("PRODID:-//{name}//Calendar//EN"),
        "CALSCALE:GREGORIAN".to_string(),
        "METHOD:PUBLISH".to_string(),
        format!("X-WR-CALNAME:{}", escape(name)),
        "REFRESH-INTERVAL;VALUE=DURATION:PT6H".to_string(),
        "X-PUBLISHED-TTL:PT6H".to_string(),
    ];
    for e in entries {
        let Ok(day) = NaiveDate::parse_from_str(&e.date, "%Y-%m-%d") else {
            continue;
        };
        let code = match (e.season_number, e.episode_number) {
            (Some(s), Some(ep)) => Some(format!("S{s:02}E{ep:02}")),
            _ => None,
        };
        let summary = match (&code, &e.episode_name) {
            (Some(c), Some(n)) if !n.trim().is_empty() => format!("{} {c} · {n}", e.title),
            (Some(c), _) => format!("{} {c}", e.title),
            _ => e.title.clone(),
        };
        let uid = match (e.season_number, e.episode_number) {
            (Some(s), Some(ep)) => format!("{}-{}-s{s}e{ep}@{host}", e.kind, e.id),
            _ => format!("{}-{}@{host}", e.kind, e.id),
        };
        lines.push("BEGIN:VEVENT".into());
        lines.push(format!("UID:{uid}"));
        lines.push(format!("DTSTAMP:{stamp}"));
        match e.air_at.as_deref() {
            Some(at) if at.len() >= 19 => {
                lines.push(format!("DTSTART:{}", compact(at)));
                lines.push(format!("DURATION:PT{EPISODE_MINUTES}M"));
            }
            _ => {
                lines.push(format!("DTSTART;VALUE=DATE:{}", day.format("%Y%m%d")));
                let next = day + Duration::days(1);
                lines.push(format!("DTEND;VALUE=DATE:{}", next.format("%Y%m%d")));
                lines.push("TRANSP:TRANSPARENT".into());
            }
        }
        lines.push(format!("SUMMARY:{}", escape(&summary)));
        lines.push(format!("URL:{}/t/{}", app.trim_end_matches('/'), e.id));
        lines.push("END:VEVENT".into());
    }
    lines.push("END:VCALENDAR".into());
    let mut out = String::new();
    for line in lines {
        fold(&line, &mut out);
    }
    out
}

/// 2026-12-10T20:00:00Z as iCalendar has it: 20261210T200000Z.
fn compact(moment: &str) -> String {
    moment.replace(['-', ':'], "")
}

/// Text as iCalendar wants it: backslashes, commas, semicolons and line
/// breaks escaped.
fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace("\r\n", "\\n")
        .replace('\n', "\\n")
}

/// One content line, folded at 75 octets without splitting a character, and
/// ended with CRLF.
fn fold(line: &str, out: &mut String) {
    let mut width = 0;
    for c in line.chars() {
        let len = c.len_utf8();
        if width + len > 75 {
            out.push_str("\r\n ");
            width = 1;
        }
        out.push(c);
        width += len;
    }
    out.push_str("\r\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(date: &str, air_at: Option<&str>, episode: Option<(i64, i64, &str)>) -> CalendarEntry {
        CalendarEntry {
            id: 12,
            kind: if episode.is_some() { "tv" } else { "movie" }.into(),
            title: "Severance, again".into(),
            poster_path: None,
            accent: None,
            date: date.into(),
            air_at: air_at.map(str::to_string),
            season_number: episode.map(|e| e.0),
            episode_number: episode.map(|e| e.1),
            episode_name: episode.map(|e| e.2.to_string()),
            episode_type: None,
            watched: false,
        }
    }

    #[test]
    fn an_episode_with_a_time_starts_then_and_a_day_alone_fills_the_day() {
        let doc = render(
            &[
                entry(
                    "2026-12-10",
                    Some("2026-12-10T02:00:00Z"),
                    Some((2, 3, "Who; Is")),
                ),
                entry("2026-12-24", None, None),
            ],
            "https://couch.test",
            "2026-12-09T08:00:00Z",
        );
        assert!(doc.starts_with("BEGIN:VCALENDAR\r\n"));
        assert!(doc.ends_with("END:VCALENDAR\r\n"));
        assert!(doc.contains("UID:tv-12-s2e3@couch.test\r\n"));
        assert!(doc.contains("DTSTART:20261210T020000Z\r\nDURATION:PT30M\r\n"));
        assert!(doc.contains("SUMMARY:Severance\\, again S02E03 · Who\\; Is\r\n"));
        assert!(doc.contains("DTSTART;VALUE=DATE:20261224\r\nDTEND;VALUE=DATE:20261225\r\n"));
        assert!(doc.contains("UID:movie-12@couch.test\r\n"));
        assert!(doc.contains("URL:https://couch.test/t/12\r\n"));
        assert!(doc.contains("DTSTAMP:20261209T080000Z\r\n"));
        assert_eq!(doc.matches("BEGIN:VEVENT").count(), 2);
    }

    #[test]
    fn long_lines_fold_at_75_octets_without_breaking_a_character() {
        let mut out = String::new();
        let line = format!("SUMMARY:{}", "é".repeat(60));
        fold(&line, &mut out);
        for part in out.split("\r\n").filter(|p| !p.is_empty()) {
            assert!(part.len() <= 75, "{} octets", part.len());
        }
        assert_eq!(out.replace("\r\n ", "").trim_end(), line);
    }

    #[test]
    fn a_day_that_does_not_parse_is_left_out() {
        let doc = render(
            &[entry("someday", None, None)],
            "http://x",
            "2026-12-09T08:00:00Z",
        );
        assert!(!doc.contains("VEVENT"));
    }
}
