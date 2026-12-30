use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use axum::Json;
use axum_extra::extract::cookie::CookieJar;
use serde::Deserialize;
use serde_json::json;

use crate::auth::{self as session, ClientAddr, Role};
use crate::error::{AppError, AppResult};
use crate::reset;
use crate::state::AppState;
use crate::store;
use crate::throttle;

#[derive(Deserialize)]
pub struct Credentials {
    pub username: String,
    pub password: String,
    /// Keep me signed in on this device. Off means a cookie that dies with
    /// the browser and a session the server forgets within a day.
    #[serde(default)]
    pub remember: bool,
    /// The six digits from an authenticator app, or a recovery code.
    #[serde(default)]
    pub code: Option<String>,
    /// Cloudflare Turnstile's answer, when the server asks for one.
    #[serde(default)]
    pub turnstile: Option<String>,
}

/// Signing up: the same fields, plus an email.
#[derive(Deserialize)]
pub struct Registration {
    #[serde(flatten)]
    pub credentials: Credentials,
    pub email: String,
}

#[derive(Deserialize)]
pub struct Confirmation {
    pub code: String,
}

/// True while the instance has no accounts at all, which is the only time the
/// setup screen is reachable.
pub async fn needs_setup(state: &AppState) -> AppResult<bool> {
    Ok(session::account_count(&state.pool).await? == 0)
}

/// The one endpoint the SvelteKit shell calls before anything else: it decides
/// between the setup screen, the login screen and the app.
pub async fn status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<impl IntoResponse> {
    let identity = match session::token_from_headers(&headers) {
        Some(token) => session::session_user(&state.pool, &token).await?,
        None => None,
    };

    // The profile picture's address, so the top bar draws it without asking
    // for a picture that is not there.
    let avatar = match &identity {
        Some(i) => session::avatar_changed_at(&state.pool, i.user_id)
            .await?
            .map(|at| store::picture_address(&i.username, "avatar", &at)),
        None => None,
    };

    let verified = match &identity {
        Some(i) => Some(crate::signup::email_of(&state.pool, i.user_id).await?.1),
        None => None,
    };
    // What the account owes before it may change anything: `{"email": null}`
    // for an address, `{"email": "…"}` for opening the link sent to it.
    let hold = match &identity {
        Some(i) => crate::signup::hold(&state, i.user_id)
            .await?
            .map(|h| match h {
                crate::signup::Hold::Add => json!({ "email": null }),
                crate::signup::Hold::Confirm(email) => json!({ "email": email }),
            }),
        None => None,
    };

    Ok(Json(json!({
        "needs_setup": needs_setup(&state).await?,
        "authenticated": identity.is_some(),
        "verified": verified,
        "hold": hold,
        // Public by design: the browser draws the check with it.
        "turnstile": state.config.turnstile.as_ref().map(|t| t.site_key.clone()),
        // Whether Forgot password can email a link: the only way to reset one.
        "mail": state.mail.is_some(),
        "links": crate::brand::links(),
        "avatar": avatar,
        "username": identity.as_ref().map(|i| i.username.clone()),
        "role": identity.as_ref().map(|i| i.role),
        "is_admin": identity.as_ref().is_some_and(|i| i.role >= Role::Admin),
        // Whether Administration has anything for them: reports and members.
        "is_moderator": identity.as_ref().is_some_and(|i| i.role >= Role::Moderator),
        "announcement": crate::site_notice::current(&state.pool).await?,
        "tmdb_configured": state.tmdb.is_configured(),
        // The country a title's page answers this viewer for, and what it
        // would be with nothing chosen in Settings.
        "region": crate::region::of(
            &state,
            identity.as_ref().map_or(crate::auth::NOBODY, |i| i.user_id),
            &headers,
        )
        .await,
        "region_auto": crate::region::pick(None, crate::region::seen(&headers), state.tmdb.region()),
        "version": env!("CARGO_PKG_VERSION"),
    })))
}

