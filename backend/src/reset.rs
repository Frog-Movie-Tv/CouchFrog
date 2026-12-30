//! Password reset links. Someone who forgot a password asks for one with
//! Forgot password and it is emailed to their confirmed address (`mailed`).
//! An administrator can have one sent to that same address for them
//! (`issue_sent`), for someone who cannot find the form or whose account
//! had no address until the administrator gave it one; the administrator
//! never sees the link. The owner's own way back in, when even that fails,
//! is `frog owner-reset-link` from a shell on the server. Every link works
//! once, expires, and only the SHA-256 of its code is stored.
//!
//! A link changes the password and signs out every device. It leaves two-factor
//! as it is: a second factor exists to survive a lost password.

use crate::clock::Stamp;
use chrono::{DateTime, Duration, Utc};
use sqlx::SqlitePool;

use crate::auth::{self, Role};
use crate::error::AppResult;

/// The owner's link from the server's shell: long enough to copy it to a
/// browser at leisure, short enough that one left in a terminal does not stay
/// a way in.
const LIFETIME_HOURS: i64 = 24;

/// A link sent by email is opened from the inbox in minutes; an hour covers a
/// slow relay and a coffee, and a forwarded or leaked mail soon stops working.
pub const MAILED_HOURS: i64 = 1;

/// A link an administrator had sent is not opened by someone sitting at
/// their inbox waiting for it: they are told about it, and read it that
/// evening. A day, like the owner's.
pub const SENT_HOURS: i64 = 24;

/// Make a day-long link for one account, replacing any it already has. The
/// code comes back once and is never retrievable again.
async fn issue(
    pool: &SqlitePool,
    user_id: i64,
    created_by: i64,
) -> AppResult<(String, DateTime<Utc>)> {
    issue_for(pool, user_id, created_by, LIFETIME_HOURS).await
}

