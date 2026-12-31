pub mod account;
pub mod admin;
pub mod airing;
pub mod anilist;
pub mod auth;
pub mod badges;
pub mod bookshelf;
pub mod browse;
pub mod episodes;
pub mod events;
pub mod ext;
pub mod feed;
pub mod front;
pub mod home;
pub mod images;
pub mod library;
pub mod meta;
pub mod notifications;
pub mod profiles;
pub mod push;
pub mod search;
pub mod settings;
pub mod shelves;
pub mod stats;
pub mod timeline;
pub mod titles;
pub mod together;
pub mod tokens;
pub mod transfer;
pub mod two_factor;
pub mod v1;

use axum::extract::DefaultBodyLimit;
use axum::http::{header, HeaderValue, Method};
use axum::routing::{delete, get, post, put};
use axum::Router;
use tower_http::compression::CompressionLayer;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;

use crate::state::AppState;

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        // Public: enough for the shell to decide between setup, login and app.
        .route("/health", get(meta::health))
        .route("/auth/status", get(auth::status))
        .route("/auth/setup", post(auth::setup))
        .route("/auth/login", post(auth::login))
        .route("/auth/signup", post(auth::signup))
        .route("/auth/verify", post(auth::verify))
        .route("/auth/reset", post(auth::reset_password))
        .route("/auth/forgot", post(auth::forgot_password))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/two-factor", get(two_factor::status))
        .route("/auth/two-factor/start", post(two_factor::start))
        .route("/auth/two-factor/confirm", post(two_factor::confirm))
        .route("/auth/two-factor/disable", post(two_factor::disable))
        .route(
            "/auth/two-factor/recovery-codes",
            post(two_factor::new_recovery_codes),
        )
        // The front page's rows. It and the pages after it (search, titles,
        // people, studios, Airing) take `Viewer`: anyone may read them.
        .route("/front", get(front::rows))
        // Everything else needs a session.
        .route("/search", get(search::search))
        .route("/search/genres", get(search::genres))
        .route("/search/backdrops/{kind}/{tmdb_id}", get(search::backdrops))
        .route("/discover/trending", get(search::trending))
        .route("/search/more", get(browse::more))
        .route("/search/books", get(browse::books))
        .route("/search/comics", get(browse::comics))
        .route("/search/manga", get(browse::manga_alone))
        .route("/studios/{id}", get(browse::studio))
        .route("/home", get(home::home))
        .route("/home/because", get(home::because))
        .route("/home/featured", get(home::featured))
        .route("/home/activity", get(home::activity))
        .route("/activity", get(home::all_activity))
        .route("/calendar", get(timeline::calendar))
        .route("/airing", get(airing::week))
        .route("/airing/day", get(airing::day))
        .route("/diary", get(timeline::diary))
        .route("/diary/undated", get(timeline::undated))
        .route("/bookshelf", get(bookshelf::get).put(bookshelf::put))
        .route("/library", get(library::list))
        .route("/library/stats", get(library::stats))
        // Undo sends back what a remove answered, notes and all.
        .route(
            "/library/bulk",
            post(library::bulk).layer(DefaultBodyLimit::max(library::BULK_MAX_BYTES)),
        )
        .route("/stats", get(stats::stats))
        .route("/stats/manga", get(stats::manga))
        .route("/stats/books", get(stats::books))
        .route("/stats/comics", get(stats::comics))
        .route("/stats/narrow", get(stats::narrow))
        .route("/stats/rewind", get(stats::rewind))
        .route("/shelves", get(shelves::list).post(shelves::create))
        .route("/shelves/order", put(shelves::reorder))
        .route(
            "/shelves/{id}",
            get(shelves::get)
                .put(shelves::update)
                .delete(shelves::remove),
        )
        .route("/shelves/{id}/items", post(shelves::add_item))
        .route("/shelves/{id}/items/order", put(shelves::reorder_items))
        .route(
            "/shelves/{id}/items/{title_id}",
            delete(shelves::remove_item),
        )
        .route(
            "/notifications",
            get(notifications::feed).delete(notifications::clear),
        )
        .route("/notifications/{id}", delete(notifications::remove))
        .route("/notifications/restore", post(notifications::restore))
        .route("/notifications/unread", get(notifications::unread))
        .route("/notifications/read", post(notifications::read))
        .route(
            "/notifications/settings",
            get(notifications::get_wants).put(notifications::put_wants),
        )
        .route("/people/choosable", get(notifications::people))
        .route("/recommendations/{id}/answer", post(notifications::answer))
        .route("/t/{id}/recommend", post(notifications::recommend))
        .route(
            "/t/{id}/together",
            get(together::get_default).put(together::set_default),
        )
        .route("/diary/with", put(together::set_on_day))
        .route("/notifications/{id}/together", post(together::answer))
        .route("/push", get(push::status))
        .route("/push/subscribe", post(push::subscribe))
        .route("/push/unsubscribe", post(push::unsubscribe))
        .route("/settings", get(settings::get))
        .route("/settings", put(settings::put))
        .route("/account", get(account::get).delete(account::delete))
        .route("/account/password", put(account::change_password))
        .route("/account/email", put(account::set_email))
        .route("/account/email/resend", post(account::resend_email))
        .route("/account/username", put(account::change_username))
        .route("/account/profile", put(account::set_profile))
        .route("/account/privacy", get(account::privacy))
        .route("/account/privacy/shares", put(account::set_shares))
        .route(
            "/account/images/{kind}",
            put(account::set_image)
                .delete(account::remove_image)
                // Room for a picture; the handler refuses anything over 3 MB.
                .layer(DefaultBodyLimit::max(account::IMAGE_MAX_BYTES + 64 * 1024)),
        )
        .route("/account/badges", get(badges::mine).put(badges::arrange))
        .route("/account/library", delete(account::clear_library))
        .route("/account/merges", get(account::merges))
        .route("/account/merges/{id}/undo", post(account::undo_merge))
        .route("/account/sessions", get(account::sessions))
        .route("/account/device", put(account::set_device))
        .route(
            "/account/sessions/others",
            delete(account::end_other_sessions),
        )
        .route("/account/sessions/{id}", delete(account::end_session))
        .route(
            "/account/calendar",
            get(feed::status).post(feed::renew).delete(feed::remove),
        )
        .route("/feed/{code}", get(feed::read))
        .route("/account/tokens", get(tokens::list).post(tokens::create))
        .route("/account/tokens/{id}", delete(tokens::revoke))
        .route("/extension/link", get(tokens::addon_link))
        .route("/admin/reports", get(admin::reports))
        .route("/admin/reports/{id}", put(admin::set_report))
        .route("/admin/users", get(admin::users))
        .route(
            "/admin/users/{id}",
            put(admin::update_user).delete(admin::delete_user),
        )
        .route(
            "/admin/users/{id}/clear-profile",
            post(admin::clear_profile),
        )
        .route("/admin/users/{id}/warn", post(admin::warn))
        .route("/admin/users/{id}/email", put(admin::set_email))
        .route("/admin/users/{id}/reset-mail", post(admin::send_reset))
        .route(
            "/admin/badges",
            get(badges::list)
                .post(badges::create)
                .layer(DefaultBodyLimit::max(badges::BODY_MAX_BYTES)),
        )
        .route(
            "/admin/badges/restore",
            post(badges::restore).layer(DefaultBodyLimit::max(badges::BODY_MAX_BYTES)),
        )
        .route(
            "/admin/badges/{id}",
            get(badges::get)
                .put(badges::update)
                .delete(badges::remove)
                .layer(DefaultBodyLimit::max(badges::BODY_MAX_BYTES)),
        )
        .route("/admin/badges/{id}/original", get(badges::original))
        .route("/admin/badges/{id}/condition", put(badges::set_condition))
        .route("/admin/badges/{id}/images/{size}", get(badges::picture))
        .route(
            "/admin/badges/{id}/holders/{user_id}",
            put(badges::award).delete(badges::revoke),
        )
        .route("/events", get(events::list))
        .route(
            "/events-hidden",
            put(events::hide_all).delete(events::show_all),
        )
        .route("/events/{slug}", get(events::page))
        .route(
            "/events/{slug}/hidden",
            put(events::hide).delete(events::show),
        )
        .route("/events/{slug}/seen", post(events::seen))
        .route("/admin/events", get(events::admin_list))
        .route("/admin/events/{slug}", delete(events::remove))
        .route("/admin/events/{slug}/state", put(events::set_state))
        .route("/admin/events/{slug}/pin", put(events::set_pin))
        .route("/admin/events/{slug}/restore", put(events::restore))
        .route("/admin/instance", get(admin::instance))
        .route("/admin/log", get(admin::log))
        .route(
            "/admin/announcement",
            put(admin::announce).delete(admin::take_down_announcement),
        )
        .route(
            "/admin/sign-up-blocks",
            get(admin::blocks).post(admin::add_block),
        )
        .route("/admin/sign-up-blocks/{id}", delete(admin::remove_block))
        .route("/admin/server", get(admin::server))
        .route("/anilist", get(anilist::status).delete(anilist::disconnect))
        .route("/anilist/connect", post(anilist::connect))
        .route("/anilist/callback", get(anilist::callback))
        .route("/anilist/sync", post(anilist::sync_now))
        .route("/anilist/entries", get(anilist::entries))
        .route("/anilist/entries/{media_id}", put(anilist::choose))
        .route("/profiles", get(profiles::list))
        .route("/profiles/{username}", get(profiles::get))
        .route("/profiles/{username}/library", get(profiles::library))
        .route("/profiles/{username}/bookshelf", get(profiles::bookshelf))
        .route("/profiles/{username}/ratings", get(profiles::ratings))
        .route("/profiles/{username}/compare", get(profiles::compare))
        .route(
            "/profiles/{username}/follow",
            put(profiles::follow).delete(profiles::unfollow),
        )
        .route(
            "/profiles/{username}/request",
            put(profiles::accept).delete(profiles::decline),
        )
        .route(
            "/profiles/{username}/follower",
            delete(profiles::remove_follower),
        )
        .route(
            "/profiles/{username}/block",
            put(profiles::block).delete(profiles::unblock),
        )
        .route(
            "/profiles/{username}/mute",
            put(profiles::mute).delete(profiles::unmute),
        )
        .route("/profiles/{username}/report", post(profiles::report))
        .route("/profiles/{username}/images/{kind}", get(profiles::image))
        .route(
            "/profiles/{username}/badges/{id}/{size}",
            get(profiles::badge_image),
        )
        .route("/profiles/{username}/badges", get(badges::everything))
        .route("/badges/{id}/{size}", get(badges::automatic_picture))
        .route("/export/library.json", get(transfer::export_json))
        .route("/export/library.csv", get(transfer::export_csv))
        .route("/import/match", post(transfer::match_titles))
        .route("/import/apply", post(transfer::apply))
        .route("/person/{person_id}", get(titles::person))
        .route("/person/{person_id}/awards", get(titles::person_awards))
        .route("/t/{id}/awards", get(titles::awards))
        // A title as a provider names it (`movie/550`, `tv/1399`,
        // `anilist/21`): opens it, adding it to the catalog if it is new.
        .route("/titles/{kind}/{id}", get(titles::detail))
        // Everything else about a title goes by Frog's own id.
        .route("/t/{id}", get(titles::detail_by_id))
        .route("/t/{id}/scores", get(titles::scores))
        .route("/t/{id}/keepers", get(titles::keepers))
        .route("/t/{id}/volumes", get(titles::volumes))
        .route("/t/{id}/edition", put(titles::follow_edition))
        .route("/t/{id}/volume", put(titles::tick_volume))
        .route("/t/{id}/issues", get(titles::issues))
        .route("/t/{id}/universe", get(titles::universe))
        .route("/t/{id}/episode-scores", get(titles::episode_scores))
        .route("/t/{id}/more", get(titles::more))
        .route("/t/{id}/watch-order", get(titles::watch_order))
        .route("/t/{id}/episode-orders", get(titles::episode_orders))
        .route("/t/{id}/episode-orders/{group}", get(titles::episode_order))
        .route("/t/{id}/chapters", put(titles::set_chapters))
        .route("/t/{id}/pages", put(titles::set_pages))
        .route(
            "/t/{id}/adaptations",
            get(titles::adaptations)
                .post(titles::link_adaptation)
                .delete(titles::unlink_adaptation),
        )
        .route(
            "/t/{id}/rewatch",
            post(titles::rewatch).delete(titles::take_back_rewatch),
        )
        .route("/t/{id}/rewatch/restore", post(titles::restore_rewatch))
        .route("/t/{id}/history", put(titles::move_day))
        .route("/t/{id}/seasons/{season}", get(titles::season))
        .route("/t/{id}/seasons/{season}/rating", put(titles::rate_season))
        .route(
            "/t/{id}/library",
            put(library::upsert).delete(library::remove),
        )
        .route("/t/{id}/shelves", get(shelves::for_title))
        .route(
            "/t/{id}/episodes/{season}/{episode}/watch",
            post(episodes::set_watched),
        )
        .route(
            "/t/{id}/episodes/{season}/{episode}/state",
            put(episodes::set_state),
        )
        .route(
            "/t/{id}/episodes/{season}/watch",
            post(episodes::set_season_watched),
        )
        .route("/t/{id}/episodes/watch", post(episodes::set_show_watched))
        .route("/diary/redate", post(timeline::redate))
        // The browser extension, with a personal token rather than a session.
        // `TokenAuth` is taken here and nowhere else.
        .route("/ext/me", get(ext::me))
        .route("/ext/resolve", post(ext::resolve))
        .route("/ext/log", post(ext::log))
        .route("/ext/undo", post(ext::undo))
        // An address under /api that is no route: a JSON 404, not the app's
        // page with a 200 that a caller would try to read as an answer.
        .fallback(no_such_api)
        .layer(axum::middleware::from_fn(json_errors))
        .layer(axum::middleware::from_fn(plain_dashes));

    // The versioned API for people's own programs: a personal token and
    // nothing else, so any origin may call it (CORS without credentials).
    let v1 = Router::new()
        .route("/me", get(ext::me))
        .route("/resolve", post(ext::resolve))
        .route("/log", post(ext::log))
        .route("/undo", post(ext::undo))
        .route("/library", get(v1::library))
        .route("/t/{id}", get(v1::title))
        .route("/openapi.json", get(v1::openapi))
        .fallback(no_such_api)
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods([Method::GET, Method::POST])
                .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
                .max_age(std::time::Duration::from_secs(86_400)),
        );

    Router::new()
        .nest("/api", api)
        .nest("/v1", v1)
        .route("/img/{size}/{*path}", get(images::proxy))
        .route("/healthz", get(meta::healthz))
        .route("/readyz", get(meta::readyz))
        // The status page's one source. Public like /healthz: it names the
        // services Frog reads from and nothing about anyone on it.
        .route("/status.json", get(meta::status))
        // Outside /api, so the service worker treats it as a page and lets it
        // through; a link from /api/extension/link opens it.
        .route("/extension/frog.xpi", get(tokens::addon_file))
        .route("/robots.txt", get(robots))
        .route("/sitemap.xml", get(sitemap))
        .merge(index_now_key())
        .fallback_service(spa(&state))
        .layer(axum::middleware::from_fn(robots_tag))
        .layer(SetResponseHeaderLayer::overriding(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(axum::middleware::from_fn(cache_hashed))
        .layer(axum::middleware::from_fn(crate::timing::server_timing))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn no_such_api() -> crate::error::AppError {
    crate::error::AppError::NotFound("no such address".into())
}

/// Every JSON answer without an en or em dash (`text::plain_dashes`): names
/// and descriptions come from a dozen sources, and this is the one place
/// they all pass. A file to keep (an export, a backup) is left as it is.
async fn plain_dashes(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let res = next.run(req).await;
    let is_json = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/json"));
    if !is_json || res.headers().contains_key(header::CONTENT_DISPOSITION) {
        return res;
    }
    let (mut parts, body) = res.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await else {
        return axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if !crate::text::has_long_dash(&bytes) {
        return axum::response::Response::from_parts(parts, axum::body::Body::from(bytes));
    }
    let plain = crate::text::plain_dashes(&String::from_utf8_lossy(&bytes)).into_owned();
    // The length changed with the text.
    parts.headers.remove(header::CONTENT_LENGTH);
    axum::response::Response::from_parts(parts, axum::body::Body::from(plain))
}

/// What axum answers itself, before a handler runs (a body that does not
/// parse, an id that is not a number, a missing content type), is plain text
/// naming Rust's types. Every API answer is `{ "error": … }` instead, in
/// words a caller can act on, and a body or address that does not fit is a
/// 400, as the API guide says.
async fn json_errors(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let res = next.run(req).await;
    let status = res.status();
    let is_json = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/json"));
    if !status.is_client_error() || is_json {
        return res;
    }
    let (_, body) = res.into_parts();
    let text = axum::body::to_bytes(body, 4096)
        .await
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let (status, message) = rejection(status, &text);
    (status, axum::Json(serde_json::json!({ "error": message }))).into_response()
}

/// A rejection's status and words, from axum's own.
fn rejection(status: axum::http::StatusCode, text: &str) -> (axum::http::StatusCode, String) {
    use axum::http::StatusCode;
    let detail = |prefix: &str| {
        text.split_once(prefix)
            .map(|(_, rest)| rest.trim().to_string())
            .filter(|rest| !rest.is_empty())
    };
    match status {
        StatusCode::UNPROCESSABLE_ENTITY | StatusCode::BAD_REQUEST
            if text.contains("JSON") || text.contains("deserialize") =>
        {
            let why = detail("target type:").or_else(|| detail("JSON:"));
            let message = match why {
                Some(why) => format!("The body does not fit: {why}"),
                None => "The body is not JSON this route understands.".into(),
            };
            (StatusCode::BAD_REQUEST, message)
        }
        StatusCode::BAD_REQUEST if text.starts_with("Invalid URL") => (
            StatusCode::BAD_REQUEST,
            "The address does not fit: an id there is not a number.".into(),
        ),
        StatusCode::BAD_REQUEST if text.contains("query string") => (
            StatusCode::BAD_REQUEST,
            "The address's query does not fit this route.".into(),
        ),
        StatusCode::UNSUPPORTED_MEDIA_TYPE => (
            status,
            "Send the body as JSON, with Content-Type: application/json.".into(),
        ),
        StatusCode::PAYLOAD_TOO_LARGE => (status, "That is too large to send here.".into()),
        StatusCode::METHOD_NOT_ALLOWED => {
            (status, "This address does not take that method.".into())
        }
        _ if text.trim().is_empty() => (
            status,
            status
                .canonical_reason()
                .unwrap_or("Not allowed")
                .to_string(),
        ),
        _ => (status, text.trim().to_string()),
    }
}

/// The built app's scripts and styles carry a hash of their contents in
/// their names (`/_app/immutable/…`), so a browser may keep them for good:
/// a new release asks for new names. Every other file of the app (the
/// mascots, logos, icons, manifests) keeps its name across releases, so it
/// is asked about again each time: without a header a browser or Cloudflare
/// guesses a lifetime from its age and goes on showing an old logo.
async fn cache_hashed(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let path = req.uri().path();
    let hashed = path.starts_with("/_app/immutable/");
    let static_file = !path.starts_with("/api/") && !path.starts_with("/img/");
    let mut res = next.run(req).await;
    if !res.status().is_success() || res.headers().contains_key(header::CACHE_CONTROL) {
        return res;
    }
    if hashed {
        res.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=31536000, immutable"),
        );
    } else if static_file {
        res.headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    }
    res
}

async fn robots() -> ([(header::HeaderName, HeaderValue); 1], String) {
    (
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/plain; charset=utf-8"),
        )],
        crate::seo::robots(crate::brand::links().app.as_deref()),
    )
}

