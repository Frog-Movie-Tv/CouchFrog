//! What Administration reads and changes: every account, and how big the
//! instance is. Who may do what to whom is `routes::admin`'s check.

use serde_json::json;
use sqlx::SqlitePool;

use crate::auth::Role;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// (id, username, role, disabled, created_at, titles tracked, last sign-in,
/// email, confirmed)
pub type UserRow = (
    i64,
    String,
    String,
    bool,
    String,
    i64,
    Option<String>,
    Option<String>,
    bool,
);

/// How many accounts one listing shows: sign-up is open, so the list is
/// found by name rather than read whole.
const USERS_SHOWN: i64 = 200;

/// Accounts whose name holds `find`, or every account when it is empty: the
/// owner first, then administrators, moderators, and the rest by name.
/// `by_email` looks in the email address as well, which only an
/// administrator may.
pub async fn users(pool: &SqlitePool, find: &str, by_email: bool) -> AppResult<Vec<UserRow>> {
    let pattern = format!(
        "%{}%",
        find.trim().to_lowercase().replace(['\\', '%', '_'], "")
    );
    Ok(sqlx::query_as(
        "SELECT u.id, u.username, u.standing, u.disabled, u.created_at,
                (SELECT COUNT(*) FROM library_entry l WHERE l.user_id = u.id),
                u.last_sign_in_at, u.email, u.email_verified_at IS NOT NULL
           FROM app_user u
          WHERE lower(u.username) LIKE ?1 OR (?3 AND lower(COALESCE(u.email, '')) LIKE ?1)
          ORDER BY CASE u.standing WHEN 'owner' THEN 0 WHEN 'admin' THEN 1
                                   WHEN 'moderator' THEN 2 ELSE 3 END,
                   u.username COLLATE NOCASE
          LIMIT ?2",
    )
    .bind(pattern)
    .bind(USERS_SHOWN)
    .bind(by_email)
    .fetch_all(pool)
    .await?)
}

/// Take down what someone wrote or put on their profile: the name shown,
/// the bio and both pictures. What they track is theirs and stays.
pub async fn clear_profile(pool: &SqlitePool, user_id: i64) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE app_user SET display_name = NULL, bio = NULL WHERE id = ?")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM user_image WHERE user_id = ?")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// An account's role and whether it is switched off, when it exists.
pub async fn standing(pool: &SqlitePool, id: i64) -> AppResult<Option<(Role, bool)>> {
    let row: Option<(String, bool)> =
        sqlx::query_as("SELECT standing, disabled FROM app_user WHERE id = ?")
            .bind(id)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(role, disabled)| (Role::from_db(&role), disabled)))
}

/// The longest warning, in characters.
pub const WARNING_MOST: usize = 500;

/// Tell a member what has to change. It lands in their notifications, which
/// no setting switches off for this kind, and in their email when there is a
/// confirmed one. Who sent it is in the log and not in the message.
pub async fn warn(state: &AppState, id: i64, message: &str) -> AppResult<()> {
    let message = message.trim();
    if message.is_empty() {
        return Err(AppError::BadRequest("Write the warning first.".into()));
    }
    if message.chars().count() > WARNING_MOST {
        return Err(AppError::BadRequest(format!(
            "Keep the warning under {WARNING_MOST} characters."
        )));
    }
    let title = "A warning from the moderators";
    let event = crate::inbox::Event {
        kind: crate::inbox::WARNING,
        payload: json!({ "text": message }),
        ref_key: Some(format!("warning:{}", crate::auth::new_code())),
        ..Default::default()
    };
    let push = json!({
        "title": title,
        "body": message,
        "url": "/notifications",
        "tag": "frog-warning",
    });
    crate::inbox::tell(state, id, &event, Some(push)).await?;

    let (email, confirmed) = crate::signup::email_of(&state.pool, id).await?;
    let (Some(email), true, Some(mail)) = (email, confirmed, state.mail.clone()) else {
        return Ok(());
    };
    // The same hourly count as every other email to one account.
    if state
        .emails
        .admit(&crate::throttle::email_keys(id))
        .is_err()
    {
        return Ok(());
    }
    let letter = crate::mail::Letter {
        heading: title.into(),
        paragraphs: message
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect(),
        footnote: Some(format!(
            "Sent to your {} account. An account that keeps breaking the rules is switched off.",
            crate::brand::NAME
        )),
        ..Default::default()
    };
    tokio::spawn(async move {
        if let Err(e) = mail.send(&email, title, &letter).await {
            tracing::warn!(error = %e, "a warning could not be emailed");
        }
    });
    Ok(())
}

/// The name an account signs in with.
pub async fn username(pool: &SqlitePool, id: i64) -> AppResult<Option<String>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT username FROM app_user WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|(name,)| name))
}

/// A moderator is an ordinary account with a mark (see the migration that
/// brought `moderator`), so both columns are written together.
pub async fn set_role(pool: &SqlitePool, id: i64, role: Role) -> AppResult<()> {
    let moderator = role == Role::Moderator;
    let base = if moderator { Role::User } else { role };
    sqlx::query("UPDATE app_user SET role = ?, moderator = ? WHERE id = ?")
        .bind(base.as_db())
        .bind(moderator)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn set_disabled(pool: &SqlitePool, id: i64, disabled: bool) -> AppResult<()> {
    sqlx::query("UPDATE app_user SET disabled = ? WHERE id = ?")
        .bind(disabled)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Remove an account; everything it owns goes with it (the keys cascade).
pub async fn delete_account(pool: &SqlitePool, id: i64) -> AppResult<()> {
    sqlx::query("DELETE FROM app_user WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Titles by kind: all, films, shows, manga, books, comics.
pub type TitleCounts = (i64, i64, i64, i64, i64, i64);

/// How big the instance is.
pub struct Figures {
    pub database_bytes: i64,
    pub accounts: i64,
    /// Titles this Frog knows, by its own id. One folded into another
    /// counts once.
    pub titles: TitleCounts,
}

/// SQLite keeps its page count in the file's header, so the size costs one
/// read. Never measure table by table here (`dbstat`): that walks the whole
/// file, and on a small server it held every connection for two minutes.
pub async fn figures(pool: &SqlitePool) -> AppResult<Figures> {
    let (pages, page_size): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT page_count FROM pragma_page_count()), (SELECT page_size FROM pragma_page_size())",
    )
    .fetch_one(pool)
    .await?;
    let titles: TitleCounts = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(kind = 'movie'), 0), COALESCE(SUM(kind = 'tv'), 0),
                COALESCE(SUM(kind = 'manga'), 0), COALESCE(SUM(kind = 'book'), 0),
                COALESCE(SUM(kind = 'comic'), 0)
           FROM title WHERE merged_into IS NULL",
    )
    .fetch_one(pool)
    .await?;
    Ok(Figures {
        database_bytes: pages * page_size,
        accounts: crate::auth::account_count(pool).await?,
        titles,
    })
}
