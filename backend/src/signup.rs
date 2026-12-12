//! Who may make an account, now that anyone can, and confirming their email.
//!
//! Sign-up is open to the internet, so it asks four things of a new account:
//! a name nobody could take for the site's own (`reserved`), an email that is
//! not one of the addresses that delete themselves (`check_email`), a passed
//! Cloudflare Turnstile check when the server has a key (`human`), and few
//! enough sign-ups from one address (`AppState::sign_ups`). The email is then
//! confirmed by a link; until it is, nobody else sees the account
//! (`store::shown_to` and the pickers read only confirmed accounts).
//!
//! Every account has a confirmed address on a server that sends mail. One
//! without (from before sign-up opened, or made at setup) or still waiting
//! on its link is held (`hold`): it may read, give or confirm an address and
//! sign out, and `Auth` refuses anything else it asks to change.
//!
//! A link is 128 random bits, kept as its SHA-256 like sessions and reset
//! links, works once and lasts two days. Without a mail relay (`mail.rs`) no
//! link can be sent, so the address counts as confirmed at once.

use crate::clock::Stamp;
use chrono::{Duration, Utc};
use serde_json::Value;
use sqlx::SqlitePool;

use crate::auth::{hash_code, new_code};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::timing::Timed;

/// How long a confirmation link works.
const LINK_HOURS: i64 = 48;

/// The longest address SMTP carries.
const EMAIL_MAX: usize = 254;

/// Names that would read as the site speaking, compared folded (case, spaces,
/// dots, dashes and underscores out). Anything with the brand's name or an
/// office in it is taken too (`reserved`).
const RESERVED: &[&str] = &[
    "about",
    "abuse",
    "account",
    "admin",
    "administrator",
    "airing",
    "anonymous",
    "api",
    "app",
    "calendar",
    "couchfrog",
    "everyone",
    "frog",
    "guest",
    "help",
    "home",
    "info",
    "join",
    "library",
    "login",
    "mail",
    "moderator",
    "noreply",
    "null",
    "official",
    "owner",
    "postmaster",
    "privacy",
    "root",
    "search",
    "security",
    "settings",
    "signin",
    "signup",
    "staff",
    "status",
    "support",
    "system",
    "team",
    "terms",
    "undefined",
    "webmaster",
    "www",
];

/// Words that make any name read as official, wherever they sit in it.
const RESERVED_PARTS: &[&str] = &["admin", "couchfrog", "moderator", "official", "support"];

/// Mail services whose addresses delete themselves within the hour, so an
/// account made with one can never be reached again. The common ones; a
/// complete list runs to thousands and changes weekly, and this is only one
/// of four things that keep sign-up honest.
const DISPOSABLE: &[&str] = &[
    "10minutemail.com",
    "10minutemail.net",
    "20minutemail.com",
    "33mail.com",
    "anonbox.net",
    "burnermail.io",
    "byom.de",
    "deadaddress.com",
    "discard.email",
    "dispostable.com",
    "dropmail.me",
    "emailondeck.com",
    "fakeinbox.com",
    "fakemail.net",
    "getairmail.com",
    "getnada.com",
    "guerrillamail.biz",
    "guerrillamail.com",
    "guerrillamail.de",
    "guerrillamail.info",
    "guerrillamail.net",
    "guerrillamail.org",
    "guerrillamailblock.com",
    "harakirimail.com",
    "inboxbear.com",
    "incognitomail.org",
    "jetable.org",
    "mail-temp.com",
    "mailcatch.com",
    "maildrop.cc",
    "mailinator.com",
    "mailinator.net",
    "mailnesia.com",
    "mailpoof.com",
    "mailsac.com",
    "mintemail.com",
    "moakt.com",
    "mohmal.com",
    "mytemp.email",
    "mytrashmail.com",
    "nada.email",
    "sharklasers.com",
    "spam4.me",
    "spambox.us",
    "spamgourmet.com",
    "temp-mail.io",
    "temp-mail.org",
    "tempail.com",
    "tempinbox.com",
    "tempmail.com",
    "tempmail.dev",
    "tempmail.net",
    "tempmailo.com",
    "tempr.email",
    "throwawaymail.com",
    "trash-mail.com",
    "trashmail.com",
    "trashmail.de",
    "trashmail.net",
    "wegwerfmail.de",
    "yopmail.com",
    "yopmail.fr",
    "yopmail.net",
];

