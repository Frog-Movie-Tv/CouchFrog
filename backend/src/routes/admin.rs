//! Running the instance: who has an account, what they may do, and how the
//! instance itself is doing. Everything here sits behind `AdminAuth`, or
//! `ModAuth` where a moderator has a part: reports, finding a member,
//! warning them, clearing a profile and switching an account off. What is
//! done is written down (`admin_log`).

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::admin;
use crate::admin_log::{self, Action};
use crate::auth::{self, AdminAuth, ModAuth, Role};
use crate::error::{AppError, AppResult};
use crate::reset;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct FindUsers {
    #[serde(default)]
    pub q: String,
}

/// Members as Administration lists them. A moderator finds people by name
/// alone and is not shown an email address.
pub async fn users(
    ModAuth(me): ModAuth,
    State(state): State<AppState>,
    Query(find): Query<FindUsers>,
) -> AppResult<Json<Value>> {
    let emails = me.is_admin();
    let rows = admin::users(&state.pool, &find.q, emails).await?;
    let users: Vec<Value> = rows
        .into_iter()
        .map(
            |(id, username, role, disabled, created_at, titles, last_sign_in, email, verified)| {
                let mut user = json!({
                    "id": id,
                    "username": username,
                    "role": role,
                    "disabled": disabled,
                    "created_at": created_at,
                    "titles": titles,
                    "last_sign_in": last_sign_in,
                });
                if emails {
                    user["email"] = json!(email);
                    user["verified"] = json!(verified);
                }
                user
            },
        )
        .collect();
    Ok(Json(json!({ "users": users })))
}

/// Take down someone's display name, bio and pictures: what an open site
/// needs when a profile says something it should not. The same rules as any
/// change to an account.
pub async fn clear_profile(
    ModAuth(me): ModAuth,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    let Some((target_role, _)) = admin::standing(&state.pool, id).await? else {
        return Err(AppError::NotFound("no such account".into()));
    };
    if id != me.user_id() && me.role() < Role::Owner {
        outranks(&me, target_role)?;
    }
    admin::clear_profile(&state.pool, id).await?;
    admin_log::note(
        &state.pool,
        me.user_id(),
        Action::ProfileCleared,
        Some(id),
        None,
    )
    .await;
    Ok(Json(json!({ "ok": true })))
}

/// Whether `me` stands above an account of that role: an owner over
/// everyone, an administrator over moderators and members, a moderator over
/// members.
fn outranks(me: &auth::Auth, target_role: Role) -> AppResult<()> {
    if me.role() == Role::Owner || target_role < me.role() {
        return Ok(());
    }
    Err(AppError::Forbidden(if target_role >= Role::Admin {
        "Only an owner can change an administrator.".into()
    } else {
        "Only an administrator can change a moderator.".into()
    }))
}

/// Whether `me` may act on the account `id`: never their own here (Settings
/// has that), never an owner's, and otherwise only one they outrank.
fn may_manage(me: &auth::Auth, id: i64, target_role: Role) -> AppResult<()> {
    if id == me.user_id() {
        return Err(AppError::BadRequest(
            "Change your own account from Settings.".into(),
        ));
    }
    if target_role == Role::Owner {
        return Err(AppError::Forbidden(
            "An owner's account cannot be changed.".into(),
        ));
    }
    outranks(me, target_role)
}

#[derive(Deserialize)]
pub struct WarnBody {
    pub message: String,
}

