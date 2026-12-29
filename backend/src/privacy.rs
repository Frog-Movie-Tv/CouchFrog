//! What an account keeps to itself beyond who sees its profile: titles kept
//! private, which kinds of watching make activity, and the people it blocks
//! or mutes. Reports about an account go to the administrators from here.
//!
//! Blocking is read by `profiles::SEES`, so everything that asks who may see
//! whom (profiles, People, Activity, Recommend, "watched with") follows it.

use std::collections::HashSet;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::SqlitePool;

use crate::clock::Stamp;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::store::{self, Shown};

/// What makes activity for others: films, shows, reading. The owner always
/// sees all of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shares {
    pub films: bool,
    pub shows: bool,
    pub reading: bool,
}

impl Default for Shares {
    fn default() -> Self {
        Self {
            films: true,
            shows: true,
            reading: true,
        }
    }
}

impl Shares {
    /// Whether watching a title of this kind makes activity.
    pub fn shows_kind(&self, kind: &str) -> bool {
        match kind {
            "movie" => self.films,
            "tv" => self.shows,
            _ => self.reading,
        }
    }
}

const SHARES: &str = "activity_shares";

/// Why someone may report an account. Anything else is refused.
pub const REASONS: [&str; 4] = ["spam", "abuse", "impersonation", "other"];

/// The longest note a report may carry, in characters.
const NOTE_MOST: usize = 1000;

/// The titles an account keeps private.
pub async fn private_titles(pool: &SqlitePool, user_id: i64) -> AppResult<HashSet<i64>> {
    let rows: Vec<(i64,)> =
        sqlx::query_as("SELECT title_id FROM library_entry WHERE user_id = ? AND private = 1")
            .bind(user_id)
            .fetch_all(pool)
            .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

/// Whether an account keeps this title private.
pub async fn is_private(pool: &SqlitePool, user_id: i64, title_id: i64) -> AppResult<bool> {
    let row: Option<(bool,)> =
        sqlx::query_as("SELECT private FROM library_entry WHERE user_id = ? AND title_id = ?")
            .bind(user_id)
            .bind(title_id)
            .fetch_optional(pool)
            .await?;
    Ok(row.is_some_and(|(p,)| p))
}

pub async fn shares(pool: &SqlitePool, user_id: i64) -> AppResult<Shares> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT value FROM app_setting WHERE user_id = ? AND key = ?")
            .bind(user_id)
            .bind(SHARES)
            .fetch_optional(pool)
            .await?;
    Ok(row
        .and_then(|(v,)| serde_json::from_str(&v).ok())
        .unwrap_or_default())
}

pub async fn set_shares(pool: &SqlitePool, user_id: i64, shares: Shares) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO app_setting (user_id, key, value, updated_at) VALUES (?, ?, ?, ?)
         ON CONFLICT (user_id, key) DO UPDATE SET
            value = excluded.value, updated_at = excluded.updated_at",
    )
    .bind(user_id)
    .bind(SHARES)
    .bind(json!(shares).to_string())
    .bind(Utc::now().stamp())
    .execute(pool)
    .await?;
    Ok(())
}

/// The account behind a name, seen or not: one the viewer blocked can no
/// longer be seen, and still has to be unblocked by name.
pub async fn account_id(pool: &SqlitePool, username: &str) -> AppResult<i64> {
    let row: Option<(i64,)> = sqlx::query_as(
        "SELECT id FROM app_user WHERE username = ? COLLATE NOCASE AND disabled = 0",
    )
    .bind(username)
    .fetch_optional(pool)
    .await?;
    row.map(|(id,)| id)
        .ok_or_else(|| AppError::NotFound("no such profile".into()))
}

fn not_yourself(user_id: i64, other: i64) -> AppResult<()> {
    if user_id == other {
        return Err(AppError::BadRequest("That is your own account.".into()));
    }
    Ok(())
}

