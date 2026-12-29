//! What each account is told inside Frog: the Notifications page and the
//! bell's count.
//!
//! Every event is written here at the moment Frog decides to tell someone,
//! the same moment a push goes out, so the page works for anyone who never
//! switched push on and nothing is told twice (`ref_key`). Which kinds an
//! account wants is one small setting (`app_setting` key `notify_kinds`),
//! and a kind switched off is neither written here nor pushed. Any kind
//! that is pushed can also be emailed (`notify_email`, every kind off until
//! the account switches one on), when the server has a mail relay.

use crate::clock::Stamp;
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::error::AppResult;

/// How long a notification is kept.
pub const KEEP_DAYS: i64 = 90;

/// `app_setting` key holding which kinds the account wants.
const KINDS_KEY: &str = "notify_kinds";
/// `app_setting` key holding which kinds are also emailed.
const EMAIL_KEY: &str = "notify_email";

/// A recommendation to you.
pub const RECOMMENDATION: &str = "recommendation";
/// Someone added a title you recommended to them. Quiet: never pushed.
pub const ADDED: &str = "added";
/// New episodes of a show you follow.
pub const EPISODE: &str = "episode";
/// A film you follow, out today.
pub const FILM: &str = "film";
/// A badge given to you.
pub const BADGE: &str = "badge";
/// Frog itself was updated.
pub const UPDATE: &str = "update";
/// Something went wrong on the server. Administrators only.
pub const OPS: &str = "ops";
/// Someone says you watched something with them.
pub const TOGETHER: &str = "together";
/// The weekly digest (`crate::digest`).
pub const DIGEST: &str = "digest";
/// A countdown: a week to go, the day before, and out (`crate::events`).
pub const EVENT: &str = "event";
/// Someone started following you (`crate::follows`).
pub const FOLLOW: &str = "follow";
/// Someone asks to follow you. It needs an answer, so no switch covers it.
pub const FOLLOW_REQUEST: &str = "follow_request";
/// Someone let you follow them.
pub const FOLLOW_ACCEPTED: &str = "follow_accepted";
/// An account was reported (`crate::privacy`). Administrators and moderators only.
pub const REPORT: &str = "report";
/// The moderators warn you about something (`crate::admin::warn`). No
/// setting covers it, so it is always told.
pub const WARNING: &str = "warning";

/// The kinds an account can switch off, each covering push and the page.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Wants {
    /// Off also takes the account out of everyone's Recommend list.
    pub recommendations: bool,
    /// New episodes and films.
    pub releases: bool,
    pub badges: bool,
    pub updates: bool,
    /// Off also takes the account out of everyone's "Watched with" list.
    pub together: bool,
    /// Monday's line about the week.
    pub digest: bool,
    /// Countdowns to the big ones.
    pub events: bool,
    /// Someone new following you.
    pub follows: bool,
}

impl Default for Wants {
    fn default() -> Self {
        Self {
            recommendations: true,
            releases: true,
            badges: true,
            updates: true,
            together: true,
            digest: true,
            events: true,
            follows: true,
        }
    }
}

impl Wants {
    /// Whether this account wants to hear about a kind at all.
    pub fn allows(&self, kind: &str) -> bool {
        match kind {
            RECOMMENDATION | ADDED => self.recommendations,
            EPISODE | FILM => self.releases,
            BADGE => self.badges,
            UPDATE => self.updates,
            TOGETHER => self.together,
            DIGEST => self.digest,
            EVENT => self.events,
            FOLLOW | FOLLOW_ACCEPTED => self.follows,
            _ => true,
        }
    }

    /// Every kind off: what an account emails until it chooses.
    pub fn none() -> Self {
        Self {
            recommendations: false,
            releases: false,
            badges: false,
            updates: false,
            together: false,
            digest: false,
            events: false,
            follows: false,
        }
    }

