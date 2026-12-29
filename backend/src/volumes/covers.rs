//! The cover a reader's library shows for a manga or a comic: the volume they
//! are on, in the printing they read. Finish one and the next takes its
//! place; once it is all read the first returns.
//!
//! Each volume's cover is kept once for everyone (`volume_cover`), written
//! whenever a title's volumes are looked up. Which of them is a reader's is
//! read with the list it is drawn in, from where they are, so a sync, a tick
//! and a change of edition all move it without anything to keep in step.

use std::collections::HashMap;

use chrono::{Duration, Utc};
use sqlx::SqlitePool;

use super::Set;
use crate::clock::Stamp;
use crate::error::AppResult;

/// How long a title's volumes stand before they are looked up again.
const AGAIN: Duration = Duration::days(14);

/// Keep the covers of a title's sets. Written only when something changed;
/// no sets says nothing, since a source that failed answers none.
pub async fn keep(pool: &SqlitePool, title_id: i64, sets: &[Set]) -> AppResult<()> {
    let mut now: Vec<(i64, i64, String)> = sets
        .iter()
        .flat_map(|set| {
            set.books
                .iter()
                .filter_map(|b| Some((set.edition, b.whole_place()?, b.cover.clone()?)))
        })
        .collect();
    now.sort();
    now.dedup_by_key(|(edition, volume, _)| (*edition, *volume));
    if now.is_empty() {
        return Ok(());
    }
    let kept: Vec<(i64, i64, String)> = sqlx::query_as(
        "SELECT edition, volume, cover FROM volume_cover
          WHERE title_id = ? ORDER BY edition, volume",
    )
    .bind(title_id)
    .fetch_all(pool)
    .await?;
    if kept == now {
        return Ok(());
    }
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM volume_cover WHERE title_id = ?")
        .bind(title_id)
        .execute(&mut *tx)
        .await?;
    for (edition, volume, cover) in &now {
        sqlx::query(
            "INSERT INTO volume_cover (title_id, edition, volume, cover) VALUES (?, ?, ?, ?)",
        )
        .bind(title_id)
        .bind(edition)
        .bind(volume)
        .bind(cover)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// The cover each manga and comic of an account's library shows, by title;
/// with `only`, a JSON list of ids, of those. Not there for one that shows its
/// own picture: nothing of it is read yet and it waits on the watchlist, it is
/// read by chapters no volume is known to hold, or no cover is known.
pub async fn on(
    pool: &SqlitePool,
    user_id: i64,
    only: Option<&str>,
) -> AppResult<HashMap<i64, String>> {
    let rows: Vec<(i64, Option<String>)> = sqlx::query_as(
        "WITH mine AS (
           SELECT l.title_id, l.edition, l.status,
                  CASE WHEN EXISTS (SELECT 1 FROM manga_volume m
                                     WHERE m.title_id = l.title_id AND m.edition = l.edition)
                       THEN COALESCE((SELECT MAX(m.volume) FROM manga_volume m
                                       WHERE m.title_id = l.title_id AND m.edition = l.edition
                                         AND m.last <= COALESCE(l.progress, 0)), 0)
                       ELSE COALESCE((SELECT MAX(v.volume) FROM volume_read v
                                       WHERE v.user_id = l.user_id AND v.title_id = l.title_id
                                         AND v.edition = l.edition),
                                     CASE WHEN COALESCE(l.progress, 0) = 0 THEN 0 END)
                  END AS done
             FROM library_entry l
            WHERE l.user_id = ?1
              AND (?2 IS NULL OR l.title_id IN (SELECT value FROM json_each(?2)))
              AND l.title_id IN (SELECT title_id FROM volume_cover))
         SELECT m.title_id,
                (SELECT c.cover FROM volume_cover c
                  WHERE c.title_id = m.title_id AND c.edition = m.edition
                    AND c.volume <= CASE m.status WHEN 'completed' THEN 1 ELSE m.done + 1 END
                  ORDER BY c.volume DESC LIMIT 1)
           FROM mine m
          WHERE m.status = 'completed' OR m.done > 0 OR (m.done = 0 AND m.status <> 'planned')",
    )
    .bind(user_id)
    .bind(only)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(title, cover)| Some((title, cover?)))
        .collect())
}

/// A manga or comic in anyone's library whose volumes were never looked up,
/// or not lately; those being read first.
pub async fn due(pool: &SqlitePool) -> AppResult<Option<i64>> {
    let row: Option<(i64,)> = sqlx::query_as(
        "SELECT t.id FROM title t
           LEFT JOIN volume_cover_check c ON c.title_id = t.id
          WHERE t.kind IN ('manga', 'comic') AND (c.next_at IS NULL OR c.next_at <= ?)
            AND EXISTS (SELECT 1 FROM library_entry l WHERE l.title_id = t.id)
          ORDER BY c.next_at IS NOT NULL,
                   NOT EXISTS (SELECT 1 FROM library_entry l
                                WHERE l.title_id = t.id AND l.status = 'watching'),
                   c.next_at, t.id
          LIMIT 1",
    )
    .bind(Utc::now().stamp())
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| r.0))
}

/// Looked up, or tried: again in a while.
pub async fn checked(pool: &SqlitePool, title_id: i64) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO volume_cover_check (title_id, next_at) VALUES (?, ?)
         ON CONFLICT (title_id) DO UPDATE SET next_at = excluded.next_at",
    )
    .bind(title_id)
    .bind((Utc::now() + AGAIN).stamp())
    .execute(pool)
    .await?;
    Ok(())
}