/// IndexNow's key file, `/{key}.txt`, holding the key alone: the engines
/// read it to see the pings came from this site. Only where IndexNow is on.
fn index_now_key() -> Router<AppState> {
    let Some(setup) = crate::indexnow::setup() else {
        return Router::new();
    };
    let key = setup.key.clone();
    Router::new().route(
        &setup.key_path(),
        get(move || async move {
            (
                [(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("text/plain; charset=utf-8"),
                )],
                key,
            )
        }),
    )
}

/// Every listed title, for search engines; nothing without a public address.
async fn sitemap(
    axum::extract::State(state): axum::extract::State<AppState>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let Some(app) = crate::brand::links().app.clone() else {
        return axum::http::StatusCode::NOT_FOUND.into_response();
    };
    match crate::seo::kept_sitemap(&state, &app).await {
        Ok(xml) => (
            [(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/xml; charset=utf-8"),
            )],
            xml,
        )
            .into_response(),
        Err(e) => e.into_response(),
    }
}

/// Without a public address nothing here is for crawlers, as it always was.
/// With one, the API's answers stay out of indexes (crawlers still fetch
/// them to draw a page), pictures may be listed in image search, and each
/// page says in its head whether it may be listed (`seo.rs`).
async fn robots_tag(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let path = req.uri().path().to_string();
    let mut res = next.run(req).await;
    if crate::brand::links().app.is_none() || path.starts_with("/api/") {
        res.headers_mut().insert(
            header::HeaderName::from_static("x-robots-tag"),
            HeaderValue::from_static("noindex, nofollow, noarchive, noimageindex"),
        );
    }
    res
}