/// Tell a member what has to change (`admin::warn`).
pub async fn warn(
    ModAuth(me): ModAuth,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<WarnBody>,
) -> AppResult<Json<Value>> {
    let Some((target_role, _)) = admin::standing(&state.pool, id).await? else {
        return Err(AppError::NotFound("no such account".into()));
    };
    may_manage(&me, id, target_role)?;
    admin::warn(&state, id, &body.message).await?;
    admin_log::note(
        &state.pool,
        me.user_id(),
        Action::Warned,
        Some(id),
        Some(body.message.trim()),
    )
    .await;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct NewEmail {
    pub email: String,
}

/// Give an account an email address, or another one. It counts as confirmed
/// on the administrator's word (`signup::vouched`), so a reset link can go
/// to it: this is for someone locked out of an account that had no address,
/// or one they can no longer read. Any reset link still open is withdrawn,
/// and the address the account had is told.
pub async fn set_email(
    AdminAuth(me): AdminAuth,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<NewEmail>,
) -> AppResult<Json<Value>> {
    let Some((target_role, _)) = admin::standing(&state.pool, id).await? else {
        return Err(AppError::NotFound("no such account".into()));
    };
    may_manage(&me, id, target_role)?;

    let email = crate::signup::check_email(&body.email)?;
    if crate::signup::email_taken(&state.pool, &email, Some(id)).await? {
        return Err(AppError::BadRequest(
            "That email already has an account.".into(),
        ));
    }
    let (before, was_confirmed) = crate::signup::email_of(&state.pool, id).await?;
    crate::signup::vouched(&state.pool, id, &email).await?;
    reset::withdraw(&state.pool, id).await?;
    admin_log::note(&state.pool, me.user_id(), Action::EmailSet, Some(id), None).await;

    // Behind the answer: a slow relay must not hold the administrator up, and
    // the old address may no longer exist at all.
    let moved = before.filter(|old| was_confirmed && !old.eq_ignore_ascii_case(&email));
    if let (Some(old), Some(mail)) = (moved, state.mail.clone()) {
        let username = admin::username(&state.pool, id).await?.unwrap_or_default();
        let to = email.clone();
        tokio::spawn(async move {
            let letter = crate::signup::moved_letter(&username, &to);
            if let Err(e) = mail
                .send(&old, "Your email address was changed", &letter)
                .await
            {
                tracing::warn!(error = %e, "the old address could not be told");
            }
        });
    }
    Ok(Json(json!({ "id": id, "email": email, "verified": true })))
}

/// Send an account a link to set a new password, to its own confirmed
/// address. The administrator learns only that it went: the link is in the
/// email and nowhere else. Four emails an hour to one account, the same
/// count Forgot password keeps.
pub async fn send_reset(
    AdminAuth(me): AdminAuth,
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    let Some((target_role, disabled)) = admin::standing(&state.pool, id).await? else {
        return Err(AppError::NotFound("no such account".into()));
    };
    may_manage(&me, id, target_role)?;
    let Some(mail) = state.mail.clone() else {
        return Err(AppError::BadRequest(
            "Passwords are reset by email, which is not set up here.".into(),
        ));
    };
    if disabled {
        return Err(AppError::BadRequest(
            "This account is switched off. Switch it on first.".into(),
        ));
    }
    let Some(email) = reset::sendable(&state.pool, id).await? else {
        return Err(AppError::BadRequest(
            "This account has no confirmed email. Give it one first.".into(),
        ));
    };
    state
        .emails
        .admit(&crate::throttle::email_keys(id))
        .map_err(|_| {
            AppError::BadRequest(
                "That is enough emails to this account for now. Try again in an hour.".into(),
            )
        })?;

    let username = admin::username(&state.pool, id).await?.unwrap_or_default();
    let base = crate::seo::origin(&headers);
    let code = reset::issue_sent(&state.pool, id, me.user_id()).await?;
    // Waited for, unlike Forgot password: the administrator should know
    // whether it went, and there is no account to keep secret from them.
    if let Err(e) = mail
        .send(
            &email,
            &reset::subject(),
            &reset::letter_sent(&base, &code, &username),
        )
        .await
    {
        reset::withdraw(&state.pool, id).await?;
        tracing::warn!(error = %e, "an administrator's reset email did not go");
        return Err(AppError::BadRequest(
            "The email could not be sent. Try again in a moment.".into(),
        ));
    }
    admin_log::note(&state.pool, me.user_id(), Action::ResetSent, Some(id), None).await;
    Ok(Json(json!({ "sent": true, "email": email })))
}

#[derive(Deserialize)]
pub struct UserPatch {
    /// owner | admin | moderator | user. Only an owner sets a role.
    pub role: Option<String>,
    pub disabled: Option<bool>,
}

/// Change someone's role or switch their account off.
///
/// Nobody changes themselves here (that is how an instance ends up with no
/// administrator or owner). Only an owner sets a role, and an owner's account
/// takes no other change: no administrator touches it, and no owner switches
/// another off. An administrator switches moderators and members off, a
/// moderator members.
pub async fn update_user(
    ModAuth(me): ModAuth,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(patch): Json<UserPatch>,
) -> AppResult<Json<Value>> {
    if id == me.user_id() {
        return Err(AppError::BadRequest(
            "Change your own account from Settings.".into(),
        ));
    }
    let Some((target_role, was_off)) = admin::standing(&state.pool, id).await? else {
        return Err(AppError::NotFound("no such account".into()));
    };
    if target_role == Role::Owner && (me.role() < Role::Owner || patch.disabled.is_some()) {
        return Err(AppError::Forbidden(
            "An owner's account cannot be changed.".into(),
        ));
    }
    outranks(&me, target_role)?;

    if let Some(role) = &patch.role {
        let role = match role.as_str() {
            "owner" => Role::Owner,
            "admin" => Role::Admin,
            "moderator" => Role::Moderator,
            "user" => Role::User,
            _ => {
                return Err(AppError::BadRequest(
                    "role must be owner, admin, moderator or user".into(),
                ))
            }
        };
        if role != target_role && me.role() < Role::Owner {
            return Err(AppError::Forbidden(
                "Only an owner can change someone's role.".into(),
            ));
        }
        if role != target_role {
            admin::set_role(&state.pool, id, role).await?;
            admin_log::note(
                &state.pool,
                me.user_id(),
                Action::Role,
                Some(id),
                Some(role.as_db()),
            )
            .await;
        }
    }

    if let Some(disabled) = patch.disabled {
        admin::set_disabled(&state.pool, id, disabled).await?;
        // Sign-in checks the flag on every request anyway; dropping the sessions
        // as well means the devices list never shows a session that cannot work.
        if disabled {
            auth::destroy_sessions_for(&state.pool, id, None).await?;
        }
        if disabled != was_off {
            let action = if disabled {
                Action::SwitchedOff
            } else {
                Action::SwitchedOn
            };
            admin_log::note(&state.pool, me.user_id(), action, Some(id), None).await;
        }
    }

    // A link made for one role must not outlive it, and one for a switched-off
    // account has nothing left to open.
    if patch.role.is_some() || patch.disabled.is_some() {
        reset::withdraw(&state.pool, id).await?;
    }

    let (role, disabled) = admin::standing(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::NotFound("no such account".into()))?;
    Ok(Json(
        json!({ "id": id, "role": role.as_db(), "disabled": disabled }),
    ))
}

/// Remove someone from this Frog for good: their library, diary, shelves,
/// settings and sessions all go with the account (the foreign keys cascade).
///
/// The same rules as changing an account: never yourself (Settings has that),
/// never an owner, and only an owner removes an administrator.
pub async fn delete_user(
    AdminAuth(me): AdminAuth,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    if id == me.user_id() {
        return Err(AppError::BadRequest(
            "Delete your own account from Settings.".into(),
        ));
    }
    let Some((target_role, _)) = admin::standing(&state.pool, id).await? else {
        return Err(AppError::NotFound("no such account".into()));
    };
    if target_role == Role::Owner {
        return Err(AppError::Forbidden(
            "An owner's account cannot be deleted.".into(),
        ));
    }
    outranks(&me, target_role)?;

    let username = admin::username(&state.pool, id).await?;
    auth::destroy_sessions_for(&state.pool, id, None).await?;
    admin::delete_account(&state.pool, id).await?;
    admin_log::note(
        &state.pool,
        me.user_id(),
        Action::Deleted,
        None,
        username.as_deref(),
    )
    .await;
    Ok(Json(json!({ "ok": true })))
}

/// How the instance is doing: version, space used, and the last backup the
/// server's backup script recorded next to the database.
pub async fn instance(
    AdminAuth(_): AdminAuth,
    State(state): State<AppState>,
) -> AppResult<Json<Value>> {
    let f = admin::figures(&state.pool).await?;
    let (titles, films, shows, manga, books, comics) = f.titles;

    Ok(Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "database_bytes": f.database_bytes,
        "accounts": f.accounts,
        "titles": { "all": titles, "films": films, "shows": shows, "manga": manga, "books": books, "comics": comics },
        "last_backup": last_backup(&state.config.database_url),
    })))
}