/// A name with its case and the characters people use to dodge a list taken out.
fn folded(name: &str) -> String {
    crate::text::fold(name)
        .chars()
        .filter(|c| !matches!(c, ' ' | '.' | '-' | '_'))
        .collect()
}

/// Whether a new account may not take this name.
pub fn reserved(name: &str) -> bool {
    let name = folded(name);
    RESERVED.contains(&name.as_str()) || RESERVED_PARTS.iter().any(|part| name.contains(part))
}

/// The address as it is kept: trimmed, its domain lower-cased. Refused when
/// it is no address at all, or one that deletes itself.
pub fn check_email(raw: &str) -> AppResult<String> {
    let email = raw.trim();
    let bad = || AppError::BadRequest("That email address does not look right.".into());
    if email.is_empty() || email.len() > EMAIL_MAX || email.chars().any(char::is_whitespace) {
        return Err(bad());
    }
    let (local, domain) = email.rsplit_once('@').ok_or_else(bad)?;
    let domain = domain.to_ascii_lowercase();
    let labels: Vec<&str> = domain.split('.').collect();
    if local.is_empty()
        || local.contains('@')
        || labels.len() < 2
        || labels.iter().any(|l| l.is_empty())
        || labels.last().is_some_and(|tld| tld.len() < 2)
    {
        return Err(bad());
    }
    if DISPOSABLE
        .iter()
        .any(|d| domain == *d || domain.ends_with(&format!(".{d}")))
    {
        return Err(AppError::BadRequest(
            "Use an address you keep: this one deletes itself.".into(),
        ));
    }
    Ok(format!("{local}@{domain}"))
}

/// Whether Turnstile says a person is at the keyboard. Without a key on the
/// server there is no check. A Cloudflare that cannot be reached lets the
/// request through, logged: sign-up stays open on a bad day, and the address
/// limit still holds.
pub async fn human(state: &AppState, token: Option<&str>, client: &str) -> AppResult<()> {
    let Some(turnstile) = &state.config.turnstile else {
        return Ok(());
    };
    let token = token.map(str::trim).unwrap_or("");
    let failed = || AppError::BadRequest("The check did not pass. Try it again.".into());
    if token.is_empty() || token.len() > 2048 {
        return Err(failed());
    }
    let answer = state
        .http
        .post(&turnstile.verify_url)
        .form(&[
            ("secret", turnstile.secret.as_str()),
            ("response", token),
            ("remoteip", client),
        ])
        .timed("turnstile")
        .await;
    match answer {
        Ok(res) => match res.json::<Value>().await {
            Ok(body) if body["success"] == Value::Bool(true) => Ok(()),
            Ok(_) => Err(failed()),
            Err(e) => {
                tracing::warn!(error = %e, "turnstile answered something unreadable");
                Ok(())
            }
        },
        Err(e) => {
            tracing::warn!(error = %e, "turnstile not reached");
            Ok(())
        }
    }
}

/// Whether an address is already some other account's, as typed or not.
pub async fn email_taken(pool: &SqlitePool, email: &str, except: Option<i64>) -> AppResult<bool> {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM app_user WHERE lower(email) = lower(?) AND id <> COALESCE(?, 0)",
    )
    .bind(email)
    .bind(except)
    .fetch_one(pool)
    .await?;
    Ok(n > 0)
}