/// First-run account creation, which makes the owner. Closed for good the
/// moment any account exists; everyone after the owner signs up.
pub async fn setup(
    State(state): State<AppState>,
    jar: CookieJar,
    headers: HeaderMap,
    Json(body): Json<Credentials>,
) -> AppResult<impl IntoResponse> {
    if !needs_setup(&state).await? {
        return Err(AppError::Conflict(
            "this instance already has an account".into(),
        ));
    }
    validate(&body)?;

    let user_id = create_account(&state, &body.username, &body.password, Role::Owner).await?;
    issue(state, jar, headers, user_id, true).await
}

/// Anyone may make an account: a name, an email and a password. What keeps
/// that from being abused is in `signup.rs`: reserved names, addresses that
/// delete themselves, Turnstile, and five sign-ups an hour from one address.
/// The account is signed in at once; until its email is confirmed nobody
/// else sees it.
pub async fn signup(
    State(state): State<AppState>,
    jar: CookieJar,
    headers: HeaderMap,
    ClientAddr(peer): ClientAddr,
    Json(body): Json<Registration>,
) -> AppResult<impl IntoResponse> {
    if needs_setup(&state).await? {
        return Err(AppError::Conflict(
            "This instance needs its owner first.".into(),
        ));
    }
    let client = session::client_key(&headers, peer);
    validate(&body.credentials)?;
    if crate::signup::reserved(&body.credentials.username) {
        return Err(AppError::BadRequest(
            "That username is kept for the site itself. Pick another.".into(),
        ));
    }
    let email = crate::signup::check_email(&body.email)?;
    crate::sign_up_blocks::check_address(&state.pool, &client).await?;
    crate::sign_up_blocks::check_domain(&state.pool, &email).await?;
    crate::signup::human(&state, body.credentials.turnstile.as_deref(), &client).await?;
    state
        .sign_ups
        .admit(&throttle::sign_up_keys(&client))
        .map_err(session::too_many_tries)?;
    if crate::signup::email_taken(&state.pool, &email, None).await? {
        return Err(AppError::Conflict(
            "That email already has an account. Sign in instead.".into(),
        ));
    }

    let user_id = create_account(
        &state,
        &body.credentials.username,
        &body.credentials.password,
        Role::User,
    )
    .await?;
    crate::signup::keep_unconfirmed(&state.pool, user_id, &email).await?;
    // The account exists either way; a relay having a bad minute only means
    // the link is asked for again from Settings.
    let base = crate::seo::origin(&headers);
    let verify = match crate::signup::start(&state, user_id, &email, &base).await {
        Ok(sent) => sent,
        Err(e) => {
            tracing::warn!(error = %e, "the confirmation email did not go");
            true
        }
    };
    let (jar, _) = issue(state, jar, headers, user_id, body.credentials.remember).await?;
    Ok((jar, Json(json!({ "ok": true, "verify": verify }))))
}

/// The link from a confirmation email. Public, since it may be opened on
/// another device; the code alone says whose address it is, and tries are
/// throttled by address like a reset link's.
pub async fn verify(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientAddr(peer): ClientAddr,
    Json(body): Json<Confirmation>,
) -> AppResult<Json<serde_json::Value>> {
    let client = session::client_key(&headers, peer);
    let keys = throttle::reset_keys(&client);
    state
        .reset_failures
        .admit(&keys)
        .map_err(session::too_many_tries)?;
    let email = crate::signup::confirm(&state.pool, &body.code).await?;
    state.reset_failures.release(&keys);
    Ok(Json(json!({ "ok": true, "email": email })))
}