    /// Whether a kind is emailed. Strict where `allows` is lenient: a kind
    /// the account cannot choose is never emailed, and neither is an update,
    /// which is a line on the Notifications page and nothing more.
    pub fn emails(&self, kind: &str) -> bool {
        match kind {
            RECOMMENDATION => self.recommendations,
            EPISODE | FILM => self.releases,
            BADGE => self.badges,
            TOGETHER => self.together,
            DIGEST => self.digest,
            EVENT => self.events,
            FOLLOW | FOLLOW_REQUEST | FOLLOW_ACCEPTED => self.follows,
            _ => false,
        }
    }
}

/// What the account wants, every kind on until it says otherwise.
pub async fn wants(pool: &SqlitePool, user_id: i64) -> AppResult<Wants> {
    read_kinds(pool, user_id, KINDS_KEY, Wants::default()).await
}

/// Which kinds the account also has emailed, none until it chooses.
pub async fn emails(pool: &SqlitePool, user_id: i64) -> AppResult<Wants> {
    read_kinds(pool, user_id, EMAIL_KEY, Wants::none()).await
}

pub async fn set_emails(pool: &SqlitePool, user_id: i64, emails: &Wants) -> AppResult<()> {
    write_kinds(pool, user_id, EMAIL_KEY, emails).await
}

async fn read_kinds(pool: &SqlitePool, user_id: i64, key: &str, base: Wants) -> AppResult<Wants> {
    let raw: Option<(String,)> =
        sqlx::query_as("SELECT value FROM app_setting WHERE user_id = ? AND key = ?")
            .bind(user_id)
            .bind(key)
            .fetch_optional(pool)
            .await?;
    // A field missing from an older save keeps its default.
    let mut out = serde_json::to_value(base).unwrap_or(Value::Null);
    if let Some(saved) = raw.and_then(|(v,)| serde_json::from_str::<Value>(&v).ok()) {
        if let (Some(base), Some(saved)) = (out.as_object_mut(), saved.as_object()) {
            for (k, v) in saved {
                if base.contains_key(k) && v.is_boolean() {
                    base.insert(k.clone(), v.clone());
                }
            }
        }
    }
    Ok(serde_json::from_value(out).unwrap_or(base))
}

pub async fn set_wants(pool: &SqlitePool, user_id: i64, wants: &Wants) -> AppResult<()> {
    write_kinds(pool, user_id, KINDS_KEY, wants).await
}

async fn write_kinds(pool: &SqlitePool, user_id: i64, key: &str, wants: &Wants) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO app_setting (user_id, key, value, updated_at) VALUES (?, ?, ?, ?)
         ON CONFLICT (user_id, key) DO UPDATE SET
            value = excluded.value, updated_at = excluded.updated_at",
    )
    .bind(user_id)
    .bind(key)
    .bind(serde_json::to_string(wants).unwrap_or_default())
    .bind(Utc::now().stamp())
    .execute(pool)
    .await?;
    Ok(())
}

/// One thing to tell one account.
#[derive(Debug, Default, Clone)]
pub struct Event<'a> {
    pub kind: &'a str,
    pub title_id: Option<i64>,
    pub actor_id: Option<i64>,
    pub payload: Value,
    /// Whatever makes this event itself: the same key is written once.
    pub ref_key: Option<String>,
}