/// Ask the account to confirm `email`, replacing any link it had. Answers
/// whether an email went out: without a relay the address is confirmed here.
/// `base` is the site's own address, for the link.
pub async fn start(state: &AppState, user_id: i64, email: &str, base: &str) -> AppResult<bool> {
    let Some(mail) = &state.mail else {
        confirmed(&state.pool, user_id, email).await?;
        return Ok(false);
    };
    let code = new_code();
    let now = Utc::now();
    sqlx::query(
        "INSERT INTO email_verification (code_hash, user_id, email, created_at, expires_at)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (user_id) DO UPDATE SET
            code_hash = excluded.code_hash, email = excluded.email,
            created_at = excluded.created_at, expires_at = excluded.expires_at",
    )
    .bind(hash_code(&code))
    .bind(user_id)
    .bind(email)
    .bind(now.stamp())
    .bind((now + Duration::hours(LINK_HOURS)).stamp())
    .execute(&state.pool)
    .await?;
    let name = crate::brand::NAME;
    let letter = crate::mail::Letter {
        heading: "Confirm your email".into(),
        paragraphs: vec![format!(
            "Welcome to {name}. One click and your account is ready: films, shows, \
             anime, manga and books, all in one place."
        )],
        button: Some(("Confirm email".into(), format!("{base}/verify?code={code}"))),
        footnote: Some(
            "The link works for two days. If you did not make an account, ignore this \
             email and nothing happens."
                .into(),
        ),
        ..Default::default()
    };
    mail.send(email, &format!("Confirm your email for {name}"), &letter)
        .await?;
    Ok(true)
}

/// An address an administrator gave an account, kept as confirmed on their
/// word. The person it is for cannot confirm it themselves: this is for
/// someone locked out, and a reset link only goes to a confirmed address.
/// Whoever opens that link is who reads the mailbox, which is the proof a
/// confirmation link would have asked for.
pub async fn vouched(pool: &SqlitePool, user_id: i64, email: &str) -> AppResult<()> {
    confirmed(pool, user_id, email).await
}

/// What the address an account had is told when an administrator gives it
/// another: the one person who would know it was not them.
pub fn moved_letter(username: &str, to: &str) -> crate::mail::Letter {
    crate::mail::Letter {
        heading: "Your email address was changed".into(),
        paragraphs: vec![format!(
            "An administrator changed the email address of the account {username} to {to}. \
             Mail about that account goes there from now on."
        )],
        footnote: Some("If you did not ask for this, tell whoever runs the site.".into()),
        ..Default::default()
    }
}

/// The account's address is its own: kept, and anything waiting cleared.
async fn confirmed(pool: &SqlitePool, user_id: i64, email: &str) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE app_user SET email = ?, email_verified_at = ? WHERE id = ?")
        .bind(email)
        .bind(Utc::now().stamp())
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM email_verification WHERE user_id = ?")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Spend a confirmation link, answering the address it confirmed. One
/// answer for every way a code can be wrong, so nothing is learnt by trying.
pub async fn confirm(pool: &SqlitePool, code: &str) -> AppResult<String> {
    let row: Option<(i64, String)> = sqlx::query_as(
        "SELECT user_id, email FROM email_verification WHERE code_hash = ? AND expires_at > ?",
    )
    .bind(hash_code(code.trim()))
    .bind(Utc::now().stamp())
    .fetch_optional(pool)
    .await?;
    let Some((user_id, email)) = row else {
        return Err(AppError::Forbidden(
            "That link has been used already, or it has expired.".into(),
        ));
    };
    if email_taken(pool, &email, Some(user_id)).await? {
        return Err(AppError::Conflict(
            "Another account has confirmed that address since.".into(),
        ));
    }
    confirmed(pool, user_id, &email).await?;
    Ok(email)
}

/// Links past their two days, whoever they were for.
pub async fn purge_expired(pool: &SqlitePool) -> AppResult<u64> {
    let gone = sqlx::query("DELETE FROM email_verification WHERE expires_at <= ?")
        .bind(Utc::now().stamp())
        .execute(pool)
        .await?;
    Ok(gone.rows_affected())
}

/// The account's address, and whether it is confirmed.
pub async fn email_of(pool: &SqlitePool, user_id: i64) -> AppResult<(Option<String>, bool)> {
    let row: Option<(Option<String>, Option<String>)> =
        sqlx::query_as("SELECT email, email_verified_at FROM app_user WHERE id = ?")
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
    Ok(row
        .map(|(email, at)| (email, at.is_some()))
        .unwrap_or((None, false)))
}

