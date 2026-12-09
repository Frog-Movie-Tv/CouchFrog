//! Who follows whom. Following someone is what puts their watching in your
//! Activity, Your people, Your week and Stats' comparisons
//! (`store::shown_to`). Recommending a title or naming someone you watched
//! with needs it both ways (`recommend::choosable`), so nobody can drop
//! things into a stranger's notifications.
//!
//! Sign-up made this necessary: on a small invited instance everyone saw
//! everyone, and the migration that opened sign-up made every account then
//! follow every other, so nothing changed for them.

use crate::clock::Stamp;
use chrono::Utc;
use sqlx::SqlitePool;

use crate::error::{AppError, AppResult};

/// Follow an account. Following yourself is refused; following twice is one.
pub async fn follow(pool: &SqlitePool, user_id: i64, follows_id: i64) -> AppResult<()> {
    if user_id == follows_id {
        return Err(AppError::BadRequest("You cannot follow yourself.".into()));
    }
    sqlx::query(
        "INSERT INTO follow (user_id, follows_id, created_at) VALUES (?, ?, ?)
         ON CONFLICT DO NOTHING",
    )
    .bind(user_id)
    .bind(follows_id)
    .bind(Utc::now().stamp())
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn unfollow(pool: &SqlitePool, user_id: i64, follows_id: i64) -> AppResult<()> {
    sqlx::query("DELETE FROM follow WHERE user_id = ? AND follows_id = ?")
        .bind(user_id)
        .bind(follows_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Whether `user_id` follows `other`, and whether `other` follows back.
pub async fn between(pool: &SqlitePool, user_id: i64, other: i64) -> AppResult<(bool, bool)> {
    let (follows, followed): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM follow WHERE user_id = ?1 AND follows_id = ?2),
                EXISTS (SELECT 1 FROM follow WHERE user_id = ?2 AND follows_id = ?1)",
    )
    .bind(user_id)
    .bind(other)
    .fetch_one(pool)
    .await?;
    Ok((follows, followed))
}

/// How many follow an account, and how many it follows.
pub async fn counts(pool: &SqlitePool, user_id: i64) -> AppResult<(i64, i64)> {
    let (followers, following): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM follow f JOIN app_user u ON u.id = f.user_id
                  WHERE f.follows_id = ?1 AND u.disabled = 0),
                (SELECT COUNT(*) FROM follow f JOIN app_user u ON u.id = f.follows_id
                  WHERE f.user_id = ?1 AND u.disabled = 0)",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok((followers, following))
}