/// Block someone: neither sees the other from now on, and neither follows
/// the other any more, or waits to.
pub async fn block(pool: &SqlitePool, user_id: i64, other: i64) -> AppResult<()> {
    not_yourself(user_id, other)?;
    let mut tx = pool.begin().await?;
    sqlx::query("INSERT OR IGNORE INTO block (user_id, blocked_id, created_at) VALUES (?, ?, ?)")
        .bind(user_id)
        .bind(other)
        .bind(Utc::now().stamp())
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "DELETE FROM follow WHERE (user_id = ?1 AND follows_id = ?2)
                               OR (user_id = ?2 AND follows_id = ?1)",
    )
    .bind(user_id)
    .bind(other)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM follow_request WHERE (user_id = ?1 AND follows_id = ?2)
                                       OR (user_id = ?2 AND follows_id = ?1)",
    )
    .bind(user_id)
    .bind(other)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn unblock(pool: &SqlitePool, user_id: i64, other: i64) -> AppResult<()> {
    sqlx::query("DELETE FROM block WHERE user_id = ? AND blocked_id = ?")
        .bind(user_id)
        .bind(other)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn mute(pool: &SqlitePool, user_id: i64, other: i64) -> AppResult<()> {
    not_yourself(user_id, other)?;
    sqlx::query("INSERT OR IGNORE INTO mute (user_id, muted_id, created_at) VALUES (?, ?, ?)")
        .bind(user_id)
        .bind(other)
        .bind(Utc::now().stamp())
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn unmute(pool: &SqlitePool, user_id: i64, other: i64) -> AppResult<()> {
    sqlx::query("DELETE FROM mute WHERE user_id = ? AND muted_id = ?")
        .bind(user_id)
        .bind(other)
        .execute(pool)
        .await?;
    Ok(())
}

/// The accounts this one muted.
pub async fn muted_ids(pool: &SqlitePool, user_id: i64) -> AppResult<HashSet<i64>> {
    let rows: Vec<(i64,)> = sqlx::query_as("SELECT muted_id FROM mute WHERE user_id = ?")
        .bind(user_id)
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

/// Whether this account muted that one.
pub async fn is_muted(pool: &SqlitePool, user_id: i64, other: i64) -> AppResult<bool> {
    Ok(muted_ids(pool, user_id).await?.contains(&other))
}

/// The accounts this one blocked, or muted, by name, for Settings.
pub async fn kept_away(pool: &SqlitePool, user_id: i64, blocked: bool) -> AppResult<Vec<Shown>> {
    let sql = if blocked {
        "SELECT u.username, u.display_name,
                (SELECT i.updated_at FROM user_image i WHERE i.user_id = u.id AND i.kind = 'avatar')
           FROM block k JOIN app_user u ON u.id = k.blocked_id
          WHERE k.user_id = ? ORDER BY u.username COLLATE NOCASE"
    } else {
        "SELECT u.username, u.display_name,
                (SELECT i.updated_at FROM user_image i WHERE i.user_id = u.id AND i.kind = 'avatar')
           FROM mute k JOIN app_user u ON u.id = k.muted_id
          WHERE k.user_id = ? ORDER BY u.username COLLATE NOCASE"
    };
    let rows: Vec<(String, Option<String>, Option<String>)> =
        sqlx::query_as(sql).bind(user_id).fetch_all(pool).await?;
    Ok(rows
        .into_iter()
        .map(|(username, display_name, at)| Shown {
            // A blocked account's picture is not served to its blocker, so
            // Settings draws initials for those.
            avatar: at
                .filter(|_| !blocked)
                .map(|at| store::picture_address(&username, "avatar", &at)),
            username,
            display_name,
        })
        .collect())
}

/// Report an account to the administrators and moderators, each told once.
pub async fn report(
    state: &AppState,
    user_id: i64,
    reported: i64,
    reason: &str,
    note: Option<&str>,
) -> AppResult<()> {
    not_yourself(user_id, reported)?;
    if !REASONS.contains(&reason) {
        return Err(AppError::BadRequest("Choose a reason.".into()));
    }
    let note = note.map(str::trim).filter(|n| !n.is_empty());
    if note.is_some_and(|n| n.chars().count() > NOTE_MOST) {
        return Err(AppError::BadRequest(format!(
            "Keep the note under {NOTE_MOST} characters."
        )));
    }
    let id = sqlx::query(
        "INSERT INTO report (user_id, reported_id, reason, note, created_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(user_id)
    .bind(reported)
    .bind(reason)
    .bind(note)
    .bind(Utc::now().stamp())
    .execute(&state.pool)
    .await?
    .last_insert_rowid();
    let admins: Vec<(i64,)> =
        sqlx::query_as("SELECT id FROM app_user WHERE standing <> 'user' AND disabled = 0")
            .fetch_all(&state.pool)
            .await?;
    let (username,): (String,) = sqlx::query_as("SELECT username FROM app_user WHERE id = ?")
        .bind(reported)
        .fetch_one(&state.pool)
        .await?;
    for (admin,) in admins {
        let event = crate::inbox::Event {
            kind: crate::inbox::REPORT,
            actor_id: Some(reported),
            payload: json!({ "username": username, "reason": reason }),
            ref_key: Some(format!("report:{id}:{admin}")),
            ..Default::default()
        };
        let push = json!({
            "title": format!("{username} was reported"),
            "body": format!("Reason: {reason}"),
            "url": "/admin#reports",
            "tag": format!("frog-report-{id}"),
        });
        crate::inbox::tell(state, admin, &event, Some(push)).await?;
    }
    Ok(())
}

/// One report, with what someone deciding on it needs to know about the
/// account it names.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Report {
    pub id: i64,
    pub from: String,
    pub about: String,
    pub about_id: i64,
    pub about_role: String,
    pub about_disabled: bool,
    /// How many times that account was warned (`admin_log`).
    pub warnings: i64,
    pub reason: String,
    pub note: Option<String>,
    pub at: String,
    pub handled_at: Option<String>,
}

/// Every report, open ones first, newest first. Moderators and up.
pub async fn reports(pool: &SqlitePool) -> AppResult<Vec<Report>> {
    Ok(sqlx::query_as(
        "SELECT r.id, a.username AS \"from\", b.username AS about, b.id AS about_id,
                b.standing AS about_role, b.disabled AS about_disabled,
                (SELECT COUNT(*) FROM admin_action l
                  WHERE l.target_id = b.id AND l.action = 'warned') AS warnings,
                r.reason, r.note, r.created_at AS at, r.handled_at
           FROM report r
           JOIN app_user a ON a.id = r.user_id
           JOIN app_user b ON b.id = r.reported_id
          ORDER BY r.handled_at IS NOT NULL, r.created_at DESC
          LIMIT 200",
    )
    .fetch_all(pool)
    .await?)
}

/// Mark a report dealt with, or open again. Whom it was about.
pub async fn set_handled(pool: &SqlitePool, id: i64, handled: bool) -> AppResult<i64> {
    let about: Option<(i64,)> =
        sqlx::query_as("UPDATE report SET handled_at = ? WHERE id = ? RETURNING reported_id")
            .bind(handled.then(|| Utc::now().stamp()))
            .bind(id)
            .fetch_optional(pool)
            .await?;
    about
        .map(|(id,)| id)
        .ok_or_else(|| AppError::NotFound("no such report".into()))
}
