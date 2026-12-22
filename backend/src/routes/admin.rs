//! Running the instance: who has an account, what they may do, and how the
//! instance itself is doing. Everything here sits behind `AdminAuth`.

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::admin;
use crate::auth::{self, AdminAuth, Role};
use crate::dbview;
use crate::error::{AppError, AppResult};
use crate::reset;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct FindUsers {
    #[serde(default)]
    pub q: String,
}

pub async fn users(
    AdminAuth(_): AdminAuth,
    State(state): State<AppState>,
    Query(find): Query<FindUsers>,
) -> AppResult<Json<Value>> {
    let rows = admin::users(&state.pool, &find.q).await?;
    let users: Vec<Value> = rows
        .into_iter()
        .map(
            |(id, username, role, disabled, created_at, titles, last_sign_in, email, verified)| {
                json!({
                    "id": id,
                    "username": username,
                    "role": role,
                    "disabled": disabled,
                    "created_at": created_at,
                    "titles": titles,
                    "last_sign_in": last_sign_in,
                    "email": email,
                    "verified": verified,
                })
            },
        )
        .collect();
    Ok(Json(json!({ "users": users })))
}

/// Take down someone's display name, bio and pictures: what an open site's
/// administrator needs when a profile says something it should not. The
/// same rules as any change to an account.
pub async fn clear_profile(
    AdminAuth(me): AdminAuth,
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    let Some((target_role, _)) = admin::standing(&state.pool, id).await? else {
        return Err(AppError::NotFound("no such account".into()));
    };
    if id != me.user_id() && target_role >= me.role() && me.role() < Role::Owner {
        return Err(AppError::Forbidden(
            "Only the owner can change an administrator.".into(),
        ));
    }
    admin::clear_profile(&state.pool, id).await?;
    tracing::info!(
        cleared = id,
        by = me.user_id(),
        "profile cleared by an administrator"
    );
    Ok(Json(json!({ "ok": true })))
}

/// Whether `me` may change how the account `id` gets in: never their own
/// here (Settings has that), never an owner's, and an administrator's only
/// as an owner.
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
    if target_role == Role::Admin && me.role() < Role::Owner {
        return Err(AppError::Forbidden(
            "Only an owner can change an administrator.".into(),
        ));
    }
    Ok(())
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
    tracing::info!(
        account = id,
        by = me.user_id(),
        "email set by an administrator"
    );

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
    tracing::info!(
        account = id,
        by = me.user_id(),
        "reset link sent by an administrator"
    );
    Ok(Json(json!({ "sent": true, "email": email })))
}

#[derive(Deserialize)]
pub struct UserPatch {
    /// owner | admin | user. Only an owner makes another owner.
    pub role: Option<String>,
    pub disabled: Option<bool>,
}

/// Change someone's role or switch their account off.
///
/// Nobody changes themselves here (that is how an instance ends up with no
/// administrator or owner). Only an owner makes or unmakes administrators and
/// owners, and an owner's account takes no other change: no administrator
/// touches it, and no owner switches another off. An administrator manages
/// ordinary accounts.
pub async fn update_user(
    AdminAuth(me): AdminAuth,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(patch): Json<UserPatch>,
) -> AppResult<Json<Value>> {
    if id == me.user_id() {
        return Err(AppError::BadRequest(
            "Change your own account from Settings.".into(),
        ));
    }
    let Some((target_role, _)) = admin::standing(&state.pool, id).await? else {
        return Err(AppError::NotFound("no such account".into()));
    };
    if target_role == Role::Owner && (me.role() < Role::Owner || patch.disabled.is_some()) {
        return Err(AppError::Forbidden(
            "An owner's account cannot be changed.".into(),
        ));
    }
    if target_role == Role::Admin && me.role() < Role::Owner {
        return Err(AppError::Forbidden(
            "Only an owner can change an administrator.".into(),
        ));
    }

    if let Some(role) = &patch.role {
        let role = match role.as_str() {
            "owner" => Role::Owner,
            "admin" => Role::Admin,
            "user" => Role::User,
            _ => {
                return Err(AppError::BadRequest(
                    "role must be owner, admin or user".into(),
                ))
            }
        };
        if role != target_role && me.role() < Role::Owner {
            return Err(AppError::Forbidden(
                "Only an owner can make or remove administrators.".into(),
            ));
        }
        admin::set_role(&state.pool, id, role).await?;
    }

    if let Some(disabled) = patch.disabled {
        admin::set_disabled(&state.pool, id, disabled).await?;
        // Sign-in checks the flag on every request anyway; dropping the sessions
        // as well means the devices list never shows a session that cannot work.
        if disabled {
            auth::destroy_sessions_for(&state.pool, id, None).await?;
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
/// never the owner, and only the owner removes an administrator.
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
            "The owner's account cannot be deleted.".into(),
        ));
    }
    if target_role == Role::Admin && me.role() < Role::Owner {
        return Err(AppError::Forbidden(
            "Only the owner can delete an administrator.".into(),
        ));
    }

    auth::destroy_sessions_for(&state.pool, id, None).await?;
    admin::delete_account(&state.pool, id).await?;
    tracing::info!(
        deleted = id,
        by = me.user_id(),
        "account deleted by an administrator"
    );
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
        "storage": f.storage,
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