/// Serve the built SvelteKit app. Anything that is not a file is a page the
/// app draws, so it gets `index.html` with that page's head written in
/// (`seo.rs`), which is what a crawler or a link preview reads.
fn spa(state: &AppState) -> ServeDir<axum::routing::MethodRouter> {
    let dir = &state.config.static_dir;
    // The front page too: served as a file it would miss its head.
    ServeDir::new(dir)
        .append_index_html_on_directories(false)
        .fallback(get(page).with_state(state.clone()))
}

/// What a browser sends back to ask whether it still has this very page.
/// Weak, since the page goes out compressed.
fn page_tag(html: &str) -> String {
    use sha2::{Digest, Sha256};
    let hash = hex::encode(Sha256::digest(html.as_bytes()));
    format!("W/\"{}\"", &hash[..32])
}

/// Where a provider's address (`/title/movie/603`) leads when Frog keeps the
/// title: its own page, said by the server, so a crawler reads one page and
/// not two. One Frog does not have is left to the app, which fetches it.
async fn own_address(state: &AppState, uri: &axum::http::Uri) -> Option<HeaderValue> {
    let (kind, id) = uri.path().strip_prefix("/title/")?.split_once('/')?;
    let address = titles::provider_address(kind, id.parse().ok()?).ok()?;
    let title = match crate::catalog::kept_at(&state.pool, &address).await {
        Ok(title) => title?,
        Err(e) => {
            tracing::warn!(error = %e, "a provider's address could not be looked up");
            return None;
        }
    };
    let query = uri.query().map(|q| format!("?{q}")).unwrap_or_default();
    HeaderValue::from_str(&format!("/t/{title}{query}")).ok()
}

