//! The bookshelf: an account's manga and books, apart from its films and shows.
//!
//! Both are library entries like any other title (`kind = 'manga'` or
//! `'book'`), but the Library shows what is watched (`store::Shelf`) and
//! these have a page of their own. Not everyone reads, so the bookshelf
//! appears once an account has a manga or book on it,
//! and anyone may hide it (`app_setting` `bookshelf_hidden`): hidden, it is
//! gone from their menu and their profile, and the books stay where they are.

use chrono::Utc;
use sqlx::SqlitePool;

use crate::clock::Stamp;
use crate::error::AppResult;

const HIDDEN: &str = "bookshelf_hidden";

/// Whether the account hid its bookshelf.
pub async fn hidden(pool: &SqlitePool, user_id: i64) -> AppResult<bool> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT value FROM app_setting WHERE user_id = ? AND key = ?")
            .bind(user_id)
            .bind(HIDDEN)
            .fetch_optional(pool)
            .await?;
    Ok(row.is_some_and(|(v,)| v == "1"))
}

/// Hide the bookshelf, or show it again.
pub async fn set_hidden(pool: &SqlitePool, user_id: i64, hide: bool) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO app_setting (user_id, key, value, updated_at) VALUES (?, ?, ?, ?)
         ON CONFLICT (user_id, key) DO UPDATE SET
            value = excluded.value, updated_at = excluded.updated_at",
    )
    .bind(user_id)
    .bind(HIDDEN)
    .bind(if hide { "1" } else { "0" })
    .bind(Utc::now().stamp())
    .execute(pool)
    .await?;
    Ok(())
}

/// How many manga and books the account has: everything on the bookshelf.
pub async fn count(pool: &SqlitePool, user_id: i64) -> AppResult<i64> {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM library_entry l JOIN title t ON t.id = l.title_id
          WHERE l.user_id = ? AND t.kind IN ('manga', 'book', 'comic')",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok(n)
}

/// Whether the bookshelf is shown: it has a book, and is not hidden.
pub async fn shown(pool: &SqlitePool, user_id: i64) -> AppResult<bool> {
    Ok(!hidden(pool, user_id).await? && count(pool, user_id).await? > 0)
}