/// Write an event to one account's page, when it wants that kind. Says
/// whether a row was written: false for a kind switched off or an event
/// already there.
pub async fn record(pool: &SqlitePool, user_id: i64, event: &Event<'_>) -> AppResult<bool> {
    if !wants(pool, user_id).await?.allows(event.kind) {
        return Ok(false);
    }
    let written = sqlx::query(
        "INSERT OR IGNORE INTO notification
            (user_id, kind, title_id, actor_id, payload, ref_key, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(user_id)
    .bind(event.kind)
    .bind(event.title_id)
    .bind(event.actor_id)
    .bind(event.payload.to_string())
    .bind(&event.ref_key)
    .bind(Utc::now().stamp())
    .execute(pool)
    .await?
    .rows_affected();
    Ok(written > 0)
}

/// Write an event and, when it is new and the account wants it, push it to
/// every browser the account subscribed. The push goes behind the request:
/// a slow push service never holds up whoever caused it.
pub async fn tell(
    state: &crate::state::AppState,
    user_id: i64,
    event: &Event<'_>,
    push: Option<Value>,
) -> AppResult<bool> {
    let written = record(&state.pool, user_id, event).await?;
    if let (true, Some(payload)) = (written, push) {
        email(state, user_id, event, &payload);
        let state = state.clone();
        tokio::spawn(async move {
            if let Err(e) = crate::push::broadcast(&state, user_id, &payload).await {
                tracing::warn!(error = %e, "a notification could not be pushed");
            }
        });
    }
    Ok(written)
}

/// Email what was just pushed, when the account asked for that kind by
/// email and the server can send mail. Behind the caller, like the push.
pub fn email(state: &crate::state::AppState, user_id: i64, event: &Event<'_>, push: &Value) {
    if state.mail.is_none() {
        return;
    }
    let state = state.clone();
    let about = About::of(event);
    let push = push.clone();
    tokio::spawn(async move {
        let sent = async {
            let Some(mail) = state.mail.clone() else {
                return Ok(());
            };
            if !emails(&state.pool, user_id).await?.emails(&about.kind) {
                return Ok(());
            }
            let address: Option<(String,)> = sqlx::query_as(
                "SELECT email FROM app_user
                  WHERE id = ? AND disabled = 0 AND email IS NOT NULL
                    AND email_verified_at IS NOT NULL",
            )
            .bind(user_id)
            .fetch_optional(&state.pool)
            .await?;
            let Some((address,)) = address else {
                return Ok(());
            };
            let (subject, letter) = dressed(&state, user_id, &about, &push).await;
            mail.send(&address, &subject, &letter).await
        };
        if let Err(e) = sent.await {
            tracing::warn!(error = %e, "a notification could not be emailed");
        }
    });
}

/// What an email needs to know about its event, kept past the request.
#[derive(Debug, Clone)]
struct About {
    kind: String,
    title_id: Option<i64>,
    actor_id: Option<i64>,
    /// The badge a badge notification is drawn with.
    badge_id: Option<i64>,
    /// How many episodes a release names.
    count: i64,
}

impl About {
    fn of(event: &Event<'_>) -> Self {
        let number = |k: &str| event.payload.get(k).and_then(Value::as_i64);
        Self {
            kind: event.kind.to_string(),
            title_id: event.title_id,
            actor_id: event.actor_id,
            badge_id: number("badge_id"),
            count: number("count").unwrap_or(1),
        }
    }
}

/// The email for an event: the push's words, a subject that says what
/// happened, the title's cover, and the person or badge it is about. A
/// picture that cannot be had leaves the email without it, never unsent.
async fn dressed(
    state: &crate::state::AppState,
    user_id: i64,
    about: &About,
    push: &Value,
) -> (String, crate::mail::Letter) {
    let (mut subject, mut letter) = letter(push);
    let pool = &state.pool;
    let title = match about.title_id {
        Some(id) => crate::catalog::get_title(pool, id).await.ok(),
        None => None,
    };
    let who = match about.actor_id {
        Some(id) => person(pool, id).await,
        None => None,
    };
    if let Some(title) = &title {
        letter.cover = cover(state, title.poster_path.as_deref()).await;
        if about.kind == RECOMMENDATION {
            if let Some(line) = title
                .overview
                .as_deref()
                .and_then(|o| shortened(o, ABOUT_CHARS))
            {
                letter.paragraphs.push(line);
            }
        }
    }
    letter.face = match (about.kind.as_str(), &who) {
        (FOLLOW | FOLLOW_REQUEST | FOLLOW_ACCEPTED | TOGETHER, Some((username, _))) => {
            face(pool, user_id, username).await
        }
        (BADGE, _) => match about.badge_id {
            Some(id) => badge(pool, id).await,
            None => None,
        },
        _ => None,
    };
    if let Some(better) = subject_for(
        &about.kind,
        title.as_ref().map(|t| t.name.as_str()),
        who.as_ref().map(|(_, shown)| shown.as_str()),
        about.count,
    ) {
        subject = better;
    }
    (subject, letter)
}

/// How long a title's description runs in a recommendation's email.
const ABOUT_CHARS: usize = 220;

/// What a subject says where the push's title alone would be a bare name in
/// a list of mail. None keeps the push's title.
pub fn subject_for(
    kind: &str,
    title: Option<&str>,
    who: Option<&str>,
    count: i64,
) -> Option<String> {
    match (kind, title, who) {
        (RECOMMENDATION, Some(title), Some(who)) => Some(format!("{who} recommends {title}")),
        (TOGETHER, Some(title), Some(who)) => Some(format!("{who} watched {title} with you")),
        (EPISODE, Some(title), _) if count > 1 => Some(format!("{count} new episodes of {title}")),
        (EPISODE, Some(title), _) => Some(format!("New episode of {title}")),
        (FILM, Some(title), _) => Some(format!("{title} is out today")),
        _ => None,
    }
}

/// A description cut to about `max` characters, at a word, with an
/// ellipsis when anything was left out.
pub fn shortened(text: &str, max: usize) -> Option<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return None;
    }
    if text.chars().count() <= max {
        return Some(text);
    }
    let cut: String = text.chars().take(max).collect();
    let cut = match cut.rfind(' ') {
        Some(at) => &cut[..at],
        None => cut.as_str(),
    };
    Some(format!(
        "{}…",
        cut.trim_end_matches(|c: char| c.is_ascii_punctuation())
    ))
}