pub async fn login(
    State(state): State<AppState>,
    jar: CookieJar,
    headers: HeaderMap,
    ClientAddr(peer): ClientAddr,
    Json(body): Json<Credentials>,
) -> AppResult<impl IntoResponse> {
    // Nothing about a name this long is worth keeping, and no account has one.
    if session::sign_in_name_too_long(&body.username) {
        return Err(AppError::WrongCredentials);
    }

    let client = session::client_key(&headers, peer);
    crate::signup::human(&state, body.turnstile.as_deref(), &client).await?;
    let keys = throttle::sign_in_keys(&body.username, &client);

    state
        .login_failures
        .admit(&keys)
        .map_err(session::too_many_tries)?;

    // NOCASE so signing in is not a spelling test, and one row per username.
    let row = session::sign_in_row(&state.pool, &body.username).await?;

    // Same message whichever part was wrong: never leak which usernames exist.
    // The password work happens either way, so the answer takes as long for a
    // name nobody has as for a real one.
    let Some((user_id, _, hash, totp_secret, disabled)) = row else {
        session::spend_password_work(&body.password);
        return Err(AppError::WrongCredentials);
    };
    if !session::verify_password(&body.password, &hash) {
        return Err(AppError::WrongCredentials);
    }
    if disabled != 0 {
        state.login_failures.release(&keys);
        return Err(AppError::Forbidden(
            "This account has been turned off. Ask an administrator.".into(),
        ));
    }

    if let Some(secret) = totp_secret {
        let code = body.code.as_deref().map(str::trim).unwrap_or("");
        if code.is_empty() {
            // Not a failure: the password was right and the app asks next.
            state.login_failures.release(&keys);
            return Err(AppError::TwoFactor(
                "Enter the code from your authenticator app.".into(),
            ));
        }
        if !crate::two_factor::second_factor_ok(&state.pool, user_id, &secret, code).await? {
            return Err(AppError::TwoFactor("That code didn't work.".into()));
        }
    }

    // The account's count goes; the address only gets this try back. Cleared
    // whole, one sign-in to an account of your own bought eight more guesses
    // at everyone else's.
    state.login_failures.clear(&keys[..1]);
    state.login_failures.release(&keys[1..]);
    issue(state, jar, headers, user_id, body.remember).await
}

#[derive(Deserialize)]
pub struct Forgotten {
    /// A username or a confirmed email address.
    pub who: String,
    #[serde(default)]
    pub turnstile: Option<String>,
}