/// What the server's own jobs last did: backups, updates, rollbacks. Written
/// by the deploy scripts beside the database; see `crate::ops`.
pub async fn server(
    AdminAuth(_): AdminAuth,
    State(state): State<AppState>,
) -> AppResult<Json<Value>> {
    let events = crate::ops::read(&state.config.database_url);
    let mut out = crate::ops::summary(&events);
    out["recorded"] = json!(!events.is_empty());
    out["scripts_current"] = json!(crate::ops::scripts_current(
        &events,
        crate::ops::release_scripts()
    ));
    Ok(Json(out))
}

/// `deploy/backup.sh` writes `last-backup` beside the database after every
/// snapshot: one line, `<UTC time> <label> <pushed|local>`. Running without
/// the deploy scripts there is simply no file.
pub fn last_backup(database_url: &str) -> Option<Value> {
    let path = crate::db::sqlite_path(database_url)?;
    let file = std::path::Path::new(&path).parent()?.join("last-backup");
    let text = std::fs::read_to_string(file).ok()?;
    let mut parts = text.split_whitespace();
    let at = parts.next()?.to_string();
    let label = parts.next().unwrap_or("").to_string();
    let pushed = parts.next() == Some("pushed");
    Some(json!({ "at": at, "label": label, "pushed": pushed }))
}