async fn page(
    axum::extract::State(state): axum::extract::State<AppState>,
    uri: axum::http::Uri,
    asked: axum::http::HeaderMap,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let index = state.config.static_dir.join("index.html");
    let Ok(html) = tokio::fs::read_to_string(&index).await else {
        return axum::http::StatusCode::NOT_FOUND.into_response();
    };
    if let Some(to) = own_address(&state, &uri).await {
        // Asked about again each time: the title may be merged into another.
        return (
            axum::http::StatusCode::MOVED_PERMANENTLY,
            [
                (header::LOCATION, to),
                (header::CACHE_CONTROL, HeaderValue::from_static("no-cache")),
            ],
        )
            .into_response();
    }
    let app = crate::brand::links().app.as_deref();
    // No such page or title: the app still draws its not-found page, but the
    // answer says 404, so nothing indexes it as a page.
    let mut status = axum::http::StatusCode::OK;
    let signed_in = crate::auth::token_from_headers(&asked).is_some();
    let html = match crate::seo::head_for(&state.pool, uri.path(), app).await {
        Ok(head) => {
            let mut block = crate::text::plain_dashes(&crate::seo::render(&head)).into_owned();
            if head.found {
                block.push_str(&crate::seo::first_asks(uri.path(), signed_in));
                block.push_str(&crate::seo::first_pictures(&head));
            } else {
                status = axum::http::StatusCode::NOT_FOUND;
            }
            let mut html = crate::seo::inject(&html, &block);
            if head.found {
                // The page's content before its scripts, for anything that
                // reads the HTML alone. A failure leaves the page as it was.
                match crate::prerender::body_for(&state, uri.path(), signed_in).await {
                    Ok(Some(body)) => {
                        let body = crate::text::plain_dashes(&body);
                        html = crate::prerender::inject(&html, &body)
                    }
                    Ok(None) => {}
                    Err(e) => tracing::warn!(error = %e, "page content not written"),
                }
            }
            if head.found && uri.path() == "/" && !signed_in {
                crate::seo::front_heading(&html)
            } else if head.found {
                crate::seo::title_backdrop(&html, &head)
            } else {
                html
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, "page head not written");
            html
        }
    };
    // The page carries its first stylesheets, a hundred kilobytes of them,
    // and is asked for again on every visit: a browser that still has this
    // very page is told so and gets no body.
    let tag = page_tag(&html);
    let cache = (header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    // The head names what to ask ahead, which differs with a session.
    let vary = (header::VARY, HeaderValue::from_static("Cookie"));
    let Ok(etag) = HeaderValue::from_str(&tag) else {
        return (status, [cache, vary], axum::response::Html(html)).into_response();
    };
    let has_it = asked
        .get(header::IF_NONE_MATCH)
        .is_some_and(|theirs| theirs.as_bytes() == tag.as_bytes());
    if has_it && status == axum::http::StatusCode::OK {
        return (
            axum::http::StatusCode::NOT_MODIFIED,
            [cache, vary, (header::ETAG, etag)],
        )
            .into_response();
    }
    (
        status,
        [cache, vary, (header::ETAG, etag)],
        axum::response::Html(html),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::rejection;
    use axum::http::StatusCode;

    #[test]
    fn axum_rejections_read_as_the_guide_says() {
        let (status, words) = rejection(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Failed to deserialize the JSON body into the target type: action: unknown variant `x`",
        );
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(words, "The body does not fit: action: unknown variant `x`");
        let (status, words) = rejection(
            StatusCode::BAD_REQUEST,
            "Invalid URL: Cannot parse `abc` to a `i64`",
        );
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(!words.contains("i64"));
        assert_eq!(
            rejection(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "Expected request with `Content-Type: application/json`"
            )
            .0,
            StatusCode::UNSUPPORTED_MEDIA_TYPE
        );
    }
}