async fn issue_for(
    pool: &SqlitePool,
    user_id: i64,
    created_by: i64,
    hours: i64,
) -> AppResult<(String, DateTime<Utc>)> {
    let code = auth::new_code();
    let now = Utc::now();
    let expires = now + Duration::hours(hours);

    withdraw(pool, user_id).await?;
    sqlx::query(
        "INSERT INTO password_reset (code_hash, user_id, created_by, created_at, expires_at)
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(auth::hash_code(&code))
    .bind(user_id)
    .bind(created_by)
    .bind(now.stamp())
    .bind(expires.stamp())
    .execute(pool)
    .await?;
    Ok((code, expires))
}

/// The account a forgotten-password request names, by its username or its
/// confirmed address, with the address to send the link to. Only a confirmed
/// address can receive one, so typing someone else's name sends nothing to
/// anyone but them; a switched-off account gets nothing.
pub async fn mailable(pool: &SqlitePool, who: &str) -> AppResult<Option<(i64, String)>> {
    Ok(sqlx::query_as(
        "SELECT id, email FROM app_user
          WHERE disabled = 0 AND email IS NOT NULL AND email_verified_at IS NOT NULL
            AND (username = ?1 COLLATE NOCASE
                 OR (instr(?1, '@') > 0 AND lower(email) = lower(?1)))
          ORDER BY username = ?1 COLLATE NOCASE DESC
          LIMIT 1",
    )
    .bind(who.trim())
    .fetch_optional(pool)
    .await?)
}

/// A link the account asked for itself, to be emailed: it lasts an hour and
/// replaces any it had.
pub async fn issue_mailed(pool: &SqlitePool, user_id: i64) -> AppResult<String> {
    Ok(issue_for(pool, user_id, user_id, MAILED_HOURS).await?.0)
}

/// Where an administrator's reset link can go: the confirmed address of an
/// account that is switched on. `None` for an account with no such address.
pub async fn sendable(pool: &SqlitePool, user_id: i64) -> AppResult<Option<String>> {
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT email FROM app_user
          WHERE id = ? AND disabled = 0
            AND email IS NOT NULL AND email_verified_at IS NOT NULL",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(email,)| email))
}

/// A link an administrator has sent to the account's own address: it lasts
/// a day and replaces any the account had. Only the email carries the code.
pub async fn issue_sent(pool: &SqlitePool, user_id: i64, by: i64) -> AppResult<String> {
    Ok(issue_for(pool, user_id, by, SENT_HOURS).await?.0)
}

pub fn subject() -> String {
    format!("Reset your {} password", crate::brand::NAME)
}

/// The email that carries a link asked for with Forgot password.
pub fn letter(base: &str, code: &str) -> crate::mail::Letter {
    crate::mail::Letter {
        heading: "Reset your password".into(),
        paragraphs: vec![
            "Someone asked to reset the password for your account. Pick a new one \
             with the button below; every device will be signed out."
                .into(),
        ],
        button: Some(("Reset password".into(), format!("{base}/reset?code={code}"))),
        footnote: Some(
            "The link works once, for an hour. If you did not ask, ignore this email: \
             your password stays as it is."
                .into(),
        ),
        ..Default::default()
    }
}

/// The email that carries a link an administrator had sent. It names the
/// account, since whoever reads it may not remember which name they took.
pub fn letter_sent(base: &str, code: &str, username: &str) -> crate::mail::Letter {
    crate::mail::Letter {
        heading: "Set a new password".into(),
        paragraphs: vec![format!(
            "An administrator sent you this link to set a new password for the account \
             {username}. Pick one with the button below; every device will be signed out."
        )],
        button: Some((
            "Set a new password".into(),
            format!("{base}/reset?code={code}"),
        )),
        footnote: Some(
            "The link works once, for a day. If you did not ask, ignore this email: \
             your password stays as it is."
                .into(),
        ),
        ..Default::default()
    }
}

/// A link for the owner, for the one case no administrator can help with. Only
/// reachable from a shell on the server, which is what proves it is the owner.
pub async fn issue_for_owner(pool: &SqlitePool) -> AppResult<Option<(String, DateTime<Utc>)>> {
    // The first owner, when there are several: the one who set the instance up.
    let owner: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM app_user WHERE role = ? ORDER BY id LIMIT 1")
            .bind(Role::Owner.as_db())
            .fetch_optional(pool)
            .await?;
    match owner {
        Some((id,)) => Ok(Some(issue(pool, id, id).await?)),
        None => Ok(None),
    }
}

/// Drop any link an account still has open: its password or role changed since
/// the link was made, so it no longer says what it did.
pub async fn withdraw(pool: &SqlitePool, user_id: i64) -> AppResult<()> {
    sqlx::query("DELETE FROM password_reset WHERE user_id = ? AND used_at IS NULL")
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Spend a code on a new password, signing out every device of that account.
/// `None` for a code that is unknown, used or expired, or whose account has been
/// switched off, which the caller answers alike. Otherwise the account's name.
///
/// The password is hashed first, so a bad code costs what a good one does.
/// Marking the code used is the statement that checks it, so two people using
/// one link at the same moment cannot both change the password.
pub async fn redeem(
    pool: &SqlitePool,
    code: &str,
    new_password: &str,
) -> AppResult<Option<String>> {
    let password_hash = auth::hash_password(new_password)?;
    let code_hash = auth::hash_code(code);
    let now = Utc::now().stamp();

    let mut tx = pool.begin().await?;
    let claimed = sqlx::query(
        "UPDATE password_reset SET used_at = ?
          WHERE code_hash = ? AND used_at IS NULL AND expires_at > ?
            AND user_id IN (SELECT id FROM app_user WHERE disabled = 0)",
    )
    .bind(&now)
    .bind(&code_hash)
    .bind(&now)
    .execute(&mut *tx)
    .await?;
    if claimed.rows_affected() != 1 {
        return Ok(None);
    }

    let (user_id,): (i64,) =
        sqlx::query_as("SELECT user_id FROM password_reset WHERE code_hash = ?")
            .bind(&code_hash)
            .fetch_one(&mut *tx)
            .await?;
    let (username,): (String,) = sqlx::query_as("SELECT username FROM app_user WHERE id = ?")
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query("UPDATE app_user SET password_hash = ? WHERE id = ?")
        .bind(&password_hash)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    // A reset is what someone does after losing the account to somebody
    // else, so what signs in without the password goes with the sessions:
    // the extension's tokens.
    for sql in [
        "DELETE FROM session WHERE user_id = ?",
        "DELETE FROM api_token WHERE user_id = ?",
    ] {
        sqlx::query(sql).bind(user_id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(Some(username))
}

/// Links past their expiry, used or not, are of no use to anyone.
pub async fn purge_expired(pool: &SqlitePool) -> AppResult<u64> {
    let gone = sqlx::query("DELETE FROM password_reset WHERE expires_at < ?")
        .bind(Utc::now().stamp())
        .execute(pool)
        .await?;
    Ok(gone.rows_affected())
}
