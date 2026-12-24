//! The announcement: one line an administrator puts over every page, for
//! visitors as well, until its time is up or someone takes it down.

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use sqlx::SqlitePool;

use crate::clock::Stamp;
use crate::error::{AppError, AppResult};

/// The longest announcement, in characters: two lines on a phone or so.
pub const TEXT_MOST: usize = 200;

/// The longest one may stay up when it is given an end.
const DAYS_MOST: i64 = 30;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
pub struct Notice {
    /// Tells one from the next, so closing one never hides another.
    pub id: i64,
    pub text: String,
    pub ends_at: Option<String>,
}

/// The one that is up, if any.
pub async fn current(pool: &SqlitePool) -> AppResult<Option<Notice>> {
    Ok(sqlx::query_as(
        "SELECT id, text, ends_at FROM site_notice
          WHERE ends_at IS NULL OR ends_at > ?
          ORDER BY id DESC LIMIT 1",
    )
    .bind(Utc::now().stamp())
    .fetch_optional(pool)
    .await?)
}

/// What may be put up: words on one line, ending later than now or never.
fn check(
    text: &str,
    ends_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> AppResult<(String, Option<String>)> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return Err(AppError::BadRequest("Write the announcement first.".into()));
    }
    if text.chars().count() > TEXT_MOST {
        return Err(AppError::BadRequest(format!(
            "Keep the announcement under {TEXT_MOST} characters."
        )));
    }
    if ends_at.is_some_and(|at| at <= now || at > now + Duration::days(DAYS_MOST)) {
        return Err(AppError::BadRequest(format!(
            "An announcement ends within {DAYS_MOST} days, or when you take it down."
        )));
    }
    Ok((text, ends_at.map(|at| at.stamp())))
}

/// Put one up in place of whatever was there.
pub async fn publish(
    pool: &SqlitePool,
    text: &str,
    ends_at: Option<DateTime<Utc>>,
) -> AppResult<Notice> {
    let now = Utc::now();
    let (text, ends_at) = check(text, ends_at, now)?;
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM site_notice")
        .execute(&mut *tx)
        .await?;
    let id = sqlx::query("INSERT INTO site_notice (text, created_at, ends_at) VALUES (?, ?, ?)")
        .bind(&text)
        .bind(now.stamp())
        .bind(&ends_at)
        .execute(&mut *tx)
        .await?
        .last_insert_rowid();
    tx.commit().await?;
    Ok(Notice { id, text, ends_at })
}

/// Take it down. Whether there was one to take.
pub async fn take_down(pool: &SqlitePool) -> AppResult<bool> {
    let up = current(pool).await?.is_some();
    sqlx::query("DELETE FROM site_notice").execute(pool).await?;
    Ok(up)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_announcement_is_one_line_with_an_end_ahead() {
        let now = Utc::now();
        assert_eq!(
            check("  Down for\n an hour ", None, now).unwrap(),
            ("Down for an hour".into(), None)
        );
        assert!(check("   ", None, now).is_err());
        assert!(check(&"a".repeat(TEXT_MOST), None, now).is_ok());
        assert!(check(&"a".repeat(TEXT_MOST + 1), None, now).is_err());
        assert!(check("Soon", Some(now + Duration::hours(1)), now).is_ok());
        assert!(check("Late", Some(now - Duration::hours(1)), now).is_err());
        assert!(check("Long", Some(now + Duration::days(31)), now).is_err());
    }
}