/// Ask for a reset link by email. The answer is the same whether or not the
/// account exists, and the email goes out after the answer, so neither the
/// words nor the time say who has an account here. Five asks an hour from one
/// address, and four emails an hour to one account.
pub async fn forgot_password(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientAddr(peer): ClientAddr,
    Json(body): Json<Forgotten>,
) -> AppResult<Json<serde_json::Value>> {
    let Some(mail) = state.mail.clone() else {
        return Err(AppError::BadRequest(
            "Passwords are reset by email, which is not set up here.".into(),
        ));
    };
    if body.who.trim().is_empty() || session::sign_in_name_too_long(&body.who) {
        return Err(AppError::BadRequest("Enter your username or email.".into()));
    }
    let client = session::client_key(&headers, peer);
    crate::signup::human(&state, body.turnstile.as_deref(), &client).await?;
    state
        .sign_ups
        .admit(&throttle::forgot_keys(&client))
        .map_err(session::too_many_tries)?;

    if let Some((user_id, email)) = reset::mailable(&state.pool, &body.who).await? {
        if state.emails.admit(&throttle::email_keys(user_id)).is_ok() {
            let base = crate::seo::origin(&headers);
            let pool = state.pool.clone();
            tokio::spawn(async move {
                let sent = async {
                    let code = reset::issue_mailed(&pool, user_id).await?;
                    mail.send(&email, &reset::subject(), &reset::letter(&base, &code))
                        .await
                };
                match sent.await {
                    Ok(()) => tracing::info!(account = user_id, "reset link emailed"),
                    Err(e) => tracing::warn!(error = %e, "the reset email did not go"),
                }
            });
        }
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct ResetBody {
    pub code: String,
    pub password: String,
}

/// Set a new password with a reset link.
///
/// Public, because the person using it cannot sign in. What keeps that safe:
/// the code is 128 random bits, only its hash is stored, it works once and
/// expires, and attempts are throttled by address. Every way a code can be wrong
/// gets one answer, after the same password work, so this says nothing about
/// which codes exist or who they are for. Nothing is signed in here: the person
/// signs in with the new password, which is also where two-factor asks.
pub async fn reset_password(
    State(state): State<AppState>,
    headers: HeaderMap,
    ClientAddr(peer): ClientAddr,
    Json(body): Json<ResetBody>,
) -> AppResult<impl IntoResponse> {
    let client = session::client_key(&headers, peer);
    let keys = throttle::reset_keys(&client);
    state
        .reset_failures
        .admit(&keys)
        .map_err(session::too_many_tries)?;

    // Says nothing about the code, so it can come first and costs no try.
    if !session::password_long_enough(&body.password) {
        state.reset_failures.release(&keys);
        return Err(AppError::BadRequest(
            "password needs at least 8 characters".into(),
        ));
    }

    let Some(username) = reset::redeem(&state.pool, &body.code, &body.password).await? else {
        return Err(AppError::Forbidden(
            "That link has been used already, or it has expired.".into(),
        ));
    };
    state.reset_failures.release(&keys);
    // Whoever forgot a password has usually just used up their tries.
    state
        .login_failures
        .clear(&throttle::sign_in_keys(&username, &client));
    tracing::info!("a password was changed with a reset link");
    Ok(Json(json!({ "ok": true })))
}

pub async fn logout(State(state): State<AppState>, jar: CookieJar) -> AppResult<impl IntoResponse> {
    if let Some(c) = jar.get(session::COOKIE_NAME) {
        session::destroy_session(&state.pool, c.value()).await?;
    }
    let jar = jar.add(session::clear_cookie(state.config.secure_cookies));
    Ok((jar, Json(json!({ "ok": true }))))
}

async fn issue(
    state: AppState,
    jar: CookieJar,
    headers: HeaderMap,
    user_id: i64,
    remember: bool,
) -> AppResult<(CookieJar, Json<serde_json::Value>)> {
    let ua = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok());

    let days = if remember {
        state.config.session_days
    } else {
        1
    };

    let token = session::create_session(&state.pool, user_id, days, ua).await?;
    let jar = jar.add(session::session_cookie(
        token,
        state.config.secure_cookies,
        remember.then_some(days),
    ));
    Ok((jar, Json(json!({ "ok": true }))))
}

fn validate(c: &Credentials) -> AppResult<()> {
    session::check_username(&c.username)?;
    if !session::password_long_enough(&c.password) {
        return Err(AppError::BadRequest(
            "password needs at least 8 characters".into(),
        ));
    }
    Ok(())
}

/// Create an account and return its id.
pub async fn create_account(
    state: &AppState,
    username: &str,
    password: &str,
    role: Role,
) -> AppResult<i64> {
    let name = username.trim();
    // Before the lock: the slow part need not make anyone else wait.
    let hash = session::hash_password(password)?;

    let _one_at_a_time = state.names.lock().await;
    if session::username_taken(&state.pool, name, None).await? {
        return Err(AppError::Conflict("that username is taken".into()));
    }

    session::insert_user(&state.pool, name, &hash, role).await
}

/// Called at startup: if the env hands us credentials and there is no account,
/// create the owner so a fresh container is usable without a browser round
/// trip.
pub async fn bootstrap_from_env(state: &AppState) -> AppResult<()> {
    let (Some(user), Some(pass)) = (
        state.config.admin_username.clone(),
        state.config.admin_password.clone(),
    ) else {
        return Ok(());
    };

    if !needs_setup(state).await? {
        return Ok(());
    }
    // Refused the way a short password is, so an owner made here obeys the same
    // rules as one made on the setup screen, which stays open for it. Only a
    // database with no accounts gets this far, so nobody is ever renamed.
    if let Err(e) = session::check_username(&user) {
        tracing::warn!(error = %e, "FROG_ADMIN_USERNAME cannot be used; skipping bootstrap");
        return Ok(());
    }
    if !session::password_long_enough(&pass) {
        tracing::warn!("FROG_ADMIN_PASSWORD is shorter than 8 characters; skipping bootstrap");
        return Ok(());
    }

    create_account(state, &user, &pass, Role::Owner).await?;
    tracing::info!(username = %user, "created the owner account from environment variables");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_proxy_header_names_the_caller_and_the_socket_is_the_fallback() {
        let mut headers = HeaderMap::new();
        headers.insert("x-forwarded-for", "203.0.113.9, 10.0.0.1".parse().unwrap());
        assert_eq!(session::client_key(&headers, None), "203.0.113.9");
        assert_eq!(session::client_key(&HeaderMap::new(), None), "unknown");
    }
}