/// An address waiting on its link, for Settings to say so.
pub async fn pending_email(pool: &SqlitePool, user_id: i64) -> AppResult<Option<String>> {
    let row: Option<(String,)> =
        sqlx::query_as("SELECT email FROM email_verification WHERE user_id = ? AND expires_at > ?")
            .bind(user_id)
            .bind(Utc::now().stamp())
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(e,)| e))
}

/// What an account still owes before it may change anything: an address
/// (`Add`), or opening the link sent to one (`Confirm`, naming it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hold {
    Add,
    Confirm(String),
}

/// The rule on plain values. Without a relay nothing is owed: no link could
/// go, so an owner made at setup keeps working on a laptop. A confirmed
/// address owes nothing, even with a new one waiting, since the old one holds
/// until then. Accounts from before sign-up opened count as confirmed with no
/// address at all, so the address itself is checked, not only the mark.
pub fn owed(
    relay: bool,
    email: Option<String>,
    verified: bool,
    waiting: Option<String>,
) -> Option<Hold> {
    if !relay || (email.is_some() && verified) {
        return None;
    }
    Some(waiting.or(email).map_or(Hold::Add, Hold::Confirm))
}

/// What this account owes (`owed`), read from the database.
pub async fn hold(state: &AppState, user_id: i64) -> AppResult<Option<Hold>> {
    if state.mail.is_none() {
        return Ok(None);
    }
    let (email, verified) = email_of(&state.pool, user_id).await?;
    if email.is_some() && verified {
        return Ok(None);
    }
    let waiting = pending_email(&state.pool, user_id).await?;
    Ok(owed(true, email, verified, waiting))
}

/// A new account's address, kept before it is confirmed so nobody else can
/// sign up with it meanwhile.
pub async fn keep_unconfirmed(pool: &SqlitePool, user_id: i64, email: &str) -> AppResult<()> {
    sqlx::query("UPDATE app_user SET email = ?, email_verified_at = NULL WHERE id = ?")
        .bind(email)
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_site_s_own_names_are_kept_back() {
        for name in [
            "admin",
            "Admin",
            "ad.min",
            "Support",
            "couch_frog",
            "CouchFrogFan",
            "the-official-one",
            "status",
        ] {
            assert!(reserved(name), "{name}");
        }
        for name in ["mihai", "zjef", "frogger", "statusquo", "apiary"] {
            assert!(!reserved(name), "{name}");
        }
    }

    #[test]
    fn an_address_is_checked_and_kept_with_its_domain_lower_cased() {
        assert_eq!(
            check_email("  Someone@Example.COM ").unwrap(),
            "Someone@example.com"
        );
        for bad in [
            "",
            "someone",
            "someone@",
            "@example.com",
            "some one@example.com",
            "someone@example",
            "someone@example.c",
            "someone@.com",
        ] {
            assert!(check_email(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_account_owes_a_confirmed_address_only_where_mail_goes() {
        let a = || Some("a@example.com".to_string());
        let b = || Some("b@example.com".to_string());
        // From before sign-up: marked confirmed, no address.
        assert_eq!(owed(true, None, true, None), Some(Hold::Add));
        assert_eq!(
            owed(true, None, true, a()),
            Some(Hold::Confirm("a@example.com".into()))
        );
        // Just signed up, link on its way or expired.
        assert_eq!(
            owed(true, a(), false, a()),
            Some(Hold::Confirm("a@example.com".into()))
        );
        assert_eq!(
            owed(true, a(), false, None),
            Some(Hold::Confirm("a@example.com".into()))
        );
        // Confirmed, whatever else waits.
        assert_eq!(owed(true, a(), true, None), None);
        assert_eq!(owed(true, a(), true, b()), None);
        // No relay, nothing owed.
        assert_eq!(owed(false, None, true, None), None);
        assert_eq!(owed(false, a(), false, None), None);
    }

    #[test]
    fn an_address_that_deletes_itself_is_refused() {
        assert!(check_email("x@mailinator.com").is_err());
        assert!(check_email("x@eu.yopmail.com").is_err());
        assert!(check_email("x@notmailinator.com").is_ok());
    }
}
