//! Who follows whom. Following someone is what puts their watching in your
//! Activity, Your people, Your week and Stats' comparisons
//! (`store::shown_to`). Recommending a title or naming someone you watched
//! with needs it both ways (`recommend::choosable`), so nobody can drop
//! things into a stranger's notifications.
//!
//! Sign-up made this necessary: on a small invited instance everyone saw
//! everyone, and the migration that opened sign-up made every account then
//! follow every other, so nothing changed for them.
//!
//! An account whose profile is for followers it accepts is asked first
//! (`follow_request`): accepting is what makes the follow.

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
    // Asked before the account opened up: there is nothing left to accept.
    drop_request(pool, user_id, follows_id).await?;
    Ok(added > 0)
}

/// Ask to follow an account that accepts its followers. Asking twice is one;
/// says whether this was new.
pub async fn ask(pool: &SqlitePool, user_id: i64, follows_id: i64) -> AppResult<bool> {
    let added = sqlx::query(
        "INSERT INTO follow_request (user_id, follows_id, created_at) VALUES (?, ?, ?)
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

/// Whether `user_id` asked to follow `other` and waits for an answer.
pub async fn asked(pool: &SqlitePool, user_id: i64, other: i64) -> AppResult<bool> {
    let (waits,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM follow_request WHERE user_id = ? AND follows_id = ?)",
    )
    .bind(user_id)
    .bind(other)
    .fetch_one(pool)
    .await?;
    Ok(waits)
}

/// Decline a request, or take one's own back. Says whether there was one.
pub async fn drop_request(pool: &SqlitePool, asker: i64, asked: i64) -> AppResult<bool> {
    let gone = sqlx::query("DELETE FROM follow_request WHERE user_id = ? AND follows_id = ?")
        .bind(asker)
        .bind(asked)
        .execute(pool)
        .await?
        .rows_affected();
    Ok(gone > 0)
}

/// Accept a request: only one that was made becomes a follow.
pub async fn accept(pool: &SqlitePool, user_id: i64, asker: i64) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    let gone = sqlx::query("DELETE FROM follow_request WHERE user_id = ? AND follows_id = ?")
        .bind(asker)
        .bind(user_id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if gone == 0 {
        return Err(AppError::NotFound("That request is gone.".into()));
    }
    sqlx::query(
        "INSERT INTO follow (user_id, follows_id, created_at) VALUES (?, ?, ?)
         ON CONFLICT DO NOTHING",
    )
    .bind(asker)
    .bind(user_id)
    .bind(Utc::now().stamp())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// An answered request takes its line off the Notifications page, so asking
/// again after a no is told again. One taken back keeps its line, so asking
/// and taking back over and over tells once.
pub async fn forget_asked(pool: &SqlitePool, asker: i64, asked: i64) -> AppResult<()> {
    let key = format!("{}:{asker}:{asked}", crate::inbox::FOLLOW_REQUEST);
    crate::inbox::forget(pool, asked, &key).await
}

/// (username, display name, has a picture, asked at)
pub type RequestRow = (String, Option<String>, bool, String);

/// Who waits for this account's answer, newest first. As with new followers,
/// only accounts that are on and confirmed are named.
pub async fn requests(pool: &SqlitePool, user_id: i64) -> AppResult<Vec<RequestRow>> {
    Ok(sqlx::query_as(
        "SELECT u.username, u.display_name,
                EXISTS (SELECT 1 FROM user_image i WHERE i.user_id = u.id AND i.kind = 'avatar'),
                r.created_at
           FROM follow_request r JOIN app_user u ON u.id = r.user_id
          WHERE r.follows_id = ? AND u.disabled = 0 AND u.email_verified_at IS NOT NULL
          ORDER BY r.created_at DESC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?)
}

/// Tell someone they have a new follower.
pub async fn tell_followed(state: &AppState, follower: i64, followed: i64) -> AppResult<()> {
    tell(state, crate::inbox::FOLLOW, follower, followed).await
}

/// Tell someone they are asked for a follow.
pub async fn tell_asked(state: &AppState, asker: i64, asked: i64) -> AppResult<()> {
    tell(state, crate::inbox::FOLLOW_REQUEST, asker, asked).await
}

/// Tell someone their request was accepted.
pub async fn tell_accepted(state: &AppState, accepter: i64, asker: i64) -> AppResult<()> {
    tell(state, crate::inbox::FOLLOW_ACCEPTED, accepter, asker).await
}

/// Tell `to` what `actor` did. Once per pair and kind for good (`ref_key`),
/// so following, unfollowing and following again never fills anyone's
/// notifications. An actor whose address is not confirmed yet is not shown to
/// anyone, so is not named either.
async fn tell(state: &AppState, kind: &str, actor: i64, to: i64) -> AppResult<()> {
    let who: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT username, display_name FROM app_user
          WHERE id = ? AND disabled = 0 AND email_verified_at IS NOT NULL",
    )
    .bind(actor)
    .fetch_optional(&state.pool)
    .await?;
    let Some((username, display_name)) = who else {
        return Ok(());
    };
    let shown = display_name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| username.clone());
    let event = crate::inbox::Event {
        kind,
        actor_id: Some(actor),
        ref_key: Some(format!("{kind}:{actor}:{to}")),
        ..Default::default()
    };
    let profile = format!("/people/{}", urlencoding::encode(&username));
    let (title, body, url) = match kind {
        crate::inbox::FOLLOW_REQUEST => (
            format!("{shown} asked to follow you"),
            "Accept or decline in Notifications.",
            "/notifications".to_string(),
        ),
        crate::inbox::FOLLOW_ACCEPTED => (
            format!("{shown} accepted your request"),
            "See what they are watching.",
            profile,
        ),
        _ => (
            format!("{shown} followed you"),
            "See what they are watching.",
            profile,
        ),
    };
    let push = json!({
        "title": title,
        "body": body,
        "url": url,
        "tag": format!("frog-{kind}-{actor}"),
    });
    crate::inbox::tell(state, to, &event, Some(push)).await?;
    Ok(())
}

/// Stop following an account, or take back having asked to.
pub async fn unfollow(pool: &SqlitePool, user_id: i64, follows_id: i64) -> AppResult<()> {
    drop_request(pool, user_id, follows_id).await?;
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