/// Every report about an account, open ones first.
pub async fn reports(ModAuth(_): ModAuth, State(state): State<AppState>) -> AppResult<Json<Value>> {
    let reports = crate::privacy::reports(&state.pool).await?;
    Ok(Json(json!({ "reports": reports })))
}

#[derive(Deserialize)]
pub struct HandledBody {
    handled: bool,
}

/// Mark a report dealt with, or open it again.
pub async fn set_report(
    ModAuth(me): ModAuth,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<HandledBody>,
) -> AppResult<Json<Value>> {
    let about = crate::privacy::set_handled(&state.pool, id, body.handled).await?;
    let action = if body.handled {
        Action::ReportHandled
    } else {
        Action::ReportOpened
    };
    admin_log::note(&state.pool, me.user_id(), action, Some(about), None).await;
    Ok(Json(json!({ "handled": body.handled })))
}

#[derive(Deserialize)]
pub struct LogPage {
    /// The last line already read; none for the newest.
    pub before: Option<i64>,
}

/// What administrators and moderators did, newest first.
pub async fn log(
    AdminAuth(_): AdminAuth,
    State(state): State<AppState>,
    Query(at): Query<LogPage>,
) -> AppResult<Json<Value>> {
    let (lines, more) = admin_log::page(&state.pool, at.before).await?;
    Ok(Json(json!({ "lines": lines, "more": more })))
}

#[derive(Deserialize)]
pub struct AnnouncementBody {
    pub text: String,
    /// When it comes down by itself; none to leave it up.
    pub ends_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Put an announcement over every page, in place of the one that is up.
pub async fn announce(
    AdminAuth(me): AdminAuth,
    State(state): State<AppState>,
    Json(body): Json<AnnouncementBody>,
) -> AppResult<Json<Value>> {
    let notice = crate::site_notice::publish(&state.pool, &body.text, body.ends_at).await?;
    admin_log::note(
        &state.pool,
        me.user_id(),
        Action::Announced,
        None,
        Some(&notice.text),
    )
    .await;
    Ok(Json(json!({ "announcement": notice })))
}

pub async fn take_down_announcement(
    AdminAuth(me): AdminAuth,
    State(state): State<AppState>,
) -> AppResult<Json<Value>> {
    if crate::site_notice::take_down(&state.pool).await? {
        let action = Action::AnnouncementRemoved;
        admin_log::note(&state.pool, me.user_id(), action, None, None).await;
    }
    Ok(Json(json!({ "announcement": null })))
}

/// Where new accounts may not come from.
pub async fn blocks(
    AdminAuth(_): AdminAuth,
    State(state): State<AppState>,
) -> AppResult<Json<Value>> {
    let blocks = crate::sign_up_blocks::all(&state.pool).await?;
    Ok(Json(json!({ "blocks": blocks })))
}

#[derive(Deserialize)]
pub struct BlockBody {
    /// A domain or a network address, as typed.
    pub value: String,
}

pub async fn add_block(
    AdminAuth(me): AdminAuth,
    State(state): State<AppState>,
    Json(body): Json<BlockBody>,
) -> AppResult<Json<Value>> {
    let block = crate::sign_up_blocks::add(&state.pool, &body.value).await?;
    admin_log::note(
        &state.pool,
        me.user_id(),
        Action::SignUpsBlocked,
        None,
        Some(&block.value),
    )
    .await;
    Ok(Json(json!({ "block": block })))
}

pub async fn remove_block(
    AdminAuth(me): AdminAuth,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    if let Some(value) = crate::sign_up_blocks::remove(&state.pool, id).await? {
        let action = Action::SignUpsAllowed;
        admin_log::note(&state.pool, me.user_id(), action, None, Some(&value)).await;
    }
    Ok(Json(json!({ "ok": true })))
}