/// (username, the name shown) of an account.
async fn person(pool: &SqlitePool, id: i64) -> Option<(String, String)> {
    sqlx::query_as(
        "SELECT username, COALESCE(NULLIF(TRIM(display_name), ''), username)
           FROM app_user WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
}

/// A title's cover, at twice the size the email draws it.
async fn cover(
    state: &crate::state::AppState,
    poster: Option<&str>,
) -> Option<crate::mail::Picture> {
    let (mime, bytes) = crate::images::cached_image(state, "w342", poster?)
        .await
        .map_err(|e| tracing::debug!(error = %e, "a cover was left out of an email"))
        .ok()?;
    Some(crate::mail::Picture {
        bytes,
        mime,
        round: false,
    })
}

/// Someone's picture, only when `viewer` may see their profile: the email
/// shows no more than the site would.
async fn face(pool: &SqlitePool, viewer: i64, username: &str) -> Option<crate::mail::Picture> {
    let (id, ..) = crate::profiles::visible(pool, viewer, username)
        .await
        .ok()?;
    let (mime, bytes): (String, Vec<u8>) =
        sqlx::query_as("SELECT mime, bytes FROM user_image WHERE user_id = ? AND kind = 'avatar'")
            .bind(id)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten()?;
    Some(crate::mail::Picture {
        bytes,
        mime,
        round: true,
    })
}

/// A badge as it is drawn, small.
async fn badge(pool: &SqlitePool, id: i64) -> Option<crate::mail::Picture> {
    let (bytes, _) = crate::badges::picture(pool, id, crate::badges::Size::Small)
        .await
        .ok()
        .flatten()?;
    Some(crate::mail::Picture {
        bytes,
        mime: "image/png".into(),
        round: false,
    })
}

/// Why the email came and where to stop it, with that page's address when
/// the server knows its own: stopping has to be as easy as it was to ask.
fn stop_line(name: &str, app: Option<&str>) -> String {
    let choose = format!(
        "You get this email because you asked for it. Choose which emails {name} \
         sends in Settings, under Notifications"
    );
    match app {
        Some(app) => format!("{choose}: {}/settings#account", app.trim_end_matches('/')),
        None => format!("{choose}."),
    }
}

/// A pushed notification as an email: its title as the subject and
/// heading, its line as the text, and a button to where it leads when the
/// server knows its own address. `dressed` adds the pictures.
pub fn letter(push: &Value) -> (String, crate::mail::Letter) {
    let name = crate::brand::NAME;
    let said = |k: &str| push.get(k).and_then(Value::as_str).unwrap_or_default();
    let title = match said("title") {
        "" => name.to_string(),
        t => t.to_string(),
    };
    let body = said("body");
    let app = crate::brand::links().app.clone();
    let button = app.as_deref().map(|app| {
        let path = match said("url") {
            "" => "/notifications",
            p => p,
        };
        (
            format!("Open {name}"),
            format!("{}{path}", app.trim_end_matches('/')),
        )
    });
    let letter = crate::mail::Letter {
        heading: title.clone(),
        paragraphs: if body.is_empty() {
            Vec::new()
        } else {
            vec![body.to_string()]
        },
        button,
        footnote: Some(stop_line(name, app.as_deref())),
        ..Default::default()
    };
    (title, letter)
}

/// A push's picture, as the service worker fetches it: the wide one, else
/// the poster.
pub fn picture(wide: Option<&str>, poster: Option<&str>) -> Option<String> {
    wide.or(poster).map(|p| format!("/img/w780{p}"))
}

/// Take one event back off an account's page, by its key: a recommendation
/// sent again is told afresh, at the top, rather than twice.
pub async fn forget(pool: &SqlitePool, user_id: i64, ref_key: &str) -> AppResult<()> {
    sqlx::query("DELETE FROM notification WHERE user_id = ? AND ref_key = ?")
        .bind(user_id)
        .bind(ref_key)
        .execute(pool)
        .await?;
    Ok(())
}

/// (id, kind, created_at, read_at, payload, title id, title name, title kind,
///  poster, actor username, actor display name, actor has a picture,
///  the title's status in this library)
type FeedRow = (
    i64,
    String,
    String,
    Option<String>,
    String,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<bool>,
    Option<String>,
);

/// The newest page of an account's notifications, before `before` (an id)
/// when given.
pub async fn list(
    pool: &SqlitePool,
    user_id: i64,
    before: Option<i64>,
    limit: i64,
) -> AppResult<Vec<Value>> {
    let rows: Vec<FeedRow> = sqlx::query_as(
        "SELECT n.id, n.kind, n.created_at, n.read_at, n.payload,
                t.id, t.name, t.kind, t.poster_path,
                u.username, u.display_name,
                CASE WHEN u.id IS NULL THEN NULL ELSE EXISTS (
                    SELECT 1 FROM user_image i WHERE i.user_id = u.id AND i.kind = 'avatar')
                END,
                (SELECT l.status FROM library_entry l
                  WHERE l.user_id = n.user_id AND l.title_id = n.title_id)
           FROM notification n
           LEFT JOIN title t ON t.id = n.title_id
           LEFT JOIN app_user u ON u.id = n.actor_id AND u.disabled = 0
          WHERE n.user_id = ?1 AND n.removed_at IS NULL AND (?2 IS NULL OR n.id < ?2)
          ORDER BY n.id DESC
          LIMIT ?3",
    )
    .bind(user_id)
    .bind(before)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                id,
                kind,
                created_at,
                read_at,
                payload,
                title_id,
                title_name,
                title_kind,
                poster,
                username,
                display_name,
                avatar,
                status,
            )| {
                json!({
                    "id": id,
                    "kind": kind,
                    "created_at": created_at,
                    "read": read_at.is_some(),
                    "payload": serde_json::from_str::<Value>(&payload).unwrap_or(Value::Null),
                    "title": title_id.map(|id| json!({
                        "id": id, "name": title_name, "kind": title_kind, "poster_path": poster,
                        "status": status,
                    })),
                    "actor": username.map(|username| json!({
                        "username": username,
                        "display_name": display_name,
                        "avatar": avatar.unwrap_or(false),
                    })),
                })
            },
        )
        .collect())
}