/// Administration → Database: every table with its rows and size.
pub async fn db_tables(
    AdminAuth(me): AdminAuth,
    State(state): State<AppState>,
) -> AppResult<Json<Value>> {
    tracing::info!(admin = me.user_id(), "database: tables listed");
    let mut conn = dbview::reader(&state.config.database_url).await?;
    let tables = dbview::tables(&mut conn).await?;
    Ok(Json(json!({ "tables": tables })))
}

#[derive(Deserialize)]
pub struct TableQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    pub sort: Option<String>,
    /// asc | desc
    pub dir: Option<String>,
    pub q: Option<String>,
}

/// One page of a table, read only, with its secrets kept back.
pub async fn db_table(
    AdminAuth(me): AdminAuth,
    State(state): State<AppState>,
    Path(name): Path<String>,
    Query(q): Query<TableQuery>,
) -> AppResult<Json<Value>> {
    let descending = match q.dir.as_deref() {
        None | Some("asc") => false,
        Some("desc") => true,
        Some(_) => return Err(AppError::BadRequest("Sort up or down.".into())),
    };
    tracing::info!(
        admin = me.user_id(),
        table = %name,
        page = q.page.unwrap_or(1),
        searched = q.q.as_deref().is_some_and(|t| !t.trim().is_empty()),
        "database: table read"
    );
    let mut conn = dbview::reader(&state.config.database_url).await?;
    let page = dbview::page(
        &mut conn,
        &name,
        dbview::Ask {
            page: q.page.unwrap_or(1),
            per_page: q.per_page.unwrap_or(dbview::PER_PAGE),
            sort: q.sort,
            descending,
            search: q.q,
        },
    )
    .await?
    .ok_or_else(|| AppError::NotFound("No such table.".into()))?;
    Ok(Json(json!(page)))
}

/// Every report about an account, open ones first.
pub async fn reports(
    AdminAuth(_): AdminAuth,
    State(state): State<AppState>,
) -> AppResult<Json<Value>> {
    let rows = crate::privacy::reports(&state.pool).await?;
    let reports: Vec<Value> = rows
        .into_iter()
        .map(|(id, from, about, reason, note, at, handled)| {
            json!({ "id": id, "from": from, "about": about, "reason": reason,
                    "note": note, "at": at, "handled_at": handled })
        })
        .collect();
    Ok(Json(json!({ "reports": reports })))
}

#[derive(Deserialize)]
pub struct HandledBody {
    handled: bool,
}

/// Mark a report dealt with, or open it again.
pub async fn set_report(
    AdminAuth(_): AdminAuth,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(body): Json<HandledBody>,
) -> AppResult<Json<Value>> {
    crate::privacy::set_handled(&state.pool, id, body.handled).await?;
    Ok(Json(json!({ "handled": body.handled })))
}
