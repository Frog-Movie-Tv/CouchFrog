//! What administrators and moderators did, for the administrators to read:
//! Administration → Log. Kept `KEEP_DAYS`, then dropped.
//!
//! An account is kept by its id, so a name changed shows changed and a
//! deleted account's name goes with it. The one exception is a deletion,
//! which would otherwise say nothing: it keeps the name in `detail`. No
//! email address is ever written here.

use chrono::{Duration, Utc};
use serde::Serialize;
use sqlx::SqlitePool;

use crate::clock::Stamp;
use crate::error::AppResult;

/// How long a line is kept.
pub const KEEP_DAYS: i64 = 180;

/// How many lines one page of the log holds.
pub const PAGE: i64 = 30;

/// What was done. `as_str` is what the table keeps and the page words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Role,
    SwitchedOff,
    SwitchedOn,
    ProfileCleared,
    EmailSet,
    ResetSent,
    Deleted,
    Warned,
    ReportHandled,
    ReportOpened,
    Announced,
    AnnouncementRemoved,
    SignUpsBlocked,
    SignUpsAllowed,
    BadgeMade,
    BadgeChanged,
    BadgeDeleted,
    BadgeGiven,
    BadgeTaken,
    EventOn,
    EventOff,
    EventPinned,
    EventRemoved,
    EventRestored,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Action::Role => "role",
            Action::SwitchedOff => "switched_off",
            Action::SwitchedOn => "switched_on",
            Action::ProfileCleared => "profile_cleared",
            Action::EmailSet => "email_set",
            Action::ResetSent => "reset_sent",
            Action::Deleted => "deleted",
            Action::Warned => "warned",
            Action::ReportHandled => "report_handled",
            Action::ReportOpened => "report_opened",
            Action::Announced => "announced",
            Action::AnnouncementRemoved => "announcement_removed",
            Action::SignUpsBlocked => "sign_ups_blocked",
            Action::SignUpsAllowed => "sign_ups_allowed",
            Action::BadgeMade => "badge_made",
            Action::BadgeChanged => "badge_changed",
            Action::BadgeDeleted => "badge_deleted",
            Action::BadgeGiven => "badge_given",
            Action::BadgeTaken => "badge_taken",
            Action::EventOn => "event_on",
            Action::EventOff => "event_off",
            Action::EventPinned => "event_pinned",
            Action::EventRemoved => "event_removed",
            Action::EventRestored => "event_restored",
        }
    }
}

/// Write one line. It never fails the thing it records: that is already
/// done, and an error here would say it was not.
pub async fn note(
    pool: &SqlitePool,
    actor: i64,
    action: Action,
    target: Option<i64>,
    detail: Option<&str>,
) {
    let written = sqlx::query(
        "INSERT INTO admin_action (actor_id, target_id, action, detail, created_at)
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(actor)
    .bind(target)
    .bind(action.as_str())
    .bind(detail)
    .bind(Utc::now().stamp())
    .execute(pool)
    .await;
    if let Err(e) = written {
        tracing::warn!(error = %e, action = action.as_str(), by = actor, "the log missed a line");
    }
}

/// One line as the page reads it. A name is missing once its account is gone.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Line {
    pub id: i64,
    pub by: Option<String>,
    pub about: Option<String>,
    pub action: String,
    pub detail: Option<String>,
    pub at: String,
}

/// The newest lines, or those before the line `before`; and whether more
/// follow.
pub async fn page(pool: &SqlitePool, before: Option<i64>) -> AppResult<(Vec<Line>, bool)> {
    let mut lines: Vec<Line> = sqlx::query_as(
        "SELECT l.id, a.username AS by, t.username AS about, l.action, l.detail,
                l.created_at AS at
           FROM admin_action l
           LEFT JOIN app_user a ON a.id = l.actor_id
           LEFT JOIN app_user t ON t.id = l.target_id
          WHERE l.id < ?
          ORDER BY l.id DESC
          LIMIT ?",
    )
    .bind(before.unwrap_or(i64::MAX))
    .bind(PAGE + 1)
    .fetch_all(pool)
    .await?;
    let more = lines.len() as i64 > PAGE;
    lines.truncate(PAGE as usize);
    Ok((lines, more))
}

/// Drop what is older than `KEEP_DAYS`.
pub async fn trim(pool: &SqlitePool) -> AppResult<u64> {
    Ok(sqlx::query("DELETE FROM admin_action WHERE created_at < ?")
        .bind((Utc::now() - Duration::days(KEEP_DAYS)).stamp())
        .execute(pool)
        .await?
        .rows_affected())
}
