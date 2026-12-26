//! `manga_volume` and `manga_volume_check`: what the chapter lists said.

use chrono::{DateTime, Duration, Utc};
use sqlx::SqlitePool;

use super::lists::Span;
use crate::clock::Stamp;
use crate::error::AppResult;

/// The manga's own volumes; any other number is a printing's.
pub const OWN: i64 = 0;

/// The chapters of each volume of one edition, in order.
pub async fn spans(pool: &SqlitePool, title_id: i64, edition: i64) -> AppResult<Vec<Span>> {
    let rows: Vec<(i64, i64, i64)> = sqlx::query_as(
        "SELECT volume, first, last FROM manga_volume
          WHERE title_id = ? AND edition = ? ORDER BY volume",
    )
    .bind(title_id)
    .bind(edition)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(volume, first, last)| Span {
            volume,
            first,
            last,
        })
        .collect())
}

/// Whether a manga's list was read, and whether it is due again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    Never,
    Due,
    Fresh,
}

pub async fn kept(pool: &SqlitePool, title_id: i64) -> AppResult<Kept> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT next_at FROM manga_volume_check WHERE title_id = ?")
            .bind(title_id)
            .fetch_optional(pool)
            .await?;
    Ok(match row {
        None => Kept::Never,
        Some((next,)) if next <= Utc::now().stamp() => Kept::Due,
        Some(_) => Kept::Fresh,
    })
}

/// Keep what the lists said, in place of what they said before. A list that
/// no longer adds up takes its volumes with it.
pub async fn keep(
    pool: &SqlitePool,
    title_id: i64,
    found: Result<&[Span], &str>,
    again: Duration,
) -> AppResult<()> {
    let now: DateTime<Utc> = Utc::now();
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM manga_volume WHERE title_id = ? AND edition = ?")
        .bind(title_id)
        .bind(OWN)
        .execute(&mut *tx)
        .await?;
    for span in found.unwrap_or_default() {
        sqlx::query(
            "INSERT INTO manga_volume (title_id, edition, volume, first, last)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(title_id)
        .bind(OWN)
        .bind(span.volume)
        .bind(span.first)
        .bind(span.last)
        .execute(&mut *tx)
        .await?;
    }
    if found.is_err() {
        // A printing's books are known by the volumes they hold.
        sqlx::query("DELETE FROM manga_volume WHERE title_id = ?")
            .bind(title_id)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query(
        "INSERT INTO manga_volume_check (title_id, checked_at, next_at, outcome)
         VALUES (?, ?, ?, ?)
         ON CONFLICT (title_id) DO UPDATE SET
            checked_at = excluded.checked_at, next_at = excluded.next_at,
            outcome = excluded.outcome",
    )
    .bind(title_id)
    .bind(now.stamp())
    .bind((now + again).stamp())
    .bind(found.err())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Wikipedia did not answer: what is kept stays, and it is asked again
/// after `again`.
pub async fn postpone(pool: &SqlitePool, title_id: i64, again: Duration) -> AppResult<()> {
    let now = Utc::now();
    sqlx::query(
        "INSERT INTO manga_volume_check (title_id, checked_at, next_at, outcome)
         VALUES (?, ?, ?, 'no answer')
         ON CONFLICT (title_id) DO UPDATE SET next_at = excluded.next_at",
    )
    .bind(title_id)
    .bind(now.stamp())
    .bind((now + again).stamp())
    .execute(pool)
    .await?;
    Ok(())
}

/// Manga in anyone's library whose list was never read or is due again,
/// the ones never read first.
pub async fn due(pool: &SqlitePool, limit: i64) -> AppResult<Vec<i64>> {
    let rows: Vec<(i64,)> = sqlx::query_as(
        "SELECT t.id FROM title t
           LEFT JOIN manga_volume_check c ON c.title_id = t.id
          WHERE t.kind = 'manga' AND t.light_novel = 0 AND (c.next_at IS NULL OR c.next_at <= ?)
            AND EXISTS (SELECT 1 FROM library_entry l WHERE l.title_id = t.id)
          ORDER BY c.next_at IS NOT NULL, c.next_at, t.id LIMIT ?",
    )
    .bind(Utc::now().stamp())
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

/// Keep a printing's books by the chapters they end at, or forget it when
/// none is known. Written only when it changed.
pub async fn keep_edition(
    pool: &SqlitePool,
    title_id: i64,
    edition: i64,
    name: &str,
    books: &[Span],
) -> AppResult<()> {
    if spans(pool, title_id, edition).await? == books {
        return Ok(());
    }
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM manga_volume WHERE title_id = ? AND edition = ?")
        .bind(title_id)
        .bind(edition)
        .execute(&mut *tx)
        .await?;
    for book in books {
        sqlx::query(
            "INSERT INTO manga_volume (title_id, edition, volume, first, last)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(title_id)
        .bind(edition)
        .bind(book.volume)
        .bind(book.first)
        .bind(book.last)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    // The plain volumes go by the title's own name.
    if edition == OWN {
        return Ok(());
    }
    name_edition(pool, title_id, edition, name).await
}

/// Keep what a printing is called, for wherever a reader of it is told of
/// its volumes.
pub async fn name_edition(
    pool: &SqlitePool,
    title_id: i64,
    edition: i64,
    name: &str,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO manga_edition (title_id, edition, name) VALUES (?, ?, ?)
         ON CONFLICT (title_id, edition) DO UPDATE SET name = excluded.name
          WHERE name <> excluded.name",
    )
    .bind(title_id)
    .bind(edition)
    .bind(name)
    .execute(pool)
    .await?;
    Ok(())
}
