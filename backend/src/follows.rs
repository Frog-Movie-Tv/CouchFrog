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
use crate::state::AppState;
use chrono::Utc;
use serde_json::json;
use sqlx::SqlitePool;

use crate::error::{AppError, AppResult};

/// Follow an account. Following yourself is refused; following twice is one.
/// Says whether this was a new follow.
pub async fn follow(pool: &SqlitePool, user_id: i64, follows_id: i64) -> AppResult<bool> {
    if user_id == follows_id {
        return Err(AppError::BadRequest("You cannot follow yourself.".into()));
    }
    let added = sqlx::query(
        "INSERT INTO follow (user_id, follows_id, created_at) VALUES (?, ?, ?)
         ON CONFLICT DO NOTHING",
    )
    .bind(user_id)
    .bind(follows_id)
    .bind(Utc::now().stamp())
    .execute(pool)
    .await?
    .rows_affected();
    Ok(added > 0)
}

/// Tell someone they have a new follower. Once per pair for good
/// (`ref_key`), so following, unfollowing and following again never fills
/// anyone's notifications. A follower whose address is not confirmed yet is
/// not shown to anyone, so is not named either.
pub async fn tell_followed(state: &AppState, follower: i64, followed: i64) -> AppResult<()> {
    let who: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT username, display_name FROM app_user
          WHERE id = ? AND disabled = 0 AND email_verified_at IS NOT NULL",
    )
    .bind(follower)
    .fetch_optional(&state.pool)
    .await?;
    let Some((username, display_name)) = who else {
        return Ok(());
    };
    let shown = display_name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| username.clone());
    let event = crate::inbox::Event {
        kind: crate::inbox::FOLLOW,
        actor_id: Some(follower),
        ref_key: Some(format!("follow:{follower}:{followed}")),
        ..Default::default()
    };
    let push = json!({
        "title": format!("{shown} followed you"),
        "body": "See what they are watching.",
        "url": format!("/people/{}", urlencoding::encode(&username)),
        "tag": format!("frog-follow-{follower}"),
    });
    crate::inbox::tell(state, followed, &event, Some(push)).await?;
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