/// How many of an account's notifications it has not seen.
pub async fn unread(pool: &SqlitePool, user_id: i64) -> AppResult<i64> {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM notification
              WHERE user_id = ? AND read_at IS NULL AND removed_at IS NULL",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok(n)
}

/// How long after a badge is given the app still celebrates it on opening.
const FRESH_BADGE_HOURS: i64 = 48;

/// The newest unread badge notification of the last two days, for the
/// app's achievement card: its id (the app shows each once), and its
/// payload with the picture and names.
pub async fn fresh_badge(pool: &SqlitePool, user_id: i64) -> AppResult<Option<Value>> {
    let since = (Utc::now() - Duration::hours(FRESH_BADGE_HOURS)).stamp();
    let row: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT id, payload, created_at FROM notification
          WHERE user_id = ? AND kind = ? AND read_at IS NULL AND removed_at IS NULL
            AND created_at >= ?
          ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(user_id)
    .bind(BADGE)
    .bind(&since)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id, payload, at)| {
        let payload: Value = serde_json::from_str(&payload).unwrap_or(Value::Null);
        json!({ "id": id, "at": at, "payload": payload })
    }))
}

/// Mark these as read, or every one when `ids` is empty.
pub async fn mark_read(pool: &SqlitePool, user_id: i64, ids: &[i64]) -> AppResult<()> {
    let now = Utc::now().stamp();
    if ids.is_empty() {
        sqlx::query("UPDATE notification SET read_at = ? WHERE user_id = ? AND read_at IS NULL")
            .bind(&now)
            .bind(user_id)
            .execute(pool)
            .await?;
        return Ok(());
    }
    for id in ids {
        sqlx::query(
            "UPDATE notification SET read_at = ?
              WHERE user_id = ? AND id = ? AND read_at IS NULL",
        )
        .bind(&now)
        .bind(user_id)
        .bind(id)
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// Take notifications off an account's page: one by id, or every one when
/// `id` is `None`. Says which went, for Undo. The rows stay, hidden, so the
/// same event is never written there again; a recommendation stays
/// answerable, since that lives on the recommendation itself.
pub async fn remove(pool: &SqlitePool, user_id: i64, id: Option<i64>) -> AppResult<Vec<i64>> {
    let rows: Vec<(i64,)> = sqlx::query_as(
        "UPDATE notification SET removed_at = ?1
          WHERE user_id = ?2 AND removed_at IS NULL AND (?3 IS NULL OR id = ?3)
          RETURNING id",
    )
    .bind(Utc::now().stamp())
    .bind(user_id)
    .bind(id)
    .fetch_all(pool)
    .await?;
    let mut ids: Vec<i64> = rows.into_iter().map(|r| r.0).collect();
    ids.sort_unstable();
    Ok(ids)
}

/// Undo of `remove`: these are back on the page as they were.
pub async fn restore(pool: &SqlitePool, user_id: i64, ids: &[i64]) -> AppResult<()> {
    sqlx::query(
        "UPDATE notification SET removed_at = NULL
          WHERE user_id = ? AND id IN (SELECT value FROM json_each(?))",
    )
    .bind(user_id)
    .bind(json!(ids).to_string())
    .execute(pool)
    .await?;
    Ok(())
}

/// Housekeeping: notifications older than `KEEP_DAYS` go, whoever's they are.
pub async fn trim(pool: &SqlitePool) -> AppResult<u64> {
    let cutoff = (Utc::now() - Duration::days(KEEP_DAYS)).stamp();
    Ok(sqlx::query("DELETE FROM notification WHERE created_at < ?")
        .bind(cutoff)
        .execute(pool)
        .await?
        .rows_affected())
}

/// Tell every account that was here before it that Frog is now `version`,
/// once per version. An account made today learns about the next one.
pub async fn note_update(pool: &SqlitePool, version: &str) -> AppResult<()> {
    let since = (Utc::now() - Duration::days(1)).stamp();
    let accounts: Vec<(i64,)> =
        sqlx::query_as("SELECT id FROM app_user WHERE disabled = 0 AND created_at < ?")
            .bind(since)
            .fetch_all(pool)
            .await?;
    for (user_id,) in accounts {
        record(
            pool,
            user_id,
            &Event {
                kind: UPDATE,
                payload: json!({ "version": version }),
                ref_key: Some(format!("update:{version}")),
                ..Default::default()
            },
        )
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_switch_covers_its_kinds_and_nothing_else() {
        let off = Wants {
            releases: false,
            ..Wants::default()
        };
        assert!(!off.allows(EPISODE));
        assert!(!off.allows(FILM));
        assert!(off.allows(RECOMMENDATION));
        assert!(off.allows(OPS), "administrators always hear of trouble");
        let quiet = Wants {
            recommendations: false,
            ..Wants::default()
        };
        assert!(
            !quiet.allows(ADDED),
            "a recommender's quiet line goes with it"
        );
    }

    #[test]
    fn nothing_is_emailed_until_chosen_and_never_a_kind_nobody_chose() {
        let none = Wants::none();
        for kind in [RECOMMENDATION, EPISODE, FILM, BADGE, UPDATE, FOLLOW, DIGEST] {
            assert!(!none.emails(kind), "{kind}");
        }
        let all = Wants::default();
        assert!(all.emails(FOLLOW));
        assert!(all.emails(EPISODE));
        assert!(!all.emails(OPS), "trouble on the server stays a push");
        assert!(!all.emails(UPDATE), "an update is only a line on the page");
        assert!(!all.emails(ADDED), "a quiet line is never emailed");
    }

    #[test]
    fn a_push_reads_as_an_email() {
        let (subject, said) = letter(&json!({
            "title": "Severance",
            "body": "New episode · S2 E1",
            "url": "/t/12",
        }));
        assert_eq!(subject, "Severance");
        assert_eq!(said.heading, "Severance");
        assert_eq!(said.paragraphs, ["New episode · S2 E1"]);
        assert!(said.text().contains("New episode"));
        let (subject, said) = letter(&json!({}));
        assert_eq!(subject, crate::brand::NAME);
        assert!(said.paragraphs.is_empty());
    }

    #[test]
    fn an_email_says_where_to_stop_it() {
        let with = stop_line("Frog", Some("https://frog.example/"));
        assert!(
            with.ends_with("Notifications: https://frog.example/settings#account"),
            "{with}"
        );
        assert!(stop_line("Frog", None).ends_with("under Notifications."));
    }

    #[test]
    fn a_subject_says_what_happened() {
        let says = |kind, who, count| subject_for(kind, Some("Severance"), who, count);
        assert_eq!(
            says(RECOMMENDATION, Some("Zjef"), 1).as_deref(),
            Some("Zjef recommends Severance")
        );
        assert_eq!(
            says(TOGETHER, Some("Zjef"), 1).as_deref(),
            Some("Zjef watched Severance with you")
        );
        assert_eq!(
            says(EPISODE, None, 1).as_deref(),
            Some("New episode of Severance")
        );
        assert_eq!(
            says(EPISODE, None, 3).as_deref(),
            Some("3 new episodes of Severance")
        );
        assert_eq!(
            says(FILM, None, 1).as_deref(),
            Some("Severance is out today")
        );
        assert_eq!(
            says(FOLLOW, Some("Zjef"), 1),
            None,
            "its title already says it"
        );
        assert_eq!(
            subject_for(RECOMMENDATION, Some("Severance"), None, 1),
            None
        );
    }

    #[test]
    fn a_description_is_cut_at_a_word() {
        assert_eq!(
            shortened("  Short  and\nsweet. ", 50).as_deref(),
            Some("Short and sweet.")
        );
        assert_eq!(shortened("", 50), None);
        let long =
            "Mark leads a team of office workers whose memories have been surgically divided.";
        let cut = shortened(long, 30).expect("cut");
        assert_eq!(cut, "Mark leads a team of office…");
        assert!(cut.chars().count() <= 31);
    }
}
