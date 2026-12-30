//! End-to-end exercise of the HTTP surface that does not need TMDB: first-run
//! setup, login, the auth wall, and the shape of an empty library.

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use frog::clock::Stamp;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use frog::config::Config;
use frog::state::AppState;

mod common;

struct Harness {
    state: AppState,
    _dir: tempfile::TempDir,
}

impl Harness {
    /// Frog's id for a title as a provider names it (see `common::title_id`).
    async fn tid(&self, kind: &str, id: i64) -> i64 {
        common::title_id(&self.state, kind, id).await
    }

    async fn new() -> Self {
        Self::with_tmdb_key("").await
    }

    /// A key makes the TMDB client count as configured. Requests are still
    /// answered from whatever a test puts in the cache.
    async fn with_tmdb_key(key: &str) -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let db_path = dir.path().join("test.db");
        let url = format!(
            "sqlite:{}?mode=rwc",
            db_path.to_string_lossy().replace('\\', "/")
        );

        let config = Config {
            // No real key: everything under test here is local.
            tmdb_api_key: key.to_string(),
            database_url: url.clone(),
            bind: "127.0.0.1:0".parse().unwrap(),
            static_dir: dir.path().join("static"),
            region: "BE".into(),
            language: "en-US".into(),
            admin_username: None,
            admin_password: None,
            secure_cookies: false,
            session_days: 7,
            anilist: None,
            metron: None,
            tvmaze_url: "http://127.0.0.1:9".into(),
            books: frog::config::BookSources::offline(),
            turnstile: None,
            extension_releases: "http://127.0.0.1:9".into(),
            mdblist: None,
        };

        let pool = frog::db::connect(&url).await.expect("database");
        let state = AppState::new(pool, config);
        common::add_title_seed(&state).await;
        Self { state, _dir: dir }
    }

    fn router(&self) -> axum::Router {
        frog::routes::router(self.state.clone())
    }

    async fn call(&self, req: Request<Body>) -> (StatusCode, Value, Option<String>) {
        let res = self.router().oneshot(req).await.expect("response");
        let status = res.status();
        let cookie = res
            .headers()
            .get(header::SET_COOKIE)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.split(';').next().unwrap_or(v).to_string());
        let bytes = res.into_body().collect().await.expect("body").to_bytes();
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, value, cookie)
    }

    async fn get(&self, path: &str, cookie: Option<&str>) -> (StatusCode, Value) {
        let mut req = Request::builder().uri(path).method("GET");
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        let (s, v, _) = self.call(req.body(Body::empty()).unwrap()).await;
        (s, v)
    }

    async fn post(
        &self,
        path: &str,
        body: Value,
        cookie: Option<&str>,
    ) -> (StatusCode, Value, Option<String>) {
        let mut req = Request::builder()
            .uri(path)
            .method("POST")
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        self.call(req.body(Body::from(body.to_string())).unwrap())
            .await
    }

    async fn put(
        &self,
        path: &str,
        body: Value,
        cookie: Option<&str>,
    ) -> (StatusCode, Value, Option<String>) {
        let mut req = Request::builder()
            .uri(path)
            .method("PUT")
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        self.call(req.body(Body::from(body.to_string())).unwrap())
            .await
    }

    async fn delete(
        &self,
        path: &str,
        cookie: Option<&str>,
    ) -> (StatusCode, Value, Option<String>) {
        let mut req = Request::builder().uri(path).method("DELETE");
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        self.call(req.body(Body::empty()).unwrap()).await
    }

    /// A DELETE carrying a body, for the ones that ask you to confirm.
    async fn delete_with(
        &self,
        path: &str,
        body: Value,
        cookie: Option<&str>,
    ) -> (StatusCode, Value, Option<String>) {
        let mut req = Request::builder()
            .uri(path)
            .method("DELETE")
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        self.call(req.body(Body::from(body.to_string())).unwrap())
            .await
    }

    /// A POST that claims to come from a particular address, for the sign-in
    /// throttle: under the test harness there is no socket, so the caller is
    /// only ever named by the proxy header.
    async fn post_from(
        &self,
        path: &str,
        body: Value,
        ip: &str,
    ) -> (StatusCode, Value, Option<String>) {
        let req = Request::builder()
            .uri(path)
            .method("POST")
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-forwarded-for", ip)
            .body(Body::from(body.to_string()))
            .unwrap();
        self.call(req).await
    }
}

#[tokio::test]
async fn health_is_public_and_reports_the_database() {
    let h = Harness::new().await;
    let (status, body) = h.get("/api/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["ok"], json!(true));
    assert_eq!(body["tmdb_configured"], json!(false));
    assert_eq!(body["region"], json!("BE"));
}

#[tokio::test]
async fn an_unknown_api_address_is_a_json_404_and_hashed_files_are_kept() {
    let h = Harness::new().await;
    let (status, body) = h.get("/api/no/such/thing", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(
        body["error"].is_string(),
        "a JSON answer, not the app: {body}"
    );

    let built = h._dir.path().join("static");
    std::fs::create_dir_all(built.join("_app/immutable")).unwrap();
    std::fs::write(built.join("index.html"), "<!doctype html>").unwrap();
    std::fs::write(built.join("_app/immutable/app.abc123.js"), "x").unwrap();
    async fn cache(h: &Harness, path: &str) -> (StatusCode, Option<String>) {
        let req = Request::builder().uri(path).body(Body::empty()).unwrap();
        let res = h.router().oneshot(req).await.unwrap();
        (
            res.status(),
            res.headers()
                .get(header::CACHE_CONTROL)
                .map(|v| v.to_str().unwrap().to_string()),
        )
    }
    let (status, kept) = cache(&h, "/_app/immutable/app.abc123.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(kept.as_deref(), Some("public, max-age=31536000, immutable"));
    let (_, page) = cache(&h, "/library").await;
    assert_eq!(
        page.as_deref(),
        Some("no-cache"),
        "the page itself is asked for again"
    );
}

#[tokio::test]
async fn every_status_change_is_kept_and_leaves_with_its_account() {
    let h = Harness::new().await;
    h.post(
        "/api/auth/setup",
        json!({ "username": "mihai", "password": "a-long-enough-pass" }),
        None,
    )
    .await;
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name) VALUES
            (1, 'tv', 5, 'A Show'), (2, 'movie', 6, 'A Film')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    let pool = &h.state.pool;
    for sql in [
        "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at)
         VALUES (1, 1, 'dropped', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'),
                (1, 2, 'planned', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
        "UPDATE library_entry SET status = 'watching' WHERE user_id = 1 AND title_id = 1",
        // Only a real change is kept.
        "UPDATE library_entry SET status = 'watching', notes = 'x' WHERE user_id = 1",
        "DELETE FROM library_entry WHERE user_id = 1 AND title_id = 1",
    ] {
        sqlx::query(sql).execute(pool).await.unwrap();
    }
    let kept: Vec<(i64, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT title_id, from_status, to_status FROM status_change
          WHERE user_id = 1 ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let s = |v: &str| Some(v.to_string());
    assert_eq!(
        kept,
        vec![
            (1, None, s("dropped")),
            (2, None, s("planned")),
            (1, s("dropped"), s("watching")),
            (2, s("planned"), s("watching")),
            (1, s("watching"), None),
        ]
    );
    // A title or an account going takes its entries by cascade, and the
    // account its history too.
    sqlx::query("DELETE FROM title WHERE id = 2")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM app_user WHERE id = 1")
        .execute(pool)
        .await
        .unwrap();
    let (left,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM status_change WHERE user_id = 1")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn an_entry_is_never_finished_before_it_was_started() {
    let h = Harness::new().await;
    h.post(
        "/api/auth/setup",
        json!({ "username": "mihai", "password": "a-long-enough-pass" }),
        None,
    )
    .await;
    sqlx::query("INSERT INTO title_seed (id, kind, tmdb_id, name) VALUES (1, 'tv', 5, 'A Show')")
        .execute(&h.state.pool)
        .await
        .unwrap();
    let dates = || async {
        sqlx::query_as::<_, (Option<String>, Option<String>)>(
            "SELECT started_at, finished_at FROM library_entry WHERE user_id = 1 AND title_id = 1",
        )
        .fetch_one(&h.state.pool)
        .await
        .unwrap()
    };
    // Written that way by any path, the start moves back to the finish.
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, started_at, finished_at,
                                    added_at, updated_at)
         VALUES (1, 1, 'completed', '2026-03-10T20:00:00Z', '2026-02-01T20:00:00Z',
                 '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    assert_eq!(dates().await.0.as_deref(), Some("2026-02-01T20:00:00Z"));
    sqlx::query("UPDATE library_entry SET finished_at = '2026-01-15T20:00:00Z' WHERE user_id = 1")
        .execute(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(dates().await.0.as_deref(), Some("2026-01-15T20:00:00Z"));
    // The same day either way round is left alone.
    sqlx::query(
        "UPDATE library_entry SET started_at = '2026-01-15T21:00:00Z',
                                  finished_at = '2026-01-15T20:00:00Z' WHERE user_id = 1",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    assert_eq!(dates().await.0.as_deref(), Some("2026-01-15T21:00:00Z"));
}

#[tokio::test]
async fn the_weekly_digest_is_written_once_and_names_the_week() {
    let h = Harness::new().await;
    h.post(
        "/api/auth/setup",
        json!({ "username": "mihai", "password": "a-long-enough-pass" }),
        None,
    )
    .await;
    // The account is older than the week the digest is about.
    sqlx::query("UPDATE app_user SET created_at = '2026-01-01T00:00:00Z'")
        .execute(&h.state.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name) VALUES (1, 'movie', 7, 'A Film')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    for (at, undated) in [
        ("2026-11-25T20:00:00Z", 0),
        // Undated, and the week before: neither counts.
        ("2026-11-25T20:00:00Z", 1),
        ("2026-11-20T20:00:00Z", 0),
    ] {
        sqlx::query(
            "INSERT INTO watch_event (user_id, title_id, watched_at, undated, source)
             VALUES (1, 1, ?, ?, 'manual')",
        )
        .bind(at)
        .bind(undated)
        .execute(&h.state.pool)
        .await
        .unwrap();
    }
    let digests = || async {
        sqlx::query_as::<_, (String,)>(
            "SELECT payload FROM notification WHERE user_id = 1 AND kind = 'digest'",
        )
        .fetch_all(&h.state.pool)
        .await
        .unwrap()
    };
    // Monday before nine: not yet.
    let early = "2026-11-30T08:00:00Z".parse().unwrap();
    frog::digest::run(&h.state, early).await.unwrap();
    assert!(digests().await.is_empty());
    let monday = "2026-11-30T10:00:00Z".parse().unwrap();
    frog::digest::run(&h.state, monday).await.unwrap();
    frog::digest::run(&h.state, monday).await.unwrap();
    let written = digests().await;
    assert_eq!(written.len(), 1, "once a week");
    let payload: Value = serde_json::from_str(&written[0].0).unwrap();
    assert_eq!(payload["body"], json!("1 film"));
    assert_eq!(payload["top"]["name"], json!("A Film"));
}

#[tokio::test]
async fn a_fresh_instance_asks_for_setup_then_signs_you_in() {
    let h = Harness::new().await;

    let (_, status) = h.get("/api/auth/status", None).await;
    assert_eq!(status["needs_setup"], json!(true));
    assert_eq!(status["authenticated"], json!(false));

    let (code, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    let cookie = cookie.expect("setup hands back a session cookie");
    assert!(cookie.starts_with("frog_session="));

    let (_, status) = h.get("/api/auth/status", Some(&cookie)).await;
    assert_eq!(status["needs_setup"], json!(false));
    assert_eq!(status["authenticated"], json!(true));
    assert_eq!(status["username"], json!("mihai"));
}

#[tokio::test]
async fn setup_runs_once_and_validates_input() {
    let h = Harness::new().await;

    let (code, body, _) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "m", "password": "short" }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("username"));

    let (code, _, _) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::OK);

    // Second attempt is refused, so an exposed instance cannot be taken over.
    let (code, _, _) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "someone-else", "password": "another-long-pass" }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::CONFLICT);
}

#[tokio::test]
async fn login_rejects_a_wrong_password_and_accepts_the_right_one() {
    let h = Harness::new().await;
    h.post(
        "/api/auth/setup",
        json!({ "username": "mihai", "password": "a-long-enough-pass" }),
        None,
    )
    .await;

    let (code, _, _) = h
        .post(
            "/api/auth/login",
            json!({ "username": "mihai", "password": "nope-nope-nope" }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);

    let (code, _, cookie) = h
        .post(
            "/api/auth/login",
            json!({ "username": "MIHAI", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::OK, "username match is case-insensitive");
    assert!(cookie.is_some());
}

#[tokio::test]
async fn private_routes_are_closed_without_a_session() {
    let h = Harness::new().await;
    for path in [
        "/api/library",
        "/api/library/stats",
        "/api/home",
        "/api/notifications",
        "/api/account",
    ] {
        let (status, _) = h.get(path, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path} should need auth");
    }
    // What exists is open to anyone: search, titles, pictures, Airing.
    for path in [
        "/api/search?q=heat",
        "/api/titles/movie/550",
        "/img/w342/abc.jpg",
        "/api/airing",
        "/api/front",
    ] {
        let (status, _) = h.get(path, None).await;
        assert_ne!(status, StatusCode::UNAUTHORIZED, "{path} is open");
    }
}

#[tokio::test]
async fn logging_out_invalidates_the_cookie() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();

    let (status, _) = h.get("/api/library", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK);

    h.post("/api/auth/logout", json!({}), Some(&cookie)).await;

    let (status, _) = h.get("/api/library", Some(&cookie)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn an_empty_library_returns_empty_lists_not_errors() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();

    let (status, body) = h.get("/api/library", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["items"], json!([]));

    let (status, body) = h.get("/api/library/stats", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["films_watched"], json!(0));
    assert_eq!(body["episodes_watched"], json!(0));
    assert_eq!(body["minutes_watched"], json!(0));
}

/// Regression: SUM() over INTEGER runtimes came back as INTEGER and blew up
/// decoding into f64, and MAX() over no rows returned a row holding NULL
/// rather than no row. Both produced a 500 on pages that must always work.
#[tokio::test]
async fn library_and_stats_survive_real_rows() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();

    // A film that was watched, and a show that never was: the second one is
    // what made MAX(watched_at) decode a NULL.
    sqlx::query(
        "INSERT INTO title_seed (kind, tmdb_id, name, runtime, genres_json)
         VALUES ('movie', 1, 'Watched Film', 139, '[\"Drama\"]'),
                ('tv', 2, 'Untouched Show', 42, '[]')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, rating, added_at, updated_at)
         VALUES (1, 1, 'completed', 90.0, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'),
                (1, 2, 'planned', NULL, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at, is_rewatch, source)
         VALUES (1, 1, NULL, '2026-01-02T20:00:00Z', 0, 'manual')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    let (status, body) = h.get("/api/library", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "library failed: {body}");
    assert_eq!(body["items"].as_array().unwrap().len(), 2);

    let (status, body) = h.get("/api/library/stats", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "stats failed: {body}");
    assert_eq!(body["films_watched"], json!(1));
    assert_eq!(body["minutes_watched"], json!(139));
    assert_eq!(body["mean_rating"], json!(90.0));
}

/// The library filter ignores case and accents: "pokemon" finds "Pokémon".
/// It still only ever looks in your own library.
#[tokio::test]
async fn the_library_filter_ignores_accents_and_case() {
    let h = Harness::new().await;
    let (owner, other) = two_accounts(&h).await;

    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, original_name) VALUES
            (1, 'tv', 60572, 'Pokémon', 'ポケットモンスター'),
            (2, 'tv', 31910, 'Naruto Shippūden', 'NARUTO -ナルト- 疾風伝'),
            (3, 'tv', 1396, 'Breaking Bad', 'Breaking Bad'),
            (4, 'movie', 11, '100% Wolf', NULL),
            (5, 'movie', 12, 'Pokémon: The First Movie', NULL)",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    frog::db::fill_search_names(&h.state.pool).await.unwrap();

    // The owner tracks the first four; the other account has the film.
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at)
         SELECT u.id, t.id, 'planned', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'
           FROM app_user u, title t
          WHERE (u.username = 'mihai' AND t.id <= 4)
             OR (u.username = 'zjef' AND t.id = 5)",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    // A title written by a binary from before search_name still matches by
    // its plain name.
    sqlx::query("UPDATE title SET search_name = NULL WHERE id = 3")
        .execute(&h.state.pool)
        .await
        .unwrap();

    let found = |body: Value| -> Vec<String> {
        body["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["name"].as_str().unwrap().to_string())
            .collect()
    };
    for (term, expected) in [
        ("pokemon", vec!["Pokémon"]),
        ("Pok%C3%A9mon", vec!["Pokémon"]),
        ("POK%C3%89MON", vec!["Pokémon"]),
        ("shippuden", vec!["Naruto Shippūden"]),
        ("SHIPPUDEN", vec!["Naruto Shippūden"]),
        ("%E7%96%BE%E9%A2%A8%E4%BC%9D", vec!["Naruto Shippūden"]),
        ("breaking", vec!["Breaking Bad"]),
        ("100%25", vec!["100% Wolf"]),
        ("0%25", vec!["100% Wolf"]),
        ("%25", vec!["100% Wolf"]),
        ("_", vec![]),
    ] {
        let (status, body) = h.get(&format!("/api/library?q={term}"), Some(&owner)).await;
        assert_eq!(status, StatusCode::OK, "{term}: {body}");
        assert_eq!(found(body), expected, "searching {term}");
    }

    let (_, body) = h.get("/api/library?q=pokemon", Some(&other)).await;
    assert_eq!(found(body), ["Pokémon: The First Movie"], "only your own");
}

/// Every filter narrows together, and the number on a status is what choosing
/// it would show given the rest of the filter. Choosing a status leaves the
/// others' numbers where they were, and nobody else's library counts.
#[tokio::test]
async fn library_filters_combine_and_each_status_says_what_it_would_show() {
    let h = Harness::new().await;
    let (owner, other) = two_accounts(&h).await;

    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, genres_json) VALUES
            (1, 'movie', 1, 'Alien', '[\"Horror\",\"Science Fiction\"]'),
            (2, 'movie', 2, 'Heat', '[\"Crime\",\"Drama\"]'),
            (3, 'tv', 3, 'Dark', '[\"Drama\",\"Mystery\"]'),
            (4, 'tv', 4, 'Arcane', '[\"Action & Adventure\",\"Animation\"]'),
            (5, 'tv', 5, 'Severance', '[\"Drama\"]')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    frog::db::fill_search_names(&h.state.pool).await.unwrap();
    // Stored before one vocabulary: Arcane's show genre reads as the film's.
    frog::db::unify_genres(&h.state.pool).await.unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, favourite, added_at, updated_at)
         SELECT u.id, t.id,
                CASE t.id WHEN 1 THEN 'completed' WHEN 2 THEN 'completed' WHEN 3 THEN 'completed'
                          WHEN 4 THEN 'watching' ELSE 'planned' END,
                t.id IN (2, 3), '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'
           FROM app_user u, title t
          WHERE u.username = 'mihai' OR (u.username = 'zjef' AND t.id = 4)",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    let ask = |query: &'static str| {
        let (h, owner) = (&h, &owner);
        async move {
            let (status, body) = h.get(&format!("/api/library?{query}"), Some(owner)).await;
            assert_eq!(status, StatusCode::OK, "{query}: {body}");
            let mut names: Vec<String> = body["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i["name"].as_str().unwrap().to_string())
                .collect();
            names.sort();
            (names, body["counts"].clone(), body["genres"].clone())
        }
    };

    let (all, counts, genres) = ask("").await;
    assert_eq!(all.len(), 5);
    assert_eq!(
        counts,
        json!({ "completed": 3, "watching": 1, "planned": 1 })
    );
    assert_eq!(
        genres,
        json!([
            "Action",
            "Adventure",
            "Animation",
            "Crime",
            "Drama",
            "Horror",
            "Mystery",
            "Science Fiction"
        ])
    );

    for (query, expected, status_counts) in [
        // A status narrows the list, not the other numbers.
        (
            "status=completed",
            vec!["Alien", "Dark", "Heat"],
            json!({ "completed": 3, "watching": 1, "planned": 1 }),
        ),
        // Any other filter is in the numbers: Completed says 1 when it shows 1.
        (
            "kind=tv",
            vec!["Arcane", "Dark", "Severance"],
            json!({ "completed": 1, "watching": 1, "planned": 1 }),
        ),
        (
            "kind=tv&status=completed",
            vec!["Dark"],
            json!({ "completed": 1, "watching": 1, "planned": 1 }),
        ),
        (
            "genre=Drama",
            vec!["Dark", "Heat", "Severance"],
            json!({ "completed": 2, "planned": 1 }),
        ),
        ("genre=Adventure", vec!["Arcane"], json!({ "watching": 1 })),
        (
            "favourite=true",
            vec!["Dark", "Heat"],
            json!({ "completed": 2 }),
        ),
        (
            "favourite=true&kind=movie&genre=Drama&status=completed&q=HEA",
            vec!["Heat"],
            json!({ "completed": 1 }),
        ),
        ("q=nothing%20like%20this", vec![], json!({})),
        (
            "status=dropped",
            vec![],
            json!({ "completed": 3, "watching": 1, "planned": 1 }),
        ),
    ] {
        let (names, counts, genres) = ask(query).await;
        assert_eq!(names, expected, "{query}");
        assert_eq!(counts, status_counts, "{query}");
        assert_eq!(genres.as_array().unwrap().len(), 8, "{query}: genres stay");
    }

    let (_, body) = h.get("/api/library", Some(&other)).await;
    assert_eq!(body["counts"], json!({ "watching": 1 }), "only your own");
    assert_eq!(
        body["genres"],
        json!(["Action", "Adventure", "Animation"]),
        "only your own"
    );
}

/// An internal fault must never put a database error on the screen.
#[tokio::test]
async fn internal_errors_are_not_shown_verbatim() {
    use axum::response::IntoResponse;
    use frog::error::AppError;

    let res = AppError::Other(anyhow::anyhow!("connection pool exploded")).into_response();
    assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    let shown = body["error"].as_str().unwrap();
    assert!(!shown.contains("exploded"), "leaked internals: {shown}");
    assert!(shown.contains("server log"), "unhelpful message: {shown}");
}

/// Marking a whole season watched must skip episodes that have not aired.
#[tokio::test]
async fn bulk_season_marking_skips_unaired_episodes() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();

    sqlx::query("INSERT INTO title_seed (kind, tmdb_id, name) VALUES ('tv', 42, 'Part Aired')")
        .execute(&h.state.pool)
        .await
        .unwrap();

    sqlx::query(
        "INSERT INTO episode (title_id, season_number, episode_number, name, air_date)
         VALUES (1, 1, 1, 'Aired',   '2020-01-01'),
                (1, 1, 2, 'Aired',   '2020-01-08'),
                (1, 1, 3, 'Future',  '2099-01-01'),
                (1, 1, 4, 'Unknown', NULL)",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    let (status, body, _) = h
        .post(
            &format!("/api/t/{}/episodes/1/watch", h.tid("tv", 42).await),
            json!({ "watched": true }),
            Some(&cookie),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (watched,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM watch_event")
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(
        watched, 2,
        "the two aired; never the future one, nor an undated one nothing later has aired after"
    );
}

#[tokio::test]
async fn bad_filters_are_rejected_rather_than_ignored() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();

    let (status, body) = h.get("/api/library?status=nonsense", Some(&cookie)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("nonsense"));
}

#[tokio::test]
async fn without_a_tmdb_key_search_says_so_instead_of_failing_opaquely() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();

    let (status, body) = h.get("/api/search?q=heat", Some(&cookie)).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(body["error"].as_str().unwrap().contains("TMDB_API_KEY"));

    let (status, _) = h.get("/api/search?q=", Some(&cookie)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// An owner account, for tests that seed personal rows straight into the
/// database instead of going through the API. Every personal row names its
/// owner now, so those rows need somebody to belong to.
async fn an_owner(h: &Harness) {
    sqlx::query(
        "INSERT INTO app_user (id, username, password_hash, role, created_at)
         VALUES (1, 'owner', 'x', 'owner', '2026-10-26')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
}

/// The calendar, Home's week and notifications agree on what is followed.
#[tokio::test]
async fn a_watchlisted_show_waits_until_it_is_started_or_has_not_begun() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "owner", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();
    let day = |offset: i64| {
        (chrono::Utc::now() + chrono::Duration::days(offset))
            .format("%Y-%m-%d")
            .to_string()
    };
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name) VALUES
            (1, 'tv', 1, 'Watching'), (2, 'tv', 2, 'Releasing'), (3, 'tv', 3, 'Not out yet'),
            (4, 'tv', 4, 'Started'), (5, 'tv', 5, 'Premieres today')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at) VALUES
            (1, 1, 'watching', 'x', 'x'), (1, 2, 'planned', 'x', 'x'), (1, 3, 'planned', 'x', 'x'),
            (1, 4, 'planned', 'x', 'x'), (1, 5, 'planned', 'x', 'x')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    for (title, season, episode, date) in [
        (1, 1, 1, day(-7)),
        (1, 1, 2, day(2)),
        (2, 1, 1, day(-7)),
        (2, 1, 2, day(2)),
        (3, 1, 1, day(2)),
        (4, 1, 1, day(-7)),
        (4, 1, 2, day(2)),
        (5, 1, 1, day(0)),
        (5, 1, 2, day(3)),
    ] {
        sqlx::query(
            "INSERT INTO episode (title_id, season_number, episode_number, air_date)
             VALUES (?, ?, ?, ?)",
        )
        .bind(title)
        .bind(season)
        .bind(episode)
        .bind(date)
        .execute(&h.state.pool)
        .await
        .unwrap();
    }
    // A special long ago does not make a show one that is releasing.
    sqlx::query(
        "INSERT INTO episode (title_id, season_number, episode_number, air_date)
         VALUES (3, 0, 1, '2001-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at)
         SELECT 1, 4, id, 'x' FROM episode WHERE title_id = 4 AND episode_number = 1",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    let (_, body) = h.get("/api/calendar", Some(&cookie)).await;
    let mut shown: Vec<&str> = body["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["title"].as_str())
        .collect();
    shown.sort_unstable();
    shown.dedup();
    assert_eq!(
        shown,
        ["Not out yet", "Premieres today", "Started", "Watching"],
        "{body}"
    );

    let (_, body) = h.get("/api/home", Some(&cookie)).await;
    let week: Vec<&str> = body["this_week"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["item"]["name"].as_str())
        .collect();
    assert!(!week.contains(&"Releasing"), "{week:?}");
    assert!(week.contains(&"Watching"), "{week:?}");

    let later = chrono::Utc::now() + chrono::Duration::days(2);
    let due = frog::announce::due(&h.state.pool, 1, later, chrono_tz::UTC)
        .await
        .unwrap();
    let names: Vec<String> = due
        .iter()
        .filter_map(|a| a.payload()["title"].as_str().map(String::from))
        .collect();
    assert!(!names.iter().any(|n| n == "Releasing"), "{names:?}");
    assert!(names.iter().any(|n| n == "Watching"), "{names:?}");
}

/// Seed one show with two aired seasons and a future episode, signed in.
async fn show_with_seasons(h: &Harness) -> String {
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;

    sqlx::query("INSERT INTO title_seed (kind, tmdb_id, name) VALUES ('tv', 48866, 'The 100')")
        .execute(&h.state.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO episode (title_id, season_number, episode_number, name, air_date)
         VALUES (1, 1, 1, 'Pilot',      '2014-03-19'),
                (1, 1, 2, 'Earth Skills','2014-03-26'),
                (1, 2, 1, 'The 48',     '2014-10-22'),
                (1, 2, 2, 'Inclement',  NULL),
                (1, 3, 1, 'Future',     '2099-01-01'),
                (1, 0, 1, 'Special',    '2014-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    cookie.unwrap()
}

/// Marking a back catalogue with no idea when must not flood the diary.
#[tokio::test]
async fn bulk_marking_with_an_unknown_date_stays_out_of_the_diary() {
    let h = Harness::new().await;
    let cookie = show_with_seasons(&h).await;

    let (status, body, _) = h
        .post(
            &format!("/api/t/{}/episodes/watch", h.tid("tv", 48866).await),
            json!({ "watched": true, "when": "unknown" }),
            Some(&cookie),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // Three aired episodes in seasons 1-2; never the future one, the special,
    // or the undated season 2 finale nothing has aired after.
    assert_eq!(body["item"]["watched_episodes"], json!(3));

    let (_, diary) = h.get("/api/diary", Some(&cookie)).await;
    assert_eq!(diary["entries"], json!([]));
    assert_eq!(diary["undated"], json!(3));
}

#[tokio::test]
async fn bulk_marking_on_release_dates_uses_each_air_date() {
    let h = Harness::new().await;
    let cookie = show_with_seasons(&h).await;

    h.post(
        &format!("/api/t/{}/episodes/1/watch", h.tid("tv", 48866).await),
        json!({ "watched": true, "when": "release" }),
        Some(&cookie),
    )
    .await;

    let dates: Vec<(String, i64)> =
        sqlx::query_as("SELECT watched_at, undated FROM watch_event ORDER BY watched_at")
            .fetch_all(&h.state.pool)
            .await
            .unwrap();
    assert_eq!(
        dates,
        vec![
            ("2014-03-19T20:00:00Z".to_string(), 0),
            ("2014-03-26T20:00:00Z".to_string(), 0)
        ]
    );

    // An episode that is out but has no known air date is kept undated
    // rather than lying. It is out because a later one has aired.
    sqlx::query(
        "INSERT INTO episode (title_id, season_number, episode_number, name, air_date)
         VALUES (1, 2, 3, 'Long Into an Abyss', '2014-11-05')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    h.post(
        &format!("/api/t/{}/episodes/2/watch", h.tid("tv", 48866).await),
        json!({ "watched": true, "when": "release" }),
        Some(&cookie),
    )
    .await;
    let (undated,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM watch_event WHERE undated = 1")
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(undated, 1);
}

#[tokio::test]
async fn a_future_bulk_date_is_refused() {
    let h = Harness::new().await;
    let cookie = show_with_seasons(&h).await;

    let (status, body, _) = h
        .post(
            &format!("/api/t/{}/episodes/watch", h.tid("tv", 48866).await),
            json!({ "watched": true, "when": "date", "date": "2099-05-01" }),
            Some(&cookie),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("future"));
}

/// Many episodes of one show on one day are one diary entry, and the whole
/// group can be moved out of the diary afterwards.
#[tokio::test]
async fn the_diary_groups_a_day_of_one_show_and_can_be_redated() {
    let h = Harness::new().await;
    let cookie = show_with_seasons(&h).await;

    h.post(
        &format!("/api/t/{}/episodes/watch", h.tid("tv", 48866).await),
        json!({ "watched": true, "when": "date", "date": "2026-10-24" }),
        Some(&cookie),
    )
    .await;

    let (_, diary) = h.get("/api/diary", Some(&cookie)).await;
    let entries = diary["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{diary}");
    assert_eq!(entries[0]["count"], json!(3));
    assert_eq!(entries[0]["day"], json!("2026-10-24"));
    assert_eq!(entries[0]["episodes"].as_array().unwrap().len(), 3);
    assert_eq!(entries[0]["episodes"][0]["season_number"], json!(1));

    let (status, body, _) = h
        .post(
            "/api/diary/redate",
            json!({ "title_id": h.tid("tv", 48866).await, "day": "2026-10-24", "when": "unknown" }),
            Some(&cookie),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["changed"], json!(3));

    let (_, diary) = h.get("/api/diary", Some(&cookie)).await;
    assert_eq!(diary["entries"], json!([]));
    assert_eq!(diary["undated"], json!(3));

    // Still watched: progress is untouched by dates.
    let (watched,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM watch_event")
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(watched, 3);
}

/// Put a show and its seasons into the TMDB cache, so code that "fetches"
/// them works offline. Keys mirror `Tmdb::cache_key` for language en-US.
async fn cache_show(h: &Harness, id: i64, name: &str, seasons: &[(i64, i64)]) {
    let detail = json!({
        "id": id,
        "name": name,
        "first_air_date": "2013-04-07",
        "genres": [{ "id": 16, "name": "Animation" }],
        "number_of_seasons": seasons.len(),
        "seasons": seasons.iter().map(|(s, n)| json!({
            "season_number": s, "name": format!("Season {s}"), "episode_count": n
        })).collect::<Vec<_>>(),
    });
    let detail_key = format!(
        "/tv/{id}?lang=en-US&append_to_response=credits,videos,images,watch/providers,recommendations,similar,external_ids,content_ratings,keywords&include_image_language=en,null,ja"
    );
    let mut rows = vec![(detail_key, detail)];
    for (s, n) in seasons {
        let episodes: Vec<Value> = (1..=*n)
            .map(|e| {
                json!({
                    "season_number": s, "episode_number": e,
                    "name": format!("Episode {e}"), "air_date": "2015-01-01"
                })
            })
            .collect();
        rows.push((
            format!("/tv/{id}/season/{s}?lang=en-US"),
            json!({ "season_number": s, "episodes": episodes }),
        ));
    }
    for (key, body) in rows {
        sqlx::query(
            "INSERT INTO tmdb_cache (cache_key, body, fetched_at, expires_at)
             VALUES (?, ?, '2026-01-01T00:00:00Z', '2099-01-01T00:00:00Z')",
        )
        .bind(key)
        .bind(body.to_string())
        .execute(&h.state.pool)
        .await
        .unwrap();
    }
}

/// An anime tracker says "Season 2, 7 episodes in": exactly those episodes
/// are ticked, undated, and a completed season ticks all of its own.
#[tokio::test]
async fn importing_an_anime_season_ticks_that_season_undated() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();
    cache_show(&h, 1429, "Attack on Titan", &[(1, 25), (2, 12), (3, 22)]).await;

    let (status, body, _) = h
        .post(
            "/api/import/apply",
            json!({ "on_conflict": "overwrite", "items": [
                { "kind": "tv", "tmdb_id": 1429, "status": "completed", "season": 1 },
                { "kind": "tv", "tmdb_id": 1429, "status": "watching", "season": 2, "progress": 7 },
                { "kind": "tv", "tmdb_id": 1429, "status": "planned", "season": 3 }
            ]}),
            Some(&cookie),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let per_season: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT e.season_number, COUNT(*) FROM watch_event w JOIN episode e ON e.id = w.episode_id
          GROUP BY e.season_number ORDER BY e.season_number",
    )
    .fetch_all(&h.state.pool)
    .await
    .unwrap();
    assert_eq!(per_season, vec![(1, 25), (2, 7)]);

    let (dated,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM watch_event WHERE undated = 0")
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(dated, 0, "imported progress has no real dates");

    // The later season's status is the one the library keeps.
    let (status,): (String,) = sqlx::query_as("SELECT status FROM library_entry")
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(status, "watching");
}

/// "Season 3 Part 2, 4 episodes in" is TMDB season 3 episodes 13 to 16.
#[tokio::test]
async fn a_later_part_of_a_season_is_offset_onto_tmdb_numbering() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();
    cache_show(&h, 1429, "Attack on Titan", &[(1, 25), (2, 12), (3, 22)]).await;

    let (status, body, _) = h
        .post(
            "/api/import/apply",
            json!({ "on_conflict": "overwrite", "items": [
                { "kind": "tv", "tmdb_id": 1429, "status": "completed", "season": 3,
                  "episode_offset": 0, "episode_total": 12 },
                { "kind": "tv", "tmdb_id": 1429, "status": "watching", "season": 3,
                  "episode_offset": 12, "progress": 4 }
            ]}),
            Some(&cookie),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let ticked: Vec<(i64,)> = sqlx::query_as(
        "SELECT e.episode_number FROM watch_event w JOIN episode e ON e.id = w.episode_id
          WHERE e.season_number = 3 ORDER BY e.episode_number",
    )
    .fetch_all(&h.state.pool)
    .await
    .unwrap();
    let numbers: Vec<i64> = ticked.into_iter().map(|(n,)| n).collect();
    assert_eq!(numbers, (1..=16).collect::<Vec<_>>());
}

/// Two-factor sign-in: setup needs a working code, sign-in then asks for one,
/// a code works once, recovery codes work once, and the password turns it off.
#[tokio::test]
async fn two_factor_sign_in_end_to_end() {
    let h = Harness::new().await;
    let creds = json!({ "username": "mihai", "password": "a-long-enough-pass" });
    let (_, _, cookie) = h.post("/api/auth/setup", creds.clone(), None).await;
    let cookie = cookie.unwrap();

    let (status, _, _) = h
        .post("/api/auth/two-factor/start", json!({}), Some(&cookie))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (pending,): (String,) = sqlx::query_as("SELECT totp_pending FROM app_user")
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    let secret = frog::totp::base32_decode(&pending).unwrap();
    let step = frog::totp::step_at(chrono::Utc::now().timestamp());
    let code = |s: i64| format!("{:06}", frog::totp::code_at(&secret, s));

    let (status, _, _) = h
        .post(
            "/api/auth/two-factor/confirm",
            json!({ "code": "000000" }),
            Some(&cookie),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a wrong code must not turn it on"
    );

    let (status, body, _) = h
        .post(
            "/api/auth/two-factor/confirm",
            json!({ "code": code(step) }),
            Some(&cookie),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let recovery: Vec<String> = serde_json::from_value(body["recovery_codes"].clone()).unwrap();
    assert_eq!(recovery.len(), 10);

    // Password alone is no longer enough, and says why.
    let (status, body, cookie_out) = h.post("/api/auth/login", creds.clone(), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["two_factor"], true);
    assert!(cookie_out.is_none());

    let with = |c: &str| {
        let mut v = creds.clone();
        v["code"] = json!(c);
        v
    };
    let (status, body, _) = h.post("/api/auth/login", with("123456"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["two_factor"], true);

    // The setup code's step is spent; the next step's code works once.
    let (status, _, _) = h.post("/api/auth/login", with(&code(step)), None).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "a code cannot be replayed"
    );
    let (status, _, signed_in) = h.post("/api/auth/login", with(&code(step + 1)), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(signed_in.is_some());
    let (status, _, _) = h.post("/api/auth/login", with(&code(step + 1)), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Recovery codes, typed loosely, work exactly once.
    let loose = recovery[0].to_uppercase().replace('-', " ");
    let (status, _, _) = h.post("/api/auth/login", with(&loose), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = h.post("/api/auth/login", with(&recovery[0]), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (_, body) = h.get("/api/auth/two-factor", Some(&cookie)).await;
    assert_eq!(body["enabled"], true);
    assert_eq!(body["recovery_codes_left"], 9);

    let (status, _, _) = h
        .post(
            "/api/auth/two-factor/disable",
            json!({ "password": "wrong-password" }),
            Some(&cookie),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = h
        .post(
            "/api/auth/two-factor/disable",
            json!({ "password": "a-long-enough-pass" }),
            Some(&cookie),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = h.post("/api/auth/login", creds, None).await;
    assert_eq!(status, StatusCode::OK);
}

/// Put a film with credits into the TMDB cache, keyed like `Tmdb::movie`.
async fn cache_film(h: &Harness, id: i64, name: &str, year: &str, actors: &[(i64, &str)]) {
    let detail = json!({
        "id": id,
        "title": name,
        "release_date": format!("{year}-05-01"),
        "runtime": 100,
        "genres": [{ "id": 18, "name": "Drama" }],
        "credits": {
            "cast": actors.iter().enumerate().map(|(i, (pid, pname))| json!({
                "id": pid, "name": pname, "order": i
            })).collect::<Vec<_>>(),
            "crew": [{ "id": 900, "name": "Same Director", "job": "Director" }]
        },
        "production_companies": [{ "id": 50, "name": "Pond Pictures" }]
    });
    let key = format!(
        "/movie/{id}?lang=en-US&append_to_response=credits,videos,images,watch/providers,recommendations,similar,external_ids,release_dates,keywords&include_image_language=en,null,ja"
    );
    sqlx::query(
        "INSERT INTO tmdb_cache (cache_key, body, fetched_at, expires_at)
         VALUES (?, ?, '2026-01-01T00:00:00Z', '2099-01-01T00:00:00Z')",
    )
    .bind(key)
    .bind(detail.to_string())
    .execute(&h.state.pool)
    .await
    .unwrap();
}

/// Where to watch answers for the country a request came from, or the one
/// chosen in Settings, and a provider's long dash leaves as a hyphen while
/// the kept name stays as it was written.
#[tokio::test]
async fn a_titles_page_answers_for_the_viewers_country_and_without_long_dashes() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();

    let stream =
        |id: i64, name: &str| json!({ "flatrate": [{ "provider_id": id, "provider_name": name }] });
    let detail = json!({
        "id": 31,
        "title": "Mission \u{2013} Possible",
        "overview": "A plan\u{2014}and a frog.",
        "release_date": "2020-05-01",
        "runtime": 100,
        "genres": [{ "id": 18, "name": "Drama" }],
        "watch/providers": { "results": {
            "BE": stream(1, "Belgian Stream"),
            "US": stream(2, "American Stream"),
            "FR": stream(3, "French Stream"),
        }},
    });
    sqlx::query(
        "INSERT INTO tmdb_cache (cache_key, body, fetched_at, expires_at)
         VALUES (?, ?, '2026-01-01T00:00:00Z', '2099-01-01T00:00:00Z')",
    )
    .bind("/movie/31?lang=en-US&append_to_response=credits,videos,images,watch/providers,recommendations,similar,external_ids,release_dates,keywords&include_image_language=en,null,ja")
    .bind(detail.to_string())
    .execute(&h.state.pool)
    .await
    .unwrap();
    let id = h.tid("movie", 31).await;

    let page = |country: Option<&'static str>| {
        let mut req = Request::builder()
            .uri(format!("/api/t/{id}"))
            .header(header::COOKIE, &cookie);
        if let Some(country) = country {
            req = req.header("cf-ipcountry", country);
        }
        h.call(req.body(Body::empty()).unwrap())
    };
    let stream_of = |body: &Value| body["providers"]["flatrate"][0]["name"].clone();

    // Nothing chosen and no country said: the instance's own.
    let (status, body, _) = page(None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["provider_region"], "BE");
    assert_eq!(stream_of(&body), "Belgian Stream");
    assert_eq!(body["item"]["name"], "Mission - Possible");
    let whole = body.to_string();
    assert!(whole.contains("A plan - and a frog."), "{whole}");
    assert!(!whole.contains(['\u{2013}', '\u{2014}']), "{whole}");
    let (kept,): (String,) = sqlx::query_as("SELECT name FROM title WHERE id = ?")
        .bind(id)
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(
        kept, "Mission \u{2013} Possible",
        "what is kept is not changed"
    );

    // Where the request came from.
    let (_, body, _) = page(Some("US")).await;
    assert_eq!(body["provider_region"], "US");
    assert_eq!(stream_of(&body), "American Stream");

    // A choice wins over it, and leaving it empty follows the request again.
    h.put("/api/settings", json!({ "region": "fr" }), Some(&cookie))
        .await;
    let (_, body, _) = page(Some("US")).await;
    assert_eq!(body["provider_region"], "FR");
    assert_eq!(stream_of(&body), "French Stream");
    let (_, status) = h.get("/api/auth/status", Some(&cookie)).await;
    assert_eq!(status["region"], "FR");
    assert_eq!(status["region_auto"], "BE");

    h.put("/api/settings", json!({ "region": "" }), Some(&cookie))
        .await;
    let (_, body, _) = page(Some("US")).await;
    assert_eq!(body["provider_region"], "US");
}

/// Credits are stored when a title is added, and stats rank people, genres,
/// decades and ratings over all time or over one year's dated watches.
#[tokio::test]
async fn stats_cover_all_time_and_a_single_year() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();

    cache_film(
        &h,
        11,
        "Older Film",
        "1994",
        &[(1, "Lead Actor"), (2, "Other")],
    )
    .await;
    cache_film(
        &h,
        12,
        "Newer Film",
        "2021",
        &[(1, "Lead Actor"), (3, "Third")],
    )
    .await;

    for (id, rating) in [(11, 95.0), (12, 70.0)] {
        let req = axum::http::Request::builder()
            .uri(format!("/api/t/{}/library", h.tid("movie", id).await))
            .method("PUT")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::COOKIE, &cookie)
            .body(Body::from(
                json!({ "status": "completed", "rating": rating }).to_string(),
            ))
            .unwrap();
        let (status, body, _) = h.call(req).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    let (people,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM title_person")
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    // 2 + 2 cast, a director each, a studio each.
    assert_eq!(people, 8);

    // Finishing a film records that you watched it -- once, however often
    // the status is set again.
    let film = h.tid("movie", 11).await;
    let put = |id: i64, body: Value| {
        axum::http::Request::builder()
            .uri(format!("/api/t/{id}/library"))
            .method("PUT")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::COOKIE, &cookie)
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    h.call(put(film, json!({ "status": "completed" }))).await;
    h.call(put(film, json!({ "rating": 95.0 }))).await;
    let (watches,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM watch_event WHERE episode_id IS NULL AND undated = 0")
            .fetch_one(&h.state.pool)
            .await
            .unwrap();
    assert_eq!(watches, 2, "one watch per finished film");
    sqlx::query("DELETE FROM watch_event")
        .execute(&h.state.pool)
        .await
        .unwrap();

    sqlx::query(
        "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at, undated)
         VALUES (1, 1, NULL, '2025-12-30T20:00:00Z', 0),
                (1, 1, NULL, '2025-12-31T20:00:00Z', 0),
                (1, 2, NULL, '2026-03-02T20:00:00Z', 0),
                (1, 2, NULL, '2020-01-01T00:00:00Z', 1)",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    let (status, all) = h.get("/api/stats", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{all}");
    assert_eq!(all["years"], json!([2026, 2025]));
    assert_eq!(
        all["totals"]["films"],
        json!(2),
        "a film once however often it was watched, undated watches included"
    );
    // A profile says what Stats says: one definition of each figure.
    let (_, me) = h.get("/api/account", Some(&cookie)).await;
    let (_, profile) = h
        .get(
            &format!("/api/profiles/{}", me["username"].as_str().unwrap()),
            Some(&cookie),
        )
        .await;
    assert_eq!(profile["stats"]["films"], all["totals"]["films"]);
    assert_eq!(profile["stats"]["minutes"], all["totals"]["minutes"]);
    assert_eq!(
        profile["stats"]["mean_rating"],
        all["totals"]["mean_rating"]
    );
    assert_eq!(
        profile["genres"][0],
        json!({ "name": "Drama", "titles": 2 })
    );
    assert_eq!(all["totals"]["minutes"], json!(400));
    assert_eq!(all["totals"]["days"], json!(3));
    assert_eq!(all["genres"][0]["name"], json!("Drama"));
    assert_eq!(all["genres"][0]["titles"], json!(2));
    assert_eq!(
        all["decades"],
        json!([{ "decade": 1990, "titles": 1 }, { "decade": 2020, "titles": 1 }])
    );
    assert_eq!(all["ratings"][9], json!(1));
    assert_eq!(all["ratings"][6], json!(1));
    assert_eq!(all["streaks"]["longest"]["days"], json!(2));
    assert_eq!(all["people"]["actors"][0]["name"], json!("Lead Actor"));
    assert_eq!(all["people"]["actors"][0]["titles"], json!(2));
    assert_eq!(all["people"]["directors"][0]["titles"], json!(2));
    assert_eq!(all["people"]["studios"][0]["name"], json!("Pond Pictures"));
    assert_eq!(
        all["top_films"][0]["name"],
        json!("Older Film"),
        "highest rated first"
    );
    assert_eq!(
        all["timeline"].as_array().unwrap().len(),
        2,
        "one point per year"
    );

    let (status, y) = h.get("/api/stats?year=2025", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{y}");
    assert_eq!(y["totals"]["films"], json!(1), "one film, watched twice");
    assert_eq!(y["timeline"].as_array().unwrap().len(), 12);
    assert_eq!(
        y["timeline"][11]["films"],
        json!(2),
        "a month shows each watch"
    );
    assert_eq!(y["people"]["actors"][0]["titles"], json!(1));
    assert_eq!(y["ratings"][6], json!(0), "only titles watched that year");
    assert_eq!(y["decades"], json!([{ "decade": 1990, "titles": 1 }]));

    let (status, _) = h.get("/api/stats?year=12", Some(&cookie)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = h.get("/api/stats", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

/// Films finished before a watch was recorded get one, undated, so they count
/// all time without appearing in the diary.
#[tokio::test]
async fn finished_films_without_a_watch_get_an_undated_one() {
    let h = Harness::new().await;
    an_owner(&h).await;
    sqlx::query(
        "INSERT INTO title_seed (kind, tmdb_id, name) VALUES
            ('movie', 1, 'Finished'), ('movie', 2, 'Planned'), ('movie', 3, 'Watched')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, finished_at, added_at, updated_at) VALUES
            (1, 1, 'completed', '2024-02-02T10:00:00Z', '2024-01-01T00:00:00Z', '2024-02-02T10:00:00Z'),
            (1, 2, 'planned', NULL, '2024-01-01T00:00:00Z', '2024-01-01T00:00:00Z'),
            (1, 3, 'completed', '2024-03-03T10:00:00Z', '2024-01-01T00:00:00Z', '2024-03-03T10:00:00Z')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO watch_event (user_id, title_id, watched_at) VALUES (1, 3, '2023-12-24T20:00:00Z')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    // 0006 backfilled this before personal rows had an owner, so replaying
    // that file against today's schema is not a thing that can happen. The
    // backfill it performed is what matters, written for the current columns.
    sqlx::query(
        "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at, is_rewatch,
                                  source, undated)
         SELECT l.user_id, l.title_id, NULL, COALESCE(l.finished_at, l.updated_at),
                0, 'manual', 1
           FROM library_entry l
           JOIN title t ON t.id = l.title_id
          WHERE t.kind = 'movie'
            AND l.status = 'completed'
            AND NOT EXISTS (SELECT 1 FROM watch_event w
                             WHERE w.user_id = l.user_id AND w.title_id = l.title_id)",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    let rows: Vec<(i64, i64)> =
        sqlx::query_as("SELECT title_id, undated FROM watch_event ORDER BY title_id")
            .fetch_all(&h.state.pool)
            .await
            .unwrap();
    assert_eq!(rows, vec![(1, 1), (3, 0)]);
}

/// Titles stored before credits were kept are filled in by the worker.
#[tokio::test]
async fn the_worker_backfills_credits_for_older_titles() {
    let h = Harness::with_tmdb_key("test-key").await;
    an_owner(&h).await;
    cache_film(&h, 21, "Old Entry", "2001", &[(5, "Someone")]).await;
    sqlx::query("INSERT INTO title_seed (kind, tmdb_id, name) VALUES ('movie', 21, 'Old Entry')")
        .execute(&h.state.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at)
         VALUES (1, 1, 'completed', '2024-01-01T00:00:00Z', '2024-01-01T00:00:00Z')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    assert_eq!(frog::jobs::backfill_credits_once(&h.state).await, 1);
    assert_eq!(
        frog::jobs::backfill_credits_once(&h.state).await,
        0,
        "done once"
    );
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM title_person WHERE name = 'Someone'")
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(n, 1);
}

/// TMDB's answers are kept gzipped. Ones kept as plain text before still
/// read, and the worker packs them a batch at a time.
#[tokio::test]
async fn cached_answers_are_packed_and_older_ones_still_read() {
    let h = Harness::with_tmdb_key("test-key").await;
    cache_film(&h, 23, "Plain Text", "2010", &[(7, "Someone")]).await;
    let film = h.state.tmdb.movie(23).await.unwrap();
    assert_eq!(film["title"], json!("Plain Text"));

    assert_eq!(frog::tmdb::pack_older(&h.state.pool, 100).await.unwrap(), 1);
    assert_eq!(frog::tmdb::pack_older(&h.state.pool, 100).await.unwrap(), 0);
    let (kind,): (String,) = sqlx::query_as("SELECT typeof(body) FROM tmdb_cache")
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(kind, "blob");
    assert_eq!(
        h.state.tmdb.movie(23).await.unwrap(),
        film,
        "the same answer"
    );

    let big = json!({ "cast": vec![json!({ "name": "A name that repeats", "order": 1 }); 200] });
    let packed = frog::tmdb::pack(&big);
    assert!(
        packed.len() * 10 < big.to_string().len(),
        "{} bytes",
        packed.len()
    );
    assert_eq!(frog::tmdb::unpack(&packed), Some(big));
    assert_eq!(frog::tmdb::unpack(b"{\"a\":1}"), Some(json!({ "a": 1 })));
    assert_eq!(frog::tmdb::unpack(b"not json"), None);
}

/// A title already stored opens from the cached detail without storing it
/// again; the backfill still writes its credits, and asks only once.
#[tokio::test]
async fn the_credits_backfill_finishes_a_title_that_was_already_stored() {
    let h = Harness::with_tmdb_key("test-key").await;
    an_owner(&h).await;
    cache_film(&h, 22, "Stored Before", "2007", &[(6, "Someone Else")]).await;
    sqlx::query(
        "INSERT INTO title_seed (kind, tmdb_id, name) VALUES ('movie', 22, 'Stored Before')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE title SET refreshed_at = '2026-11-16T00:00:00Z', people_synced_at = NULL")
        .execute(&h.state.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at)
         VALUES (1, 1, 'completed', '2024-01-01T00:00:00Z', '2024-01-01T00:00:00Z')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    assert_eq!(frog::jobs::backfill_credits_once(&h.state).await, 1);
    assert_eq!(
        frog::jobs::backfill_credits_once(&h.state).await,
        0,
        "not asked again"
    );
    let (n,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM title_person WHERE name = 'Someone Else'")
            .fetch_one(&h.state.pool)
            .await
            .unwrap();
    assert_eq!(n, 1);
}

/// Each account's browser says which zone it is in, which decides when
/// midnight is for an episode with no time. A zone nobody knows is ignored.
#[tokio::test]
async fn each_account_keeps_the_time_zone_its_browser_reports() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    let pool = &h.state.pool;
    let id = |name: &'static str| async move {
        sqlx::query_as::<_, (i64,)>("SELECT id FROM app_user WHERE username = ?")
            .bind(name)
            .fetch_one(pool)
            .await
            .unwrap()
            .0
    };
    let (owner_id, guest_id) = (id("mihai").await, id("zjef").await);
    assert_eq!(
        frog::announce::time_zone(pool, owner_id).await,
        chrono_tz::UTC,
        "nothing reported yet"
    );

    let mut sub = browser_subscription("https://fcm.googleapis.com/fcm/send/zone-1");
    sub["time_zone"] = json!("Europe/Brussels");
    let (status, body, _) = h.post("/api/push/subscribe", sub, Some(&owner)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut sub = browser_subscription("https://fcm.googleapis.com/fcm/send/zone-2");
    sub["time_zone"] = json!("Mars/Olympus_Mons");
    let (status, _, _) = h.post("/api/push/subscribe", sub, Some(&guest)).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "an unknown zone does not refuse the device"
    );

    assert_eq!(
        frog::announce::time_zone(pool, owner_id).await,
        chrono_tz::Europe::Brussels
    );
    assert_eq!(
        frog::announce::time_zone(pool, guest_id).await,
        chrono_tz::UTC
    );
}

/// A browser subscription with real P-256 keys, as `PushSubscription.toJSON()`.
fn browser_subscription(endpoint: &str) -> Value {
    use base64::Engine;
    let rng = ring::rand::SystemRandom::new();
    let key =
        ring::agreement::EphemeralPrivateKey::generate(&ring::agreement::ECDH_P256, &rng).unwrap();
    let public = key.compute_public_key().unwrap();
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    json!({
        "endpoint": endpoint,
        "keys": { "p256dh": b64.encode(public.as_ref()), "auth": b64.encode([7u8; 16]) }
    })
}

#[tokio::test]
async fn push_subscriptions_are_validated_and_counted() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();

    let (status, body) = h.get("/api/push", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let key = body["public_key"].as_str().unwrap().to_string();
    assert_eq!(key.len(), 87, "65 bytes, base64url without padding");
    let (_, again) = h.get("/api/push", Some(&cookie)).await;
    assert_eq!(again["public_key"], json!(key), "the key is generated once");

    let (status, _, _) = h
        .post(
            "/api/push/subscribe",
            browser_subscription("https://127.0.0.1/steal"),
            Some(&cookie),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "never a local address");

    let mut broken = browser_subscription("https://fcm.googleapis.com/fcm/send/x");
    broken["keys"]["p256dh"] = json!("nope");
    let (status, _, _) = h.post("/api/push/subscribe", broken, Some(&cookie)).await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "keys we cannot encrypt for"
    );

    let endpoint = "https://fcm.googleapis.com/fcm/send/device-1";
    let (status, body, _) = h
        .post(
            "/api/push/subscribe",
            browser_subscription(endpoint),
            Some(&cookie),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, body) = h.get("/api/push", Some(&cookie)).await;
    assert_eq!(body["devices"], json!(1));

    h.post(
        "/api/push/unsubscribe",
        json!({ "endpoint": endpoint }),
        Some(&cookie),
    )
    .await;
    let (_, body) = h.get("/api/push", Some(&cookie)).await;
    assert_eq!(body["devices"], json!(0));

    let (status, _) = h.get("/api/push", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

/// What gets announced: episodes the minute they air when the time is known,
/// at midnight on their day when it is not, films on their release day;
/// each once, never what you watched or switched off.
#[tokio::test]
async fn new_episodes_and_films_are_announced_once_when_they_come_out() {
    use chrono::TimeZone;
    let h = Harness::new().await;
    an_owner(&h).await;
    let at = |hour: u32, minute: u32| {
        chrono::Utc
            .with_ymd_and_hms(2026, 10, 26, hour, minute, 0)
            .unwrap()
    };

    sqlx::query(
        "INSERT INTO title_seed (kind, tmdb_id, name, poster_path) VALUES
            ('tv', 1, 'Followed', '/f.jpg'), ('tv', 2, 'Muted', NULL), ('tv', 3, 'Dropped', NULL),
            ('tv', 4, 'Timed', NULL), ('movie', 5, 'A Film', '/p.jpg')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE title SET backdrop_path = '/wide.jpg', release_date = '2026-10-26' WHERE name = 'A Film'")
        .execute(&h.state.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, notify, added_at, updated_at) VALUES
            (1, 1, 'watching', 1, 'x', 'x'), (1, 2, 'watching', 0, 'x', 'x'),
            (1, 3, 'dropped', 1, 'x', 'x'), (1, 4, 'watching', 1, 'x', 'x'),
            (1, 5, 'planned', 1, 'x', 'x')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO episode (title_id, season_number, episode_number, name, air_date, air_at) VALUES
            (1, 2, 1, 'Premiere',  '2026-10-25', NULL),
            (1, 2, 2, 'Second',    '2026-10-26', NULL),
            (1, 2, 3, 'Tomorrow',  '2026-10-27', NULL),
            (1, 2, 4, 'Last week', '2026-10-19', NULL),
            (1, 0, 1, 'Special',   '2026-10-26', NULL),
            (2, 1, 1, 'Muted',     '2026-10-26', NULL),
            (3, 1, 1, 'Dropped',   '2026-10-26', NULL),
            (4, 1, 1, 'Tonight',   '2026-10-26', '2026-10-26T21:00:00Z')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    let pool = &h.state.pool;
    let due = |now| async move {
        frog::announce::due(pool, 1, now, chrono_tz::UTC)
            .await
            .unwrap()
    };

    // Midday: the undated-time episodes and the film, not the one airing tonight.
    let noon = due(at(12, 0)).await;
    let names: Vec<&str> = noon.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["Followed", "A Film"], "{noon:?}");
    assert_eq!(noon[0].episode_ids.len(), 2);
    let payload = noon[0].payload();
    assert_eq!(payload["title"], json!("Followed"));
    assert_eq!(payload["body"], json!("2 new episodes · S2 E1-E2"));
    // The show's own address, by Frog's id.
    assert_eq!(
        payload["url"],
        json!(format!("/t/{}", h.tid("tv", 1).await))
    );
    // No backdrop: the poster stands in.
    assert_eq!(payload["image"], json!("/img/w780/f.jpg"));
    let film = noon[1].payload();
    assert_eq!(film["body"], json!("Out today"));
    assert_eq!(film["image"], json!("/img/w780/wide.jpg"));

    // At the minute it airs, and not before.
    let names = |list: &[frog::announce::Announcement]| {
        list.iter().map(|a| a.name.clone()).collect::<Vec<_>>()
    };
    assert!(!names(&due(at(20, 59)).await).contains(&"Timed".to_string()));
    let tonight = due(at(21, 0)).await;
    let timed = tonight.iter().find(|a| a.name == "Timed").unwrap();
    assert_eq!(
        timed.payload()["body"],
        json!("New episode · S1 E1 · Tonight")
    );

    // Midnight is the account's own: in Auckland the 27th has begun at 12:00 UTC.
    let far = frog::announce::due(pool, 1, at(12, 0), chrono_tz::Pacific::Auckland)
        .await
        .unwrap();
    let followed = far.iter().find(|a| a.name == "Followed").unwrap();
    assert_eq!(followed.episode_ids.len(), 2, "the 26th and the 27th");

    // Watching one leaves a single-episode line.
    sqlx::query(
        "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at) VALUES (1, 1, 1, 'x')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    assert_eq!(
        due(at(12, 0)).await[0].payload()["body"],
        json!("New episode · S2 E2 · Second")
    );

    sqlx::query("INSERT INTO push_sent (user_id, episode_id, sent_at) VALUES (1, 2, 'x')")
        .execute(&h.state.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO push_sent_title (user_id, title_id, sent_at) VALUES (1, 5, 'x')")
        .execute(&h.state.pool)
        .await
        .unwrap();
    assert!(due(at(12, 0)).await.is_empty());

    // A show watched to the end comes back with a new season: announced on
    // the day, without waiting for its status to move back to Watching.
    sqlx::query("INSERT INTO title_seed (kind, tmdb_id, name) VALUES ('tv', 6, 'Back Again')")
        .execute(&h.state.pool)
        .await
        .unwrap();
    let back = h.tid("tv", 6).await;
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, notify, added_at, updated_at)
         VALUES (1, ?, 'completed', 1, 'x', 'x')",
    )
    .bind(back)
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO episode (title_id, season_number, episode_number, name, air_date)
         VALUES (?, 2, 1, 'Return', '2026-10-26')",
    )
    .bind(back)
    .execute(&h.state.pool)
    .await
    .unwrap();
    assert_eq!(names(&due(at(12, 0)).await), ["Back Again"]);
}

/// The worker's show refresh asks TMDB again rather than reading what a page
/// view kept for twelve hours: the detail and the seasons it names are past
/// their time, and every other answer is left alone.
#[tokio::test]
async fn a_show_refresh_reads_past_what_was_kept() {
    let h = Harness::new().await;
    let pool = &h.state.pool;
    let tv = "/tv/77?lang=en-US&append_to_response=credits,videos,images,watch/providers,recommendations,similar,external_ids,content_ratings,keywords&include_image_language=en,null,ja";
    let keys = [
        tv,
        "/tv/77/season/1?lang=en-US",
        "/tv/77/season/2?lang=en-US",
        "/tv/78/season/2?lang=en-US",
    ];
    for key in keys {
        sqlx::query(
            "INSERT INTO tmdb_cache (cache_key, body, fetched_at, expires_at)
             VALUES (?, '{\"credits\":{\"cast\":[{\"id\":1}]}}', '2026-01-01T00:00:00Z',
                     '2099-01-01T00:00:00Z')",
        )
        .bind(key)
        .execute(pool)
        .await
        .unwrap();
    }
    assert_eq!(h.state.tmdb.kept("tv", 77).await.map(|k| k.1), Some(true));

    h.state.tmdb.expire_tv(77).await;
    h.state.tmdb.expire_seasons(77, &[2]).await;

    assert_eq!(
        h.state.tmdb.kept("tv", 77).await.map(|k| k.1),
        Some(false),
        "kept, but no longer current"
    );
    let mut current = Vec::new();
    for key in keys {
        let (expires,): (String,) =
            sqlx::query_as("SELECT expires_at FROM tmdb_cache WHERE cache_key = ?")
                .bind(key)
                .fetch_one(pool)
                .await
                .unwrap();
        current.push(expires.starts_with("2099"));
    }
    assert_eq!(current, [false, true, false, true]);
}

/// TMDB often lists an episode, or gives it its day, only after it aired,
/// and the refresh may meet it a day later still. It is announced when Frog
/// learns of it if it came out in the last week, for a show already listed
/// and followed; a show listed or followed for the first time announces
/// nothing it already had.
#[tokio::test]
async fn an_episode_listed_after_it_aired_is_still_announced() {
    use chrono::TimeZone;
    let h = Harness::new().await;
    an_owner(&h).await;
    let pool = &h.state.pool;
    let noon = chrono::Utc
        .with_ymd_and_hms(2026, 10, 26, 12, 0, 0)
        .unwrap();
    sqlx::query(
        "INSERT INTO title_seed (kind, tmdb_id, name) VALUES
            ('tv', 1, 'Listed Late'), ('tv', 2, 'Just Added'), ('tv', 3, 'First Listing')",
    )
    .execute(pool)
    .await
    .unwrap();
    let (late, added, first) = (
        h.tid("tv", 1).await,
        h.tid("tv", 2).await,
        h.tid("tv", 3).await,
    );
    for (title, added_at) in [
        (late, "2026-09-01T00:00:00Z"),
        (added, "2026-10-26T09:30:00Z"),
        (first, "2026-09-01T00:00:00Z"),
    ] {
        sqlx::query(
            "INSERT INTO library_entry (user_id, title_id, status, notify, added_at, updated_at)
             VALUES (1, ?, 'watching', 1, ?, ?)",
        )
        .bind(title)
        .bind(added_at)
        .bind(added_at)
        .execute(pool)
        .await
        .unwrap();
    }
    let learned = "2026-10-26T10:00:00Z";
    for (title, episode, day, dated_at) in [
        // Listed long ago: what makes the show one Frog already knew.
        (late, 1, "2026-10-15", None),
        // Out on Thursday, listed this morning: told.
        (late, 2, "2026-10-22", Some(learned)),
        // Out three weeks ago: too old to call new.
        (late, 3, "2026-10-05", Some(learned)),
        // Learned two days ago and not told then: past the day and a half.
        (late, 4, "2026-10-23", Some("2026-10-24T10:00:00Z")),
        // Not out yet.
        (late, 5, "2026-10-29", Some(learned)),
        (added, 1, "2026-10-15", None),
        (added, 2, "2026-10-23", Some(learned)),
        (first, 1, "2026-10-15", Some(learned)),
        (first, 2, "2026-10-23", Some(learned)),
    ] {
        sqlx::query(
            "INSERT INTO episode (title_id, season_number, episode_number, air_date, dated_at)
             VALUES (?, 1, ?, ?, ?)",
        )
        .bind(title)
        .bind(episode)
        .bind(day)
        .bind(dated_at)
        .execute(pool)
        .await
        .unwrap();
    }

    let due = frog::announce::due(pool, 1, noon, chrono_tz::UTC)
        .await
        .unwrap();
    let told: Vec<(&str, Vec<i64>)> = due
        .iter()
        .map(|a| {
            (
                a.name.as_str(),
                a.episodes.iter().map(|e| e.1).collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(told, [("Listed Late", vec![2])]);

    // Told once.
    frog::announce::run(&h.state, noon).await.unwrap();
    let again = frog::announce::due(pool, 1, noon + chrono::Duration::minutes(1), chrono_tz::UTC)
        .await
        .unwrap();
    assert!(again.is_empty(), "{again:?}");
    let (lines,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM notification WHERE user_id = 1 AND kind = 'episode'")
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(lines, 1);
}

#[tokio::test]
async fn a_show_can_be_muted_from_its_library_entry() {
    let h = Harness::new().await;
    show_with_seasons(&h).await;
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at)
         VALUES (1, 1, 'watching', 'x', 'x')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    // The title is not in the TMDB cache, so go through the store directly.
    let patch = frog::store::LibraryPatch {
        notify: Some(false),
        ..Default::default()
    };
    let entry = frog::store::apply_patch(&h.state.pool, 1, 1, &patch)
        .await
        .unwrap();
    assert!(!entry.notify);
    assert_eq!(entry.status, "watching", "nothing else changes");
}

impl Harness {
    /// Any method with a JSON body, for routes beyond GET and POST.
    async fn send(
        &self,
        method: &str,
        path: &str,
        body: Value,
        cookie: &str,
    ) -> (StatusCode, Value) {
        let req = Request::builder()
            .uri(path)
            .method(method)
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::COOKIE, cookie)
            .body(Body::from(body.to_string()))
            .unwrap();
        let (s, v, _) = self.call(req).await;
        (s, v)
    }
}

/// Five titles: three shows at different points, two films (one seen).
async fn shelf_library(h: &Harness) -> String {
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, release_date, genres_json, poster_path) VALUES
            (1, 'tv', 101, 'Half Watched', '2019-01-01', '[\"Drama\"]', '/a.jpg'),
            (2, 'tv', 102, 'Untouched',    '2021-01-01', '[\"Comedy\"]', '/b.jpg'),
            (3, 'tv', 103, 'Finished',     '2010-01-01', '[\"Drama\"]', '/c.jpg'),
            (4, 'movie', 201, 'Seen Film',  '1999-01-01', '[\"Drama\"]', NULL),
            (5, 'movie', 202, 'Unseen Film','2024-01-01', '[\"Horror\"]', '/e.jpg')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, rating, favourite, added_at, updated_at) VALUES
            (1, 1, 'watching', 85.0, 1, '2026-01-01', 'x'),
            (1, 2, 'planned', 90.0, 0, '2026-01-02', 'x'),
            (1, 3, 'completed', 80.0, 0, '2026-01-03', 'x'),
            (1, 4, 'completed', 70.0, 0, '2026-01-04', 'x'),
            (1, 5, 'planned', NULL, 0, '2026-01-05', 'x')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO episode (id, title_id, season_number, episode_number) VALUES
            (1, 1, 1, 1), (2, 1, 1, 2), (3, 2, 1, 1), (4, 3, 1, 1), (5, 3, 0, 1)",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at) VALUES
            (1, 1, 1, 'x'), (1, 3, 4, 'x'), (1, 4, NULL, 'x')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    cookie.unwrap()
}

fn names(body: &Value) -> Vec<String> {
    body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap().to_string())
        .collect()
}

/// A title can sit on a hand-picked shelf without being in the library. Its
/// episodes still count, and what the shelf shows is what its own page would.
#[tokio::test]
async fn a_shelf_counts_the_episodes_of_a_title_outside_the_library() {
    let h = Harness::new().await;
    let cookie = shelf_library(&h).await;
    sqlx::query("UPDATE episode SET air_date = '2020-01-01' WHERE title_id = 1")
        .execute(&h.state.pool)
        .await
        .unwrap();

    let (_, body, _) = h
        .post(
            "/api/shelves",
            json!({ "name": "Kept", "kind": "manual", "title_ids": [1, 3] }),
            Some(&cookie),
        )
        .await;
    let id = body["shelf"]["id"].as_i64().unwrap();
    sqlx::query("DELETE FROM library_entry WHERE user_id = 1 AND title_id = 1")
        .execute(&h.state.pool)
        .await
        .unwrap();

    let (status, body) = h.get(&format!("/api/shelves/{id}"), Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let outside = &body["items"][0];
    assert_eq!(outside["name"], json!("Half Watched"));
    assert_eq!(outside["entry"], Value::Null);
    assert_eq!(outside["total_episodes"], json!(2));
    assert_eq!(outside["watched_episodes"], json!(1));
}

/// A watchlist says how long each title is and how much is left: a film until
/// it is seen, a show by what is out and unwatched, the shelf by its sum.
#[tokio::test]
async fn a_watchlist_counts_the_time_left() {
    let h = Harness::new().await;
    let cookie = shelf_library(&h).await;
    sqlx::query(
        "UPDATE title SET runtime = CASE id WHEN 1 THEN 45 WHEN 2 THEN 30 WHEN 4 THEN 120 ELSE 100 END",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE episode SET air_date = '2020-01-01'")
        .execute(&h.state.pool)
        .await
        .unwrap();
    // One more episode of Untouched, not out yet: it counts in its length only.
    sqlx::query(
        "INSERT INTO episode (id, title_id, season_number, episode_number, air_date)
         VALUES (6, 2, 1, 2, '2999-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    let (_, body, _) = h
        .post(
            "/api/shelves",
            json!({ "name": "Tonight", "kind": "watchlist", "title_ids": [1, 2, 4, 5] }),
            Some(&cookie),
        )
        .await;
    let id = body["shelf"]["id"].as_i64().unwrap();

    let (status, body) = h.get(&format!("/api/shelves/{id}"), Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let lengths = &body["lengths"];
    assert_eq!(lengths["1"]["total"], json!(90));
    assert_eq!(lengths["1"]["left"], json!(45));
    assert_eq!(lengths["1"]["episodes_left"], json!(1));
    assert_eq!(lengths["2"]["total"], json!(60));
    assert_eq!(lengths["2"]["left"], json!(30));
    assert_eq!(lengths["4"]["left"], json!(0));
    assert_eq!(lengths["4"]["watched"], json!(true));
    assert_eq!(lengths["5"]["left"], json!(100));

    let (_, list) = h.get("/api/shelves", Some(&cookie)).await;
    let shelf = &list["shelves"][0];
    assert_eq!(shelf["minutes"], json!({ "total": 370, "left": 175 }));
    assert_eq!(shelf["books"][0]["name"], json!("Half Watched"));
    assert_eq!(shelf["books"][0]["minutes"], json!(90));
    assert_eq!(shelf["books"][0]["year"], json!("2019"));
}

/// A watchlist holds titles without putting them in the library, and stays a
/// watchlist through a delete and its undo.
#[tokio::test]
async fn a_watchlist_holds_titles_outside_the_library() {
    let h = Harness::new().await;
    let cookie = shelf_library(&h).await;
    sqlx::query("DELETE FROM library_entry WHERE user_id = 1 AND title_id = 1")
        .execute(&h.state.pool)
        .await
        .unwrap();

    let (status, body, _) = h
        .post(
            "/api/shelves",
            json!({ "name": "To watch", "kind": "watchlist" }),
            Some(&cookie),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["shelf"]["kind"], json!("watchlist"));
    let id = body["shelf"]["id"].as_i64().unwrap();

    let (status, _, _) = h
        .post(
            &format!("/api/shelves/{id}/items"),
            json!({ "title_id": 1 }),
            Some(&cookie),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (entries,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM library_entry WHERE user_id = 1 AND title_id = 1")
            .fetch_one(&h.state.pool)
            .await
            .unwrap();
    assert_eq!(entries, 0, "still not in the library");

    let (_, body) = h.get(&format!("/api/shelves/{id}"), Some(&cookie)).await;
    assert_eq!(body["shelf"]["kind"], json!("watchlist"));
    assert_eq!(body["items"][0]["entry"], Value::Null);
    let (_, membership) = h.get("/api/t/1/shelves", Some(&cookie)).await;
    assert_eq!(membership["shelves"][0]["on"], json!(true));

    let req = Request::builder()
        .uri(format!("/api/shelves/{id}"))
        .method("DELETE")
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .unwrap();
    let (_, gone, _) = h.call(req).await;
    assert_eq!(gone["kind"], json!("watchlist"));
    let (_, back, _) = h.post("/api/shelves", gone, Some(&cookie)).await;
    assert_eq!(back["shelf"]["kind"], json!("watchlist"));
    assert_eq!(back["shelf"]["count"], json!(1));
}

/// Home is built from one reading of the account's numbers: each row still
/// shows its own.
#[tokio::test]
async fn home_rows_each_show_their_own_numbers() {
    let h = Harness::new().await;
    let cookie = shelf_library(&h).await;
    sqlx::query("UPDATE episode SET air_date = '2020-01-01'")
        .execute(&h.state.pool)
        .await
        .unwrap();

    let (status, body) = h.get("/api/home", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let hero = &body["hero"]["item"];
    assert_eq!(hero["name"], json!("Half Watched"));
    assert_eq!(hero["watched_episodes"], json!(1));
    assert_eq!(hero["total_episodes"], json!(2));
    assert_eq!(hero["entry"]["status"], json!("watching"));

    let recent = body["recent"].as_array().unwrap();
    let finished = recent.iter().find(|i| i["name"] == "Finished").unwrap();
    // The special does not count.
    assert_eq!(finished["watched_episodes"], json!(1));
    assert_eq!(finished["total_episodes"], json!(1));
    assert_eq!(finished["entry"]["rating"], json!(80.0));
}

#[tokio::test]
async fn a_manual_shelf_keeps_your_order_and_comes_back_after_delete() {
    let h = Harness::new().await;
    let cookie = shelf_library(&h).await;

    let (status, body, _) = h
        .post(
            "/api/shelves",
            json!({ "name": "  Comfort  ", "kind": "manual" }),
            Some(&cookie),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["shelf"]["name"], json!("Comfort"), "trimmed");
    let id = body["shelf"]["id"].as_i64().unwrap();

    for tmdb in [103, 101, 202] {
        let kind = if tmdb > 200 { "movie" } else { "tv" };
        let (s, b, _) = h
            .post(
                &format!("/api/shelves/{id}/items"),
                json!({ "title_id": h.tid(kind, tmdb).await }),
                Some(&cookie),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{b}");
    }
    // Adding twice changes nothing.
    h.post(
        &format!("/api/shelves/{id}/items"),
        json!({ "title_id": h.tid("tv", 101).await }),
        Some(&cookie),
    )
    .await;

    let (_, body) = h.get(&format!("/api/shelves/{id}"), Some(&cookie)).await;
    assert_eq!(names(&body), ["Finished", "Half Watched", "Unseen Film"]);

    let (s, _) = h
        .send(
            "PUT",
            &format!("/api/shelves/{id}/items/order"),
            json!({ "title_ids": [5, 3, 1] }),
            &cookie,
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let (_, body) = h.get(&format!("/api/shelves/{id}"), Some(&cookie)).await;
    assert_eq!(names(&body), ["Unseen Film", "Finished", "Half Watched"]);

    let (_, list) = h.get("/api/shelves", Some(&cookie)).await;
    assert_eq!(list["shelves"][0]["count"], json!(3));
    assert_eq!(
        list["shelves"][0]["posters"],
        json!(["/e.jpg", "/c.jpg", "/a.jpg"])
    );

    let (_, membership) = h
        .get(
            &format!("/api/t/{}/shelves", h.tid("tv", 101).await),
            Some(&cookie),
        )
        .await;
    assert_eq!(membership["shelves"][0]["on"], json!(true));
    let (_, membership) = h
        .get(
            &format!("/api/t/{}/shelves", h.tid("tv", 102).await),
            Some(&cookie),
        )
        .await;
    assert_eq!(membership["shelves"][0]["on"], json!(false));

    let gone = h.tid("tv", 103).await;
    let req = Request::builder()
        .uri(format!("/api/shelves/{id}/items/{gone}"))
        .method("DELETE")
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .unwrap();
    h.call(req).await;
    let (_, body) = h.get(&format!("/api/shelves/{id}"), Some(&cookie)).await;
    assert_eq!(names(&body), ["Unseen Film", "Half Watched"]);

    // Delete hands back enough to undo it.
    let req = Request::builder()
        .uri(format!("/api/shelves/{id}"))
        .method("DELETE")
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .unwrap();
    let (s, gone, _) = h.call(req).await;
    assert_eq!(s, StatusCode::OK);
    let (_, list) = h.get("/api/shelves", Some(&cookie)).await;
    assert_eq!(list["shelves"], json!([]));
    let (items_left,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM shelf_item")
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(items_left, 0, "items go with the shelf");

    let (_, back, _) = h.post("/api/shelves", gone, Some(&cookie)).await;
    let back_id = back["shelf"]["id"].as_i64().unwrap();
    let (_, body) = h
        .get(&format!("/api/shelves/{back_id}"), Some(&cookie))
        .await;
    assert_eq!(
        names(&body),
        ["Unseen Film", "Half Watched"],
        "undo restores order"
    );
}

#[tokio::test]
async fn smart_shelves_follow_their_rules() {
    let h = Harness::new().await;
    let cookie = shelf_library(&h).await;

    let smart = |rules: Value| json!({ "name": "Smart", "kind": "smart", "rules": rules });
    let make = |rules: Value| {
        let h = &h;
        let cookie = cookie.clone();
        async move {
            let (s, body, _) = h.post("/api/shelves", smart(rules), Some(&cookie)).await;
            assert_eq!(s, StatusCode::OK, "{body}");
            let id = body["shelf"]["id"].as_i64().unwrap();
            let (_, body) = h.get(&format!("/api/shelves/{id}"), Some(&cookie)).await;
            let mut n = names(&body);
            n.sort();
            n
        }
    };

    // The roadmap's example: shows in progress rated 8 or more.
    assert_eq!(
        make(json!({ "kind": "tv", "progress": "started", "min_rating": 80 })).await,
        ["Half Watched"]
    );
    assert_eq!(
        make(json!({ "progress": "unstarted" })).await,
        ["Unseen Film", "Untouched"]
    );
    assert_eq!(
        make(json!({ "progress": "finished" })).await,
        ["Finished", "Seen Film"],
        "a special left unwatched does not keep a show unfinished"
    );
    assert_eq!(
        make(json!({ "progress": "unfinished", "kind": "tv" })).await,
        ["Half Watched", "Untouched"]
    );
    assert_eq!(
        make(json!({ "genres": ["Drama", "Horror"], "to_year": 2015 })).await,
        ["Finished", "Seen Film"]
    );
    assert_eq!(
        make(json!({ "statuses": ["planned"], "max_rating": 95 })).await,
        ["Untouched"],
        "an unrated title has no rating to compare"
    );
    assert_eq!(make(json!({ "favourite": true })).await, ["Half Watched"]);
    assert_eq!(make(json!({})).await.len(), 5, "no rules is everything");

    // Sorting and limits follow the library's own keys.
    let (_, body, _) = h
        .post(
            "/api/shelves",
            smart(json!({ "sort": "rating", "order": "desc", "limit": 2 })),
            Some(&cookie),
        )
        .await;
    let id = body["shelf"]["id"].as_i64().unwrap();
    let (_, body) = h.get(&format!("/api/shelves/{id}"), Some(&cookie)).await;
    assert_eq!(names(&body), ["Untouched", "Half Watched"]);

    for bad in [
        json!({ "statuses": ["binged"] }),
        json!({ "progress": "halfway" }),
        json!({ "min_rating": 140 }),
        json!({ "kind": "podcast" }),
    ] {
        let (s, _, _) = h
            .post("/api/shelves", smart(bad.clone()), Some(&cookie))
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}");
    }
    let (s, _, _) = h
        .post(
            "/api/shelves",
            json!({ "name": "   ", "kind": "manual" }),
            Some(&cookie),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "a name is required");

    // A smart shelf cannot be filled by hand.
    let (s, _, _) = h
        .post(
            &format!("/api/shelves/{id}/items"),
            json!({ "title_id": h.tid("tv", 101).await }),
            Some(&cookie),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let (s, body) = h
        .send(
            "PUT",
            &format!("/api/shelves/{id}"),
            json!({ "name": "Top two", "rules": { "kind": "movie" } }),
            &cookie,
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert_eq!(body["shelf"]["name"], json!("Top two"));
    assert_eq!(body["shelf"]["count"], json!(2));
}

/// Cache a film whose TMDB recommendations are the given (id, poster) pairs.
async fn cache_recommending(h: &Harness, id: i64, recs: &[(i64, Option<&str>)]) {
    let detail = json!({
        "id": id,
        "title": format!("Seed {id}"),
        "poster_path": "/p.jpg", "overview": "A film.", "genres": [{ "id": 18, "name": "Drama" }],
        "release_date": "2020-01-01", "vote_count": 120, "runtime": 100,
        "recommendations": { "results": recs.iter().map(|(rid, poster)| json!({
            "id": rid, "title": format!("Pick {rid}"), "poster_path": poster, "release_date": "2020-01-01",
            "overview": "A film.", "genre_ids": [18], "vote_count": 120, "popularity": 9.0
        })).collect::<Vec<_>>() }
    });
    let key = format!(
        "/movie/{id}?lang=en-US&append_to_response=credits,videos,images,watch/providers,recommendations,similar,external_ids,release_dates,keywords&include_image_language=en,null,ja"
    );
    sqlx::query(
        "INSERT INTO tmdb_cache (cache_key, body, fetched_at, expires_at)
         VALUES (?, ?, '2026-01-01T00:00:00Z', '2099-01-01T00:00:00Z')",
    )
    .bind(key)
    .bind(detail.to_string())
    .execute(&h.state.pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn because_you_watched_skips_your_library_and_never_repeats() {
    let h = Harness::with_tmdb_key("test-key").await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();

    // Two seeds rated highly, one rated low (never a seed), and one tracked
    // title that the first seed recommends.
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name) VALUES
            (1, 'movie', 10, 'Seed 10'), (2, 'movie', 20, 'Seed 20'),
            (3, 'movie', 30, 'Meh'), (4, 'movie', 101, 'Pick 101')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, rating, added_at, updated_at) VALUES
            (1, 1, 'completed', 95, 'x', 'x'), (1, 2, 'completed', 80, 'x', 'x'),
            (1, 3, 'completed', 40, 'x', 'x'), (1, 4, 'planned', NULL, 'x', 'x')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    cache_recommending(
        &h,
        10,
        &[
            (101, Some("/p.jpg")),
            (102, None),
            (103, Some("/p.jpg")),
            (104, Some("/p.jpg")),
            (105, Some("/p.jpg")),
            (106, Some("/p.jpg")),
        ],
    )
    .await;
    // The second seed mostly repeats the first; what is left is too few for
    // a row of its own.
    cache_recommending(
        &h,
        20,
        &[
            (103, Some("/p.jpg")),
            (104, Some("/p.jpg")),
            (105, Some("/p.jpg")),
            (201, Some("/p.jpg")),
        ],
    )
    .await;

    let (status, body) = h.get("/api/home/because", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let rows = body["rows"].as_array().unwrap();
    // Either seed may lead, by the time of day; whichever does, the other's
    // leftovers are too few for a row of their own.
    assert_eq!(rows.len(), 1, "{body}");
    let ids: Vec<i64> = rows[0]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["tmdb_id"].as_i64().unwrap())
        .collect();
    let expected: &[i64] = match rows[0]["seed"]["name"].as_str() {
        Some("Seed 10") => &[103, 104, 105, 106],
        Some("Seed 20") => &[103, 104, 105, 201],
        other => panic!("a seed rated low led: {other:?}"),
    };
    assert_eq!(ids, expected, "not what you track, not what has no poster");

    let plain = Harness::new().await;
    let (_, _, c) = plain
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let (_, body) = plain.get("/api/home/because", c.as_deref()).await;
    assert_eq!(body["rows"], json!([]), "no key, no rows, no error");
}

#[tokio::test]
async fn featured_is_trending_with_a_picture_and_not_in_your_library() {
    let h = Harness::with_tmdb_key("test-key").await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();

    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name) VALUES (1, 'movie', 301, 'Mine')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at)
         VALUES (1, 1, 'planned', 'x', 'x')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    let film = |id: i64, backdrop: Option<&str>| {
        json!({ "id": id, "media_type": "movie", "title": format!("Seed {id}"),
                "poster_path": "/p.jpg", "backdrop_path": backdrop, "release_date": "2026-01-01",
                "overview": "A film.", "genre_ids": [18], "vote_count": 120, "popularity": 9.0 })
    };
    let trending = json!({ "results": [
        film(301, Some("/b.jpg")),
        film(302, None),
        { "id": 900, "media_type": "person", "name": "Someone" },
        film(303, Some("/b.jpg")),
        film(304, Some("/b.jpg")),
        film(305, Some("/b.jpg")),
        film(306, Some("/b.jpg")),
        film(307, Some("/b.jpg")),
    ]});
    sqlx::query(
        "INSERT INTO tmdb_cache (cache_key, body, fetched_at, expires_at)
         VALUES ('/trending/all/week?lang=en-US', ?, '2026-01-01T00:00:00Z', '2099-01-01T00:00:00Z')",
    )
    .bind(trending.to_string())
    .execute(&h.state.pool)
    .await
    .unwrap();
    for id in 303..=307 {
        cache_recommending(&h, id, &[]).await;
    }

    let names = |body: &serde_json::Value| -> Vec<String> {
        body["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["item"]["name"].as_str().unwrap().to_string())
            .collect()
    };
    let (status, body) = h.get("/api/home/featured", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        names(&body),
        ["Seed 303", "Seed 304", "Seed 305", "Seed 306"],
        "not yours, not without a picture, not a person, four at most"
    );
    assert!(
        body["items"][0]["item"]["id"].as_i64().is_some(),
        "a Frog title: {body}"
    );
    let ranks: Vec<i64> = body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["rank"].as_i64().unwrap())
        .collect();
    assert_eq!(ranks, [3, 4, 5, 6], "TMDB's own places, people not counted");
    let (_, again) = h.get("/api/home/featured", Some(&cookie)).await;
    assert_eq!(names(&again), names(&body), "read back from the catalog");

    let (status, _) = h.get("/api/home/featured", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let plain = Harness::new().await;
    let (_, _, c) = plain
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let (_, body) = plain.get("/api/home/featured", c.as_deref()).await;
    assert_eq!(
        body["items"],
        json!([]),
        "no key, nothing featured, no error"
    );
}

/// A database migrated from a checkout with other line endings still starts;
/// a migration whose SQL really changed is still refused.
#[tokio::test]
async fn migrations_differing_only_in_line_endings_are_accepted() {
    use sha2::{Digest, Sha384};

    let h = Harness::new().await;
    let pool = &h.state.pool;
    let migrator = frog::db::migrator();
    let first = migrator.iter().next().unwrap();

    // Record migration 1 as if it had been applied from the other ending.
    let other = if first.sql.as_str().contains("\r\n") {
        first.sql.as_str().replace("\r\n", "\n")
    } else {
        first.sql.as_str().replace('\n', "\r\n")
    };
    let foreign = Sha384::digest(other.as_bytes()).to_vec();
    sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = ?")
        .bind(&foreign)
        .bind(first.version)
        .execute(pool)
        .await
        .unwrap();
    assert!(
        migrator.run(pool).await.is_err(),
        "without reconciling, sqlx refuses"
    );

    frog::db::heal_line_endings(pool, &migrator).await.unwrap();
    migrator
        .run(pool)
        .await
        .expect("reconciled, it starts again");

    // A real edit is not something to paper over.
    let edited = Sha384::digest(b"DROP TABLE title;").to_vec();
    sqlx::query("UPDATE _sqlx_migrations SET checksum = ? WHERE version = ?")
        .bind(&edited)
        .bind(first.version)
        .execute(pool)
        .await
        .unwrap();
    frog::db::heal_line_endings(pool, &migrator).await.unwrap();
    assert!(migrator.run(pool).await.is_err());
}

/// After a failed update the previous image starts on a database that already
/// holds the new release's migrations. It must come up rather than refuse, or
/// a rollback leaves the site down.
#[tokio::test]
async fn an_older_binary_starts_on_a_newer_schema() {
    let h = Harness::new().await;
    let url = h.state.config.database_url.clone();

    // A migration from a release this binary has never heard of, applied.
    sqlx::query(
        "INSERT INTO _sqlx_migrations
             (version, description, success, checksum, execution_time)
         VALUES (299912312359, 'from the future', 1, X'00', 0)",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    assert!(
        sqlx::migrate!("./migrations")
            .run(&h.state.pool)
            .await
            .is_err(),
        "sqlx's default refuses it"
    );
    h.state.pool.close().await;

    let pool = frog::db::connect(&url)
        .await
        .expect("starts on a schema one step ahead");
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM _sqlx_migrations WHERE version = ?")
        .bind(299912312359_i64)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 1, "and leaves the newer record alone");
}

// ---------------------------------------------------------------------------
// Up next.
// ---------------------------------------------------------------------------

/// A signed-in owner watching a show of three aired seasons of four episodes,
/// plus a special. Returns the cookie.
async fn watching_a_long_show(h: &Harness) -> String {
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let pool = &h.state.pool;
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name) VALUES (1, 'tv', 60572, 'Pokémon')",
    )
    .execute(pool)
    .await
    .unwrap();
    for season in 0..=3 {
        for episode in 1..=4 {
            sqlx::query(
                "INSERT INTO episode (title_id, season_number, episode_number, air_date)
                 VALUES (1, ?, ?, '2020-01-01')",
            )
            .bind(season)
            .bind(episode)
            .execute(pool)
            .await
            .unwrap();
        }
    }
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at)
         VALUES (1, 1, 'watching', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
    )
    .execute(pool)
    .await
    .unwrap();
    cookie.unwrap()
}

/// Record watches: (season, episode, when), `None` for an undated one.
async fn watched(h: &Harness, watches: &[(i64, i64, Option<&str>)]) {
    for (season, episode, at) in watches {
        sqlx::query(
            "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at, is_rewatch,
                                      source, undated)
             SELECT 1, 1, id, ?, 0, 'manual', ?
               FROM episode WHERE title_id = 1 AND season_number = ? AND episode_number = ?",
        )
        .bind(at.unwrap_or("2026-10-29T12:00:00Z"))
        .bind(at.is_none())
        .bind(season)
        .bind(episode)
        .execute(&h.state.pool)
        .await
        .unwrap();
    }
}

async fn next_up(h: &Harness) -> Option<(i64, i64)> {
    frog::store::next_episode(&h.state.pool, 1, 1)
        .await
        .unwrap()
        .map(|n| (n.season_number, n.episode_number))
}

async fn clear_watches(h: &Harness) {
    sqlx::query("DELETE FROM watch_event WHERE user_id = 1")
        .execute(&h.state.pool)
        .await
        .unwrap();
}

/// Watched in order, the next episode is simply the next one, across a
/// season boundary, and a show not started begins at the beginning.
#[tokio::test]
async fn up_next_follows_a_show_watched_in_order() {
    let h = Harness::new().await;
    watching_a_long_show(&h).await;

    assert_eq!(next_up(&h).await, Some((1, 1)), "nothing watched yet");

    watched(
        &h,
        &[
            (1, 1, Some("2026-01-01T20:00:00Z")),
            (1, 2, Some("2026-01-02T20:00:00Z")),
        ],
    )
    .await;
    assert_eq!(next_up(&h).await, Some((1, 3)));

    watched(
        &h,
        &[
            (1, 3, Some("2026-01-03T20:00:00Z")),
            (1, 4, Some("2026-01-04T20:00:00Z")),
        ],
    )
    .await;
    assert_eq!(next_up(&h).await, Some((2, 1)), "on to the next season");

    // A special never counts as where you are.
    watched(&h, &[(0, 4, Some("2026-01-05T20:00:00Z"))]).await;
    assert_eq!(next_up(&h).await, Some((2, 1)));
}

/// After an import, up next follows the latest watching, not the first gap
/// left somewhere early in the show.
#[tokio::test]
async fn up_next_continues_from_the_latest_watch_not_the_first_gap() {
    let h = Harness::new().await;
    watching_a_long_show(&h).await;

    // Undated, as an import ticks them: two from season 1, most of season 3.
    watched(
        &h,
        &[(1, 1, None), (1, 2, None), (3, 1, None), (3, 2, None)],
    )
    .await;
    assert_eq!(next_up(&h).await, Some((3, 3)), "not S01E03");

    // Dated: the most recent watch decides, wherever it is in the show.
    clear_watches(&h).await;
    watched(
        &h,
        &[
            (2, 2, Some("2026-03-01T20:00:00Z")),
            (1, 1, Some("2026-01-01T20:00:00Z")),
            (1, 2, Some("2026-01-02T20:00:00Z")),
        ],
    )
    .await;
    assert_eq!(next_up(&h).await, Some((2, 3)));

    // A dated watch earlier in the show than the furthest undated one does
    // not pull it back.
    watched(&h, &[(3, 3, None)]).await;
    assert_eq!(next_up(&h).await, Some((3, 4)));

    // Nothing left after where you are: back to what was skipped.
    watched(&h, &[(3, 4, Some("2026-03-02T20:00:00Z"))]).await;
    assert_eq!(next_up(&h).await, Some((1, 3)));
}

/// Home shows the same episode the title page does.
#[tokio::test]
async fn home_continues_from_where_you_are() {
    let h = Harness::new().await;
    let cookie = watching_a_long_show(&h).await;
    watched(&h, &[(1, 1, None), (3, 1, None)]).await;

    let (status, body) = h.get("/api/home", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // The only show in progress leads Home, so it is the hero.
    let next = &body["hero"]["next"];
    assert_eq!(
        (
            next["season_number"].as_i64(),
            next["episode_number"].as_i64()
        ),
        (Some(3), Some(2)),
        "{body}"
    );
}

// ---------------------------------------------------------------------------
// Isolation between accounts.
//
// Frog was single-user, so these are the tests that have to keep being true:
// nothing one account stores may be read or changed by another, on any route.
// The checks go through the HTTP surface rather than the store, because that
// is the only thing an actual attacker can reach.
// ---------------------------------------------------------------------------

/// Two accounts: the owner from first-run, and a second one that signed up.
/// They follow each other, as everyone did before sign-up opened. Returns a
/// cookie for each.
async fn two_accounts(h: &Harness) -> (String, String) {
    let (code, _, owner) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass", "remember": true }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    let owner = owner.expect("setup signs the owner in");

    let (code, body, guest) = sign_up(h, "zjef", "another-long-pass").await;
    assert_eq!(code, StatusCode::OK, "{body:?}");
    let guest = guest.expect("signing up signs you in");
    for (who, whom) in [(&owner, "zjef"), (&guest, "mihai")] {
        let (code, body, _) = h
            .put(
                &format!("/api/profiles/{whom}/follow"),
                json!({}),
                Some(who),
            )
            .await;
        assert_eq!(code, StatusCode::OK, "{body:?}");
    }
    // Following tells the followed; the fixture's own follows are setup, not
    // news, so they leave nothing on either page.
    sqlx::query("DELETE FROM notification WHERE kind = 'follow'")
        .execute(&h.state.pool)
        .await
        .unwrap();

    (owner, guest)
}

/// A new account, signed up with an address of its own name.
async fn sign_up(h: &Harness, name: &str, password: &str) -> (StatusCode, Value, Option<String>) {
    h.post(
        "/api/auth/signup",
        json!({
            "username": name,
            "email": format!("{}@example.com", name.to_lowercase().replace(' ', "")),
            "password": password,
            "remember": true,
        }),
        None,
    )
    .await
}

/// Make an account an administrator, as the owner does in Administration.
async fn promote(h: &Harness, owner: &str, name: &str) {
    let id = user_id(h, name).await;
    let (code, body, _) = h
        .put(
            &format!("/api/admin/users/{id}"),
            json!({ "role": "admin" }),
            Some(owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body:?}");
}

/// A film, a show with one aired episode, and the owner's own history of both.
async fn seed_owner_history(h: &Harness) {
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, runtime) VALUES
            (1, 'movie', 1, 'Private Film', 100),
            (2, 'tv', 2, 'Private Show', 30)",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO episode (id, title_id, season_number, episode_number, name, air_date)
         VALUES (1, 2, 1, 1, 'Pilot', '2026-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, rating, favourite, notes,
                                    added_at, updated_at)
         VALUES (1, 1, 'completed', 90.0, 1, 'mine', '2026-01-01', '2026-01-01'),
                (1, 2, 'watching', 70.0, 0, NULL, '2026-01-01', '2026-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at)
         VALUES (1, 1, NULL, '2026-01-02T20:00:00Z'),
                (1, 2, 1, '2026-01-03T20:00:00Z')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO episode_state (user_id, episode_id, notes, updated_at)
         VALUES (1, 1, 'a private note', '2026-01-03')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO shelf (id, user_id, name, kind, rules_json, position, created_at)
         VALUES (1, 1, 'Owner shelf', 'manual', '{}', 0, '2026-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO shelf_item (shelf_id, title_id, position) VALUES (1, 1, 0)")
        .execute(&h.state.pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_second_account_sees_none_of_the_first_accounts_data() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    seed_owner_history(&h).await;

    h.post("/api/settings", json!({}), Some(&owner)).await;
    let (code, _, _) = h
        .put(
            "/api/settings",
            json!({ "theme": "pond-secret" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK);

    // The owner can see their own things, so the assertions below mean
    // something.
    let (_, mine) = h.get("/api/library", Some(&owner)).await;
    assert_eq!(mine["items"].as_array().unwrap().len(), 2);

    let (code, body) = h.get("/api/library", Some(&guest)).await;
    assert_eq!(code, StatusCode::OK);
    assert!(
        body["items"].as_array().unwrap().is_empty(),
        "the guest sees an empty library, got {body:?}"
    );

    let (_, body) = h.get("/api/library/stats", Some(&guest)).await;
    assert_eq!(body["films_watched"], json!(0));
    assert_eq!(body["episodes_watched"], json!(0));
    assert_eq!(body["minutes_watched"], json!(0));
    assert_eq!(body["mean_rating"], Value::Null);
    assert!(body["by_status"].as_object().unwrap().is_empty());

    let (_, body) = h.get("/api/stats", Some(&guest)).await;
    assert_eq!(body["totals"]["films"], json!(0));
    assert_eq!(body["totals"]["episodes"], json!(0));
    assert!(body["years"].as_array().unwrap().is_empty());

    let (_, body) = h.get("/api/home", Some(&guest)).await;
    for row in ["continuing", "waiting", "recent", "favourites"] {
        if let Some(list) = body[row].as_array() {
            assert!(list.is_empty(), "{row} leaked, got {body:?}");
        }
    }
    assert_eq!(body["hero"], Value::Null, "the hero leaked: {body:?}");

    let (_, body) = h.get("/api/diary", Some(&guest)).await;
    assert!(body["entries"].as_array().unwrap().is_empty());
    assert_eq!(body["total"], json!(0));
    assert_eq!(body["undated"], json!(0));

    let (_, body) = h.get("/api/calendar", Some(&guest)).await;
    assert!(body["entries"].as_array().unwrap().is_empty());

    let (_, body) = h.get("/api/shelves", Some(&guest)).await;
    assert!(body["shelves"].as_array().unwrap().is_empty());

    // Someone else's shelf is simply not there, by id.
    let (code, _) = h.get("/api/shelves/1", Some(&guest)).await;
    assert_eq!(code, StatusCode::NOT_FOUND);

    let (_, body) = h
        .get(
            &format!("/api/t/{}/shelves", h.tid("movie", 1).await),
            Some(&guest),
        )
        .await;
    assert!(body["shelves"].as_array().unwrap().is_empty());

    let (_, body) = h.get("/api/export/library.json", Some(&guest)).await;
    assert!(body["titles"].as_array().unwrap().is_empty());
    assert_eq!(body["settings"], json!({}));

    // Preferences are per account, so the owner's theme is not the guest's.
    let (_, body) = h.get("/api/settings", Some(&guest)).await;
    assert_eq!(body, json!({}), "the owner's settings leaked: {body:?}");

    let (_, body) = h.get("/api/push", Some(&guest)).await;
    assert_eq!(body["devices"], json!(0));
}

/// Unticking an episode watched three times clears all three, and undo puts
/// all three back on their own days, rewatches still rewatches.
#[tokio::test]
async fn undoing_an_untick_puts_back_every_watch() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    seed_owner_history(&h).await;
    let show = h.tid("tv", 2).await;
    let path = format!("/api/t/{show}/episodes/1/1/watch");
    for day in ["2024-01-01", "2025-01-01"] {
        let (code, _, _) = h
            .post(
                &path,
                json!({ "watched": true, "watched_at": format!("{day}T20:00:00Z") }),
                Some(&owner),
            )
            .await;
        assert_eq!(code, StatusCode::OK);
    }
    let held = |h: &Harness| {
        let pool = h.state.pool.clone();
        async move {
            let rows: Vec<(String, bool)> = sqlx::query_as(
                "SELECT watched_at, is_rewatch FROM watch_event w JOIN episode e ON e.id = w.episode_id
                  WHERE w.user_id = 1 AND e.title_id = ? AND e.season_number = 1
                    AND e.episode_number = 1
                  ORDER BY watched_at",
            )
            .bind(show)
            .fetch_all(&pool)
            .await
            .unwrap();
            rows
        }
    };
    let before = held(&h).await;
    assert!(before.len() >= 2, "{before:?}");

    let (code, answer, _) = h
        .post(&path, json!({ "watched": false }), Some(&owner))
        .await;
    assert_eq!(code, StatusCode::OK);
    assert!(held(&h).await.is_empty());
    assert_eq!(answer["cleared"].as_array().unwrap().len(), before.len());

    let (code, _, _) = h
        .post(
            &path,
            json!({ "watched": true, "restore": answer["cleared"] }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(held(&h).await, before);
}

#[tokio::test]
async fn a_second_account_cannot_change_the_first_accounts_data() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    seed_owner_history(&h).await;

    // Removing "the same" film only ever removes your own row.
    let (code, _, _) = h
        .delete(
            &format!("/api/t/{}/library", h.tid("movie", 1).await),
            Some(&guest),
        )
        .await;
    assert!(
        code == StatusCode::OK || code == StatusCode::NOT_FOUND,
        "{code}"
    );

    // Ticking the shared episode records the guest's watch, never the owner's.
    let (code, _, _) = h
        .post(
            &format!("/api/t/{}/episodes/1/1/watch", h.tid("tv", 2).await),
            json!({ "watched": true }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    // ...and un-ticking it does not clear the owner's.
    let (code, _, _) = h
        .post(
            &format!("/api/t/{}/episodes/1/1/watch", h.tid("tv", 2).await),
            json!({ "watched": false }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::OK);

    // Someone else's shelf cannot be renamed, emptied or deleted.
    let (code, _, _) = h
        .put(
            "/api/shelves/1",
            json!({ "name": "Taken over" }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::NOT_FOUND);
    let (code, _, _) = h
        .post(
            "/api/shelves/1/items",
            json!({ "title_id": h.tid("tv", 2).await }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::NOT_FOUND);
    let (code, _, _) = h.delete("/api/shelves/1", Some(&guest)).await;
    assert_eq!(code, StatusCode::NOT_FOUND);

    // Nor can their diary be rewritten.
    let (code, body, _) = h
        .post(
            "/api/diary/redate",
            json!({
                "title_id": h.tid("movie", 1).await,
                "day": "2026-01-02",
                "when": "unknown",
            }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(body["changed"], json!(0), "the guest redated someone else");

    // The owner's rows are exactly as they were.
    let film_id = h.tid("movie", 1).await;
    let (_, mine) = h.get("/api/library", Some(&owner)).await;
    let items = mine["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "the owner lost a title: {mine:?}");
    let film = items
        .iter()
        .find(|i| i["id"] == json!(film_id))
        .expect("the film is still there");
    assert_eq!(film["entry"]["rating"], json!(90.0));
    assert_eq!(film["entry"]["notes"], json!("mine"));

    let (_, diary) = h.get("/api/diary", Some(&owner)).await;
    assert_eq!(diary["total"], json!(2), "the owner's diary changed");
    assert_eq!(diary["undated"], json!(0));

    let (_, shelves) = h.get("/api/shelves", Some(&owner)).await;
    let shelves = shelves["shelves"].as_array().unwrap();
    assert_eq!(shelves.len(), 1);
    assert_eq!(shelves[0]["name"], json!("Owner shelf"));
    assert_eq!(shelves[0]["count"], json!(1));

    let (_, show) = h.get("/api/library?status=watching", Some(&owner)).await;
    let watched = show["items"][0]["watched_episodes"].clone();
    assert_eq!(watched, json!(1), "the owner's progress changed: {show:?}");
}

#[tokio::test]
async fn only_administrators_reach_the_admin_routes() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;

    let (code, _) = h.get("/api/admin/users", Some(&owner)).await;
    assert_eq!(code, StatusCode::OK);

    let (code, body) = h.get("/api/admin/users", Some(&guest)).await;
    assert_eq!(code, StatusCode::FORBIDDEN, "{body:?}");

    let id = user_id(&h, "mihai").await;
    let (code, _, _) = h
        .post(
            &format!("/api/admin/users/{id}/clear-profile"),
            json!({}),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN);

    // Invite links are gone for good.
    let (code, _) = h.get("/api/invites", Some(&owner)).await;
    assert_eq!(code, StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------------------
// What the server's jobs did (deploy/ops-log.sh writes it, Frog reads it).
// ---------------------------------------------------------------------------

/// Append lines to the log beside the test database, as the scripts do.
fn ops_log(h: &Harness, lines: &[(&str, &str, bool, &str)]) {
    use std::io::Write;
    let path = frog::ops::log_path(&h.state.config.database_url).unwrap();
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    for (at, kind, ok, reason) in lines {
        let line = json!({ "at": at, "kind": kind, "ok": ok, "reason": reason });
        writeln!(file, "{line}").unwrap();
    }
}

/// The admin page reads the latest backup, update and rollback, and nobody
/// below administrator can.
#[tokio::test]
async fn administrators_see_what_the_server_jobs_did() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;

    let (code, body) = h.get("/api/admin/server", Some(&owner)).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(body["recorded"], json!(false), "no log yet: {body}");
    assert_eq!(body["backup"], Value::Null);

    ops_log(
        &h,
        &[
            (
                "2026-10-28T03:00:00.000Z",
                "backup",
                true,
                "Nightly backup copied off the server.",
            ),
            (
                "2026-10-29T03:00:00.000Z",
                "backup",
                false,
                "Nightly backup could not be copied off the server; it is kept on the server.",
            ),
            (
                "2026-10-29T04:00:00.000Z",
                "update",
                false,
                "The new image (0123456789ab) never became healthy.",
            ),
            (
                "2026-10-29T04:02:00.000Z",
                "rollback",
                true,
                "Back on the previous image.",
            ),
        ],
    );
    // A torn line from a script killed half way does not hide the rest.
    std::fs::OpenOptions::new()
        .append(true)
        .open(frog::ops::log_path(&h.state.config.database_url).unwrap())
        .and_then(|mut f| std::io::Write::write_all(&mut f, b"{\"at\":\"2026-10-29T05"))
        .unwrap();

    let (_, body) = h.get("/api/admin/server", Some(&owner)).await;
    assert_eq!(body["recorded"], json!(true));
    assert_eq!(body["backup"]["ok"], json!(false), "{body}");
    assert_eq!(body["backup"]["at"], "2026-10-29T03:00:00.000Z");
    assert_eq!(body["update"]["ok"], json!(false));
    assert_eq!(body["rollback"]["reason"], "Back on the previous image.");

    let (code, _) = h.get("/api/admin/server", Some(&guest)).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (code, _) = h.get("/api/admin/server", None).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
}

/// Each failure reaches administrators once: not again on the next check,
/// and not again when the update timer retries the same broken release.
#[tokio::test]
async fn administrators_are_told_about_each_failure_once() {
    let h = Harness::new().await;
    two_accounts(&h).await;
    let owner_id = 1;
    let told = || frog::jobs::report_ops_failures(&h.state);

    assert_eq!(told().await.unwrap(), vec![], "no log, nothing to do");

    // The first look starts from now rather than replaying old history.
    ops_log(
        &h,
        &[(
            "2026-10-27T03:00:00.000Z",
            "backup",
            false,
            "An old failure.",
        )],
    );
    assert_eq!(
        told().await.unwrap(),
        vec![(owner_id, 0)],
        "only administrators"
    );

    let broken = "The new image (0123456789ab) never became healthy.";
    ops_log(
        &h,
        &[
            ("2026-10-29T04:00:00.000Z", "update", false, broken),
            (
                "2026-10-29T04:02:00.000Z",
                "rollback",
                true,
                "Back on the previous image.",
            ),
        ],
    );
    assert_eq!(told().await.unwrap(), vec![(owner_id, 1)]);
    assert_eq!(told().await.unwrap(), vec![(owner_id, 0)], "not twice");

    // The timer tries the same release again a quarter of an hour later.
    ops_log(&h, &[("2026-10-29T04:15:00.000Z", "update", false, broken)]);
    assert_eq!(
        told().await.unwrap(),
        vec![(owner_id, 0)],
        "a repeat is not news"
    );

    // A different release failing is.
    ops_log(
        &h,
        &[(
            "2026-10-29T06:00:00.000Z",
            "update",
            false,
            "The new image (ba9876543210) never became healthy.",
        )],
    );
    assert_eq!(told().await.unwrap(), vec![(owner_id, 1)]);

    // So is the same failure coming back after things worked again.
    ops_log(
        &h,
        &[
            (
                "2026-10-30T03:00:00.000Z",
                "backup",
                true,
                "Nightly backup copied off the server.",
            ),
            (
                "2026-10-31T03:00:00.000Z",
                "backup",
                false,
                "An old failure.",
            ),
        ],
    );
    assert_eq!(told().await.unwrap(), vec![(owner_id, 1)]);
}

#[tokio::test]
async fn anyone_signs_up_with_a_name_and_an_address_of_their_own() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;

    let join = |name: &str, email: &str| {
        let body = json!({
            "username": name,
            "email": email,
            "password": "yet-another-long-pass",
        });
        h.post("/api/auth/signup", body, None)
    };

    let (code, body, cookie) = join("first", "first@example.com").await;
    assert_eq!(code, StatusCode::OK, "{body:?}");
    let first = cookie.expect("signing up signs you in");
    // No mail relay here, so the address counts as confirmed at once.
    assert_eq!(body["verify"], json!(false));
    let (_, status) = h.get("/api/auth/status", Some(&first)).await;
    assert_eq!(status["verified"], json!(true));
    assert_eq!(status["role"], json!("user"));

    // The same address again, however it is written, is refused.
    let (code, body, _) = join("second", "FIRST@Example.com").await;
    assert_eq!(code, StatusCode::CONFLICT, "{body:?}");
    // So are names kept for the site, and addresses that delete themselves.
    let (code, _, _) = join("admin", "a@example.com").await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    let (code, _, _) = join("Couch_Frog", "b@example.com").await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    let (code, _, _) = join("third", "c@mailinator.com").await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    let (code, _, _) = join("fourth", "not an address").await;
    assert_eq!(code, StatusCode::BAD_REQUEST);

    // A confirmed address signs in as well as the name does.
    assert_eq!(
        sign_in(&h, "first@example.com", "yet-another-long-pass")
            .await
            .0,
        StatusCode::OK
    );

    // A new account follows nobody, and People lists it first, then every
    // profile it may see, without a search.
    let (_, people) = h.get("/api/profiles", Some(&first)).await;
    let names: Vec<&str> = people["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["username"].as_str())
        .collect();
    assert_eq!(names.first(), Some(&"first"), "{people}");
    assert!(names.contains(&"mihai"), "{people}");
    let (_, found) = h.get("/api/profiles?q=mih", Some(&first)).await;
    assert_eq!(found["profiles"][0]["username"], json!("mihai"));
    let (_, choosable) = h
        .get("/api/people/choosable?kind=recommend", Some(&owner))
        .await;
    assert!(!choosable.to_string().contains("\"first\""), "{choosable}");

    // Setup stays closed now that the instance has accounts.
    let (code, _, _) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "sneaky", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::CONFLICT);
}

#[tokio::test]
async fn sign_ups_from_one_address_are_held_to_five_an_hour() {
    let h = Harness::new().await;
    two_accounts(&h).await;
    // two_accounts made one already.
    for n in 0..4 {
        let (code, body, _) = sign_up(&h, &format!("many{n}"), "a-long-enough-pass").await;
        assert_eq!(code, StatusCode::OK, "{body:?}");
    }
    let (code, _, _) = sign_up(&h, "onetoomany", "a-long-enough-pass").await;
    assert_eq!(code, StatusCode::TOO_MANY_REQUESTS);
}

/// A new follower is told once per pair, on the page and, when chosen, by email.
#[tokio::test]
async fn a_new_follower_is_told_once_and_emailed_when_chosen() {
    let mut h = Harness::new().await;
    let (_, guest) = two_accounts(&h).await;
    let (code, _, frank) = sign_up(&h, "frank", "a-third-long-pass").await;
    assert_eq!(code, StatusCode::OK);
    let frank = frank.unwrap();
    let (mail, outbox) = frog::mail::Mail::outbox();
    h.state.mail = Some(std::sync::Arc::new(mail));
    let h = &h;

    // Nothing is emailed until asked for; asking keeps the other kinds.
    let (_, settings) = h.get("/api/notifications/settings", Some(&guest)).await;
    assert_eq!(settings["follows"], json!(true));
    assert_eq!(settings["email"]["follows"], json!(false));
    assert_eq!(settings["mail"], json!(true));
    let mut chosen = settings.clone();
    chosen["email"]["follows"] = json!(true);
    let (code, saved, _) = h
        .put("/api/notifications/settings", chosen, Some(&guest))
        .await;
    assert_eq!(code, StatusCode::OK, "{saved}");
    assert_eq!(saved["email"]["follows"], json!(true));
    assert_eq!(saved["email"]["releases"], json!(false));

    for _ in 0..2 {
        h.put("/api/profiles/zjef/follow", json!({}), Some(&frank))
            .await;
        h.delete("/api/profiles/zjef/follow", Some(&frank)).await;
    }
    let (_, feed) = h.get("/api/notifications", Some(&guest)).await;
    let told: Vec<&Value> = feed["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["kind"] == json!("follow") && n["actor"]["username"] == json!("frank"))
        .collect();
    assert_eq!(told.len(), 1, "{feed}");

    let mut emailed = Vec::new();
    for _ in 0..50 {
        emailed = outbox
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.to == "zjef@example.com")
            .map(|m| m.subject.clone())
            .collect();
        if !emailed.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    assert_eq!(emailed, ["frank followed you"]);
}

/// The code in the newest confirmation email sent to `to`.
fn link_code(outbox: &frog::mail::Outbox, to: &str) -> String {
    let sent = outbox.lock().unwrap();
    let mail = sent
        .iter()
        .rev()
        .find(|m| m.to == to)
        .unwrap_or_else(|| panic!("no email to {to}"));
    let at = mail.body.find("code=").expect("a link") + "code=".len();
    mail.body[at..]
        .split_whitespace()
        .next()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn an_account_without_a_confirmed_email_reads_but_changes_nothing_until_it_has_one() {
    let mut h = Harness::new().await;
    // Made with no relay: the owner at setup has no address at all, as the
    // accounts from before sign-up opened, and the guest's counts as confirmed.
    let (owner, guest) = two_accounts(&h).await;
    let (mail, outbox) = frog::mail::Mail::outbox();
    h.state.mail = Some(std::sync::Arc::new(mail));
    let h = &h;

    let follow = |cookie: String| async move {
        h.put("/api/profiles/zjef/follow", json!({}), Some(&cookie))
            .await
            .0
    };

    // The owner is asked for an address, may read, and may not change anything.
    let (_, status) = h.get("/api/auth/status", Some(&owner)).await;
    assert_eq!(status["hold"], json!({ "email": null }));
    assert_eq!(h.get("/api/account", Some(&owner)).await.0, StatusCode::OK);
    assert_eq!(follow(owner.clone()).await, StatusCode::FORBIDDEN);
    // The guest has one and goes on as before.
    let (_, status) = h.get("/api/auth/status", Some(&guest)).await;
    assert_eq!(status["hold"], Value::Null);
    let (code, _, _) = h
        .put("/api/profiles/mihai/follow", json!({}), Some(&guest))
        .await;
    assert_eq!(code, StatusCode::OK);

    // An address another account has is refused, however it is written.
    let (code, body, _) = h
        .put(
            "/api/account/email",
            json!({ "email": "ZJEF@example.com", "password": "a-long-enough-pass" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::CONFLICT, "{body}");
    // So is one given without the account's password.
    let (code, _, _) = h
        .put(
            "/api/account/email",
            json!({ "email": "mihai@example.com", "password": "wrong-password" }),
            Some(&owner),
        )
        .await;
    assert_ne!(code, StatusCode::OK);

    // Its own goes out by link, and the hold lasts until the link is opened.
    let (code, body, _) = h
        .put(
            "/api/account/email",
            json!({ "email": "mihai@example.com", "password": "a-long-enough-pass" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body["verify"], json!(true));
    let (_, status) = h.get("/api/auth/status", Some(&owner)).await;
    assert_eq!(status["hold"], json!({ "email": "mihai@example.com" }));
    assert_eq!(follow(owner.clone()).await, StatusCode::FORBIDDEN);
    let (code, _, _) = h
        .post("/api/account/email/resend", json!({}), Some(&owner))
        .await;
    assert_eq!(code, StatusCode::OK);

    let code = link_code(&outbox, "mihai@example.com");
    let (status, body, _) = h
        .post("/api/auth/verify", json!({ "code": code }), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, status) = h.get("/api/auth/status", Some(&owner)).await;
    assert_eq!(status["hold"], Value::Null);
    assert_eq!(follow(owner.clone()).await, StatusCode::OK);
    assert_eq!(
        sign_in(h, "mihai@example.com", "a-long-enough-pass")
            .await
            .0,
        StatusCode::OK
    );

    // A new sign-up is held the same way until it opens its link.
    let (code, body, fresh) = sign_up(h, "newcomer", "a-long-enough-pass").await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body["verify"], json!(true));
    let fresh = fresh.unwrap();
    let (_, status) = h.get("/api/auth/status", Some(&fresh)).await;
    assert_eq!(status["hold"], json!({ "email": "newcomer@example.com" }));
    assert_eq!(follow(fresh.clone()).await, StatusCode::FORBIDDEN);
    let code = link_code(&outbox, "newcomer@example.com");
    h.post("/api/auth/verify", json!({ "code": code }), None)
        .await;
    assert_eq!(follow(fresh).await, StatusCode::OK);
}

#[tokio::test]
async fn a_disabled_account_cannot_sign_in_or_keep_using_its_session() {
    let h = Harness::new().await;
    let (_, guest) = two_accounts(&h).await;

    let (code, _) = h.get("/api/library", Some(&guest)).await;
    assert_eq!(code, StatusCode::OK);

    sqlx::query("UPDATE app_user SET disabled = 1 WHERE username = 'zjef'")
        .execute(&h.state.pool)
        .await
        .unwrap();

    // The session stops working on the very next request, not at next sign-in.
    let (code, _) = h.get("/api/library", Some(&guest)).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);

    let (code, body, _) = h
        .post(
            "/api/auth/login",
            json!({ "username": "zjef", "password": "another-long-pass" }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN, "{body:?}");
}

#[tokio::test]
async fn an_oversized_name_is_refused_like_a_wrong_password_and_nothing_is_kept() {
    let h = Harness::new().await;
    two_accounts(&h).await;

    let (wrong, body_wrong, _) = h
        .post_from(
            "/api/auth/login",
            json!({ "username": "nobody-here", "password": "wrong-password" }),
            "203.0.113.2",
        )
        .await;
    let before = h.state.login_failures.len();

    for n in 0..20 {
        let name = format!("{n}{}", "x".repeat(1024 * 1024));
        let (code, body, _) = h
            .post_from(
                "/api/auth/login",
                json!({ "username": name, "password": "wrong-password" }),
                "203.0.113.3",
            )
            .await;
        assert_eq!(code, wrong);
        assert_eq!(body, body_wrong);
    }
    assert_eq!(h.state.login_failures.len(), before);
}

#[tokio::test]
async fn a_refused_sign_in_leaves_nothing_behind() {
    let h = Harness::new().await;
    two_accounts(&h).await;

    // Shut the door on one address.
    for _ in 0..8 {
        h.post_from(
            "/api/auth/login",
            json!({ "username": "zjef", "password": "wrong-password" }),
            "203.0.113.4",
        )
        .await;
    }
    let held = h.state.login_failures.len();

    for n in 0..50 {
        let (code, _, _) = h
            .post_from(
                "/api/auth/login",
                json!({ "username": format!("name-{n}"), "password": "wrong-password" }),
                "203.0.113.4",
            )
            .await;
        assert_eq!(code, StatusCode::TOO_MANY_REQUESTS);
    }
    assert_eq!(h.state.login_failures.len(), held);
}

#[tokio::test]
async fn a_right_password_waiting_for_its_code_is_not_a_failure() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    sqlx::query("UPDATE app_user SET totp_secret = 'JBSWY3DPEHPK3PXP' WHERE username = 'zjef'")
        .execute(&h.state.pool)
        .await
        .unwrap();
    assert!(!owner.is_empty());

    for _ in 0..20 {
        let (code, _, _) = h
            .post_from(
                "/api/auth/login",
                json!({ "username": "zjef", "password": "another-long-pass" }),
                "203.0.113.6",
            )
            .await;
        assert_eq!(code, StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn an_unknown_name_counts_towards_the_door_like_a_real_one() {
    let h = Harness::new().await;
    two_accounts(&h).await;

    // Were only real names counted, the 429 would say which names are real.
    let mut answers = Vec::new();
    for _ in 0..9 {
        let (code, _, _) = h
            .post_from(
                "/api/auth/login",
                json!({ "username": "nobody-here", "password": "wrong-password" }),
                "203.0.113.5",
            )
            .await;
        answers.push(code);
    }
    assert_eq!(answers[7], StatusCode::UNAUTHORIZED);
    assert_eq!(answers[8], StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn a_name_from_before_the_limit_still_signs_in() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;

    let (_, status) = h.get("/api/auth/status", Some(&owner)).await;
    assert_eq!(status["username"], json!("mihai"));

    let long = "an-account-from-before-there-was-a-limit-of-any-kind";
    sqlx::query("UPDATE app_user SET username = ? WHERE username = 'zjef'")
        .bind(long)
        .execute(&h.state.pool)
        .await
        .unwrap();

    let (code, body, cookie) = h
        .post(
            "/api/auth/login",
            json!({ "username": long.to_uppercase(), "password": "another-long-pass" }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body:?}");
    let (_, status) = h.get("/api/auth/status", cookie.as_deref()).await;
    assert_eq!(status["username"], json!(long), "and is not renamed");
}

#[tokio::test]
async fn setup_holds_a_new_name_to_the_limit_in_characters() {
    let h = Harness::new().await;
    for name in ["😀", "é", "x", "a-name-of-twenty-one-"] {
        let (code, body, _) = h
            .post(
                "/api/auth/setup",
                json!({ "username": name, "password": "a-long-enough-pass" }),
                None,
            )
            .await;
        assert_eq!(code, StatusCode::BAD_REQUEST, "{name}");
        assert!(body["error"].as_str().unwrap().contains("username"));
    }
    let (code, body, _) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "😀".repeat(20), "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body:?}");
}

#[tokio::test]
async fn signing_up_holds_a_new_name_to_the_limit() {
    let h = Harness::new().await;
    two_accounts(&h).await;
    let (status, body, _) = sign_up(&h, &"x".repeat(21), "a-long-enough-pass").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body:?}");
    let (status, body, _) = sign_up(&h, &"x".repeat(20), "a-long-enough-pass").await;
    assert_eq!(status, StatusCode::OK, "{body:?}");
}

#[tokio::test]
async fn a_password_is_counted_in_characters_too() {
    let h = Harness::new().await;
    let (code, body, _) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "😀😀😀" }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "{body:?}");
    assert!(body["error"].as_str().unwrap().contains("password"));
}

#[tokio::test]
async fn an_owner_from_the_environment_follows_the_same_rules() {
    async fn accounts_after(user: &str, pass: &str) -> i64 {
        let mut h = Harness::new().await;
        let config = std::sync::Arc::get_mut(&mut h.state.config).expect("only reference");
        config.admin_username = Some(user.into());
        config.admin_password = Some(pass.into());
        frog::routes::auth::bootstrap_from_env(&h.state)
            .await
            .expect("bootstrap");
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM app_user")
            .fetch_one(&h.state.pool)
            .await
            .unwrap();
        count
    }
    assert_eq!(accounts_after("mihai", "a-long-enough-pass").await, 1);
    assert_eq!(
        accounts_after(&"x".repeat(21), "a-long-enough-pass").await,
        0,
        "the setup screen stays open instead"
    );
    assert_eq!(accounts_after("😀", "a-long-enough-pass").await, 0);
    assert_eq!(accounts_after("mihai", "😀😀😀").await, 0);
}

async fn user_id(h: &Harness, username: &str) -> i64 {
    let (id,): (i64,) = sqlx::query_as("SELECT id FROM app_user WHERE username = ?")
        .bind(username)
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    id
}

/// A reset link for one account, made the way Forgot password makes the one it
/// emails (the email itself: `a_forgotten_password_is_reset_from_an_emailed_link`).
async fn reset_code(h: &Harness, id: i64) -> String {
    frog::reset::issue_mailed(&h.state.pool, id).await.unwrap()
}

/// Reset links come only by email: an administrator can have one sent to
/// the account's own address, but never makes one to hand over.
#[tokio::test]
async fn an_administrator_makes_no_reset_links() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    let member_id = user_id(&h, "zjef").await;
    let (code, _, _) = h
        .post(
            &format!("/api/admin/users/{member_id}/reset"),
            json!({}),
            Some(&owner),
        )
        .await;
    assert!(
        code == StatusCode::NOT_FOUND || code == StatusCode::METHOD_NOT_ALLOWED,
        "{code}"
    );
    let (open,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM password_reset")
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(open, 0);
}

/// The owner from `two_accounts` was set up with no address. With a relay
/// that account is asked for one before it may change anything, so tests
/// that switch mail on give it one first.
async fn owner_has_an_address(h: &Harness) {
    sqlx::query(
        "UPDATE app_user SET email = 'mihai@example.com', email_verified_at = created_at
          WHERE username = 'mihai'",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
}

/// Wait for the email a request sent behind its answer.
async fn mailed_to(outbox: &frog::mail::Outbox, to: &str) -> Option<frog::mail::Sent> {
    for _ in 0..50 {
        let found = outbox
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|m| m.to == to)
            .cloned();
        if found.is_some() {
            return found;
        }
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    None
}

/// Someone locked out of an account with no address: an administrator gives
/// it one and has a reset link sent there. The administrator is told only
/// that it went.
#[tokio::test]
async fn an_administrator_gives_an_account_an_email_and_sends_it_a_reset_link() {
    let mut h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    let member_id = user_id(&h, "zjef").await;
    let owner_id = user_id(&h, "mihai").await;
    // An account from before sign-up asked for an address.
    sqlx::query("UPDATE app_user SET email = NULL, email_verified_at = NULL WHERE id = ?")
        .bind(member_id)
        .execute(&h.state.pool)
        .await
        .unwrap();
    owner_has_an_address(&h).await;
    let (code, body, _) = sign_up(&h, "ann", "a-long-enough-pass").await;
    assert_eq!(code, StatusCode::OK, "{body:?}");
    let email_path = format!("/api/admin/users/{member_id}/email");
    let reset_path = format!("/api/admin/users/{member_id}/reset-mail");

    // No relay: nothing can be sent, and the answer says so.
    let (code, body, _) = h.post(&reset_path, json!({}), Some(&owner)).await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "{body}");

    let (mail, outbox) = frog::mail::Mail::outbox();
    h.state.mail = Some(std::sync::Arc::new(mail));
    let h = &h;

    // Nowhere to send it yet.
    let (code, body, _) = h.post(&reset_path, json!({}), Some(&owner)).await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "{body}");
    assert!(outbox.lock().unwrap().is_empty());

    // Not an address, and not somebody else's.
    let (code, _, _) = h
        .put(
            &email_path,
            json!({ "email": "not an address" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    let (code, _, _) = h
        .put(
            &email_path,
            json!({ "email": "ANN@example.com" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "an address has one account");

    // Only an administrator, and never for themselves.
    let (code, _, _) = h
        .put(
            &format!("/api/admin/users/{owner_id}/email"),
            json!({ "email": "mine@example.com" }),
            Some(&member),
        )
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (code, _, _) = h
        .put(
            &format!("/api/admin/users/{owner_id}/email"),
            json!({ "email": "mine@example.com" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "your own is in Settings");

    let (code, body, _) = h
        .put(
            &email_path,
            json!({ "email": " zjef.new@example.com " }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body["email"], json!("zjef.new@example.com"));
    assert_eq!(body["verified"], json!(true));
    let (_, list) = h.get("/api/admin/users", Some(&owner)).await;
    let listed = list["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == "zjef")
        .unwrap();
    assert_eq!(listed["email"], json!("zjef.new@example.com"));
    assert_eq!(listed["verified"], json!(true));
    assert!(
        outbox.lock().unwrap().is_empty(),
        "an account with no address before has nobody to tell"
    );

    // The link goes to that address and nowhere else.
    let (code, body, _) = h.post(&reset_path, json!({}), Some(&owner)).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({ "sent": true, "email": "zjef.new@example.com" })
    );
    let sent = mailed_to(&outbox, "zjef.new@example.com").await.unwrap();
    assert!(sent.body.contains("zjef"), "it names the account");
    assert!(
        !sent.body.contains("   "),
        "a sentence broken over lines keeps one space: {}",
        sent.body
    );
    let code = link_code(&outbox, "zjef.new@example.com");
    assert!(!body.to_string().contains(&code));

    let (status, body, _) = h
        .post(
            "/api/auth/reset",
            json!({ "code": code, "password": "a-brand-new-pass" }),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body:?}");
    assert_eq!(
        sign_in(h, "zjef", "a-brand-new-pass").await.0,
        StatusCode::OK
    );

    // Another address: the one it had is told, and a link still open stops
    // working, since it was sent to a mailbox that is no longer theirs.
    let (code, _, _) = h.post(&reset_path, json!({}), Some(&owner)).await;
    assert_eq!(code, StatusCode::OK);
    let open = link_code(&outbox, "zjef.new@example.com");
    let (code, body, _) = h
        .put(
            &email_path,
            json!({ "email": "zjef.third@example.com" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let mut told = None;
    for _ in 0..50 {
        told = outbox
            .lock()
            .unwrap()
            .iter()
            .find(|m| m.subject == "Your email address was changed")
            .cloned();
        if told.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    let told = told.expect("the old address is told");
    assert_eq!(told.to, "zjef.new@example.com");
    assert!(told.body.contains("zjef.third@example.com"));
    let (status, _, _) = h
        .post(
            "/api/auth/reset",
            json!({ "code": open, "password": "yet-another-pass" }),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // An account that is switched off gets nothing.
    let (code, _, _) = h
        .put(
            &format!("/api/admin/users/{member_id}"),
            json!({ "disabled": true }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    let before = outbox.lock().unwrap().len();
    let (code, _, _) = h.post(&reset_path, json!({}), Some(&owner)).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    assert_eq!(outbox.lock().unwrap().len(), before);
}

/// The same rule as every other change to an account: an administrator
/// manages members, only an owner an administrator, and nobody an owner.
#[tokio::test]
async fn giving_an_email_or_a_reset_link_keeps_the_rules_of_rank() {
    let mut h = Harness::new().await;
    let (owner, admin) = two_accounts(&h).await;
    owner_has_an_address(&h).await;
    promote(&h, &owner, "zjef").await;
    let (code, body, _) = sign_up(&h, "ann", "a-long-enough-pass").await;
    assert_eq!(code, StatusCode::OK, "{body:?}");
    let (code, body, _) = sign_up(&h, "bob", "a-long-enough-pass").await;
    assert_eq!(code, StatusCode::OK, "{body:?}");
    promote(&h, &owner, "bob").await;
    let (mail, outbox) = frog::mail::Mail::outbox();
    h.state.mail = Some(std::sync::Arc::new(mail));
    let h = &h;
    let owner_id = user_id(h, "mihai").await;
    let ann = user_id(h, "ann").await;
    let bob = user_id(h, "bob").await;

    for (target, expected) in [
        (owner_id, StatusCode::FORBIDDEN),
        (bob, StatusCode::FORBIDDEN),
        (ann, StatusCode::OK),
    ] {
        let (code, body, _) = h
            .put(
                &format!("/api/admin/users/{target}/email"),
                json!({ "email": format!("moved{target}@example.com") }),
                Some(&admin),
            )
            .await;
        assert_eq!(code, expected, "email of {target}: {body}");
    }
    for (target, expected) in [
        (owner_id, StatusCode::FORBIDDEN),
        (bob, StatusCode::FORBIDDEN),
        (ann, StatusCode::OK),
    ] {
        let (code, body, _) = h
            .post(
                &format!("/api/admin/users/{target}/reset-mail"),
                json!({}),
                Some(&admin),
            )
            .await;
        assert_eq!(code, expected, "reset for {target}: {body}");
    }
    // The owner may, for an administrator.
    let (code, body, _) = h
        .post(
            &format!("/api/admin/users/{bob}/reset-mail"),
            json!({}),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let to: Vec<String> = outbox
        .lock()
        .unwrap()
        .iter()
        .filter(|m| m.subject.starts_with("Reset your"))
        .map(|m| m.to.clone())
        .collect();
    assert_eq!(
        to,
        vec![format!("moved{ann}@example.com"), "bob@example.com".into()]
    );

    // Four emails an hour to one account, whoever asks.
    for n in 0..3 {
        let (code, body, _) = h
            .post(
                &format!("/api/admin/users/{bob}/reset-mail"),
                json!({}),
                Some(&owner),
            )
            .await;
        assert_eq!(code, StatusCode::OK, "{n}: {body}");
    }
    let (code, _, _) = h
        .post(
            &format!("/api/admin/users/{bob}/reset-mail"),
            json!({}),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_reset_link_changes_the_password_once_and_signs_out_every_device() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    let member_id = user_id(&h, "zjef").await;

    let code = reset_code(&h, member_id).await;

    // Only the hash is stored.
    let (stored,): (String,) = sqlx::query_as("SELECT code_hash FROM password_reset")
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(stored, frog::auth::hash_code(&code));
    assert_ne!(stored, code);

    // A second device, to be signed out with the first.
    let (_, second) = sign_in(&h, "zjef", "another-long-pass").await;
    let second = second.unwrap();

    let (status, body, cookie) = h
        .post(
            "/api/auth/reset",
            json!({ "code": code, "password": "a-brand-new-pass" }),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body:?}");
    assert!(cookie.is_none(), "it signs nobody in");

    for device in [&member, &second] {
        let (status, _) = h.get("/api/account", Some(device)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(
        sign_in(&h, "zjef", "another-long-pass").await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        sign_in(&h, "zjef", "a-brand-new-pass").await.0,
        StatusCode::OK
    );

    // The owner was not touched.
    let (status, _) = h.get("/api/account", Some(&owner)).await;
    assert_eq!(status, StatusCode::OK);
}

/// Forgot password emails a link to a confirmed address, by name or address,
/// answers the same for an account that does not exist, and the link sets a
/// new password once.
#[tokio::test]
async fn a_forgotten_password_is_reset_from_an_emailed_link() {
    let mut h = Harness::new().await;
    let (_, _) = two_accounts(&h).await;

    // No relay: nothing can be sent, and the app is told to point elsewhere.
    let (code, body, _) = h
        .post("/api/auth/forgot", json!({ "who": "zjef" }), None)
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "{body}");
    let (_, status) = h.get("/api/auth/status", None).await;
    assert_eq!(status["mail"], json!(false));

    let (mail, outbox) = frog::mail::Mail::outbox();
    h.state.mail = Some(std::sync::Arc::new(mail));
    let h = &h;
    let (_, status) = h.get("/api/auth/status", None).await;
    assert_eq!(status["mail"], json!(true));

    // Someone nobody has: the same answer, and nothing sent.
    let (code, nobody, _) = h
        .post(
            "/api/auth/forgot",
            json!({ "who": "nobody@example.com" }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    let (code, real, _) = h
        .post(
            "/api/auth/forgot",
            json!({ "who": "ZJEF@example.com" }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(nobody, real, "the answer says nothing about who exists");

    let mut sent = 0;
    for _ in 0..50 {
        sent = outbox
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.to == "zjef@example.com")
            .count();
        if sent > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    assert_eq!(sent, 1);
    assert!(outbox
        .lock()
        .unwrap()
        .iter()
        .all(|m| m.to != "nobody@example.com"));
    let code = link_code(&outbox, "zjef@example.com");

    let (status, body, _) = h
        .post(
            "/api/auth/reset",
            json!({ "code": code, "password": "a-forgotten-pass" }),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body:?}");
    assert_eq!(
        sign_in(h, "zjef", "a-forgotten-pass").await.0,
        StatusCode::OK
    );
    let (status, _, _) = h
        .post(
            "/api/auth/reset",
            json!({ "code": code, "password": "yet-another-pass" }),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a link works once");
}

#[tokio::test]
async fn a_bad_reset_code_gets_one_answer_however_it_is_bad() {
    let h = Harness::new().await;
    two_accounts(&h).await;
    let member_id = user_id(&h, "zjef").await;

    let redeem = |code: String, ip: &'static str| {
        let h = &h;
        async move {
            h.post_from(
                "/api/auth/reset",
                json!({ "code": code, "password": "a-brand-new-pass" }),
                ip,
            )
            .await
        }
    };

    let (status, unknown, _) = redeem("made-up".into(), "203.0.113.20").await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Used.
    let used = reset_code(&h, member_id).await;
    assert_eq!(redeem(used.clone(), "203.0.113.21").await.0, StatusCode::OK);
    let (status, body, _) = redeem(used, "203.0.113.22").await;
    assert_eq!((status, &body), (StatusCode::FORBIDDEN, &unknown));

    // Expired.
    let expired = reset_code(&h, member_id).await;
    sqlx::query("UPDATE password_reset SET expires_at = '2020-01-01T00:00:00+00:00'")
        .execute(&h.state.pool)
        .await
        .unwrap();
    let (status, body, _) = redeem(expired, "203.0.113.23").await;
    assert_eq!((status, &body), (StatusCode::FORBIDDEN, &unknown));

    // Replaced by a newer link.
    let older = reset_code(&h, member_id).await;
    let newer = reset_code(&h, member_id).await;
    let (status, body, _) = redeem(older, "203.0.113.24").await;
    assert_eq!((status, &body), (StatusCode::FORBIDDEN, &unknown));

    // Its account was switched off after the link was made.
    sqlx::query("UPDATE app_user SET disabled = 1 WHERE id = ?")
        .bind(member_id)
        .execute(&h.state.pool)
        .await
        .unwrap();
    let (status, body, _) = redeem(newer, "203.0.113.25").await;
    assert_eq!((status, &body), (StatusCode::FORBIDDEN, &unknown));
}

#[tokio::test]
async fn a_short_password_does_not_spend_a_reset_link() {
    let h = Harness::new().await;
    two_accounts(&h).await;
    let code = reset_code(&h, user_id(&h, "zjef").await).await;
    let (status, _, _) = h
        .post(
            "/api/auth/reset",
            json!({ "code": code, "password": "😀😀😀" }),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = h
        .post(
            "/api/auth/reset",
            json!({ "code": code, "password": "long-enough-now" }),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn trying_reset_codes_is_throttled_by_address_and_a_real_link_clears_the_sign_in_door() {
    let h = Harness::new().await;
    two_accounts(&h).await;

    let mut answers = Vec::new();
    for n in 0..9 {
        let (code, _, _) = h
            .post_from(
                "/api/auth/reset",
                json!({ "code": format!("guess-{n}"), "password": "a-brand-new-pass" }),
                "203.0.113.30",
            )
            .await;
        answers.push(code);
    }
    assert_eq!(answers[7], StatusCode::FORBIDDEN);
    assert_eq!(answers[8], StatusCode::TOO_MANY_REQUESTS);

    // Someone who used up their sign-in tries gets back in with the link.
    for _ in 0..8 {
        h.post_from(
            "/api/auth/login",
            json!({ "username": "zjef", "password": "wrong-password" }),
            "203.0.113.31",
        )
        .await;
    }
    let (locked, _, _) = h
        .post_from(
            "/api/auth/login",
            json!({ "username": "zjef", "password": "wrong-password" }),
            "203.0.113.31",
        )
        .await;
    assert_eq!(locked, StatusCode::TOO_MANY_REQUESTS);

    let code = reset_code(&h, user_id(&h, "zjef").await).await;
    let (status, _, _) = h
        .post_from(
            "/api/auth/reset",
            json!({ "code": code, "password": "a-brand-new-pass" }),
            "203.0.113.31",
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body, _) = h
        .post_from(
            "/api/auth/login",
            json!({ "username": "zjef", "password": "a-brand-new-pass" }),
            "203.0.113.31",
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body:?}");
}

#[tokio::test]
async fn two_factor_stays_after_a_reset() {
    let h = Harness::new().await;
    two_accounts(&h).await;
    let id = user_id(&h, "zjef").await;
    sqlx::query("UPDATE app_user SET totp_secret = 'JBSWY3DPEHPK3PXP' WHERE id = ?")
        .bind(id)
        .execute(&h.state.pool)
        .await
        .unwrap();
    let code = reset_code(&h, id).await;
    h.post(
        "/api/auth/reset",
        json!({ "code": code, "password": "a-brand-new-pass" }),
        None,
    )
    .await;
    let (status, body, cookie) = h
        .post(
            "/api/auth/login",
            json!({ "username": "zjef", "password": "a-brand-new-pass" }),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body:?}");
    assert!(cookie.is_none(), "the code is still asked for");
}

#[tokio::test]
async fn a_reset_link_does_not_outlive_a_change_to_its_account() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    let id = user_id(&h, "zjef").await;
    let open = |h: &'_ Harness| {
        let pool = h.state.pool.clone();
        async move {
            let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM password_reset")
                .fetch_one(&pool)
                .await
                .unwrap();
            n
        }
    };

    reset_code(&h, id).await;
    assert_eq!(open(&h).await, 1);
    let (status, body, _) = h
        .put(
            "/api/account/password",
            json!({ "current": "another-long-pass", "password": "changed-by-hand" }),
            Some(&member),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body:?}");
    assert_eq!(open(&h).await, 0, "changing the password withdraws it");

    reset_code(&h, id).await;
    h.put(
        &format!("/api/admin/users/{id}"),
        json!({ "role": "admin" }),
        Some(&owner),
    )
    .await;
    assert_eq!(open(&h).await, 0, "a new role withdraws it");
}

#[tokio::test]
async fn the_reset_routes_sit_where_they_should() {
    let h = Harness::new().await;
    let (status, _, _) = h
        .put(
            "/api/account/username",
            json!({ "username": "new", "password": "x" }),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_owner_can_make_their_own_link_from_the_server() {
    let h = Harness::new().await;
    assert!(frog::reset::issue_for_owner(&h.state.pool)
        .await
        .unwrap()
        .is_none());
    two_accounts(&h).await;
    let (code, _) = frog::reset::issue_for_owner(&h.state.pool)
        .await
        .unwrap()
        .expect("an owner");
    let (status, _, _) = h
        .post(
            "/api/auth/reset",
            json!({ "code": code, "password": "the-owner-again" }),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        sign_in(&h, "mihai", "the-owner-again").await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn renaming_asks_for_the_password_and_follows_the_rules_of_a_new_name() {
    let h = Harness::new().await;
    let (_owner, member) = two_accounts(&h).await;
    let rename = |username: &str, password: &str| {
        h.put(
            "/api/account/username",
            json!({ "username": username, "password": password }),
            Some(&member),
        )
    };

    assert_eq!(
        rename("newname", "wrong-password").await.0,
        StatusCode::BAD_REQUEST
    );
    for name in ["😀", "x", " ", "a-name-of-twenty-one-"] {
        assert_eq!(
            rename(name, "another-long-pass").await.0,
            StatusCode::BAD_REQUEST,
            "{name}"
        );
    }
    for name in ["mihai", "MIHAI", " Mihai "] {
        assert_eq!(
            rename(name, "another-long-pass").await.0,
            StatusCode::CONFLICT,
            "{name}"
        );
    }
    let (status, _, _) = rename("Zjef", "another-long-pass").await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a new case of your own name is yours"
    );

    let (status, body, _) = rename("  Émile  ", "another-long-pass").await;
    assert_eq!(status, StatusCode::OK, "{body:?}");
    assert_eq!(body["username"], json!("Émile"));
    let (_, status_now) = h.get("/api/auth/status", Some(&member)).await;
    assert_eq!(status_now["username"], json!("Émile"), "the session stays");

    // Case beyond ASCII is the same name too.
    let (status, _, _) = sign_up(&h, "émile", "a-third-long-pass").await;
    assert_eq!(status, StatusCode::CONFLICT);

    assert_eq!(
        sign_in(&h, "zjef", "another-long-pass").await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        sign_in(&h, "Émile", "another-long-pass").await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_rename_moves_the_profile_and_its_pictures_with_it() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    h.put(
        "/api/account/profile",
        json!({ "public": true }),
        Some(&member),
    )
    .await;
    let png = b"\x89PNG\r\n\x1a\nsmall".to_vec();
    let req = Request::builder()
        .uri("/api/account/images/avatar")
        .method("PUT")
        .header(header::COOKIE, &member)
        .body(Body::from(png.clone()))
        .unwrap();
    let (status, _, _) = h.call(req).await;
    assert_eq!(status, StatusCode::OK);

    let (status, body, _) = h
        .put(
            "/api/account/username",
            json!({ "username": "someone-else", "password": "another-long-pass" }),
            Some(&member),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body:?}");

    let (status, _) = h.get("/api/profiles/zjef", Some(&owner)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, profile) = h.get("/api/profiles/someone-else", Some(&owner)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(profile["username"], json!("someone-else"));
    let avatar = profile["avatar"].as_str().expect("a picture");
    assert!(avatar.starts_with("/api/profiles/someone-else/images/avatar"));

    let req = Request::builder()
        .uri(avatar)
        .header(header::COOKIE, &owner)
        .body(Body::empty())
        .unwrap();
    let res = h.router().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(bytes.to_vec(), png, "the same picture, under the new name");
}

/// A title and a library entry, written straight in: no TMDB here.
async fn track(h: &Harness, user: i64, title: i64, rating: Option<f64>) {
    let now = "2026-01-01T00:00:00+00:00";
    sqlx::query(
        "INSERT OR IGNORE INTO title (id, kind, name, refreshed_at) VALUES (?, 'movie', ?, ?)",
    )
    .bind(title)
    .bind(format!("Film {title}"))
    .bind(now)
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT OR REPLACE INTO library_entry (user_id, title_id, status, rating, notes, added_at, updated_at)
         VALUES (?, ?, 'completed', ?, 'my private note', ?, ?)",
    )
    .bind(user)
    .bind(title)
    .bind(rating)
    .bind(now)
    .bind(now)
    .execute(&h.state.pool)
    .await
    .unwrap();
}

async fn watch(h: &Harness, user: i64, title: i64, undated: bool) {
    sqlx::query(
        "INSERT INTO watch_event (user_id, title_id, watched_at, undated) VALUES (?, ?, ?, ?)",
    )
    .bind(user)
    .bind(title)
    .bind((chrono::Utc::now() - chrono::Duration::hours(2)).stamp())
    .bind(undated)
    .execute(&h.state.pool)
    .await
    .unwrap();
}

async fn activity(h: &Harness, cookie: &str) -> Vec<Value> {
    let (status, body) = h.get("/api/home/activity", Some(cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body:?}");
    body["items"].as_array().unwrap().clone()
}

/// Someone whose watching the owner should see, once their profile is on.
async fn someone_to_see(h: &Harness, member: &str) -> i64 {
    h.put(
        "/api/account/profile",
        json!({ "public": true }),
        Some(member),
    )
    .await;
    let id = user_id(h, "zjef").await;
    track(h, id, 9301, Some(80.0)).await;
    watch(h, id, 9301, false).await;
    id
}

#[tokio::test]
async fn the_activity_row_shows_someone_with_their_profile_on() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    someone_to_see(&h, &member).await;

    let items = activity(&h, &owner).await;
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0]["who"]["username"], json!("zjef"));
    assert_eq!(items[0]["title"]["name"], json!("Film 9301"));
    assert_eq!(items[0]["did"], json!("watched"));
}

/// A show watched today and a week ago: Home's row says what today was, and
/// the Activity page has each day as its own card, page by page.
#[tokio::test]
async fn the_activity_row_counts_one_day_and_the_page_has_each_day() {
    let h = Harness::new().await;
    let (_, member) = two_accounts(&h).await;
    let id = user_id(&h, "zjef").await;
    track(&h, id, 9302, None).await;
    let now = chrono::Utc::now();
    for (n, ago) in [(1, 7 * 24), (2, 3), (3, 2)] {
        sqlx::query(
            "INSERT INTO episode (id, title_id, season_number, episode_number) VALUES (?, 9302, 1, ?)",
        )
        .bind(93020 + n)
        .bind(n)
        .execute(&h.state.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at, undated)
             VALUES (?, 9302, ?, ?, 0)",
        )
        .bind(id)
        .bind(93020 + n)
        .bind((now - chrono::Duration::hours(ago)).stamp())
        .execute(&h.state.pool)
        .await
        .unwrap();
    }
    sqlx::query("UPDATE title SET kind = 'tv' WHERE id = 9302")
        .execute(&h.state.pool)
        .await
        .unwrap();

    let items = activity(&h, &member).await;
    assert_eq!(items.len(), 1, "{items:?}");
    // Two hours and three hours ago fall on one day only if it is past 03:00
    // UTC; either way the week-old episode is not counted in.
    let today = items[0]["episodes"].as_u64().unwrap();
    assert!(today == 1 || today == 2, "{items:?}");

    let (_, first) = h.get("/api/activity?limit=1", Some(&member)).await;
    assert_eq!(first["items"].as_array().unwrap().len(), 1, "{first}");
    let next = first["next"].as_str().expect("there is more").to_string();
    let mut seen = first["items"][0]["episodes"].as_u64().unwrap();
    let mut cursor = Some(next);
    while let Some(before) = cursor {
        let (_, page) = h
            .get(
                &format!(
                    "/api/activity?limit=1&before={}",
                    urlencoding::encode(&before)
                ),
                Some(&member),
            )
            .await;
        for item in page["items"].as_array().unwrap() {
            seen += item["episodes"].as_u64().unwrap();
        }
        cursor = page["next"].as_str().map(str::to_string);
    }
    assert_eq!(seen, 3, "every episode once, over the pages");
}

#[tokio::test]
async fn the_activity_row_shows_your_own_watching_too() {
    let h = Harness::new().await;
    let (_, member) = two_accounts(&h).await;
    someone_to_see(&h, &member).await;
    let items = activity(&h, &member).await;
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0]["who"]["username"], json!("zjef"));
}

#[tokio::test]
async fn your_own_watching_shows_with_your_profile_off() {
    let h = Harness::new().await;
    let (_, member) = two_accounts(&h).await;
    someone_to_see(&h, &member).await;
    h.put(
        "/api/account/profile",
        json!({ "public": false }),
        Some(&member),
    )
    .await;
    assert_eq!(activity(&h, &member).await.len(), 1);
}

#[tokio::test]
async fn a_calendar_feed_opens_by_its_code_alone_until_it_is_renewed() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    let (code, _) = h.get("/api/account/calendar", None).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
    let (_, status) = h.get("/api/account/calendar", Some(&owner)).await;
    assert_eq!(status["on"], json!(false));

    let (code, made, _) = h
        .post("/api/account/calendar", json!({}), Some(&owner))
        .await;
    assert_eq!(code, StatusCode::OK);
    let url = made["url"].as_str().expect("an address").to_string();
    let path = &url[url.find("/api/feed/").expect("the feed's path")..];
    assert!(path.ends_with(".ics"));

    // A calendar app asks with no session.
    let req = Request::builder().uri(path).body(Body::empty()).unwrap();
    let res = h.router().oneshot(req).await.expect("response");
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.headers()[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .starts_with("text/calendar"));
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert!(String::from_utf8_lossy(&body).starts_with("BEGIN:VCALENDAR\r\n"));
    let (_, status) = h.get("/api/account/calendar", Some(&owner)).await;
    assert_eq!(status["on"], json!(true));
    assert!(status["last_read_at"].is_string());

    // A new address shuts the old one; turning it off shuts both.
    let (_, again, _) = h
        .post("/api/account/calendar", json!({}), Some(&owner))
        .await;
    assert_eq!(h.get(path, None).await.0, StatusCode::NOT_FOUND);
    let fresh = again["url"].as_str().unwrap().to_string();
    let fresh = &fresh[fresh.find("/api/feed/").unwrap()..];
    assert_eq!(h.get(fresh, None).await.0, StatusCode::OK);
    h.delete("/api/account/calendar", Some(&owner)).await;
    assert_eq!(h.get(fresh, None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        h.get("/api/feed/guess.ics", None).await.0,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn ready_says_whether_the_database_answers() {
    let h = Harness::new().await;
    let (code, body) = h.get("/readyz", None).await;
    assert_eq!(code, StatusCode::OK, "{body:?}");
    assert_eq!(body["database"], json!(true));
    assert_eq!(body["ready"], json!(true));
}

#[tokio::test]
async fn a_profile_shows_to_whom_its_owner_says() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    let (_, _, third) = sign_up(&h, "third", "a-third-long-pass").await;
    let third = third.expect("signed in");
    let set = |v: &'static str| {
        let h = &h;
        let member = member.clone();
        async move {
            h.put(
                "/api/account/profile",
                json!({ "visibility": v }),
                Some(&member),
            )
            .await
            .0
        }
    };
    let sees = |who: Option<String>| {
        let h = &h;
        async move { h.get("/api/profiles/zjef", who.as_deref()).await.0 }
    };

    assert_eq!(sees(None).await, StatusCode::OK, "public to anyone");

    assert_eq!(set("members").await, StatusCode::OK);
    assert_eq!(sees(None).await, StatusCode::NOT_FOUND, "a visitor");
    assert_eq!(sees(Some(third.clone())).await, StatusCode::OK);

    // Only the accounts zjef follows: mihai, not third.
    assert_eq!(set("following").await, StatusCode::OK);
    assert_eq!(sees(Some(owner.clone())).await, StatusCode::OK);
    assert_eq!(sees(Some(third.clone())).await, StatusCode::NOT_FOUND);
    h.delete("/api/profiles/mihai/follow", Some(&member)).await;
    assert_eq!(sees(Some(owner.clone())).await, StatusCode::NOT_FOUND);

    assert_eq!(set("private").await, StatusCode::OK);
    assert_eq!(sees(Some(third)).await, StatusCode::NOT_FOUND);
    assert_eq!(
        sees(Some(member.clone())).await,
        StatusCode::OK,
        "always to yourself"
    );
    let (_, account) = h.get("/api/account", Some(&member)).await;
    assert_eq!(account["visibility"], json!("private"));
    assert_eq!(
        account["profile_public"],
        json!(false),
        "the old switch follows"
    );

    assert_eq!(set("friends").await, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn hidden_parts_of_a_profile_stay_with_its_owner() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    someone_to_see(&h, &member).await;
    let (code, account, _) = h
        .put(
            "/api/account/profile",
            json!({ "hides": ["stats", "library", "ratings", "stats"] }),
            Some(&member),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(account["hides"], json!(["library", "ratings", "stats"]));

    for part in ["library", "ratings", "bookshelf", "compare"] {
        let (code, _) = h
            .get(&format!("/api/profiles/zjef/{part}"), Some(&owner))
            .await;
        assert_eq!(code, StatusCode::NOT_FOUND, "{part}");
    }
    let (_, profile) = h.get("/api/profiles/zjef", Some(&owner)).await;
    assert_eq!(profile["stats"], Value::Null);
    assert_eq!(profile["recent"], json!([]));
    assert_eq!(profile["taste"], Value::Null);
    assert_eq!(profile["hidden"], json!(["library", "ratings", "stats"]));

    // The owner keeps all of it.
    let (code, _) = h.get("/api/profiles/zjef/library", Some(&member)).await;
    assert_eq!(code, StatusCode::OK);
    let (_, mine) = h.get("/api/profiles/zjef", Some(&member)).await;
    assert!(mine["stats"].is_object());
    assert_eq!(mine["hidden"], json!([]));

    // Ratings alone: the library shows, without a score in it.
    h.put(
        "/api/account/profile",
        json!({ "hides": ["ratings"] }),
        Some(&member),
    )
    .await;
    let (code, library) = h.get("/api/profiles/zjef/library", Some(&owner)).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(library["items"][0]["entry"]["rating"], Value::Null);
    assert_eq!(
        h.put(
            "/api/account/profile",
            json!({ "hides": ["diary"] }),
            Some(&member)
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
}

/// A hidden library keeps the ratings list too: it names the same titles and
/// says where each stands.
#[tokio::test]
async fn a_hidden_library_takes_the_ratings_list_with_it() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    someone_to_see(&h, &member).await;
    let ratings = "/api/profiles/zjef/ratings";
    assert_eq!(h.get(ratings, Some(&owner)).await.0, StatusCode::OK);

    h.put(
        "/api/account/profile",
        json!({ "hides": ["library"] }),
        Some(&member),
    )
    .await;
    assert_eq!(h.get(ratings, Some(&owner)).await.0, StatusCode::NOT_FOUND);
    assert_eq!(h.get(ratings, None).await.0, StatusCode::NOT_FOUND);
    let (code, mine) = h.get(ratings, Some(&member)).await;
    assert_eq!(code, StatusCode::OK, "its owner keeps it");
    assert_eq!(mine["ratings"].as_array().unwrap().len(), 1);
}

/// An account that accepts its followers shows a name and nothing else until
/// it says yes, and closes again when it takes the follower out.
#[tokio::test]
async fn a_profile_for_accepted_followers_opens_on_a_yes() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    someone_to_see(&h, &member).await;
    let (_, _, third) = sign_up(&h, "third", "a-third-long-pass").await;
    let third = third.expect("signed in");
    let (code, _, _) = h
        .put(
            "/api/account/profile",
            json!({ "visibility": "followers", "bio": "my secret bio" }),
            Some(&member),
        )
        .await;
    assert_eq!(code, StatusCode::OK);

    // mihai followed before, and still sees it.
    let (_, seen) = h.get("/api/profiles/zjef", Some(&owner)).await;
    assert!(seen["stats"].is_object(), "{seen}");

    // A visitor finds nothing, as with any profile that is not for everyone.
    for path in ["/api/profiles/zjef", "/api/profiles/zjef/images/avatar"] {
        assert_eq!(h.get(path, None).await.0, StatusCode::NOT_FOUND, "{path}");
    }
    // Another member gets the name, and every part of it stays shut.
    {
        let who = Some(third.as_str());
        let (code, shut) = h.get("/api/profiles/zjef", who).await;
        assert_eq!(code, StatusCode::OK);
        assert_eq!(shut["locked"], json!(true), "{shut}");
        assert_eq!(shut["username"], json!("zjef"));
        assert_eq!(shut["stats"], Value::Null);
        for told in ["Film 9301", "my secret bio", "joined"] {
            assert!(!shut.to_string().contains(told), "{told}: {shut}");
        }
        for part in ["library", "ratings", "bookshelf", "badges"] {
            let path = format!("/api/profiles/zjef/{part}");
            assert_eq!(h.get(&path, who).await.0, StatusCode::NOT_FOUND, "{part}");
        }
    }
    let (_, everyone) = h.get("/api/activity", Some(&third)).await;
    assert!(!everyone.to_string().contains("Film 9301"), "{everyone}");

    // Found by name, never listed unasked.
    let (_, listed) = h.get("/api/profiles", Some(&third)).await;
    assert!(!listed.to_string().contains("\"zjef\""), "{listed}");
    let (_, found) = h.get("/api/profiles?q=zje", Some(&third)).await;
    assert_eq!(found["profiles"][0]["locked"], json!(true), "{found}");

    // Following asks; asking twice is one request, told once.
    for _ in 0..2 {
        let (code, answer, _) = h
            .put("/api/profiles/zjef/follow", json!({}), Some(&third))
            .await;
        assert_eq!(code, StatusCode::OK);
        assert_eq!(answer, json!({ "following": false, "requested": true }));
    }
    let (_, page) = h.get("/api/notifications", Some(&member)).await;
    assert_eq!(page["follow_requests"].as_array().unwrap().len(), 1);
    assert_eq!(page["follow_requests"][0]["username"], json!("third"));
    assert_eq!(page["items"][0]["kind"], json!("follow_request"));
    assert_eq!(page["items"].as_array().unwrap().len(), 1, "{page}");

    // Only the one asked can accept, and only what was asked.
    for (path, who) in [
        ("/api/profiles/third/request", &owner),
        ("/api/profiles/zjef/request", &third),
        ("/api/profiles/mihai/request", &member),
    ] {
        let (code, _, _) = h.put(path, json!({}), Some(who)).await;
        assert_eq!(code, StatusCode::NOT_FOUND, "{path}");
    }
    let (_, shut) = h.get("/api/profiles/zjef", Some(&third)).await;
    assert_eq!(shut["locked"], json!(true));
    assert_eq!(shut["requested"], json!(true));

    // Declined, asked again, taken back, asked again and accepted.
    let ask = || h.put("/api/profiles/zjef/follow", json!({}), Some(&third));
    let asked = || async {
        let (_, page) = h.get("/api/notifications", Some(&member)).await;
        let items = page["items"].as_array().unwrap().clone();
        items
            .iter()
            .filter(|n| n["kind"] == json!("follow_request"))
            .count()
    };
    h.delete("/api/profiles/third/request", Some(&member)).await;
    let (_, shut) = h.get("/api/profiles/zjef", Some(&third)).await;
    assert_eq!(shut["requested"], json!(false));
    assert_eq!(asked().await, 0, "an answered request leaves the page");
    ask().await;
    assert_eq!(asked().await, 1, "asking again after a no is told again");
    h.delete("/api/profiles/zjef/follow", Some(&third)).await;
    let (code, _, _) = h
        .put("/api/profiles/third/request", json!({}), Some(&member))
        .await;
    assert_eq!(code, StatusCode::NOT_FOUND, "taken back");
    ask().await;
    let (code, _, _) = h
        .put("/api/profiles/third/request", json!({}), Some(&member))
        .await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(asked().await, 0);

    let (_, open) = h.get("/api/profiles/zjef", Some(&third)).await;
    assert_eq!(open["following"], json!(true), "{open}");
    assert!(open["stats"].is_object());
    assert_eq!(activity(&h, &third).await.len(), 1);
    let (_, told) = h.get("/api/notifications", Some(&third)).await;
    assert_eq!(told["items"][0]["kind"], json!("follow_accepted"));

    // Taken out of the followers: shut again.
    h.delete("/api/profiles/third/follower", Some(&member))
        .await;
    let (_, shut) = h.get("/api/profiles/zjef", Some(&third)).await;
    assert_eq!(shut["locked"], json!(true));

    // Blocked: the request goes, and there is no account to ask any more.
    ask().await;
    h.put("/api/profiles/third/block", json!({}), Some(&member))
        .await;
    let (_, page) = h.get("/api/notifications", Some(&member)).await;
    assert_eq!(page["follow_requests"], json!([]));
    assert_eq!(
        h.get("/api/profiles/zjef", Some(&third)).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(ask().await.0, StatusCode::NOT_FOUND);
    let (_, found) = h.get("/api/profiles?q=zje", Some(&third)).await;
    assert_eq!(found["profiles"], json!([]));
}

/// The diary can be asked for one name or one title, and lists what has no
/// date apart, by title.
#[tokio::test]
async fn the_diary_finds_a_title_and_lists_what_has_no_date() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    let id = user_id(&h, "mihai").await;
    for film in [9401, 9402] {
        track(&h, id, film, None).await;
        watch(&h, id, film, false).await;
    }
    for undated in [true, true, false] {
        sqlx::query(
            "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at, is_rewatch,
                                      source, undated)
             VALUES (?, 9401, NULL, '2026-01-02T20:00:00Z', 1, 'manual', ?)",
        )
        .bind(id)
        .bind(undated)
        .execute(&h.state.pool)
        .await
        .unwrap();
    }

    let (_, all) = h.get("/api/diary", Some(&owner)).await;
    assert_eq!(all["total"], json!(3), "{all}");
    for find in ["q=film%209401", "title_id=9401"] {
        let (_, one) = h.get(&format!("/api/diary?{find}"), Some(&owner)).await;
        assert_eq!(one["total"], json!(2), "{find}: {one}");
        assert_eq!(one["entries"].as_array().unwrap().len(), 2);
        assert_eq!(one["entries"][1]["day"], json!("2026-01-02"));
        assert_eq!(one["undated"], json!(2));
    }
    let (_, none) = h.get("/api/diary?q=9402", Some(&owner)).await;
    assert_eq!(none["undated"], json!(0));

    let (_, loose) = h.get("/api/diary/undated", Some(&owner)).await;
    assert_eq!(loose["entries"].as_array().unwrap().len(), 1, "{loose}");
    assert_eq!(loose["entries"][0]["count"], json!(2));
    let (_, theirs) = h.get("/api/diary/undated", Some(&guest)).await;
    assert_eq!(theirs["entries"], json!([]), "only one's own");
}

/// Activity's Everyone shows an open profile nobody follows, and the viewer's
/// own watches; Following shows only whom they follow, and a library kept
/// back keeps its owner out of Everyone too.
#[tokio::test]
async fn activity_reads_everyone_or_only_whom_you_follow() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    someone_to_see(&h, &member).await;
    let (code, _, _) = h.delete("/api/profiles/zjef/follow", Some(&owner)).await;
    assert_eq!(code, StatusCode::OK);

    let names = |body: &Value| -> Vec<String> {
        body["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["who"]["username"].as_str().unwrap().to_string())
            .collect()
    };
    let (_, everyone) = h.get("/api/activity", Some(&owner)).await;
    assert_eq!(names(&everyone), ["zjef"], "{everyone}");
    let mine = user_id(&h, "mihai").await;
    track(&h, mine, 9302, None).await;
    watch(&h, mine, 9302, false).await;
    let (_, following) = h.get("/api/activity?who=following", Some(&owner)).await;
    assert!(names(&following).is_empty(), "{following}");

    h.put(
        "/api/account/profile",
        json!({ "hides": ["library"] }),
        Some(&member),
    )
    .await;
    let (_, everyone) = h.get("/api/activity", Some(&owner)).await;
    assert_eq!(names(&everyone), ["mihai"], "{everyone}");
}

#[tokio::test]
async fn a_private_profile_never_reaches_the_activity_row() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    someone_to_see(&h, &member).await;
    h.put(
        "/api/account/profile",
        json!({ "public": false }),
        Some(&member),
    )
    .await;
    assert!(activity(&h, &owner).await.is_empty());
}

#[tokio::test]
async fn a_switched_off_account_never_reaches_the_activity_row() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    let id = someone_to_see(&h, &member).await;
    let (status, _, _) = h
        .put(
            &format!("/api/admin/users/{id}"),
            json!({ "disabled": true }),
            Some(&owner),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(activity(&h, &owner).await.is_empty());
}

#[tokio::test]
async fn undated_watches_and_titles_taken_out_stay_off_the_activity_row() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    let id = someone_to_see(&h, &member).await;

    sqlx::query("DELETE FROM watch_event WHERE user_id = ?")
        .bind(id)
        .execute(&h.state.pool)
        .await
        .unwrap();
    watch(&h, id, 9301, true).await;
    assert!(activity(&h, &owner).await.is_empty(), "undated");

    watch(&h, id, 9301, false).await;
    assert_eq!(activity(&h, &owner).await.len(), 1);
    sqlx::query("DELETE FROM library_entry WHERE user_id = ?")
        .bind(id)
        .execute(&h.state.pool)
        .await
        .unwrap();
    assert!(
        activity(&h, &owner).await.is_empty(),
        "no longer in the library"
    );
}

/// TMDB often lists only the episodes of a weekly show that have aired,
/// so the newest one is the last Frog holds for its season. That is no
/// season's end while TMDB says a later episode of it is still to air.
#[tokio::test]
async fn a_season_still_airing_is_not_completed_by_its_newest_episode() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    let id = someone_to_see(&h, &member).await;
    let now = "2026-01-01T00:00:00Z";
    sqlx::query(
        "INSERT INTO title (id, kind, name, refreshed_at, next_air_season, next_air_episode)
         VALUES (9390, 'tv', 'Weekly Show', ?, 2, 4)",
    )
    .bind(now)
    .execute(&h.state.pool)
    .await
    .unwrap();
    for (season, episode) in [(1, 1), (1, 2), (2, 1), (2, 2), (2, 3)] {
        sqlx::query(
            "INSERT INTO episode (title_id, season_number, episode_number, name)
             VALUES (9390, ?, ?, 'An episode')",
        )
        .bind(season)
        .bind(episode)
        .execute(&h.state.pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at)
         VALUES (?, 9390, 'watching', ?, ?)",
    )
    .bind(id)
    .bind(now)
    .bind(now)
    .execute(&h.state.pool)
    .await
    .unwrap();
    let watch_episode = async |season: i64, episode: i64| {
        sqlx::query("DELETE FROM watch_event WHERE user_id = ? AND title_id = 9390")
            .bind(id)
            .execute(&h.state.pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at, undated)
             SELECT ?, 9390, e.id, ?, 0 FROM episode e
              WHERE e.title_id = 9390 AND e.season_number = ? AND e.episode_number = ?",
        )
        .bind(id)
        .bind((chrono::Utc::now() - chrono::Duration::hours(1)).stamp())
        .bind(season)
        .bind(episode)
        .execute(&h.state.pool)
        .await
        .unwrap();
    };
    let card = async || {
        activity(&h, &owner)
            .await
            .into_iter()
            .find(|i| i["title"]["name"] == json!("Weekly Show"))
            .expect("the show's card")
    };

    // Season 2's newest episode, with episode 4 still to air.
    watch_episode(2, 3).await;
    assert!(card()
        .await
        .get("finished_season")
        .is_none_or(Value::is_null));

    // Season 1 is over: TMDB's next episode is another season's.
    watch_episode(1, 2).await;
    assert_eq!(card().await["finished_season"], json!(1));

    // And season 2 once nothing more of it is to air.
    sqlx::query("UPDATE title SET next_air_season = NULL, next_air_episode = NULL WHERE id = 9390")
        .execute(&h.state.pool)
        .await
        .unwrap();
    watch_episode(2, 3).await;
    let done = card().await;
    assert!(
        done["finished_season"] == json!(2) || done["did"] == json!("finished"),
        "{done:?}"
    );
}

#[tokio::test]
async fn a_note_appears_nowhere_in_what_others_see() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    let id = someone_to_see(&h, &member).await;
    let me = user_id(&h, "mihai").await;
    for title in 9401..9407 {
        track(&h, id, title, Some(70.0)).await;
        track(&h, me, title, Some(60.0)).await;
    }

    let (_, feed) = h.get("/api/home/activity", Some(&owner)).await;
    let (_, profile) = h.get("/api/profiles/zjef", Some(&owner)).await;
    assert_eq!(profile["taste"]["shared"], json!(6));
    for body in [feed, profile] {
        let text = body.to_string();
        assert!(!text.contains("my private note"), "{text}");
        assert!(!text.contains("\"notes\""), "{text}");
    }
}

#[tokio::test]
async fn a_large_import_lists_its_titles_a_card_each() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    let id = someone_to_see(&h, &member).await;
    for title in 9500..9560 {
        track(&h, id, title, None).await;
        watch(&h, id, title, false).await;
    }
    let items = activity(&h, &owner).await;
    assert_eq!(items.len(), 12, "the row is full; Activity has the rest");
    assert!(items.iter().all(|i| i.get("also").is_none()), "{items:?}");
    let mut names: Vec<&str> = items
        .iter()
        .map(|i| i["title"]["name"].as_str().unwrap())
        .collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 12, "each title once");
}

#[tokio::test]
async fn names_differing_only_in_case_cannot_both_join_at_once() {
    let h = Harness::new().await;
    let (_owner, _) = two_accounts(&h).await;
    for round in 0..4 {
        let mut joins = Vec::new();
        for spelling in [
            format!("Same{round}"),
            format!("same{round}"),
            format!("SAME{round}"),
        ] {
            let router = h.router();
            // Each from an address of its own: the sign-up limit is not
            // what this is about.
            let req = Request::builder()
                .uri("/api/auth/signup")
                .method("POST")
                .header(header::CONTENT_TYPE, "application/json")
                .header(
                    "x-forwarded-for",
                    format!("10.0.{round}.{}", spelling.len() + joins.len()),
                )
                .body(Body::from(
                    json!({
                        "username": spelling,
                        "email": format!("{spelling}-{}@example.com", joins.len()),
                        "password": "a-long-enough-pass",
                    })
                    .to_string(),
                ))
                .unwrap();
            joins.push(tokio::spawn(async move {
                router.oneshot(req).await.expect("response").status()
            }));
        }
        let mut ok = 0;
        for join in joins {
            let status = join.await.unwrap();
            if status == StatusCode::OK {
                ok += 1;
            } else {
                assert_eq!(status, StatusCode::CONFLICT);
            }
        }
        assert_eq!(ok, 1, "exactly one of them gets the name");
        let (accounts,): (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM app_user WHERE username = ? COLLATE NOCASE")
                .bind(format!("same{round}"))
                .fetch_one(&h.state.pool)
                .await
                .unwrap();
        assert_eq!(accounts, 1);
    }
}

#[tokio::test]
async fn the_activity_row_is_behind_a_session() {
    let h = Harness::new().await;
    let (status, _) = h.get("/api/home/activity", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

/// Five titles rated by both, the owner ten points above the other account.
async fn five_shared(h: &Harness) -> (i64, i64) {
    let (me, them) = (user_id(h, "mihai").await, user_id(h, "zjef").await);
    for title in 9601..9606 {
        track(h, me, title, Some(80.0)).await;
        track(h, them, title, Some(70.0)).await;
    }
    (me, them)
}

#[tokio::test]
async fn taste_match_shows_on_a_profile_you_may_see_once_five_titles_are_shared() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    h.put(
        "/api/account/profile",
        json!({ "public": true }),
        Some(&member),
    )
    .await;
    let (me, them) = five_shared(&h).await;

    let (_, profile) = h.get("/api/profiles/zjef", Some(&owner)).await;
    assert_eq!(profile["taste"], json!({ "percent": 80, "shared": 5 }));

    sqlx::query("UPDATE library_entry SET rating = NULL WHERE user_id = ? AND title_id = 9605")
        .bind(them)
        .execute(&h.state.pool)
        .await
        .unwrap();
    let (_, profile) = h.get("/api/profiles/zjef", Some(&owner)).await;
    assert!(profile["taste"].is_null(), "four is not enough");

    // A show rated by season counts at the average of its seasons.
    let now = "2026-01-01T00:00:00+00:00";
    for (season, rating) in [(1, 60.0), (2, 80.0)] {
        sqlx::query(
            "INSERT INTO season_rating (user_id, title_id, season_number, rating, updated_at)
             VALUES (?, 9605, ?, ?, ?)",
        )
        .bind(them)
        .bind(season)
        .bind(rating)
        .bind(now)
        .execute(&h.state.pool)
        .await
        .unwrap();
    }
    let (_, profile) = h.get("/api/profiles/zjef", Some(&owner)).await;
    assert_eq!(profile["taste"], json!({ "percent": 80, "shared": 5 }));
    assert!(me > 0);
}

#[tokio::test]
async fn taste_match_is_never_shown_on_your_own_profile() {
    let h = Harness::new().await;
    let (_, member) = two_accounts(&h).await;
    h.put(
        "/api/account/profile",
        json!({ "public": true }),
        Some(&member),
    )
    .await;
    five_shared(&h).await;
    let (_, profile) = h.get("/api/profiles/zjef", Some(&member)).await;
    assert!(profile["taste"].is_null());
}

#[tokio::test]
async fn taste_match_cannot_be_read_through_a_private_or_switched_off_profile() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    h.put(
        "/api/account/profile",
        json!({ "public": true }),
        Some(&member),
    )
    .await;
    let (_, them) = five_shared(&h).await;

    h.put(
        "/api/account/profile",
        json!({ "public": false }),
        Some(&member),
    )
    .await;
    let (status, body) = h.get("/api/profiles/zjef", Some(&owner)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body:?}");
    assert!(body.get("taste").is_none());

    h.put(
        "/api/account/profile",
        json!({ "public": true }),
        Some(&member),
    )
    .await;
    sqlx::query("UPDATE app_user SET disabled = 1 WHERE id = ?")
        .bind(them)
        .execute(&h.state.pool)
        .await
        .unwrap();
    let (status, _) = h.get("/api/profiles/zjef", Some(&owner)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn signing_in_is_throttled_per_account_and_per_address() {
    let h = Harness::new().await;
    let (_, _) = two_accounts(&h).await;

    // Hammer one account from one address until it locks.
    let mut locked = false;
    for _ in 0..12 {
        let (code, _, _) = h
            .post_from(
                "/api/auth/login",
                json!({ "username": "zjef", "password": "wrong-password" }),
                "203.0.113.1",
            )
            .await;
        if code == StatusCode::TOO_MANY_REQUESTS {
            locked = true;
            break;
        }
    }
    assert!(locked, "the account never locked");

    // That account stays locked from a fresh address: moving house does not
    // buy another eight guesses.
    let (code, _, _) = h
        .post_from(
            "/api/auth/login",
            json!({ "username": "zjef", "password": "another-long-pass" }),
            "198.51.100.7",
        )
        .await;
    assert_eq!(code, StatusCode::TOO_MANY_REQUESTS);

    // The other account, from a different address, is untouched: one target
    // cannot lock everybody out.
    let (code, body, _) = h
        .post_from(
            "/api/auth/login",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            "198.51.100.7",
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body:?}");
}

/// Sign in again as someone, from a fresh device.
async fn sign_in(h: &Harness, username: &str, password: &str) -> (StatusCode, Option<String>) {
    let (code, _, cookie) = h
        .post(
            "/api/auth/login",
            json!({ "username": username, "password": password, "remember": true }),
            None,
        )
        .await;
    (code, cookie)
}

#[tokio::test]
async fn changing_the_password_signs_out_every_other_device() {
    let h = Harness::new().await;
    let (_, guest) = two_accounts(&h).await;
    let (_, laptop) = sign_in(&h, "zjef", "another-long-pass").await;
    let laptop = laptop.unwrap();

    let (code, body, _) = h
        .put(
            "/api/account/password",
            json!({ "current": "wrong-password", "password": "brand-new-password" }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "{body}");

    let (code, body, _) = h
        .put(
            "/api/account/password",
            json!({ "current": "another-long-pass", "password": "short" }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "{body}");

    let (code, body, _) = h
        .put(
            "/api/account/password",
            json!({ "current": "another-long-pass", "password": "brand-new-password" }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body["signed_out"], json!(1));

    let (code, _) = h.get("/api/account", Some(&guest)).await;
    assert_eq!(code, StatusCode::OK, "this device stays signed in");
    let (code, _) = h.get("/api/account", Some(&laptop)).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED, "the other device is out");

    assert_eq!(
        sign_in(&h, "zjef", "another-long-pass").await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        sign_in(&h, "zjef", "brand-new-password").await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn your_devices_are_listed_and_can_be_signed_out() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    let (_, second) = sign_in(&h, "zjef", "another-long-pass").await;
    let second = second.unwrap();

    let (code, body) = h.get("/api/account/sessions", Some(&guest)).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let sessions = body["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 2, "only my own devices: {body}");
    assert_eq!(
        sessions
            .iter()
            .filter(|s| s["current"] == json!(true))
            .count(),
        1
    );
    let other = sessions
        .iter()
        .find(|s| s["current"] == json!(false))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    // A device can say what it is (an iPad's Safari calls itself a Mac), and
    // it says so only for itself.
    let (code, _, _) = h
        .put(
            "/api/account/device",
            json!({ "form": "tablet" }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    let (code, _, _) = h
        .put(
            "/api/account/device",
            json!({ "form": "toaster" }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    let (_, body) = h.get("/api/account/sessions", Some(&guest)).await;
    let form = |current: bool| {
        body["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["current"] == json!(current))
            .unwrap()["form"]
            .clone()
    };
    assert_eq!(form(true), json!("tablet"));
    assert_eq!(form(false), json!("computer"));

    // Another account cannot end my session, even knowing its id.
    let (code, _, _) = h
        .delete(&format!("/api/account/sessions/{other}"), Some(&owner))
        .await;
    assert_eq!(code, StatusCode::NOT_FOUND);
    let (code, _) = h.get("/api/account", Some(&second)).await;
    assert_eq!(code, StatusCode::OK);

    let (code, _, _) = h
        .delete(&format!("/api/account/sessions/{other}"), Some(&guest))
        .await;
    assert_eq!(code, StatusCode::OK);
    let (code, _) = h.get("/api/account", Some(&second)).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);

    // "Sign out everywhere else" spares this device.
    let (_, third) = sign_in(&h, "zjef", "another-long-pass").await;
    let (code, body, _) = h.delete("/api/account/sessions/others", Some(&guest)).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(body["signed_out"], json!(1));
    assert_eq!(h.get("/api/account", Some(&guest)).await.0, StatusCode::OK);
    assert_eq!(
        h.get("/api/account", third.as_deref()).await.0,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn leaving_deletes_your_data_and_only_yours() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    seed_owner_history(&h).await;

    // The guest tracks something of their own.
    let guest_id: (i64,) = sqlx::query_as("SELECT id FROM app_user WHERE username = 'zjef'")
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at)
         VALUES (?, 1, 'planned', 'x', 'x')",
    )
    .bind(guest_id.0)
    .execute(&h.state.pool)
    .await
    .unwrap();

    let (code, _) = h
        .send(
            "DELETE",
            "/api/account",
            json!({ "password": "wrong-password" }),
            &guest,
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);

    let (code, body) = h
        .send(
            "DELETE",
            "/api/account",
            json!({ "password": "another-long-pass" }),
            &guest,
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(
        h.get("/api/account", Some(&guest)).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (left,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM library_entry WHERE user_id = ?")
        .bind(guest_id.0)
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(left, 0, "the account's rows went with it");
    let (_, library) = h.get("/api/library", Some(&owner)).await;
    assert!(
        !library["items"].as_array().unwrap().is_empty(),
        "the owner's library is untouched"
    );

    // The owner cannot leave their own instance.
    let (code, _) = h
        .send(
            "DELETE",
            "/api/account",
            json!({ "password": "a-long-enough-pass" }),
            &owner,
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn an_owner_makes_a_co_owner() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    let (_, body) = h.get("/api/admin/users", Some(&owner)).await;
    let owner_id = body["users"][0]["id"].as_i64().unwrap();
    let guest_id = body["users"][1]["id"].as_i64().unwrap();

    let (code, body, _) = h
        .put(
            &format!("/api/admin/users/{guest_id}"),
            json!({ "role": "owner" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body["role"], json!("owner"));
    let (_, account) = h.get("/api/account", Some(&guest)).await;
    assert_eq!(account["role"], json!("owner"), "{account}");

    // Neither owner switches the other off.
    let (code, _, _) = h
        .put(
            &format!("/api/admin/users/{owner_id}"),
            json!({ "disabled": true }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN);

    // An owner may step another back down.
    let (code, body, _) = h
        .put(
            &format!("/api/admin/users/{guest_id}"),
            json!({ "role": "admin" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body["role"], json!("admin"));
}

#[tokio::test]
async fn administrators_manage_accounts_within_their_rank() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;

    let (code, body) = h.get("/api/admin/users", Some(&owner)).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let users = body["users"].as_array().unwrap();
    assert_eq!(users[0]["role"], json!("owner"), "owner listed first");
    let owner_id = users[0]["id"].as_i64().unwrap();
    let guest_id = users[1]["id"].as_i64().unwrap();

    assert_eq!(
        h.get("/api/admin/users", Some(&guest)).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        h.get("/api/admin/instance", Some(&guest)).await.0,
        StatusCode::FORBIDDEN
    );

    // Promote the guest; as an administrator they still cannot touch the owner,
    // themselves, or another administrator's rank.
    let (code, body, _) = h
        .put(
            &format!("/api/admin/users/{guest_id}"),
            json!({ "role": "admin" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body["role"], json!("admin"));

    let (code, _, _) = h
        .put(
            &format!("/api/admin/users/{owner_id}"),
            json!({ "disabled": true }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (code, _, _) = h
        .put(
            &format!("/api/admin/users/{guest_id}"),
            json!({ "role": "user" }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "not on yourself");

    // A third account, joined as a user: the new administrator may disable it,
    // which signs it out at once, but may not promote it.
    let (_, _, third) = sign_up(&h, "third", "third-long-pass").await;
    let third = third.unwrap();
    let (_, body) = h.get("/api/admin/users", Some(&guest)).await;
    let third_id = body["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == json!("third"))
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let (code, _, _) = h
        .put(
            &format!("/api/admin/users/{third_id}"),
            json!({ "role": "admin" }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN, "only the owner makes admins");
    let (code, _, _) = h
        .put(
            &format!("/api/admin/users/{third_id}"),
            json!({ "role": "owner" }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN, "nor owners");
    let (code, _, _) = h
        .put(
            &format!("/api/admin/users/{third_id}"),
            json!({ "disabled": true }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(
        h.get("/api/account", Some(&third)).await.0,
        StatusCode::UNAUTHORIZED
    );
    // Sign-in says the account is switched off, as it does for any disabled one.
    assert_eq!(
        sign_in(&h, "third", "third-long-pass").await.0,
        StatusCode::FORBIDDEN
    );

    let (code, body) = h.get("/api/admin/instance", Some(&owner)).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body["accounts"], json!(3));
    assert!(body["database_bytes"].as_i64().unwrap() > 0);
    assert_eq!(body["last_backup"], Value::Null, "no backup script here");
}

/// Nobody reads the database through the app, whatever their role.
#[tokio::test]
async fn the_database_cannot_be_read_from_administration() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    for path in ["/api/admin/db/tables", "/api/admin/db/tables/app_user"] {
        let (code, _) = h.get(path, Some(&owner)).await;
        assert_eq!(code, StatusCode::NOT_FOUND, "{path}");
    }
}

/// A database that cannot answer is the server's fault, not a sign-out: 401
/// sends someone with a good session to the sign-in page.
#[tokio::test]
async fn a_database_that_cannot_answer_signs_nobody_out() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    assert_eq!(h.get("/api/account", Some(&owner)).await.0, StatusCode::OK);
    h.state.pool.close().await;
    for path in ["/api/account", "/api/auth/status", "/api/front"] {
        let (code, _) = h.get(path, Some(&owner)).await;
        assert_eq!(code, StatusCode::INTERNAL_SERVER_ERROR, "{path}");
    }
}

#[tokio::test]
async fn a_profile_is_only_seen_when_its_owner_turns_it_on() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    seed_owner_history(&h).await;

    // On for a new account, so people find each other from the start.
    let (_, body) = h.get("/api/profiles", Some(&guest)).await;
    assert_eq!(body["profiles"].as_array().unwrap().len(), 2, "{body}");
    let (code, _, _) = h
        .put(
            "/api/account/profile",
            json!({ "public": false }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK);

    // Off: not listed, and looking answers like a missing account.
    let (_, body) = h.get("/api/profiles", Some(&guest)).await;
    let names: Vec<_> = body["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["username"].clone())
        .collect();
    assert_eq!(names, vec![json!("zjef")], "only yourself: {body}");
    let (code, hidden) = h.get("/api/profiles/mihai", Some(&guest)).await;
    let (code_missing, missing) = h.get("/api/profiles/nobody", Some(&guest)).await;
    assert_eq!(code, StatusCode::NOT_FOUND);
    assert_eq!((code, hidden), (code_missing, missing));

    let (code, _, _) = h
        .put(
            "/api/account/profile",
            json!({ "public": true }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    let (code, body) = h.get("/api/profiles/MIHAI", Some(&guest)).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body["username"], json!("mihai"));
    assert!(body["stats"]["films"].as_i64().unwrap() >= 1, "{body}");

    // A shown profile is open to visitors too, who follow nobody.
    let (code, body) = h.get("/api/profiles/mihai", None).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body["me"], json!(false));
    assert_eq!(body["following"], json!(false));
    assert_eq!(body["taste"], json!(null));
}

/// AniList sync merges: new titles are added, a status only moves forward,
/// your own rating, pause or drop is never undone, and a sync that changes
/// nothing says so.
#[tokio::test]
async fn a_sync_merge_never_undoes_what_you_did_in_frog() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    for (id, name) in [(31, "Rated Film"), (32, "Paused Film"), (33, "New Film")] {
        cache_film(&h, id, name, "2020", &[]).await;
    }
    let put = |id: i64, body: Value| {
        let owner = owner.clone();
        let h = &h;
        async move {
            h.put(
                &format!("/api/t/{}/library", h.tid("movie", id).await),
                body,
                Some(&owner),
            )
            .await
        }
    };
    put(31, json!({ "status": "watching", "rating": 90.0 })).await;
    put(32, json!({ "status": "paused" })).await;

    let incoming = json!({
        "on_conflict": "merge",
        "items": [
            { "kind": "movie", "tmdb_id": 31, "status": "completed", "rating": 50.0 },
            { "kind": "movie", "tmdb_id": 32, "status": "completed", "rating": 70.0 },
            { "kind": "movie", "tmdb_id": 33, "status": "planned", "rating": null }
        ]
    });
    let (status, body, _) = h
        .post("/api/import/apply", incoming.clone(), Some(&owner))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["added"], json!(1), "{body}");
    assert_eq!(body["updated"], json!(2), "{body}");

    let entry = |id: i64| {
        let owner = owner.clone();
        let h = &h;
        async move {
            let (_, b) = h
                .get(&format!("/api/titles/movie/{id}"), Some(&owner))
                .await;
            b["item"]["entry"].clone()
        }
    };
    let rated = entry(31).await;
    assert_eq!(rated["status"], json!("completed"), "moved forward");
    assert_eq!(rated["rating"], json!(90.0), "your own rating stays");
    let paused = entry(32).await;
    assert_eq!(paused["status"], json!("paused"), "a pause is yours");
    assert_eq!(paused["rating"], json!(70.0), "an empty rating is filled");

    // The same list again changes nothing, and says so.
    let (_, body, _) = h.post("/api/import/apply", incoming, Some(&owner)).await;
    assert_eq!(body["updated"], json!(0), "{body}");
    assert_eq!(body["skipped"], json!(3), "{body}");
}

/// The stats add up to the library you see: a title taken out of it leaves
/// the numbers, and a finished film imported without a date still counts.
#[tokio::test]
async fn stats_only_count_what_is_in_the_library() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "zjef", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();
    cache_film(&h, 41, "Kept Film", "2001", &[]).await;
    cache_film(&h, 42, "Removed Film", "2002", &[]).await;

    let (status, body, _) = h
        .post(
            "/api/import/apply",
            json!({ "on_conflict": "overwrite", "items": [
                { "kind": "movie", "tmdb_id": 41, "status": "completed" },
                { "kind": "movie", "tmdb_id": 42, "status": "completed" }
            ]}),
            Some(&cookie),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (_, stats) = h.get("/api/stats", Some(&cookie)).await;
    assert_eq!(
        stats["totals"]["films"],
        json!(2),
        "undated finished films count"
    );
    let (_, diary) = h.get("/api/diary", Some(&cookie)).await;
    assert_eq!(diary["entries"], json!([]), "but stay out of the diary");

    h.delete(
        &format!("/api/t/{}/library", h.tid("movie", 42).await),
        Some(&cookie),
    )
    .await;
    let (_, stats) = h.get("/api/stats", Some(&cookie)).await;
    assert_eq!(stats["totals"]["films"], json!(1), "{}", stats["totals"]);
    assert_eq!(stats["totals"]["titles"], json!(1));
    let (_, library) = h.get("/api/library/stats", Some(&cookie)).await;
    assert_eq!(library["films_watched"], json!(1), "{library}");
}

/// Administrators delete accounts within their rank, and everything personal
/// goes with the account.
#[tokio::test]
async fn administrators_delete_accounts_within_their_rank() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    let (_, body) = h.get("/api/admin/users", Some(&owner)).await;
    let users = body["users"].as_array().unwrap().clone();
    let owner_id = users[0]["id"].as_i64().unwrap();
    let guest_id = users[1]["id"].as_i64().unwrap();

    // The guest has a shelf and a setting of their own.
    h.post("/api/shelves", json!({ "name": "Mine" }), Some(&guest))
        .await;
    h.put("/api/settings", json!({ "theme": "dark" }), Some(&guest))
        .await;

    // A user cannot delete anyone; nobody deletes themselves or the owner here.
    let (code, _, _) = h
        .delete(&format!("/api/admin/users/{owner_id}"), Some(&guest))
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (code, _, _) = h
        .delete(&format!("/api/admin/users/{owner_id}"), Some(&owner))
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "not yourself");

    // An administrator cannot delete another administrator; the owner can.
    h.put(
        &format!("/api/admin/users/{guest_id}"),
        json!({ "role": "admin" }),
        Some(&owner),
    )
    .await;
    let (_, _, third) = sign_up(&h, "third", "third-long-pass").await;
    assert!(third.is_some());
    promote(&h, &owner, "third").await;
    let (_, body) = h.get("/api/admin/users", Some(&owner)).await;
    let third_id = body["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == json!("third"))
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let (code, _, _) = h
        .delete(&format!("/api/admin/users/{third_id}"), Some(&guest))
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN, "only the owner removes admins");

    let (code, body, _) = h
        .delete(&format!("/api/admin/users/{guest_id}"), Some(&owner))
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(
        h.get("/api/account", Some(&guest)).await.0,
        StatusCode::UNAUTHORIZED,
        "signed out at once"
    );
    for table in ["shelf", "app_setting", "session"] {
        let (left,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT COUNT(*) FROM {table} WHERE user_id = ?"
        )))
        .bind(guest_id)
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
        assert_eq!(left, 0, "{table} rows went with the account");
    }
    let (code, _, _) = h
        .delete(&format!("/api/admin/users/{guest_id}"), Some(&owner))
        .await;
    assert_eq!(code, StatusCode::NOT_FOUND);
}

/// A profile of one's own: name, about, pins and pictures, shown only where
/// the profile itself may be seen.
#[tokio::test]
async fn profiles_carry_a_name_an_about_pins_and_pictures() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    cache_film(&h, 51, "Pinned Film", "2003", &[]).await;
    h.put(
        &format!("/api/t/{}/library", h.tid("movie", 51).await),
        json!({ "status": "completed", "rating": 90.0 }),
        Some(&owner),
    )
    .await;

    let (code, body, _) = h
        .put(
            "/api/account/profile",
            json!({
                "display_name": "  Mihai  ",
                "bio": "Films first.",
                "banner_backdrop": "/abc123.jpg",
                "pins": [{ "title_id": h.tid("movie", 51).await }]
            }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body["display_name"], json!("Mihai"));

    let (code, _, _) = h
        .put(
            "/api/account/profile",
            json!({ "bio": "x".repeat(601) }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    let (code, _, _) = h
        .put(
            "/api/account/profile",
            json!({ "banner_backdrop": "https://evil.example/x.jpg" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);

    // A real PNG goes in; an SVG pretending to be one does not.
    let png: Vec<u8> = [&b"\x89PNG\r\n\x1a\n"[..], &[0u8; 32]].concat();
    let put_image = |bytes: Vec<u8>, cookie: String| {
        let h = &h;
        async move {
            let req = axum::http::Request::builder()
                .uri("/api/account/images/avatar")
                .method("PUT")
                .header(header::COOKIE, cookie)
                .header(header::CONTENT_TYPE, "image/png")
                .body(Body::from(bytes))
                .unwrap();
            h.call(req).await.0
        }
    };
    assert_eq!(put_image(png.clone(), owner.clone()).await, StatusCode::OK);
    assert_eq!(
        put_image(b"<svg onload=alert(1)>".to_vec(), owner.clone()).await,
        StatusCode::BAD_REQUEST
    );

    let (_, profile) = h.get("/api/profiles/mihai", Some(&owner)).await;
    assert_eq!(profile["display_name"], json!("Mihai"));
    assert_eq!(profile["bio"], json!("Films first."));
    assert_eq!(profile["pinned"][0]["id"], json!(h.tid("movie", 51).await));
    assert_eq!(profile["stats"]["films"], json!(1));
    let avatar = profile["avatar"]
        .as_str()
        .expect("an avatar address")
        .to_string();
    let (code, _) = h.get(&avatar, Some(&owner)).await;
    assert_eq!(code, StatusCode::OK);

    // Private: the other account sees neither the profile nor its picture.
    let (code, _, _) = h
        .put(
            "/api/account/profile",
            json!({ "public": false }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(
        h.get("/api/profiles/mihai", Some(&guest)).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(h.get(&avatar, Some(&guest)).await.0, StatusCode::NOT_FOUND);
    h.put(
        "/api/account/profile",
        json!({ "public": true }),
        Some(&owner),
    )
    .await;
    assert_eq!(h.get(&avatar, Some(&guest)).await.0, StatusCode::OK);
    assert_eq!(
        h.get(&avatar, None).await.0,
        StatusCode::OK,
        "a shown profile's picture is public"
    );
}

#[tokio::test]
async fn emptying_a_library_takes_only_your_own() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    seed_owner_history(&h).await;

    // Give the guest something of their own, so "it emptied everything"
    // and "it emptied the right account" are different results.
    // The diary lists what is in a library, so the watched show is in theirs.
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at)
         VALUES (2, 1, 'watching', 'x', 'x'), (2, 2, 'watching', 'x', 'x')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at)
         VALUES (2, 2, 1, '2026-02-02T20:00:00Z')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    // The phrase has to be typed, and the password has to be right.
    let (code, _, _) = h
        .delete_with(
            "/api/account/library",
            json!({ "password": "a-long-enough-pass", "confirm": "yes" }),
            Some(&owner),
        )
        .await;
    assert_eq!(
        code,
        StatusCode::BAD_REQUEST,
        "a vague confirmation is refused"
    );

    let (code, _, _) = h
        .delete_with(
            "/api/account/library",
            json!({ "password": "wrong-password", "confirm": "delete my library" }),
            Some(&owner),
        )
        .await;
    assert_eq!(
        code,
        StatusCode::BAD_REQUEST,
        "the wrong password is refused"
    );

    // Nothing has gone yet.
    let (_, before) = h.get("/api/library", Some(&owner)).await;
    assert_eq!(before["items"].as_array().unwrap().len(), 2);

    let (code, body, _) = h
        .delete_with(
            "/api/account/library",
            json!({ "password": "a-long-enough-pass", "confirm": "Delete My Library" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body:?}");
    assert_eq!(body["titles"], json!(2));
    assert_eq!(body["watches"], json!(2));
    assert_eq!(body["shelves"], json!(1));

    // The owner is empty...
    let (_, mine) = h.get("/api/library", Some(&owner)).await;
    assert!(mine["items"].as_array().unwrap().is_empty());
    let (_, diary) = h.get("/api/diary", Some(&owner)).await;
    assert_eq!(diary["total"], json!(0));
    let (_, shelves) = h.get("/api/shelves", Some(&owner)).await;
    assert!(shelves["shelves"].as_array().unwrap().is_empty());

    // ...and still signed in, with the account intact.
    let (code, status) = h.get("/api/auth/status", Some(&owner)).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(status["authenticated"], json!(true));

    // The guest kept everything.
    let (_, theirs) = h.get("/api/library", Some(&guest)).await;
    assert_eq!(
        theirs["items"].as_array().unwrap().len(),
        2,
        "the guest lost a title: {theirs:?}"
    );
    let (_, their_diary) = h.get("/api/diary", Some(&guest)).await;
    assert_eq!(their_diary["total"], json!(1), "the guest lost a watch");
}

/// A sign-in that does not match says so in words a person can act on, and
/// the same words whether the username or the password was wrong.
#[tokio::test]
async fn a_wrong_sign_in_says_so_plainly() {
    let h = Harness::new().await;
    h.post(
        "/api/auth/setup",
        json!({ "username": "zjef", "password": "a-long-enough-pass" }),
        None,
    )
    .await;

    let (code, wrong_password, _) = h
        .post(
            "/api/auth/login",
            json!({ "username": "zjef", "password": "not-the-password" }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
    let (code, wrong_name, _) = h
        .post(
            "/api/auth/login",
            json!({ "username": "nobody", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
    assert_eq!(
        wrong_password["error"],
        json!("That username and password don't match.")
    );
    assert_eq!(
        wrong_password, wrong_name,
        "never says which part was wrong"
    );
}

/// One search finds people, studios and characters besides titles: people
/// and studios from TMDB, characters from the casts of titles already looked
/// up. Studios named exactly that come first.
#[tokio::test]
async fn search_finds_people_studios_and_characters() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();

    let cache = |key: String, body: Value| {
        let pool = h.state.pool.clone();
        async move {
            sqlx::query(
                "INSERT INTO tmdb_cache (cache_key, body, fetched_at, expires_at)
                 VALUES (?, ?, '2026-01-01T00:00:00Z', '2099-01-01T00:00:00Z')",
            )
            .bind(key)
            .bind(body.to_string())
            .execute(&pool)
            .await
            .unwrap();
        }
    };
    cache(
        "/search/person?lang=en-US&query=pond&include_adult=false".into(),
        json!({ "results": [{ "id": 7, "name": "Pond Person", "known_for_department": "Acting",
                              "known_for": [{ "title": "Pond Movie" }] }] }),
    )
    .await;
    cache(
        "/search/company?lang=en-US&query=pond".into(),
        json!({ "results": [
            { "id": 2, "name": "Pond Pictures Holding", "logo_path": null },
            { "id": 1, "name": "Pond", "logo_path": "/logo.png", "origin_country": "BE" }
        ] }),
    )
    .await;
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, poster_path)
         VALUES (11, 'movie', 11, 'Lily', '/lily.jpg')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    frog::catalog::store_credits(
        &h.state.pool,
        11,
        &json!({ "credits": { "cast": [
            { "id": 30, "name": "An Actor", "character": "Captain Pond (voice)",
              "profile_path": "/a.jpg" },
            { "id": 31, "name": "Someone", "character": "Self" }
        ] } }),
    )
    .await
    .unwrap();

    let (status, found) = h.get("/api/search/more?q=pond", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(found["people"][0]["name"], json!("Pond Person"));
    assert_eq!(found["people"][0]["known_for"][0], json!("Pond Movie"));
    assert_eq!(
        found["studios"][0]["name"],
        json!("Pond"),
        "exact name first"
    );
    assert_eq!(found["studios"].as_array().unwrap().len(), 2);
    let characters = found["characters"].as_array().unwrap();
    assert_eq!(characters.len(), 1, "{found}");
    assert_eq!(characters[0]["name"], json!("Captain Pond"));
    assert_eq!(characters[0]["actor"]["id"], json!(30));
    assert_eq!(characters[0]["title"]["tmdb_id"], json!(11));
    assert_eq!(
        characters[0]["image"]["path"],
        json!("/lily.jpg"),
        "a character is pictured by their title, not by the actor's face"
    );

    // Signed out, search still answers: what exists is public.
    let (status, _) = h.get("/api/search/more?q=pond", None).await;
    assert_eq!(status, StatusCode::OK);
}

/// Marking a whole show leaves specials alone unless they are named: a
/// finished show means its seasons, and the specials seen are chosen.
#[tokio::test]
async fn marking_a_show_ticks_only_the_specials_chosen() {
    let h = Harness::new().await;
    let cookie = show_with_seasons(&h).await;
    sqlx::query(
        "INSERT INTO episode (title_id, season_number, episode_number, name, air_date)
         VALUES (1, 0, 2, 'Another special', '2015-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    let (status, body, _) = h
        .post(
            &format!("/api/t/{}/episodes/watch", h.tid("tv", 48866).await),
            json!({ "watched": true, "when": "unknown", "specials": [2] }),
            Some(&cookie),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let ticked: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT e.season_number, e.episode_number FROM watch_event w
           JOIN episode e ON e.id = w.episode_id
          WHERE w.user_id = 1 AND e.season_number = 0",
    )
    .fetch_all(&h.state.pool)
    .await
    .unwrap();
    assert_eq!(ticked, vec![(0, 2)], "only the special that was chosen");
}

/// Ticking the last aired episode completes the show, even for an account
/// that once saved the setting that used to keep it Watching.
#[tokio::test]
async fn ticking_the_last_episode_completes_the_show() {
    let h = Harness::new().await;
    let cookie = show_with_seasons(&h).await;
    // Only aired episodes, so ticking them all finishes the show.
    sqlx::query("DELETE FROM episode WHERE air_date > date('now')")
        .execute(&h.state.pool)
        .await
        .unwrap();
    let (status, _) = h
        .send(
            "PUT",
            "/api/settings",
            json!({ "autoComplete": false }),
            &cookie,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, body, _) = h
        .post(
            &format!("/api/t/{}/episodes/watch", h.tid("tv", 48866).await),
            json!({ "watched": true, "when": "unknown" }),
            Some(&cookie),
        )
        .await;
    assert_eq!(
        body["item"]["entry"]["status"],
        json!("completed"),
        "{body}"
    );
}

/// TMDB matches whole words, so a few letters of a title this Frog already
/// knows find it anyway, ahead of TMDB's own results.
#[tokio::test]
async fn search_finds_known_titles_by_their_first_letters() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();
    sqlx::query(
        "INSERT INTO title_seed (kind, tmdb_id, name, release_date) VALUES ('movie', 157336, 'Interstellar', '2014-11-05')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE title SET search_name = lower(name)")
        .execute(&h.state.pool)
        .await
        .unwrap();
    searched(
        &h,
        "inter",
        json!([
            // A real film as TMDB lists one: search leaves out bare entries.
            { "media_type": "movie", "id": 1, "title": "Inter-Pol", "release_date": "1967-01-01",
              "poster_path": "/interpol.jpg", "overview": "A spy caper.", "genre_ids": [35],
              "vote_count": 40, "vote_average": 6.1, "popularity": 3.2 }
        ]),
    )
    .await;

    let (status, body) = h.get("/api/search?q=inter", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let names: Vec<&str> = body["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["name"].as_str())
        .collect();
    assert_eq!(names, ["Interstellar", "Inter-Pol"]);
}

/// TMDB's answers to a name, as search reads them: films and shows asked
/// for apart, each from its own cached page.
async fn searched(h: &Harness, query: &str, results: Value) {
    for kind in ["movie", "tv"] {
        let mine: Vec<&Value> = results
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["media_type"] == kind)
            .collect();
        sqlx::query(
            "INSERT INTO tmdb_cache (cache_key, body, fetched_at, expires_at)
             VALUES (?, ?, '2026-01-01T00:00:00Z', '2099-01-01T00:00:00Z')",
        )
        .bind(format!(
            "/search/{kind}?lang=en-US&query={query}&page=1&include_adult=false"
        ))
        .bind(json!({ "results": mine, "total_pages": 1 }).to_string())
        .execute(&h.state.pool)
        .await
        .unwrap();
    }
}

/// Which part of the banner shows is kept, and only as a real position.
#[tokio::test]
async fn the_banner_position_is_kept_and_checked() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();

    let (status, _) = h
        .send(
            "PUT",
            "/api/account/profile",
            json!({ "banner_position": "50% 22.5%" }),
            &cookie,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, account) = h.get("/api/account", Some(&cookie)).await;
    assert_eq!(account["banner_position"], json!("50% 22.5%"));

    for bad in ["50%", "50% 120%", "url(x) 1%", "50px 10px"] {
        let (status, _) = h
            .send(
                "PUT",
                "/api/account/profile",
                json!({ "banner_position": bad }),
                &cookie,
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }
}

// ---------------------------------------------------------------------------
// Library's edit mode: one request per action.
// ---------------------------------------------------------------------------

/// A library of a film not out yet, a film, a show with an aired episode and a
/// future one, and a show with nothing out, with `h`'s owner keeping all four.
async fn library_to_edit(h: &Harness, cookie: &str) {
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, release_date) VALUES
            (1, 'movie', 11, 'Out', '1995-12-15'),
            (2, 'movie', 12, 'Not Out', '2099-01-01'),
            (3, 'tv', 13, 'Airing', '2020-01-01'),
            (4, 'tv', 14, 'Coming', '2099-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO episode (title_id, season_number, episode_number, name, air_date) VALUES
            (3, 1, 1, 'Aired', '2020-01-01'),
            (3, 1, 2, 'Aired too', '2020-01-08'),
            (3, 1, 3, 'Future', '2099-01-01'),
            (3, 0, 1, 'Special', '2019-01-01'),
            (4, 1, 1, 'Later', '2099-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    for id in 1..=4 {
        let (code, body, _) = h
            .put(
                &format!("/api/t/{id}/library"),
                json!({ "status": "planned", "sync_seasons": false }),
                Some(cookie),
            )
            .await;
        assert_eq!(code, StatusCode::OK, "{body}");
    }
}

async fn shelf_named(h: &Harness, cookie: &str, name: &str) -> i64 {
    let (_, made, _) = h
        .post(
            "/api/shelves",
            json!({ "name": name, "kind": "manual" }),
            Some(cookie),
        )
        .await;
    made["shelf"]["id"].as_i64().expect("a shelf")
}

async fn bulk(h: &Harness, body: Value, cookie: &str) -> Value {
    let (code, answer, _) = h.post("/api/library/bulk", body, Some(cookie)).await;
    assert_eq!(code, StatusCode::OK, "{answer}");
    answer
}

async fn watches_of(h: &Harness, title: i64) -> Vec<(Option<i64>, String, bool)> {
    sqlx::query_as(
        "SELECT episode_id, watched_at, undated FROM watch_event
          WHERE title_id = ? ORDER BY id",
    )
    .bind(title)
    .fetch_all(&h.state.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn marking_watched_ticks_aired_episodes_and_never_what_is_not_out() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    library_to_edit(&h, &owner).await;

    let answer = bulk(
        &h,
        json!({ "action": "watched", "title_ids": [1, 2, 3, 4], "when": "date",
                "date": "2021-03-04" }),
        &owner,
    )
    .await;
    assert_eq!(
        (&answer["marked"], &answer["skipped"]),
        (&json!(2), &json!(2))
    );
    assert_eq!(answer["before"].as_array().unwrap().len(), 4, "for undo");

    let film = watches_of(&h, 1).await;
    assert_eq!(film.len(), 1);
    assert_eq!(film[0].1, "2021-03-04T20:00:00Z");
    assert!(watches_of(&h, 2).await.is_empty(), "not out yet");
    let show = watches_of(&h, 3).await;
    assert_eq!(
        show.len(),
        2,
        "the two aired; no future episode, no special"
    );
    assert!(show.iter().all(|w| w.1 == "2021-03-04T20:00:00Z"));
    assert!(watches_of(&h, 4).await.is_empty(), "nothing out");

    let (_, library) = h
        .get("/api/library?sort=name&order=asc", Some(&owner))
        .await;
    let statuses: Vec<(&str, &str)> = library["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["name"].as_str().unwrap(),
                i["entry"]["status"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        statuses,
        [
            ("Airing", "completed"),
            ("Coming", "planned"),
            ("Not Out", "planned"),
            ("Out", "completed")
        ]
    );

    // Again: no second watch of anything.
    bulk(
        &h,
        json!({ "action": "watched", "title_ids": [1, 3], "when": "today" }),
        &owner,
    )
    .await;
    assert_eq!(watches_of(&h, 1).await.len(), 1);
    assert_eq!(watches_of(&h, 3).await.len(), 2);

    // Undo puts the titles back as they were before the first marking: the
    // watches it added go, and so do the statuses.
    bulk(
        &h,
        json!({ "action": "unmark", "entries": answer["before"] }),
        &owner,
    )
    .await;
    assert!(watches_of(&h, 1).await.is_empty());
    assert!(watches_of(&h, 3).await.is_empty());
    for id in [1, 3] {
        let entry = frog::store::get_entry(&h.state.pool, 1, id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(entry.status, "planned", "title {id}");
    }
}

#[tokio::test]
async fn a_bad_date_changes_nothing() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    library_to_edit(&h, &owner).await;
    let (code, _, _) = h
        .post(
            "/api/library/bulk",
            json!({ "action": "watched", "title_ids": [1, 3], "when": "date",
                    "date": "3000-01-01" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    assert!(watches_of(&h, 1).await.is_empty());
    assert!(watches_of(&h, 3).await.is_empty());
    let entry = frog::store::get_entry(&h.state.pool, 1, 1)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(entry.status, "planned");
}

#[tokio::test]
async fn adding_many_titles_skips_what_is_held_and_undoes_cleanly() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    // Four titles Frog has, none in either library yet.
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, release_date) VALUES
            (1, 'movie', 11, 'Out', '1995-12-15'),
            (2, 'movie', 12, 'Not Out', '2099-01-01'),
            (3, 'tv', 13, 'Airing', '2020-01-01'),
            (4, 'tv', 14, 'Coming', '2099-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    // A film Frog has never seen, as TMDB would answer it.
    cache_film(&h, 77, "From the Studio", "2001", &[]).await;

    // One already held, at a status the add must not touch.
    bulk(
        &h,
        json!({ "action": "add", "status": "paused", "title_ids": [3] }),
        &owner,
    )
    .await;

    let answer = bulk(
        &h,
        json!({ "action": "add", "status": "planned", "title_ids": [1, 3, 3],
                "refs": [{ "kind": "tv", "tmdb_id": 14 }, { "kind": "movie", "tmdb_id": 77 }] }),
        &owner,
    )
    .await;
    assert_eq!(answer["skipped"], json!(1), "{answer}");
    let added: Vec<i64> = serde_json::from_value(answer["added"].clone()).unwrap();
    assert_eq!(
        added.len(),
        3,
        "the film, the show by its ref and the new film"
    );
    let studio = h.tid("movie", 77).await;
    assert!(added.contains(&studio));
    assert!(added.contains(&4), "a ref Frog already has is that title");
    let pool = h.state.pool.clone();
    let status = |id: i64| {
        let pool = pool.clone();
        async move {
            frog::store::get_entry(&pool, 1, id)
                .await
                .unwrap()
                .map(|e| e.status)
        }
    };
    assert_eq!(
        status(3).await.as_deref(),
        Some("paused"),
        "held, untouched"
    );
    assert_eq!(status(studio).await.as_deref(), Some("planned"));
    assert!(
        frog::store::get_entry(&h.state.pool, 2, 1)
            .await
            .unwrap()
            .is_none(),
        "the other account's library is its own"
    );
    let _ = guest;

    // Undo is a remove of exactly what came in.
    bulk(
        &h,
        json!({ "action": "remove", "title_ids": answer["added"] }),
        &owner,
    )
    .await;
    for id in [1, 4, studio] {
        assert!(status(id).await.is_none(), "title {id}");
    }
    assert_eq!(status(3).await.as_deref(), Some("paused"));

    // Completed marks them watched, on the day asked; one not out waits.
    let done = bulk(
        &h,
        json!({ "action": "add", "status": "completed", "title_ids": [1, 2],
                "when": "date", "date": "2021-03-04" }),
        &owner,
    )
    .await;
    assert_eq!((&done["marked"], &done["not_out"]), (&json!(1), &json!(1)));
    assert_eq!(status(1).await.as_deref(), Some("completed"));
    assert_eq!(status(2).await.as_deref(), Some("planned"));
    let film = watches_of(&h, 1).await;
    assert_eq!(film.len(), 1);
    assert_eq!(film[0].1, "2021-03-04T20:00:00Z");

    // A bad date adds nothing at all.
    let (code, _, _) = h
        .post(
            "/api/library/bulk",
            json!({ "action": "add", "status": "completed", "title_ids": [4],
                    "when": "date", "date": "3000-01-01" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    assert!(status(4).await.is_none());

    // Nothing, an unknown status, and more than a request may hold.
    for body in [
        json!({ "action": "add", "status": "planned" }),
        json!({ "action": "add", "status": "someday", "title_ids": [4] }),
        json!({ "action": "add", "status": "planned",
                "title_ids": (0..=frog::bulk::MAX_ADD as i64).collect::<Vec<_>>() }),
    ] {
        let (code, _, _) = h.post("/api/library/bulk", body, Some(&owner)).await;
        assert_eq!(code, StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn undoing_a_remove_puts_back_every_field() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    library_to_edit(&h, &owner).await;
    sqlx::query(
        "UPDATE library_entry
            SET status = 'paused', rating = 87, favourite = 1, notes = 'Line one',
                started_at = '2001-01-01', finished_at = '2002-02-02', rewatch_count = 3,
                added_at = '2000-01-01', updated_at = '2003-03-03', notify = 0, progress = 5
          WHERE user_id = 1 AND title_id = 3",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    let held = "SELECT status, rating, favourite, notes, started_at, finished_at, rewatch_count,
                       added_at, updated_at, notify, progress
                  FROM library_entry WHERE user_id = 1 AND title_id = 3";
    type Held = (
        String,
        Option<f64>,
        bool,
        Option<String>,
        Option<String>,
        Option<String>,
        i64,
        String,
        String,
        bool,
        Option<i64>,
    );
    let before: Held = sqlx::query_as(held).fetch_one(&h.state.pool).await.unwrap();

    let removed = bulk(
        &h,
        json!({ "action": "remove", "title_ids": [1, 3] }),
        &owner,
    )
    .await;
    let (_, library) = h.get("/api/library", Some(&owner)).await;
    assert_eq!(library["items"].as_array().unwrap().len(), 2);

    let answer = bulk(
        &h,
        json!({ "action": "restore", "entries": removed["before"] }),
        &owner,
    )
    .await;
    assert_eq!(answer["restored"], json!(2));
    let after: Held = sqlx::query_as(held).fetch_one(&h.state.pool).await.unwrap();
    assert_eq!(before, after);
    let (_, library) = h.get("/api/library", Some(&owner)).await;
    assert_eq!(library["items"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn a_removed_show_is_no_longer_watched_and_undo_brings_its_watches_back() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    library_to_edit(&h, &owner).await;
    for episode in [1, 2] {
        let (code, body, _) = h
            .post(
                &format!("/api/t/3/episodes/1/{episode}/watch"),
                json!({ "watched": true, "watched_at": format!("2024-05-0{episode}T20:00:00Z") }),
                Some(&owner),
            )
            .await;
        assert_eq!(code, StatusCode::OK, "{body}");
    }
    let (_, diary) = h.get("/api/diary", Some(&owner)).await;
    assert_eq!(diary["entries"].as_array().unwrap().len(), 2);
    let watched = watches_of(&h, 3).await;

    let removed = bulk(&h, json!({ "action": "remove", "title_ids": [3] }), &owner).await;
    assert!(
        watches_of(&h, 3).await.is_empty(),
        "the episodes are unticked"
    );
    let (_, diary) = h.get("/api/diary", Some(&owner)).await;
    assert!(diary["entries"].as_array().unwrap().is_empty(), "{diary}");

    bulk(
        &h,
        json!({ "action": "restore", "entries": removed["before"] }),
        &owner,
    )
    .await;
    assert_eq!(watches_of(&h, 3).await, watched, "every watch, on its day");
    let (_, diary) = h.get("/api/diary", Some(&owner)).await;
    assert_eq!(diary["entries"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn editing_one_library_cannot_reach_another() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    library_to_edit(&h, &owner).await;

    // The guest names the owner's titles: they are simply not in that library.
    let answer = bulk(
        &h,
        json!({ "action": "remove", "title_ids": [1, 2, 3, 4] }),
        &guest,
    )
    .await;
    assert_eq!(answer["before"], json!([]));
    bulk(
        &h,
        json!({ "action": "favourite", "title_ids": [1], "favourite": true }),
        &guest,
    )
    .await;
    bulk(
        &h,
        json!({ "action": "watched", "title_ids": [1, 3], "when": "today" }),
        &guest,
    )
    .await;
    let (_, library) = h.get("/api/library", Some(&owner)).await;
    assert_eq!(library["items"].as_array().unwrap().len(), 4);
    assert!(watches_of(&h, 1).await.is_empty());
    let shelf = shelf_named(&h, &owner, "Mine").await;
    let (code, _, _) = h
        .post(
            "/api/library/bulk",
            json!({ "action": "shelf", "title_ids": [1], "shelf_id": shelf }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::NOT_FOUND, "another account's shelf");

    // An undo made up by the guest lands in the guest's own library at most.
    let forged = json!({ "action": "restore", "entries": [{
        "title_id": 1, "status": "dropped", "rating": null, "favourite": false, "notes": null,
        "started_at": null, "finished_at": null, "rewatch_count": 0,
        "added_at": "2000-01-01", "updated_at": "2000-01-01", "notify": true, "progress": null
    }] });
    bulk(&h, forged, &guest).await;
    let mine = frog::store::get_entry(&h.state.pool, 1, 1)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(mine.status, "planned");
}

#[tokio::test]
async fn status_favourite_and_shelf_go_in_one_request() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    library_to_edit(&h, &owner).await;

    let moved = bulk(
        &h,
        json!({ "action": "status", "title_ids": [1, 3], "status": "dropped" }),
        &owner,
    )
    .await;
    assert_eq!(moved["before"].as_array().unwrap().len(), 2);
    let (_, dropped) = h.get("/api/library?status=dropped", Some(&owner)).await;
    assert_eq!(dropped["items"].as_array().unwrap().len(), 2);

    // Completed means seen: a film gets its watch, a show its aired episodes,
    // on the day the person says.
    let done = bulk(
        &h,
        json!({ "action": "status", "title_ids": [1, 3], "status": "completed",
                "when": "unknown" }),
        &owner,
    )
    .await;
    assert_eq!((&done["marked"], &done["skipped"]), (&json!(2), &json!(0)));
    assert_eq!(done["before"].as_array().unwrap().len(), 2, "for undo");
    assert_eq!(watches_of(&h, 1).await.len(), 1);
    assert!(watches_of(&h, 3).await.iter().all(|w| w.2), "undated");

    let (code, body, _) = h
        .post(
            "/api/library/bulk",
            json!({ "action": "status", "title_ids": [1], "status": "nonsense" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "{body}");

    bulk(
        &h,
        json!({ "action": "favourite", "title_ids": [1, 2], "favourite": true }),
        &owner,
    )
    .await;
    let (_, faves) = h.get("/api/library?favourite=true", Some(&owner)).await;
    assert_eq!(faves["items"].as_array().unwrap().len(), 2);

    let shelf = shelf_named(&h, &owner, "Picked").await;
    for expected in [2, 0] {
        let answer = bulk(
            &h,
            json!({ "action": "shelf", "title_ids": [1, 3], "shelf_id": shelf }),
            &owner,
        )
        .await;
        assert_eq!(answer["added"], json!(expected), "only what is new there");
    }
    let (_, full) = h.get(&format!("/api/shelves/{shelf}"), Some(&owner)).await;
    assert_eq!(full["items"].as_array().unwrap().len(), 2);

    let (_, smart, _) = h
        .post(
            "/api/shelves",
            json!({ "name": "Rules", "kind": "smart", "rules": {} }),
            Some(&owner),
        )
        .await;
    let (code, _, _) = h
        .post(
            "/api/library/bulk",
            json!({ "action": "shelf", "title_ids": [1], "shelf_id": smart["shelf"]["id"] }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "a smart shelf has no hands");

    let (code, _, _) = h
        .post(
            "/api/library/bulk",
            json!({ "action": "remove", "title_ids": [] }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_bulk_action_is_behind_the_wall() {
    let h = Harness::new().await;
    let (code, _, _) = h
        .post(
            "/api/library/bulk",
            json!({ "action": "remove", "title_ids": [1] }),
            None,
        )
        .await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
}

// ---------------------------------------------------------------------------
// Someone's whole library, from their profile.
// ---------------------------------------------------------------------------

/// The owner's library of four titles, with a note on every one, and their
/// profile on or off.
async fn a_shared_library(h: &Harness, owner: &str, public: bool) {
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, genres_json) VALUES
            (1, 'movie', 21, 'Alpha', '[\"Drama\"]'),
            (2, 'movie', 22, 'Beta', '[\"Comedy\"]'),
            (3, 'tv', 23, 'Gamma', '[\"Drama\"]'),
            (4, 'tv', 24, 'Delta', '[\"Drama\"]')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    for (id, status) in [
        (1, "completed"),
        (2, "planned"),
        (3, "watching"),
        (4, "paused"),
    ] {
        let (code, body, _) = h
            .put(
                &format!("/api/t/{id}/library"),
                json!({ "status": status, "rating": 70 + id, "notes": "private note",
                        "favourite": id == 1, "sync_seasons": false }),
                Some(owner),
            )
            .await;
        assert_eq!(code, StatusCode::OK, "{body}");
    }
    let (code, body, _) = h
        .put(
            "/api/account/profile",
            json!({ "public": public }),
            Some(owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn a_shared_library_never_carries_notes() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    a_shared_library(&h, &owner, true).await;

    // My own page keeps them, so the note really is there to leak.
    let (_, mine) = h.get("/api/library", Some(&owner)).await;
    assert!(mine.to_string().contains("private note"));

    let (code, theirs) = h.get("/api/profiles/mihai/library", Some(&guest)).await;
    assert_eq!(code, StatusCode::OK, "{theirs}");
    assert_eq!(theirs["total"], json!(4));
    let text = theirs.to_string();
    assert!(!text.contains("private note"), "{text}");
    assert!(!text.contains("\"notes\""), "not even empty: {text}");

    // The fields it does carry, and nothing about how the entry came about.
    let entry = &theirs["items"][0]["entry"];
    let mut fields: Vec<&str> = entry
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    fields.sort_unstable();
    assert_eq!(fields, ["favourite", "rating", "status"]);

    // Nor anywhere else a profile answers from.
    let (_, profile) = h.get("/api/profiles/mihai", Some(&guest)).await;
    assert!(!profile.to_string().contains("private note"));
}

#[tokio::test]
async fn rewatches_are_counted_filtered_and_shown_to_others() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    a_shared_library(&h, &owner, true).await;

    // A film watched again, and a show AniList counts two rewatches of.
    let (code, body, _) = h.post("/api/t/1/rewatch", json!({}), Some(&owner)).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    sqlx::query("UPDATE library_entry SET rewatch_count = 2 WHERE title_id = 3")
        .execute(&h.state.pool)
        .await
        .unwrap();

    let again = |list: &Value| -> Vec<(String, i64)> {
        let mut out: Vec<(String, i64)> = list["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| {
                (
                    i["name"].as_str().unwrap().to_string(),
                    i["rewatches"].as_i64().unwrap(),
                )
            })
            .collect();
        out.sort();
        out
    };
    let (_, mine) = h.get("/api/library?rewatched=true", Some(&owner)).await;
    assert_eq!(
        again(&mine),
        [("Alpha".to_string(), 1), ("Gamma".to_string(), 2)]
    );
    let (_, all) = h.get("/api/library", Some(&owner)).await;
    assert_eq!(all["items"].as_array().unwrap().len(), 4);

    let (code, theirs) = h
        .get("/api/profiles/mihai/library?rewatched=true", Some(&guest))
        .await;
    assert_eq!(code, StatusCode::OK, "{theirs}");
    assert_eq!(
        again(&theirs),
        [("Alpha".to_string(), 1), ("Gamma".to_string(), 2)]
    );
}

#[tokio::test]
async fn a_rewatch_is_taken_back_and_undone() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    a_shared_library(&h, &owner, true).await;
    let rewatches = |body: &Value| body["history"]["rewatches"].as_i64().unwrap();
    let film_watches = || async {
        let (n,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM watch_event WHERE title_id = 1 AND episode_id IS NULL",
        )
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
        n
    };

    // A film seen three times: taking one back removes its newest watch.
    for day in [
        "2026-01-01T20:00:00Z",
        "2026-02-01T20:00:00Z",
        "2026-03-01T20:00:00Z",
    ] {
        let (code, body, _) = h
            .post(
                "/api/t/1/rewatch",
                json!({ "watched_at": day }),
                Some(&owner),
            )
            .await;
        assert_eq!(code, StatusCode::OK, "{body}");
    }
    let before = film_watches().await;
    let (newest,): (String,) = sqlx::query_as(
        "SELECT MAX(watched_at) FROM watch_event WHERE title_id = 1 AND episode_id IS NULL",
    )
    .fetch_one(&h.state.pool)
    .await
    .unwrap();
    let (code, taken, _) = h.delete("/api/t/1/rewatch", Some(&owner)).await;
    assert_eq!(code, StatusCode::OK, "{taken}");
    assert_eq!(film_watches().await, before - 1);
    assert_eq!(
        taken["taken"]["watches"][0]["watched_at"], newest,
        "the newest goes"
    );

    // Someone else cannot take back the owner's.
    let (code, _, _) = h.delete("/api/t/1/rewatch", Some(&guest)).await;
    assert_ne!(code, StatusCode::OK);
    assert_eq!(film_watches().await, before - 1);

    // Undo puts it back as it was.
    let (code, back, _) = h
        .post(
            "/api/t/1/rewatch/restore",
            taken["taken"].clone(),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{back}");
    assert_eq!(film_watches().await, before);
    assert_eq!(rewatches(&back), rewatches(&taken) + 1);

    // A show counted as rewatched on its entry comes down by one, and not
    // below nothing.
    sqlx::query("UPDATE library_entry SET rewatch_count = 1 WHERE title_id = 3")
        .execute(&h.state.pool)
        .await
        .unwrap();
    let (code, body, _) = h.delete("/api/t/3/rewatch", Some(&owner)).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(rewatches(&body), 0);
    let (code, _, _) = h.delete("/api/t/3/rewatch", Some(&owner)).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);

    // A show seen through twice: the second time through goes, episode by
    // episode, and the first stays; a future episode is never touched.
    sqlx::query(
        "INSERT INTO episode (id, title_id, season_number, episode_number, air_date)
         VALUES (901, 4, 1, 1, '2020-01-01'), (902, 4, 1, 2, '2020-01-08'),
                (903, 4, 1, 3, '2099-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at, is_rewatch, source)
         SELECT user_id, 4, e, d, d > '2021', 'manual'
           FROM library_entry,
                (SELECT 901 e UNION SELECT 902),
                (SELECT '2020-02-01T20:00:00Z' d UNION SELECT '2022-02-01T20:00:00Z')
          WHERE title_id = 4",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    let show_watches = || async {
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT watched_at FROM watch_event WHERE title_id = 4 ORDER BY episode_id, watched_at",
        )
        .fetch_all(&h.state.pool)
        .await
        .unwrap();
        rows.into_iter().map(|r| r.0).collect::<Vec<_>>()
    };
    let all = show_watches().await;
    let (code, taken, _) = h.delete("/api/t/4/rewatch", Some(&owner)).await;
    assert_eq!(code, StatusCode::OK, "{taken}");
    assert_eq!(rewatches(&taken), 0);
    assert_eq!(
        show_watches().await,
        ["2020-02-01T20:00:00Z", "2020-02-01T20:00:00Z"],
        "the first time through stays"
    );
    let (code, back, _) = h
        .post(
            "/api/t/4/rewatch/restore",
            taken["taken"].clone(),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{back}");
    assert_eq!(show_watches().await, all);
    assert_eq!(rewatches(&back), 1);
}

#[tokio::test]
async fn a_shared_library_goes_by_the_same_rule_as_the_profile() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    a_shared_library(&h, &owner, false).await;

    let (private, off) = h.get("/api/profiles/mihai/library", Some(&guest)).await;
    let (missing, none) = h.get("/api/profiles/nobody/library", Some(&guest)).await;
    assert_eq!(private, StatusCode::NOT_FOUND);
    assert_eq!(missing, StatusCode::NOT_FOUND);
    assert_eq!(off, none, "a private library answers like a missing one");

    // You always see your own.
    let (code, _) = h.get("/api/profiles/mihai/library", Some(&owner)).await;
    assert_eq!(code, StatusCode::OK);

    // A visitor is told no more than another account is.
    let (code, _) = h.get("/api/profiles/mihai/library", None).await;
    assert_eq!(code, StatusCode::NOT_FOUND);

    // Switched on: nothing else to turn on.
    h.put(
        "/api/account/profile",
        json!({ "public": true }),
        Some(&owner),
    )
    .await;
    let (code, _) = h.get("/api/profiles/mihai/library", Some(&guest)).await;
    assert_eq!(code, StatusCode::OK);
}

#[tokio::test]
async fn a_shared_library_filters_sorts_and_comes_in_pages() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    a_shared_library(&h, &owner, true).await;
    let names = |v: &Value| -> Vec<String> {
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["name"].as_str().unwrap().to_string())
            .collect()
    };

    let (_, first) = h
        .get(
            "/api/profiles/mihai/library?sort=name&order=asc&limit=3",
            Some(&guest),
        )
        .await;
    assert_eq!(names(&first), ["Alpha", "Beta", "Delta"]);
    assert_eq!(first["total"], json!(4), "more than one page holds");
    let (_, second) = h
        .get(
            "/api/profiles/mihai/library?sort=name&order=asc&limit=3&offset=3",
            Some(&guest),
        )
        .await;
    assert_eq!(names(&second), ["Gamma"]);

    let (_, shows) = h
        .get(
            "/api/profiles/mihai/library?kind=tv&status=paused",
            Some(&guest),
        )
        .await;
    assert_eq!(names(&shows), ["Delta"]);
    assert_eq!(shows["total"], json!(1));
    assert_eq!(shows["counts"]["watching"], json!(1));

    let (_, liked) = h
        .get("/api/profiles/mihai/library?favourite=true", Some(&guest))
        .await;
    assert_eq!(names(&liked), ["Alpha"]);

    let (_, rated) = h
        .get(
            "/api/profiles/mihai/library?sort=rating&order=desc&limit=1",
            Some(&guest),
        )
        .await;
    assert_eq!(names(&rated), ["Delta"], "by their ratings");

    let (code, _) = h
        .get("/api/profiles/mihai/library?status=nonsense", Some(&guest))
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
}

// ---------------------------------------------------------------------------
// A show with nothing watched, on Home.
// ---------------------------------------------------------------------------

/// A show TMDB's cache can answer for, with `episodes` episodes in one season.
async fn a_show_on_tmdb(h: &Harness, tmdb_id: i64, episodes: i64) {
    let detail = json!({
        "id": tmdb_id, "name": "Monsters vs. Aliens", "first_air_date": "2013-03-23",
        "number_of_episodes": episodes, "number_of_seasons": 1, "status": "Ended",
        "seasons": [{ "season_number": 1, "episode_count": episodes, "name": "Season 1" }],
        "credits": { "cast": [{ "id": 5727, "name": "Diedrich Bader" }] }
    });
    let season = json!({
        "season_number": 1,
        "episodes": (1..=episodes).map(|n| json!({
            "episode_number": n, "name": format!("Episode {n}"), "air_date": "2013-03-23"
        })).collect::<Vec<_>>()
    });
    let keys = [
        format!("/tv/{tmdb_id}?lang=en-US&append_to_response=credits,videos,images,watch/providers,recommendations,similar,external_ids,content_ratings,keywords&include_image_language=en,null,ja"),
        format!("/tv/{tmdb_id}/season/1?lang=en-US"),
    ];
    for (key, body) in keys.iter().zip([&detail, &season]) {
        sqlx::query(
            "INSERT OR REPLACE INTO tmdb_cache (cache_key, body, fetched_at, expires_at)
             VALUES (?, ?, '2026-01-01T00:00:00Z', '2099-01-01T00:00:00Z')",
        )
        .bind(key)
        .bind(body.to_string())
        .execute(&h.state.pool)
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn a_show_imported_with_nothing_to_tick_still_has_its_episodes() {
    let h = Harness::with_tmdb_key("test-key").await;
    let (owner, _) = two_accounts(&h).await;
    a_show_on_tmdb(&h, 60789, 3).await;

    // What Netflix's row for a show's own name sends: no season, no episodes.
    let (code, body, _) = h
        .post(
            "/api/import/apply",
            json!({ "items": [{ "kind": "tv", "tmdb_id": 60789, "status": "watching",
                                "progress": 0 }], "on_conflict": "skip" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body["added"], json!(1), "{body}");

    let id = h.tid("tv", 60789).await;
    let (listed,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM episode WHERE title_id = ?")
        .bind(id)
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(listed, 3);

    // A tracker's Watching stands, and the show says where to start.
    let (_, home) = h.get("/api/home", Some(&owner)).await;
    assert_eq!(home["hero"]["next"]["episode_number"], json!(1));
    assert_eq!(home["hero"]["next"]["aired"], json!(true));
}

#[tokio::test]
async fn a_planned_import_that_ticks_episodes_is_under_way() {
    let h = Harness::with_tmdb_key("test-key").await;
    let (owner, _) = two_accounts(&h).await;
    a_show_on_tmdb(&h, 60789, 3).await;

    // Netflix sent it as planned, and the review gave it a season.
    let (code, body, _) = h
        .post(
            "/api/import/apply",
            json!({ "items": [{ "kind": "tv", "tmdb_id": 60789, "status": "planned",
                                "season": 1, "progress": 2 }], "on_conflict": "skip" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let (_, library) = h.get("/api/library", Some(&owner)).await;
    assert_eq!(library["items"][0]["entry"]["status"], json!("watching"));
    assert_eq!(library["items"][0]["watched_episodes"], json!(2));
}

#[tokio::test]
async fn a_manga_being_read_is_continued_reading_not_watching() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, episode_count, season_count)
         VALUES (1, 'manga', -30001, 'Monster', 162, NULL),
                (2, 'tv', 84958, 'Loki', 2, 1)",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, progress, added_at, updated_at)
         VALUES (1, 1, 'watching', 27, '2026-01-01', '2026-01-02'),
                (1, 2, 'watching', NULL, '2026-01-01', '2026-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO episode (id, title_id, season_number, episode_number, air_date)
         VALUES (1, 2, 1, 1, '2020-01-01'), (2, 2, 1, 2, '2020-01-08')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at, source)
         VALUES (1, 2, 1, '2020-01-02T20:00:00Z', 'manual')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    let (_, home) = h.get("/api/home", Some(&owner)).await;
    let names = |key: &str| {
        home[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["item"]["name"].clone())
            .collect::<Vec<_>>()
    };
    // The show leads Home, and the manga has a row of its own.
    assert_eq!(home["hero"]["item"]["name"], json!("Loki"), "{home}");
    assert_eq!(names("reading"), [json!("Monster")], "{home}");
    assert!(!names("continue").contains(&json!("Monster")), "{home}");
    assert!(names("waiting").is_empty(), "{home}");
}

#[tokio::test]
async fn nothing_watched_and_no_next_episode_stays_off_continue_watching() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    // As an older import left it: no episodes listed, and only TMDB's count.
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, episode_count, season_count)
         VALUES (1, 'tv', 60789, 'Monsters vs. Aliens', 50, 1),
                (2, 'tv', 70000, 'Caught Up', NULL, 1)",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at)
         VALUES (1, 1, 'watching', '2026-01-01', '2026-01-01'),
                (1, 2, 'watching', '2026-01-01', '2026-01-02')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO episode (id, title_id, season_number, episode_number, air_date)
         VALUES (1, 2, 1, 1, '2020-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at, source)
         VALUES (1, 2, 1, '2020-01-02T20:00:00Z', 'manual')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    let (_, home) = h.get("/api/home", Some(&owner)).await;
    let shown = [&home["hero"]]
        .into_iter()
        .map(|e| e["item"]["name"].clone())
        .chain(
            home["continue"]
                .as_array()
                .unwrap()
                .iter()
                .chain(home["waiting"].as_array().unwrap())
                .map(|e| e["item"]["name"].clone()),
        )
        .collect::<Vec<_>>();
    assert_eq!(shown, [json!("Caught Up")], "{home}");
}

#[tokio::test]
async fn the_repair_moves_only_a_show_that_cannot_have_been_watched() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name) VALUES
            (1, 'tv', 1, 'Never listed'),
            (2, 'tv', 2, 'Listed'),
            (3, 'tv', 3, 'Paused'),
            (4, 'tv', -4, 'From AniList'),
            (5, 'movie', 5, 'A film'),
            (6, 'tv', 6, 'On AniList')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO episode (title_id, season_number, episode_number, air_date)
         VALUES (2, 1, 1, '2020-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, rating, notes, added_at, updated_at)
         VALUES (1, 1, 'watching', 80, 'kept', '2026-01-01', '2026-01-01'),
                (1, 2, 'watching', NULL, NULL, '2026-01-01', '2026-01-01'),
                (1, 3, 'paused', NULL, NULL, '2026-01-01', '2026-01-01'),
                (1, 4, 'watching', NULL, NULL, '2026-01-01', '2026-01-01'),
                (1, 5, 'watching', NULL, NULL, '2026-01-01', '2026-01-01'),
                (1, 6, 'watching', NULL, NULL, '2026-01-01', '2026-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO anilist_entry (user_id, media_id, title_id, state, name, updated_at)
         VALUES (1, 9, 6, 'placed', 'On AniList', '2026-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    sqlx::raw_sql(include_str!(
        "../migrations/202610311000_nothing_watched_is_not_watching.sql"
    ))
    .execute(&h.state.pool)
    .await
    .unwrap();

    let (_, library) = h
        .get("/api/library?sort=name&order=asc", Some(&owner))
        .await;
    let status = |name: &str| {
        library["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["name"] == name)
            .unwrap()["entry"]["status"]
            .clone()
    };
    assert_eq!(status("Never listed"), json!("planned"));
    assert_eq!(
        status("Listed"),
        json!("watching"),
        "somebody could tick it"
    );
    assert_eq!(status("Paused"), json!("paused"));
    assert_eq!(status("From AniList"), json!("watching"));
    assert_eq!(status("A film"), json!("watching"));
    assert_eq!(status("On AniList"), json!("watching"));
    let kept = frog::store::get_entry(&h.state.pool, 1, 1)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (kept.rating, kept.notes.as_deref()),
        (Some(80.0), Some("kept"))
    );
}

/// A rating or a note sent as null is cleared, not left as it was: Clear on a
/// title page and Undo in the rating deck both send null.
#[tokio::test]
async fn a_null_rating_or_note_clears_it() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    let (user,): (i64,) = sqlx::query_as("SELECT id FROM app_user WHERE username = 'mihai'")
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    track(&h, user, 77, Some(80.0)).await;

    let (code, body, _) = h
        .put(
            "/api/t/77/library",
            json!({ "rating": null, "notes": null }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let (rating, notes): (Option<f64>, Option<String>) = sqlx::query_as(
        "SELECT rating, notes FROM library_entry WHERE user_id = ? AND title_id = 77",
    )
    .bind(user)
    .fetch_one(&h.state.pool)
    .await
    .unwrap();
    assert_eq!(rating, None, "the rating is cleared");
    assert_eq!(notes, None, "the note is cleared");

    // Leaving a field out still leaves it as it is.
    track(&h, user, 77, Some(60.0)).await;
    h.put(
        "/api/t/77/library",
        json!({ "favourite": true }),
        Some(&owner),
    )
    .await;
    let (rating,): (Option<f64>,) =
        sqlx::query_as("SELECT rating FROM library_entry WHERE user_id = ? AND title_id = 77")
            .bind(user)
            .fetch_one(&h.state.pool)
            .await
            .unwrap();
    assert_eq!(rating, Some(60.0));
}

/// The Airing page: an episode falls on its moment's day where the viewer is,
/// else on TMDB's day; one entry a show, films beside them, most popular
/// first, filtered and paged.
#[tokio::test]
async fn the_airing_page_places_each_episode_on_the_viewers_day() {
    use chrono::NaiveDate;
    use frog::airing::{day, Filters, Kind};
    let h = Harness::new().await;
    an_owner(&h).await;
    sqlx::query(
        "INSERT INTO title_seed (kind, tmdb_id, name) VALUES ('tv', 81723, 'The Gilded Age')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    let gilded = h.tid("tv", 81723).await;
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at)
         VALUES (1, ?, 'watching', 'x', 'x')",
    )
    .bind(gilded)
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO airing_show (tmdb_id, name, search_name, network, genres, anime, popularity, listed_at)
         VALUES (81723, 'The Gilded Age', 'the gilded age', 'HBO', '|Drama|', 0, 51.3, 'x'),
                (73223, 'Black Clover', 'black clover', 'TV Tokyo', '|Animation|', 1, 45.1, 'x'),
                (100, 'Late Talk', 'late talk', 'NBC', '|Talk|', 0, 500, 'x'),
                (200, 'Quiet Drama', 'quiet drama', NULL, '|Drama|', 0, 3, 'x')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO airing_episode (tmdb_id, season, episode, name, air_date, air_at, air_source) VALUES
            (81723, 4, 3, 'Ain''t That Good News', '2026-11-15', '2026-11-16T02:00:00Z', 'tvmaze'),
            (73223, 2, 7, 'Episode 7', '2026-11-14', '2026-11-14T14:00:00Z', 'anilist'),
            (100, 12, 40, NULL, '2026-11-16', NULL, NULL),
            (100, 12, 41, NULL, '2026-11-16', NULL, NULL),
            (200, 1, 1, 'Pilot', '2026-11-15', NULL, NULL)",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    // A film, with a TMDB id a show has too: TMDB's ids are unique per kind only.
    sqlx::query(
        "INSERT INTO airing_film (tmdb_id, name, search_name, genres, popularity, release_date,
                                  release_type, listed_at)
         VALUES (100, 'A Film', 'a film', '|Drama|', 80, '2026-11-16', 3, 'x')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    let pool = &h.state.pool;
    let brussels: chrono_tz::Tz = "Europe/Brussels".parse().unwrap();
    let d = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
    let all = Filters::default();
    let names =
        |day: &frog::airing::Day| day.items.iter().map(|i| i.name.clone()).collect::<Vec<_>>();
    let on = |zone, date: &'static str, filters: Filters, offset, limit| async move {
        day(pool, 1, zone, d(date), &filters, offset, limit)
            .await
            .unwrap()
    };

    // Sunday 21:00 in New York is Monday in Brussels, under Monday.
    assert_eq!(
        names(&on(brussels, "2026-11-15", all.clone(), 0, 30).await),
        ["Quiet Drama"]
    );
    let monday = on(brussels, "2026-11-16", all.clone(), 0, 30).await;
    assert_eq!(names(&monday), ["Late Talk", "A Film", "The Gilded Age"]);
    assert_eq!(monday.total, 3);
    let talk = &monday.items[0];
    assert_eq!(
        (talk.episode, talk.more, talk.air_at.as_deref()),
        (40, 1, None)
    );
    assert!(!talk.in_list && talk.id.is_none());
    let film = &monday.items[1];
    assert_eq!((film.kind.as_str(), film.release_type), ("movie", Some(3)));
    assert!(!film.in_list && film.id.is_none());
    let ours = &monday.items[2];
    assert!(ours.in_list);
    assert_eq!(ours.id, Some(gilded));
    // In New York it stays on Sunday.
    let new_york: chrono_tz::Tz = "America/New_York".parse().unwrap();
    assert_eq!(
        names(&on(new_york, "2026-11-15", all.clone(), 0, 30).await),
        ["The Gilded Age", "Quiet Drama"]
    );

    // Filters: the library, the kind, a genre, a name.
    let mine = Filters {
        mine: true,
        ..Filters::default()
    };
    assert_eq!(
        names(&on(brussels, "2026-11-16", mine.clone(), 0, 30).await),
        ["The Gilded Age"]
    );
    let kind = |k| Filters {
        kind: Some(k),
        ..Filters::default()
    };
    assert_eq!(
        names(&on(brussels, "2026-11-14", kind(Kind::Anime), 0, 30).await),
        ["Black Clover"]
    );
    assert!(on(brussels, "2026-11-14", kind(Kind::Shows), 0, 30)
        .await
        .items
        .is_empty());
    assert_eq!(
        names(&on(brussels, "2026-11-16", kind(Kind::Shows), 0, 30).await),
        ["Late Talk", "The Gilded Age"]
    );
    assert_eq!(
        names(&on(brussels, "2026-11-16", kind(Kind::Films), 0, 30).await),
        ["A Film"]
    );
    let drama = Filters {
        genre: Some("Drama".into()),
        ..Filters::default()
    };
    assert_eq!(
        names(&on(brussels, "2026-11-16", drama, 0, 30).await),
        ["A Film", "The Gilded Age"]
    );
    let named = Filters {
        search: Some("gilded".into()),
        ..Filters::default()
    };
    assert_eq!(
        names(&on(brussels, "2026-11-16", named, 0, 30).await),
        ["The Gilded Age"]
    );

    // A page at a time, the total counting them all.
    let third = on(brussels, "2026-11-16", all.clone(), 2, 1).await;
    assert_eq!(
        (names(&third), third.total),
        (vec!["The Gilded Age".to_string()], 3)
    );

    // Another account sees no badge, and its "My list" is empty.
    sqlx::query(
        "INSERT INTO app_user (id, username, password_hash, role, created_at)
         VALUES (2, 'other', 'x', 'user', 'x')",
    )
    .execute(pool)
    .await
    .unwrap();
    let theirs = day(pool, 2, brussels, d("2026-11-16"), &all, 0, 30)
        .await
        .unwrap();
    assert!(theirs.items.iter().all(|i| !i.in_list));
    let theirs = day(pool, 2, brussels, d("2026-11-16"), &mine, 0, 30)
        .await
        .unwrap();
    assert_eq!(theirs.total, 0);
}

/// The page's week answers anyone and says when nothing is built yet.
#[tokio::test]
async fn the_airing_week_says_when_it_is_not_ready() {
    let h = Harness::new().await;
    let (status, _) = h.get("/api/airing", None).await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.expect("setup signs in");
    let (status, body) = h.get("/api/airing?tz=Europe/Brussels", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["ready"], json!(false));
    assert_eq!(body["zone"], json!("Europe/Brussels"));
    assert_eq!(body["days"].as_array().map(Vec::len), Some(7));
    let (status, _) = h.get("/api/airing/day?date=nope", Some(&cookie)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// A merge can be undone from the app: both titles hold what they held
/// before, the copy is its own again, and an AniList entry stays apart.
#[tokio::test]
async fn a_merge_is_undone_and_its_anilist_entry_stays_apart() {
    let h = Harness::new().await;
    an_owner(&h).await;
    let pool = &h.state.pool;
    sqlx::query(
        "INSERT INTO title_seed (kind, tmdb_id, name) VALUES
            ('movie', -501, 'The Copy'), ('movie', 77, 'The Film')",
    )
    .execute(pool)
    .await
    .unwrap();
    let copy = h.tid("movie", -501).await;
    let film = h.tid("movie", 77).await;
    for sql in [
        "INSERT INTO library_entry (user_id, title_id, status, rating, notes, added_at, updated_at)
         VALUES (1, ?1, 'completed', 80, 'loved it', '2026-01-01', '2026-01-01'),
                (1, ?2, 'planned', NULL, NULL, '2026-02-01', '2026-02-01')",
        "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at, source)
         VALUES (1, ?1, NULL, '2026-01-02T20:00:00Z', 'manual')",
        "INSERT INTO shelf (id, user_id, name, kind, position, created_at)
         VALUES (1, 1, 'Mine', 'manual', 0, 'x')",
        "INSERT INTO shelf_item (shelf_id, title_id, position) VALUES (1, ?1, 3)",
        "INSERT INTO anilist_entry (user_id, media_id, name, state, title_id, updated_at)
         VALUES (1, 501, 'The Copy', 'placed', ?2, 'x')",
    ] {
        sqlx::query(sql)
            .bind(copy)
            .bind(film)
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }

    assert!(
        frog::store::move_title_data(pool, 1, copy, film, "anilist: placed on TMDB")
            .await
            .unwrap()
    );
    let merges = frog::store::merges(pool, 1).await.unwrap();
    assert_eq!(merges.len(), 1);
    assert_eq!(
        (merges[0].from_name.as_str(), merges[0].to_name.as_str()),
        ("The Copy", "The Film")
    );
    let id = merges[0].id;

    // Somebody else cannot undo it.
    sqlx::query(
        "INSERT INTO app_user (id, username, password_hash, role, created_at)
         VALUES (2, 'other', 'x', 'user', 'x')",
    )
    .execute(pool)
    .await
    .unwrap();
    assert!(matches!(
        frog::anilist::undo_merge(&h.state, 2, id).await,
        Err(frog::error::AppError::NotFound(_))
    ));

    frog::anilist::undo_merge(&h.state, 1, id).await.unwrap();

    let entry = |title: i64| async move {
        sqlx::query_as::<_, (String, Option<f64>, Option<String>)>(
            "SELECT status, rating, notes FROM library_entry WHERE user_id = 1 AND title_id = ?",
        )
        .bind(title)
        .fetch_optional(pool)
        .await
        .unwrap()
    };
    assert_eq!(
        entry(copy).await,
        Some(("completed".into(), Some(80.0), Some("loved it".into())))
    );
    assert_eq!(entry(film).await, Some(("planned".into(), None, None)));
    let (watches,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM watch_event WHERE user_id = 1 AND title_id = ?")
            .bind(copy)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(watches, 1);
    let shelved: Vec<(i64, i64)> =
        sqlx::query_as("SELECT title_id, position FROM shelf_item WHERE shelf_id = 1")
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(shelved, [(copy, 3)]);
    let (merged_into,): (Option<i64>,) =
        sqlx::query_as("SELECT merged_into FROM title WHERE id = ?")
            .bind(copy)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(merged_into, None);
    let (kept, kept_on): (bool, Option<i64>) = sqlx::query_as(
        "SELECT kept_apart, title_id FROM anilist_entry WHERE user_id = 1 AND media_id = 501",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(kept);
    assert_eq!(kept_on, Some(copy));

    // Once is enough.
    assert!(matches!(
        frog::anilist::undo_merge(&h.state, 1, id).await,
        Err(frog::error::AppError::Conflict(_))
    ));
    assert!(frog::store::merges(pool, 1).await.unwrap()[0]
        .undone_at
        .is_some());
}

/// A series copy's watches move onto the same episodes of the TMDB show it
/// is the first season of; one the show does not list stays behind.
#[tokio::test]
async fn a_series_copy_hands_its_watches_to_the_shows_first_season() {
    let h = Harness::new().await;
    an_owner(&h).await;
    let pool = &h.state.pool;
    sqlx::query(
        "INSERT INTO title_seed (kind, tmdb_id, name) VALUES ('tv', -97940, 'Copy'), ('tv', 73223, 'Show')",
    )
    .execute(pool)
    .await
    .unwrap();
    let (copy, show) = (h.tid("tv", -97940).await, h.tid("tv", 73223).await);
    for sql in [
        "INSERT INTO episode (title_id, season_number, episode_number) VALUES
            (?1, 1, 1), (?1, 1, 2), (?1, 1, 3), (?2, 1, 1), (?2, 1, 2)",
        "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at, source)
         SELECT 1, ?1, id, '2026-01-0' || episode_number, 'manual' FROM episode WHERE title_id = ?1",
    ] {
        sqlx::query(sql).bind(copy).bind(show).execute(pool).await.unwrap();
    }
    let moved = frog::store::move_first_season_watches(pool, copy, show)
        .await
        .unwrap();
    assert_eq!(moved, 2);
    let on_show: Vec<(i64,)> = sqlx::query_as(
        "SELECT e.episode_number FROM watch_event w JOIN episode e ON e.id = w.episode_id
          WHERE w.title_id = ? AND e.title_id = w.title_id ORDER BY 1",
    )
    .bind(show)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(on_show, [(1,), (2,)]);
    let (left,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM watch_event WHERE title_id = ?")
        .bind(copy)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(left, 1);
}

/// Under a pick, Stats' days, streaks and people count only the titles kept.
#[tokio::test]
async fn stats_narrow_days_streaks_and_people_to_a_pick() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.expect("setup signs in");
    let pool = &h.state.pool;
    sqlx::query("INSERT INTO title_seed (kind, tmdb_id, name, runtime) VALUES ('movie', 1, 'One', 100), ('movie', 2, 'Two', 90)")
        .execute(pool)
        .await
        .unwrap();
    let (one, two) = (h.tid("movie", 1).await, h.tid("movie", 2).await);
    for sql in [
        "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at)
         VALUES (1, ?1, 'completed', 'x', 'x'), (1, ?2, 'completed', 'x', 'x')",
        "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at, source) VALUES
            (1, ?1, NULL, '2026-03-01T20:00:00Z', 'manual'),
            (1, ?1, NULL, '2026-03-02T20:00:00Z', 'manual'),
            (1, ?2, NULL, '2026-04-10T20:00:00Z', 'manual')",
        "INSERT INTO title_person (title_id, tmdb_id, name, role, ord) VALUES
            (?1, 500, 'Lead One', 'cast', 0), (?2, 600, 'Lead Two', 'cast', 0)",
    ] {
        sqlx::query(sql)
            .bind(one)
            .bind(two)
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }

    let (status, all) = h.get("/api/stats", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{all}");
    assert_eq!(all["totals"]["days"], json!(3));

    let (status, picked) = h
        .get(&format!("/api/stats/narrow?ids={one}"), Some(&cookie))
        .await;
    assert_eq!(status, StatusCode::OK, "{picked}");
    assert_eq!(picked["days"], json!(2));
    assert_eq!(picked["streaks"]["longest"]["days"], json!(2));
    let actors: Vec<&str> = picked["people"]["actors"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a["name"].as_str())
        .collect();
    assert_eq!(actors, ["Lead One"]);

    // A month picked as well: only what was watched in it.
    let (_, april) = h
        .get(
            &format!("/api/stats/narrow?ids={one},{two}&unit=2026-04"),
            Some(&cookie),
        )
        .await;
    assert_eq!(april["days"], json!(1));

    for bad in ["ids=1;DROP", "ids=1&unit=2026-4x", "ids=1&unit=x"] {
        let (status, _) = h
            .get(&format!("/api/stats/narrow?{bad}"), Some(&cookie))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }
}

// ---------------------------------------------------------------------------
// Recommendations and the Notifications page.
// ---------------------------------------------------------------------------

async fn account_id(h: &Harness, name: &str) -> i64 {
    let (id,): (i64,) = sqlx::query_as("SELECT id FROM app_user WHERE username = ?")
        .bind(name)
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    id
}

#[tokio::test]
async fn a_recommendation_reaches_only_who_it_was_for_and_answers_once() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    let zjef = account_id(&h, "zjef").await;
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name) VALUES (1, 'tv', 11, 'Severance')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    // A private profile cannot be chosen, nor sent anything.
    let (code, _, _) = h
        .put(
            "/api/account/profile",
            json!({ "public": false }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    let (_, people) = h
        .get("/api/people/choosable?title_id=1", Some(&owner))
        .await;
    assert_eq!(people["people"], json!([]), "{people}");
    let (code, _, _) = h
        .post("/api/t/1/recommend", json!({ "to": [zjef] }), Some(&owner))
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);

    h.send(
        "PUT",
        "/api/account/profile",
        json!({ "public": true }),
        &guest,
    )
    .await;
    let (_, people) = h
        .get("/api/people/choosable?title_id=1", Some(&owner))
        .await;
    assert_eq!(people["people"][0]["username"], json!("zjef"));
    assert_eq!(people["people"][0]["sent"], json!(false));

    let (code, sent, _) = h
        .post(
            "/api/t/1/recommend",
            json!({ "to": [zjef], "note": "  The second season!  " }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{sent}");
    assert_eq!(sent["told"], json!(1));
    // Again: the same one, told afresh, never two.
    h.post("/api/t/1/recommend", json!({ "to": [zjef] }), Some(&owner))
        .await;

    let (_, feed) = h.get("/api/notifications", Some(&guest)).await;
    let for_you = feed["for_you"].as_array().unwrap();
    assert_eq!(for_you.len(), 1, "{feed}");
    assert_eq!(for_you[0]["title"]["name"], json!("Severance"));
    assert_eq!(for_you[0]["from"]["username"], json!("mihai"));
    assert_eq!(
        for_you[0]["note"],
        json!(null),
        "the newest note is what it says"
    );
    let items = feed["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{feed}");
    assert_eq!(items[0]["kind"], json!("recommendation"));
    assert_eq!(feed["unread"], json!(1));
    let (_, people) = h
        .get("/api/people/choosable?title_id=1", Some(&owner))
        .await;
    assert_eq!(people["people"][0]["sent"], json!(true));

    // The sender's own page holds none of it, and cannot answer it.
    let (_, mine) = h.get("/api/notifications", Some(&owner)).await;
    assert_eq!(mine["items"], json!([]), "{mine}");
    assert_eq!(mine["for_you"], json!([]));
    let id = for_you[0]["id"].as_i64().unwrap();
    let (code, _, _) = h
        .post(
            &format!("/api/recommendations/{id}/answer"),
            json!({ "answer": "dismissed" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::NOT_FOUND);

    // Read, dismissed, undone, added: the sender hears of the add, once.
    let (_, read, _) = h
        .post("/api/notifications/read", json!({}), Some(&guest))
        .await;
    assert_eq!(read["unread"], json!(0));
    for answer in [
        json!("dismissed"),
        json!(null),
        json!("added"),
        json!("added"),
    ] {
        let (code, _, _) = h
            .post(
                &format!("/api/recommendations/{id}/answer"),
                json!({ "answer": answer }),
                Some(&guest),
            )
            .await;
        assert_eq!(code, StatusCode::OK);
        if answer == json!("dismissed") {
            let (_, feed) = h.get("/api/notifications", Some(&guest)).await;
            assert_eq!(feed["for_you"], json!([]), "a dismissed one is gone");
        }
    }
    let (_, mine) = h.get("/api/notifications", Some(&owner)).await;
    let kinds: Vec<&str> = mine["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["kind"].as_str())
        .collect();
    assert_eq!(kinds, ["added"], "{mine}");
    assert_eq!(mine["items"][0]["actor"]["username"], json!("zjef"));

    // Someone who wants no recommendations is not offered, nor sent any.
    let (_, wants) = h.get("/api/notifications/settings", Some(&guest)).await;
    let mut off = wants.clone();
    off["recommendations"] = json!(false);
    h.send("PUT", "/api/notifications/settings", off, &guest)
        .await;
    let (_, people) = h.get("/api/people/choosable", Some(&owner)).await;
    assert_eq!(people["people"], json!([]));
    let (code, _, _) = h
        .post("/api/t/1/recommend", json!({ "to": [zjef] }), Some(&owner))
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);

    // A note past the limit is refused.
    h.send("PUT", "/api/notifications/settings", wants, &guest)
        .await;
    let (code, _, _) = h
        .post(
            "/api/t/1/recommend",
            json!({ "to": [zjef], "note": "x".repeat(frog::recommend::NOTE_MAX + 1) }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_film_out_today_reaches_the_page_once_without_push() {
    let h = Harness::new().await;
    let (_, guest) = two_accounts(&h).await;
    let zjef = account_id(&h, "zjef").await;
    let now = chrono::Utc::now();
    let today = now.format("%Y-%m-%d").to_string();
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, release_date) VALUES (1, 'movie', 11, 'Out Today', ?)",
    )
    .bind(&today)
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, notify, added_at, updated_at)
         VALUES (?, 1, 'planned', 1, 'x', 'x')",
    )
    .bind(zjef)
    .execute(&h.state.pool)
    .await
    .unwrap();

    for _ in 0..2 {
        frog::announce::run(&h.state, now).await.unwrap();
    }
    let (_, feed) = h.get("/api/notifications", Some(&guest)).await;
    let items = feed["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{feed}");
    assert_eq!(items[0]["kind"], json!("film"));
    assert_eq!(items[0]["title"]["name"], json!("Out Today"));
    let (_, unread) = h.get("/api/notifications/unread", Some(&guest)).await;
    assert_eq!(unread["unread"], json!(1));
}

#[tokio::test]
async fn releases_switched_off_are_neither_on_the_page_nor_announced_later() {
    let h = Harness::new().await;
    let (_, guest) = two_accounts(&h).await;
    let zjef = account_id(&h, "zjef").await;
    let now = chrono::Utc::now();
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, release_date) VALUES (1, 'movie', 11, 'Quiet', ?)",
    )
    .bind(now.format("%Y-%m-%d").to_string())
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, notify, added_at, updated_at)
         VALUES (?, 1, 'planned', 1, 'x', 'x')",
    )
    .bind(zjef)
    .execute(&h.state.pool)
    .await
    .unwrap();
    let (_, mut wants) = h.get("/api/notifications/settings", Some(&guest)).await;
    wants["releases"] = json!(false);
    h.send("PUT", "/api/notifications/settings", wants.clone(), &guest)
        .await;
    frog::announce::run(&h.state, now).await.unwrap();
    // Switched back on, the day's film was already passed over: no burst.
    wants["releases"] = json!(true);
    h.send("PUT", "/api/notifications/settings", wants, &guest)
        .await;
    frog::announce::run(&h.state, now).await.unwrap();
    let (_, feed) = h.get("/api/notifications", Some(&guest)).await;
    assert_eq!(feed["items"], json!([]), "{feed}");
}

// ---------------------------------------------------------------------------
// Who a watch was with.
// ---------------------------------------------------------------------------

async fn together_lines(h: &Harness, cookie: &str) -> Vec<Value> {
    let (_, feed) = h.get("/api/notifications", Some(cookie)).await;
    feed["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["kind"] == json!("together"))
        .cloned()
        .collect()
}

async fn named_on(h: &Harness, owner: i64, title: i64) -> i64 {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM watch_with x JOIN watch_event w ON w.id = x.watch_event_id
          WHERE x.user_id = ? AND w.title_id = ?",
    )
    .bind(owner)
    .bind(title)
    .fetch_one(&h.state.pool)
    .await
    .unwrap();
    n
}

#[tokio::test]
async fn watching_with_someone_tells_them_and_never_writes_for_them() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    let mihai = account_id(&h, "mihai").await;
    let zjef = account_id(&h, "zjef").await;
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, release_date) VALUES
            (1, 'movie', 11, 'Together Film', '2001-01-01'),
            (2, 'tv', 12, 'Together Show', '2020-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    for n in 1..=4 {
        sqlx::query(
            "INSERT INTO episode (title_id, season_number, episode_number, name, air_date)
             VALUES (2, 1, ?, 'Aired', '2020-01-01')",
        )
        .bind(n)
        .execute(&h.state.pool)
        .await
        .unwrap();
    }

    // A private profile cannot be named.
    let (code, _, _) = h
        .put(
            "/api/account/profile",
            json!({ "public": false }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    let (code, _, _) = h
        .post(
            "/api/library/bulk",
            json!({ "action": "add", "status": "completed", "title_ids": [1],
                    "when": "today", "with": [zjef] }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    assert!(frog::store::get_entry(&h.state.pool, mihai, 1)
        .await
        .unwrap()
        .is_none());

    h.send(
        "PUT",
        "/api/account/profile",
        json!({ "public": true }),
        &guest,
    )
    .await;
    bulk(
        &h,
        json!({ "action": "add", "status": "completed", "title_ids": [1],
                "when": "date", "date": "2021-05-01", "with": [zjef] }),
        &owner,
    )
    .await;
    assert_eq!(named_on(&h, mihai, 1).await, 1);
    let lines = together_lines(&h, &guest).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(
        lines[0]["payload"]["text"],
        json!("mihai watched Together Film with you")
    );
    // Nothing of theirs changed.
    assert!(frog::store::get_entry(&h.state.pool, zjef, 1)
        .await
        .unwrap()
        .is_none());

    // One episode before the show is watched together, three after: only
    // those three name them, on one line.
    let tick = |n: i64| format!("/api/t/2/episodes/1/{n}/watch");
    h.post(&tick(1), json!({}), Some(&owner)).await;
    let (code, set) = h
        .send(
            "PUT",
            "/api/t/2/together",
            json!({ "with": [zjef] }),
            &owner,
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{set}");
    assert_eq!(set["with"][0]["username"], json!("zjef"));
    for n in 2..=4 {
        h.post(&tick(n), json!({}), Some(&owner)).await;
    }
    assert_eq!(named_on(&h, mihai, 2).await, 3);
    let lines = together_lines(&h, &guest).await;
    assert_eq!(lines.len(), 2, "{lines:?}");
    let show = lines
        .iter()
        .find(|l| l["title"]["name"] == json!("Together Show"))
        .unwrap();
    assert_eq!(
        show["payload"]["text"],
        json!("mihai watched 3 episodes of Together Show with you")
    );

    // Added to their own diary, once, however often they ask.
    let id = show["id"].as_i64().unwrap();
    let path = format!("/api/notifications/{id}/together");
    let (_, first, _) = h
        .post(
            &path,
            json!({ "action": "add", "status": "watching" }),
            Some(&guest),
        )
        .await;
    assert_eq!(first["copied"], json!(3), "{first}");
    let (_, again, _) = h
        .post(&path, json!({ "action": "add" }), Some(&guest))
        .await;
    assert_eq!(again["copied"], json!(0));
    let (mine,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM watch_event WHERE user_id = ? AND title_id = 2")
            .bind(zjef)
            .fetch_one(&h.state.pool)
            .await
            .unwrap();
    assert_eq!(mine, 3);
    // A copy is judged for badges on when the owner recorded the watch, not
    // on when it was copied: added three days late, it still counts.
    let copies: Vec<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT c.watched_at, o.logged_at, c.logged_at, c.logged_how
           FROM watch_event c
           JOIN watch_event o ON o.user_id = ? AND o.title_id = c.title_id
                             AND o.episode_id IS c.episode_id AND o.watched_at = c.watched_at
          WHERE c.user_id = ? AND c.title_id = 2",
    )
    .bind(mihai)
    .bind(zjef)
    .fetch_all(&h.state.pool)
    .await
    .unwrap();
    assert_eq!(copies.len(), 3);
    let parse = |at: &str| frog::awards::eligible::parse(at).unwrap();
    for (watched, original, logged, how) in copies {
        assert_eq!(logged.as_deref(), Some(original.as_str()));
        assert_eq!(how.as_deref(), Some(frog::awards::eligible::TOGETHER));
        let copy = |logged_at: chrono::DateTime<chrono::Utc>| frog::awards::eligible::Logged {
            id: 0,
            title_id: 2,
            watched_at: parse(&watched),
            logged_at: Some(logged_at),
            how: how.clone(),
            undated: false,
            minutes: 24.0,
        };
        let late = parse(&original) + chrono::Duration::days(3);
        assert!(frog::awards::eligible::recorded_as_it_happened(
            &copy(parse(&original)),
            late
        ));
        // Stamped with the moment it was copied, it would not have.
        assert!(!frog::awards::eligible::recorded_as_it_happened(
            &copy(late),
            late
        ));
    }
    // The owner cannot answer for them.
    let (code, _, _) = h
        .post(&path, json!({ "action": "not_me" }), Some(&owner))
        .await;
    assert_eq!(code, StatusCode::NOT_FOUND);

    // Undo of a removal keeps who the film was with.
    let removed = bulk(&h, json!({ "action": "remove", "title_ids": [1] }), &owner).await;
    assert_eq!(named_on(&h, mihai, 1).await, 0);
    bulk(
        &h,
        json!({ "action": "restore", "entries": removed["before"] }),
        &owner,
    )
    .await;
    assert_eq!(named_on(&h, mihai, 1).await, 1, "undo brings the name back");

    // The export names them by username.
    let (_, export) = h.get("/api/export/library.json", Some(&owner)).await;
    let film = export["titles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == json!("Together Film"))
        .unwrap();
    assert_eq!(film["watched_with"][0]["with"], json!("zjef"), "{film}");

    // And a backup read back in names them again, without telling them.
    sqlx::query(
        "DELETE FROM watch_with WHERE user_id = ?
            AND watch_event_id IN (SELECT id FROM watch_event WHERE title_id = 1)",
    )
    .bind(mihai)
    .execute(&h.state.pool)
    .await
    .unwrap();
    let told = together_lines(&h, &guest).await.len();
    let (code, applied, _) = h
        .post(
            "/api/import/apply",
            json!({ "on_conflict": "overwrite", "items": [{
                "kind": "movie", "tmdb_id": 11, "status": "completed",
                "watched_at": film["watches"][0]["watched_at"],
                "watched_with": film["watched_with"],
            }]}),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{applied}");
    assert_eq!(named_on(&h, mihai, 1).await, 1, "{applied}");
    assert_eq!(together_lines(&h, &guest).await.len(), told);

    // Not me: their name comes off the film, and the line goes.
    let film_line = together_lines(&h, &guest)
        .await
        .into_iter()
        .find(|l| l["title"]["name"] == json!("Together Film"))
        .unwrap();
    let path = format!("/api/notifications/{}/together", film_line["id"]);
    h.post(&path, json!({ "action": "not_me" }), Some(&guest))
        .await;
    assert_eq!(named_on(&h, mihai, 1).await, 0);
    assert_eq!(named_on(&h, mihai, 2).await, 3, "only that line's watches");

    // Their card says who it was with, to whoever may see both.
    h.send(
        "PUT",
        "/api/account/profile",
        json!({ "public": true }),
        &owner,
    )
    .await;
    let (_, feed) = h.get("/api/home/activity", Some(&guest)).await;
    let card = feed["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["title"]["name"] == json!("Together Show") && c["who"]["username"] == "mihai")
        .unwrap_or_else(|| panic!("{feed}"));
    assert_eq!(card["with"][0]["username"], json!("zjef"), "{card}");
    assert!(card.get("who_id").is_none(), "an id is never sent");

    // The pair's list, from either side, and the figure in Stats.
    assert_eq!(
        frog::together::between(&h.state.pool, zjef, mihai)
            .await
            .unwrap(),
        vec![(2, 1)]
    );
    let (_, stats) = h.get("/api/stats", Some(&owner)).await;
    assert_eq!(stats["most_with"]["username"], json!("zjef"), "{stats}");
    assert_eq!(stats["most_with"]["watches"], json!(3));

    // Someone who would rather not be named cannot be.
    let (_, mut wants) = h.get("/api/notifications/settings", Some(&guest)).await;
    wants["together"] = json!(false);
    h.send("PUT", "/api/notifications/settings", wants, &guest)
        .await;
    let (code, _) = h
        .send(
            "PUT",
            "/api/t/2/together",
            json!({ "with": [zjef] }),
            &owner,
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);

    // An account that goes takes every mention of it.
    frog::admin::delete_account(&h.state.pool, zjef)
        .await
        .unwrap();
    assert_eq!(named_on(&h, mihai, 2).await, 0);
    let (left,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM watching_with WHERE user_id = ?")
        .bind(mihai)
        .fetch_one(&h.state.pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn a_notification_removed_stays_gone_and_undo_brings_it_back() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    let zjef = account_id(&h, "zjef").await;
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name) VALUES
            (1, 'tv', 11, 'Severance'), (2, 'movie', 12, 'Arrival')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    h.send(
        "PUT",
        "/api/account/profile",
        json!({ "public": true }),
        &guest,
    )
    .await;
    for t in [1, 2] {
        let (code, body, _) = h
            .post(
                &format!("/api/t/{t}/recommend"),
                json!({ "to": [zjef] }),
                Some(&owner),
            )
            .await;
        assert_eq!(code, StatusCode::OK, "{body}");
    }
    let (_, feed) = h.get("/api/notifications", Some(&guest)).await;
    let ids: Vec<i64> = feed["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids.len(), 2, "{feed}");
    assert_eq!(feed["unread"], json!(2));

    // Only its owner can remove it.
    let (code, theirs, _) = h
        .delete(&format!("/api/notifications/{}", ids[0]), Some(&owner))
        .await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(theirs["ids"], json!([]));

    let (code, gone, _) = h
        .delete(&format!("/api/notifications/{}", ids[0]), Some(&guest))
        .await;
    assert_eq!(code, StatusCode::OK, "{gone}");
    assert_eq!(gone["ids"], json!([ids[0]]));
    assert_eq!(gone["unread"], json!(1));
    let (_, feed) = h.get("/api/notifications", Some(&guest)).await;
    assert_eq!(feed["items"].as_array().unwrap().len(), 1);
    // The recommendation itself is still there to answer.
    assert_eq!(feed["for_you"].as_array().unwrap().len(), 2, "{feed}");
    let rec = feed["for_you"][0]["id"].as_i64().unwrap();
    let (code, _, _) = h
        .post(
            &format!("/api/recommendations/{rec}/answer"),
            json!({ "answer": "dismissed" }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::OK);

    // The same event is never written to the page again.
    let (key,): (String,) =
        sqlx::query_as("SELECT ref_key FROM notification WHERE id = ? AND user_id = ?")
            .bind(ids[0])
            .bind(zjef)
            .fetch_one(&h.state.pool)
            .await
            .unwrap();
    let again = frog::inbox::record(
        &h.state.pool,
        zjef,
        &frog::inbox::Event {
            kind: frog::inbox::RECOMMENDATION,
            title_id: Some(1),
            actor_id: None,
            payload: json!({}),
            ref_key: Some(key),
        },
    )
    .await
    .unwrap();
    assert!(!again);

    // Clear all, then Undo, puts both back.
    let (_, cleared, _) = h.delete("/api/notifications", Some(&guest)).await;
    assert_eq!(cleared["ids"], json!([ids[1]]), "only what was still there");
    let (_, feed) = h.get("/api/notifications", Some(&guest)).await;
    assert_eq!(feed["items"], json!([]));
    assert_eq!(feed["unread"], json!(0));
    let (code, back, _) = h
        .post(
            "/api/notifications/restore",
            json!({ "ids": [ids[0], ids[1]] }),
            Some(&guest),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{back}");
    assert_eq!(back["unread"], json!(2));
    let (_, feed) = h.get("/api/notifications", Some(&guest)).await;
    assert_eq!(feed["items"].as_array().unwrap().len(), 2);
    // Nobody else's are touched by an Undo either.
    let (_, mine) = h.get("/api/notifications", Some(&owner)).await;
    assert_eq!(mine["items"], json!([]));
}

#[tokio::test]
async fn watched_together_is_one_line_per_show_until_it_is_answered() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    let mihai = account_id(&h, "mihai").await;
    let zjef = account_id(&h, "zjef").await;
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, release_date)
         VALUES (2, 'tv', 12, 'Breaking Bad', '2008-01-20')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    for (season, n) in [(1, 1), (1, 2), (2, 1), (2, 2), (2, 3)] {
        sqlx::query(
            "INSERT INTO episode (title_id, season_number, episode_number, name, air_date)
             VALUES (2, ?, ?, 'Aired', '2008-01-20')",
        )
        .bind(season)
        .bind(n)
        .execute(&h.state.pool)
        .await
        .unwrap();
    }
    h.send(
        "PUT",
        "/api/account/profile",
        json!({ "public": true }),
        &guest,
    )
    .await;
    h.send(
        "PUT",
        "/api/t/2/together",
        json!({ "with": [zjef] }),
        &owner,
    )
    .await;
    let tick = |season: i64, n: i64, day: &str| {
        let path = format!("/api/t/2/episodes/{season}/{n}/watch");
        let body = json!({ "watched_at": format!("{day}T20:00:00Z") });
        (path, body)
    };

    // Three evenings, one line: first one episode, then the season it
    // completes, then more than a season.
    let (p, b) = tick(2, 1, "2026-11-10");
    h.post(&p, b, Some(&owner)).await;
    let lines = together_lines(&h, &guest).await;
    assert_eq!(lines.len(), 1);
    assert_eq!(
        lines[0]["payload"]["text"],
        json!("mihai watched Breaking Bad with you")
    );
    for (n, day) in [(2, "2026-11-11"), (3, "2026-11-12")] {
        let (p, b) = tick(2, n, day);
        h.post(&p, b, Some(&owner)).await;
    }
    let lines = together_lines(&h, &guest).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(
        lines[0]["payload"]["text"],
        json!("mihai watched season 2 of Breaking Bad with you")
    );
    let (p, b) = tick(1, 1, "2026-11-13");
    h.post(&p, b, Some(&owner)).await;
    let lines = together_lines(&h, &guest).await;
    assert_eq!(lines.len(), 1);
    assert_eq!(
        lines[0]["payload"]["text"],
        json!("mihai watched 4 episodes of Breaking Bad with you")
    );

    // Add to my diary: every watch, each on its own day.
    let first = lines[0]["id"].as_i64().unwrap();
    let path = format!("/api/notifications/{first}/together");
    let (_, added, _) = h
        .post(
            &path,
            json!({ "action": "add", "status": "watching" }),
            Some(&guest),
        )
        .await;
    assert_eq!(added["copied"], json!(4), "{added}");
    let days: Vec<(String,)> = sqlx::query_as(
        "SELECT substr(watched_at, 1, 10) FROM watch_event
          WHERE user_id = ? AND title_id = 2 ORDER BY watched_at",
    )
    .bind(zjef)
    .fetch_all(&h.state.pool)
    .await
    .unwrap();
    let days: Vec<&str> = days.iter().map(|d| d.0.as_str()).collect();
    assert_eq!(
        days,
        ["2026-11-10", "2026-11-11", "2026-11-12", "2026-11-13"]
    );

    // Answered, it stays as it is; the next watch starts a new line.
    let (p, b) = tick(1, 2, "2026-11-14");
    h.post(&p, b, Some(&owner)).await;
    let lines = together_lines(&h, &guest).await;
    assert_eq!(lines.len(), 2, "{lines:?}");
    let old = lines.iter().find(|l| l["id"] == json!(first)).unwrap();
    assert_eq!(
        old["payload"]["text"],
        json!("mihai watched 4 episodes of Breaking Bad with you")
    );
    let new = lines.iter().find(|l| l["id"] != json!(first)).unwrap();
    assert_eq!(
        new["payload"]["text"],
        json!("mihai watched Breaking Bad with you")
    );

    // Not me on the new line takes the name off its watches only.
    let path = format!("/api/notifications/{}/together", new["id"]);
    h.post(&path, json!({ "action": "not_me" }), Some(&guest))
        .await;
    assert_eq!(named_on(&h, mihai, 2).await, 4);
}

#[tokio::test]
async fn a_card_names_who_it_was_watched_with_for_its_owner_only() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    let zjef = account_id(&h, "zjef").await;
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, release_date) VALUES
            (1, 'movie', 11, 'Together Film', '2001-01-01'),
            (2, 'tv', 12, 'Together Show', '2020-01-01'),
            (3, 'movie', 13, 'Alone Film', '2002-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    for cookie in [&owner, &guest] {
        h.send(
            "PUT",
            "/api/account/profile",
            json!({ "public": true }),
            cookie,
        )
        .await;
    }
    bulk(
        &h,
        json!({ "action": "add", "status": "completed", "title_ids": [1],
                "when": "date", "date": "2021-05-01", "with": [zjef] }),
        &owner,
    )
    .await;
    bulk(
        &h,
        json!({ "action": "add", "status": "completed", "title_ids": [3],
                "when": "date", "date": "2021-05-02" }),
        &owner,
    )
    .await;
    bulk(
        &h,
        json!({ "action": "add", "status": "watching", "title_ids": [2] }),
        &owner,
    )
    .await;
    // A show being watched with someone names them before an episode is.
    h.send(
        "PUT",
        "/api/t/2/together",
        json!({ "with": [zjef] }),
        &owner,
    )
    .await;

    let (code, mine) = h.get("/api/library", Some(&owner)).await;
    assert_eq!(code, StatusCode::OK);
    let card = |id: i64| {
        mine["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == json!(id))
            .cloned()
            .unwrap()
    };
    assert_eq!(card(1)["watched_with"][0]["username"], json!("zjef"));
    assert_eq!(card(2)["watched_with"][0]["username"], json!("zjef"));
    assert!(card(3).get("watched_with").is_none(), "{}", card(3));

    // Someone else's view of that library never says who.
    let (code, theirs) = h.get("/api/profiles/mihai/library", Some(&guest)).await;
    assert_eq!(code, StatusCode::OK);
    let items = theirs["items"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    assert!(items.iter().all(|i| i.get("watched_with").is_none()));
}

/// Search lists what is worth listing: a short made for an EP and a talk
/// show go, a real film stays. An administrator's word beats the rules, and
/// a title in someone's library is always theirs to see.
#[tokio::test]
async fn search_leaves_out_what_is_not_worth_listing() {
    let h = Harness::new().await;
    let (_, _, cookie) = h
        .post(
            "/api/auth/setup",
            json!({ "username": "mihai", "password": "a-long-enough-pass" }),
            None,
        )
        .await;
    let cookie = cookie.unwrap();
    searched(
        &h,
        "shapes",
        json!([
            { "media_type": "movie", "id": 11, "title": "In Shapes", "poster_path": "/s.jpg",
              "overview": "A musical short for an EP.", "genre_ids": [10402],
              "vote_count": 1, "popularity": 0.6 },
            { "media_type": "tv", "id": 12, "name": "Shapes Tonight", "poster_path": "/t.jpg",
              "overview": "Guests talk shapes.", "genre_ids": [10767], "first_air_date": "2015-01-01",
              "vote_count": 300, "popularity": 9.0 },
            { "media_type": "movie", "id": 13, "title": "Shapes of Water", "poster_path": "/w.jpg",
              "overview": "A love story.", "genre_ids": [18], "release_date": "2017-12-01",
              "vote_count": 9000, "popularity": 40.0 }
        ]),
    )
    .await;
    let names = |body: &Value| -> Vec<String> {
        body["results"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|r| r["name"].as_str().map(str::to_string))
            .collect()
    };

    let (status, body) = h.get("/api/search?q=shapes", Some(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(names(&body), ["Shapes of Water"]);

    // Kept by Frog and judged hidden: out of search, unless it is in the library.
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name) VALUES (5, 'movie', 11, 'In Shapes')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE title SET quality_tier = 'hidden', quality_reason = 'short film' WHERE id = 5",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    let (_, body) = h.get("/api/search?q=shapes", Some(&cookie)).await;
    assert!(!names(&body).contains(&"In Shapes".to_string()), "{body}");
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at)
         VALUES (1, 5, 'completed', 'x', 'x')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    let (_, body) = h.get("/api/search?q=shapes", Some(&cookie)).await;
    assert!(names(&body).contains(&"In Shapes".to_string()), "{body}");
}

/// Following is one way and only ever your own: who you follow is whose
/// watching you see, and recommending needs both ways.
#[tokio::test]
async fn following_is_one_way_and_recommending_needs_both() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    let (_, _, newcomer) = sign_up(&h, "newcomer", "a-long-enough-pass").await;
    let newcomer = newcomer.unwrap();

    let (code, _, _) = h
        .put("/api/profiles/newcomer/follow", json!({}), Some(&newcomer))
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "not yourself");
    let (code, _, _) = h
        .put(
            "/api/profiles/nobody-here/follow",
            json!({}),
            Some(&newcomer),
        )
        .await;
    assert_eq!(code, StatusCode::NOT_FOUND);

    let (code, _, _) = h
        .put("/api/profiles/mihai/follow", json!({}), Some(&newcomer))
        .await;
    assert_eq!(code, StatusCode::OK);
    let (_, profile) = h.get("/api/profiles/mihai", Some(&newcomer)).await;
    assert_eq!(profile["following"], json!(true), "{profile}");
    assert_eq!(profile["follows_you"], json!(false), "{profile}");
    let (_, theirs) = h.get("/api/profiles/newcomer", Some(&owner)).await;
    assert_eq!(theirs["follows_you"], json!(true), "{theirs}");

    // One way is not enough to send a recommendation.
    let (_, people) = h
        .get("/api/people/choosable?kind=recommend", Some(&owner))
        .await;
    assert!(!people.to_string().contains("newcomer"), "{people}");
    h.put("/api/profiles/newcomer/follow", json!({}), Some(&owner))
        .await;
    let (_, people) = h
        .get("/api/people/choosable?kind=recommend", Some(&owner))
        .await;
    assert!(people.to_string().contains("newcomer"), "{people}");

    // Twice is still once, and unfollowing is undone the same way.
    let (code, _, _) = h
        .put("/api/profiles/mihai/follow", json!({}), Some(&newcomer))
        .await;
    assert_eq!(code, StatusCode::OK);
    let (code, _, _) = h
        .delete("/api/profiles/mihai/follow", Some(&newcomer))
        .await;
    assert_eq!(code, StatusCode::OK);
    let (_, profile) = h.get("/api/profiles/mihai", Some(&newcomer)).await;
    assert_eq!(profile["following"], json!(false), "{profile}");
    let (code, _, _) = h.delete("/api/profiles/mihai/follow", None).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
}

/// Someone signed out reads what exists, at a pace a person browses.
#[tokio::test]
async fn a_visitor_is_held_to_a_browsing_pace_and_an_account_is_not() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    let mut refused = None;
    for n in 0..200 {
        let (status, _) = h.get("/api/airing", None).await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            refused = Some(n);
            break;
        }
    }
    assert_eq!(refused, Some(120), "the 121st request in a minute waits");
    let (status, _) = h.get("/api/airing", Some(&owner)).await;
    assert_eq!(status, StatusCode::OK, "a session is never counted");
    // Pictures are counted apart, so the page's posters still load.
    let (status, _) = h.get("/img/w342/abc.jpg", None).await;
    assert_ne!(status, StatusCode::TOO_MANY_REQUESTS);
    // One picture asked for under a new name each time is refused, not kept.
    let (status, _) = h.get("/img/w342/abc.jpg%3F1", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// Each page is served with its own head, which is what a link preview and
/// a search engine read; without a public address nothing asks to be listed.
#[tokio::test]
async fn each_page_is_served_with_a_head_of_its_own() {
    let h = Harness::new().await;
    let built = h._dir.path().join("static");
    std::fs::create_dir_all(&built).unwrap();
    std::fs::write(
        built.join("index.html"),
        "<!doctype html><head><!-- brand: x -->\n<title>old</title>\n<!-- /brand --></head>\
         <body><div id=\"splash\" aria-hidden=\"true\"><img alt=\"\" /></div></body>",
    )
    .unwrap();
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, release_date, overview) VALUES
            (1, 'movie', 11, 'Pond & Lily', '2001-01-01', 'A frog finds a lily pad.')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    let router = h.router();
    let page = |path: &'static str| {
        let router = router.clone();
        async move {
            let req = Request::builder().uri(path).body(Body::empty()).unwrap();
            let res = router.oneshot(req).await.unwrap();
            let robots = res
                .headers()
                .get("x-robots-tag")
                .map(|v| v.to_str().unwrap().to_string());
            let body = res.into_body().collect().await.unwrap().to_bytes();
            (String::from_utf8(body.to_vec()).unwrap(), robots)
        }
    };

    let (html, robots) = page("/t/1").await;
    assert!(html.contains("<title>Pond &amp; Lily (2001)"), "{html}");
    assert!(html.contains("A frog finds a lily pad."), "{html}");
    assert!(html.contains("application/ld+json"), "{html}");
    assert!(!html.contains("<title>old</title>"), "{html}");
    assert!(robots.unwrap().contains("noindex"), "no public address set");

    // A title's page asks for the title while its scripts load.
    assert!(html.contains("href=\"/api/t/1\" as=\"fetch\""), "{html}");

    // A title with no synopsis still says something, and never "()".
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name) VALUES (2, 'tv', 12, 'Lily Pads')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();
    let (html, _) = page("/t/2").await;
    assert!(html.contains("<title>Lily Pads · "), "{html}");
    assert!(!html.contains("()"), "{html}");
    assert!(
        html.contains("content=\"Track Lily Pads on "),
        "a title with no synopsis is described: {html}"
    );

    // A title's page carries its content and links before any script.
    let (html, _) = page("/t/1").await;
    assert!(html.contains("<main id=\"prerender\">"), "{html}");
    assert!(html.contains("<h1>Pond &amp; Lily</h1>"), "{html}");
    assert!(html.contains("<p>A frog finds a lily pad.</p>"), "{html}");
    let prerender = html.find("id=\"prerender\"").unwrap();
    assert!(
        prerender < html.find("</body>").unwrap(),
        "the copy is in the body: {html}"
    );
    let (html, _) = page("/library").await;
    assert!(
        !html.contains("id=\"prerender\""),
        "a private page has none"
    );
    let (html, _) = page("/calendar").await;
    assert!(html.contains("<h1>Airing this week</h1>"), "{html}");

    // Search is crawled for its links and never listed.
    let (html, _) = page("/search").await;
    assert!(html.contains("content=\"noindex, follow\""), "{html}");
    let (html, _) = page("/calendar").await;
    assert!(html.contains("<title>Calendar · "), "{html}");
    assert!(html.contains("air, day by day"), "{html}");

    let (html, _) = page("/library").await;
    assert!(
        html.contains("noindex"),
        "a personal page is never listed: {html}"
    );
    assert!(!html.contains("href=\"/api/t/"), "{html}");

    // The front page asks for what a visitor sees, Home for an account's.
    let (html, _) = page("/").await;
    assert!(html.contains("href=\"/api/front\" as=\"fetch\""), "{html}");
    // A visitor's front page brings its heading; nobody else's page does.
    assert!(html.contains("<h1 class=\"front-title\">"), "{html}");
    let req = Request::builder()
        .uri("/")
        .header("cookie", "frog_session=anything")
        .body(Body::empty())
        .unwrap();
    let res = router.clone().oneshot(req).await.unwrap();
    assert_eq!(res.headers().get("vary").unwrap(), "Cookie");
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("href=\"/api/home\" as=\"fetch\""), "{html}");
    assert!(!html.contains("front-title"), "{html}");

    // The page is asked for on every visit: a browser that still has it
    // gets no body, and another page's is not taken for it.
    let ask = |path: &'static str, has: Option<String>| {
        let router = router.clone();
        async move {
            let mut req = Request::builder().uri(path);
            if let Some(tag) = has {
                req = req.header("if-none-match", tag);
            }
            let res = router
                .oneshot(req.body(Body::empty()).unwrap())
                .await
                .unwrap();
            let status = res.status();
            let tag = res
                .headers()
                .get("etag")
                .map(|v| v.to_str().unwrap().to_string());
            let body = res.into_body().collect().await.unwrap().to_bytes();
            (status, tag, body.len())
        }
    };
    let (status, tag, size) = ask("/t/1", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(size > 0);
    let tag = tag.expect("the page says which it is");
    let (status, again, size) = ask("/t/1", Some(tag.clone())).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert_eq!(size, 0);
    assert_eq!(again.as_deref(), Some(tag.as_str()));
    let (status, other, size) = ask("/library", Some(tag.clone())).await;
    assert_eq!(status, StatusCode::OK, "another page is another page");
    assert!(size > 0);
    assert_ne!(other, Some(tag));

    let (status, _) = h.get("/sitemap.xml", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "no address, no sitemap");
    let req = Request::builder()
        .uri("/robots.txt")
        .body(Body::empty())
        .unwrap();
    let res = h.router().oneshot(req).await.unwrap();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(&body[..], b"User-agent: *\nDisallow: /\n");
}

/// A page that draws a few titles reads the facts of those alone, and they
/// are the same facts the whole library's reading gives.
#[tokio::test]
async fn the_facts_of_a_few_titles_are_the_whole_librarys() {
    let h = Harness::new().await;
    two_accounts(&h).await;
    let pool = &h.state.pool;
    for sql in [
        "INSERT INTO title_seed (id, kind, tmdb_id, name, release_date) VALUES
            (1, 'tv', 11, 'The Long Pond', '2001-01-01'),
            (2, 'movie', 12, 'Lily', '2003-01-01'),
            (3, 'manga', 13, 'Reeds', '2005-01-01'),
            (4, 'tv', 14, 'Only on a Shelf', '2006-01-01')",
        "INSERT INTO episode (id, title_id, season_number, episode_number, air_date) VALUES
            (1, 1, 0, 1, '2001-01-01'), (2, 1, 1, 1, '2001-01-01'),
            (3, 1, 1, 2, date('now', '-2 day')), (4, 1, 1, 3, date('now', '+9 day')),
            (5, 4, 1, 1, NULL), (6, 4, 1, 2, '2006-01-08')",
        "INSERT INTO library_entry (user_id, title_id, status, progress, added_at, updated_at)
            SELECT 1, id, CASE id WHEN 2 THEN 'completed' ELSE 'watching' END,
                   CASE id WHEN 3 THEN 12 END, '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'
              FROM title WHERE id < 4",
        "INSERT INTO watch_event (user_id, title_id, episode_id, watched_at, is_rewatch, undated)
            VALUES (1, 1, 2, '2026-02-01T20:00:00Z', 0, 0),
                   (1, 2, NULL, '2026-02-02T20:00:00Z', 0, 0),
                   (1, 2, NULL, '2026-02-03T20:00:00Z', 1, 0)",
        "INSERT INTO shelf (id, user_id, name, kind, created_at)
            VALUES (1, 1, 'Reeds', 'manual', '2026-01-01T00:00:00Z')",
        "INSERT INTO shelf_item (shelf_id, title_id, position)
            VALUES (1, 4, 0)",
    ] {
        sqlx::query(sql)
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    let whole = frog::store::ItemFacts::load(pool, 1).await.unwrap();
    let few = frog::store::ItemFacts::load_for(pool, 1, [1, 4, 3, 2])
        .await
        .unwrap();
    for id in 1..=4 {
        let title = frog::catalog::get_title(pool, id).await.unwrap();
        let json =
            |f: &frog::store::ItemFacts| serde_json::to_value(f.item(title.clone())).unwrap();
        assert_eq!(json(&few), json(&whole), "title {id}");
    }
    let show = frog::catalog::get_title(pool, 1).await.unwrap();
    let show = serde_json::to_value(few.item(show)).unwrap();
    assert_eq!(show["watched_episodes"], 1);
    assert_eq!(
        show["total_episodes"], 2,
        "the one still to come is not out"
    );
    assert_eq!(show["new_episodes"], 1);
    assert_eq!(show["next_episode"]["episode"], 2);
}

/// Reading a season again writes only the episodes that changed, and leaves
/// the day AniList or TVmaze gave one alone.
#[tokio::test]
async fn an_unchanged_season_is_not_written_again() {
    use frog::tmdb::models::EpisodeInfo;
    let h = Harness::new().await;
    let pool = &h.state.pool;
    for sql in [
        "INSERT INTO title_seed (id, kind, tmdb_id, name) VALUES (1, 'tv', 11, 'Pond')",
        "CREATE TABLE written (id INTEGER)",
        "CREATE TRIGGER wrote AFTER UPDATE ON episode BEGIN INSERT INTO written VALUES (new.id); END",
    ] {
        sqlx::query(sql).execute(pool).await.unwrap();
    }
    let mut season: Vec<EpisodeInfo> = (1..=3)
        .map(|n| EpisodeInfo {
            season_number: 1,
            episode_number: n,
            name: Some(format!("Part {n}")),
            air_date: Some(format!("2026-01-0{n}")),
            tmdb_vote: Some(7.5),
            ..Default::default()
        })
        .collect();
    let written = || async {
        let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM written")
            .fetch_one(pool)
            .await
            .unwrap();
        n
    };
    let save = |season: Vec<EpisodeInfo>| async move {
        frog::catalog::upsert_episodes(pool, 1, &season)
            .await
            .unwrap();
    };
    save(season.clone()).await;
    save(season.clone()).await;
    assert_eq!(written().await, 0);
    season[1].name = Some("The Middle".into());
    save(season.clone()).await;
    assert_eq!(written().await, 1);
    // TVmaze dates the third a day later; TMDB's day is not news.
    sqlx::query(
        "UPDATE episode SET air_date = '2026-01-04', air_source = 'tvmaze' WHERE episode_number = 3",
    )
    .execute(pool)
    .await
    .unwrap();
    save(season).await;
    assert_eq!(written().await, 2, "only the update just above");
    let (day,): (String,) = sqlx::query_as("SELECT air_date FROM episode WHERE episode_number = 3")
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(day, "2026-01-04");
}

/// A person's and a studio's page say who they are and link what Frog lists
/// of theirs; one with nothing listed is followed and never indexed. The
/// sitemap says when a title's words changed, never when it was last read.
#[tokio::test]
async fn people_and_studios_are_pages_a_search_engine_can_read() {
    let h = Harness::new().await;
    let pool = &h.state.pool;
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, release_date) VALUES
            (1, 'movie', 11, 'Pond & Lily', '2001-01-01'),
            (2, 'movie', 12, 'A Hidden Short', '2003-01-01')",
    )
    .execute(pool)
    .await
    .unwrap();
    for sql in [
        "UPDATE title SET quality_tier = CASE id WHEN 1 THEN 'listable' ELSE 'hidden' END,
                refreshed_at = '2026-12-20T00:00:00Z'",
        "INSERT INTO title_person (title_id, role, ord, tmdb_id, name, profile_path) VALUES
            (1, 'cast', 0, 700, 'Ada Frog', '/ada.jpg'),
            (1, 'director', 0, 700, 'Ada Frog', '/ada.jpg'),
            (1, 'studio', 0, 700, 'Lily Films', '/lily.png'),
            (2, 'cast', 0, 701, 'Nobody Much', NULL)",
    ] {
        sqlx::query(sql).execute(pool).await.unwrap();
    }
    let app = Some("https://frog.test");
    let head = |path: &'static str| frog::seo::head_for(pool, path, app);

    let ada = head("/person/700").await.unwrap();
    assert!(ada.title.starts_with("Ada Frog · "), "{ada:?}");
    assert!(ada.index && ada.found);
    let data = ada.data.unwrap();
    assert_eq!(data["@type"], "Person");
    assert_eq!(data["image"], "https://frog.test/img/w500/ada.jpg");
    assert_eq!(ada.image.unwrap(), "https://frog.test/img/w500/ada.jpg");
    // The same number is another company's: the two are never mixed up.
    let studio = head("/studio/700").await.unwrap();
    assert!(studio.title.starts_with("Lily Films · "), "{studio:?}");
    assert_eq!(studio.data.unwrap()["@type"], "Organization");
    for thin in ["/person/701", "/person/999", "/studio/701"] {
        let head = head(thin).await.unwrap();
        assert!(!head.index && head.follow && head.found, "{thin}: {head:?}");
    }
    assert!(!head("/title/movie/99").await.unwrap().index);

    let body = |path: &'static str| frog::prerender::body_for(&h.state, path, false);
    let html = body("/person/700").await.unwrap().unwrap();
    assert!(html.contains("<h1>Ada Frog</h1>"), "{html}");
    assert!(html.contains("<h2>Directed</h2>") && html.contains("<h2>Appears in</h2>"));
    assert!(html.contains("<a href=\"/t/1\">"), "{html}");
    assert_eq!(body("/person/701").await.unwrap(), None);

    let listed = frog::seo::listed(pool, "https://frog.test").await.unwrap();
    let title = listed.iter().find(|(l, _)| l.ends_with("/t/1")).unwrap();
    assert_eq!(title.1, None, "read again is not changed");
    sqlx::query("UPDATE title SET page_changed_at = '2026-12-01T08:00:00Z' WHERE id = 1")
        .execute(pool)
        .await
        .unwrap();
    let listed = frog::seo::listed(pool, "https://frog.test").await.unwrap();
    let day = |end: &str| listed.iter().find(|(l, _)| l.ends_with(end)).cloned();
    assert_eq!(day("/t/1").unwrap().1.as_deref(), Some("2026-12-01"));
    assert!(day("/person/700").is_some() && day("/studio/700").is_some());
    assert!(day("/person/701").is_none() && day("/t/2").is_none());
}

/// A provider's address leads to Frog's own page when the title is kept. A
/// crawler asking for one that is not gets nothing fetched for it.
#[tokio::test]
async fn a_providers_address_leads_to_the_title_itself() {
    let h = Harness::new().await;
    let built = h._dir.path().join("static");
    std::fs::create_dir_all(&built).unwrap();
    std::fs::write(built.join("index.html"), "<head></head><body></body>").unwrap();
    sqlx::query("INSERT INTO title_seed (id, kind, tmdb_id, name) VALUES (1, 'movie', 11, 'Pond')")
        .execute(&h.state.pool)
        .await
        .unwrap();
    let router = h.router();
    let ask = |path: &'static str, agent: &'static str| {
        let router = router.clone();
        async move {
            let req = Request::builder()
                .uri(path)
                .header("user-agent", agent)
                .body(Body::empty())
                .unwrap();
            let res = router.oneshot(req).await.unwrap();
            let to = res
                .headers()
                .get("location")
                .map(|v| v.to_str().unwrap().to_string());
            (res.status(), to)
        }
    };
    let (status, to) = ask("/title/movie/11?from=x", "Mozilla/5.0").await;
    assert_eq!(status, StatusCode::MOVED_PERMANENTLY);
    assert_eq!(to.as_deref(), Some("/t/1?from=x"));
    // A show of the same number is another title, and is not kept.
    assert_eq!(ask("/title/tv/11", "Mozilla/5.0").await.0, StatusCode::OK);
    let bot = "Mozilla/5.0 (compatible; Googlebot/2.1)";
    assert_eq!(
        ask("/api/titles/tv/11", bot).await.0,
        StatusCode::NOT_FOUND,
        "nothing is added for a crawler"
    );
}

/// A title kept private leaves Activity, the profile and the taste match for
/// everyone else, and stays whole for its owner. The kinds an account keeps
/// out of activity leave it for others only.
#[tokio::test]
async fn a_private_title_and_unshared_kinds_stay_with_their_owner() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    let zjef = someone_to_see(&h, &member).await;
    track(&h, zjef, 9302, Some(60.0)).await;
    watch(&h, zjef, 9302, false).await;

    let names = |items: &[Value]| -> Vec<String> {
        items
            .iter()
            .map(|i| i["title"]["name"].as_str().unwrap().to_string())
            .collect()
    };
    let mut seen = names(&activity(&h, &owner).await);
    seen.sort();
    assert_eq!(seen, ["Film 9301", "Film 9302"]);

    let (code, body, _) = h
        .put(
            "/api/t/9302/library",
            json!({ "private": true }),
            Some(&member),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(names(&activity(&h, &owner).await), ["Film 9301"]);
    let (_, library) = h.get("/api/profiles/zjef/library", Some(&owner)).await;
    assert!(!library.to_string().contains("Film 9302"), "{library}");
    let (_, ratings) = h.get("/api/profiles/zjef/ratings", Some(&owner)).await;
    assert!(!ratings.to_string().contains("Film 9302"), "{ratings}");
    // Its owner still has it all.
    let (_, mine) = h.get("/api/activity", Some(&member)).await;
    assert!(mine.to_string().contains("Film 9302"), "{mine}");
    let (_, own) = h.get("/api/profiles/zjef/library", Some(&member)).await;
    assert!(own.to_string().contains("Film 9302"), "{own}");

    // Films kept out of activity: the other film goes too, for others only.
    let (code, _, _) = h
        .put(
            "/api/account/privacy/shares",
            json!({ "films": false, "shows": true, "reading": true }),
            Some(&member),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    assert!(activity(&h, &owner).await.is_empty());
    let (_, privacy) = h.get("/api/account/privacy", Some(&member)).await;
    assert_eq!(privacy["shares"]["films"], json!(false), "{privacy}");
    let (_, mine) = h.get("/api/activity", Some(&member)).await;
    assert!(mine.to_string().contains("Film 9301"), "{mine}");
}

/// Blocking hides each account from the other and ends both follows; muting
/// only quiets Activity; a report reaches every administrator.
#[tokio::test]
async fn block_mute_and_report() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    someone_to_see(&h, &member).await;
    h.put("/api/profiles/zjef/follow", json!({}), Some(&owner))
        .await;
    assert_eq!(activity(&h, &owner).await.len(), 1);

    // Muted: gone from Activity, still a profile to open.
    let (code, _, _) = h
        .put("/api/profiles/zjef/mute", json!({}), Some(&owner))
        .await;
    assert_eq!(code, StatusCode::OK);
    assert!(activity(&h, &owner).await.is_empty());
    let (code, profile) = h.get("/api/profiles/zjef", Some(&owner)).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(profile["muted"], json!(true), "{profile}");
    h.delete("/api/profiles/zjef/mute", Some(&owner)).await;
    assert_eq!(activity(&h, &owner).await.len(), 1);

    // Blocked: neither sees the other, and the follow is gone.
    let (code, _, _) = h
        .put("/api/profiles/zjef/block", json!({}), Some(&owner))
        .await;
    assert_eq!(code, StatusCode::OK);
    let (code, _) = h.get("/api/profiles/zjef", Some(&owner)).await;
    assert_eq!(code, StatusCode::NOT_FOUND);
    let (code, _) = h.get("/api/profiles/mihai", Some(&member)).await;
    assert_eq!(code, StatusCode::NOT_FOUND);
    assert!(activity(&h, &owner).await.is_empty());
    let (_, people) = h.get("/api/profiles", Some(&member)).await;
    assert!(!people.to_string().contains("\"mihai\""), "{people}");
    let (_, privacy) = h.get("/api/account/privacy", Some(&owner)).await;
    assert_eq!(
        privacy["blocked"][0]["username"],
        json!("zjef"),
        "{privacy}"
    );
    h.delete("/api/profiles/zjef/block", Some(&owner)).await;
    let (code, profile) = h.get("/api/profiles/zjef", Some(&owner)).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(profile["following"], json!(false), "{profile}");

    // A report: a reason is needed, and the owner hears of it.
    let (code, _, _) = h
        .post(
            "/api/profiles/mihai/report",
            json!({ "reason": "because" }),
            Some(&member),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    let (code, _, _) = h
        .post(
            "/api/profiles/mihai/report",
            json!({ "reason": "spam", "note": "links everywhere" }),
            Some(&member),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    let (_, feed) = h.get("/api/notifications", Some(&owner)).await;
    assert!(feed.to_string().contains("\"report\""), "{feed}");
    let (code, reports) = h.get("/api/admin/reports", Some(&owner)).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(reports["reports"][0]["about"], json!("mihai"), "{reports}");
    let (code, _) = h.get("/api/admin/reports", Some(&member)).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let id = reports["reports"][0]["id"].as_i64().unwrap();
    let (code, _, _) = h
        .put(
            &format!("/api/admin/reports/{id}"),
            json!({ "handled": true }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
}

/// A moderator looks after reports and members, and nothing else.
#[tokio::test]
async fn a_moderator_handles_reports_and_members_only() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    let (_, _, moderator) = sign_up(&h, "mod", "a-third-long-pass").await;
    let moderator = moderator.unwrap();
    let (_, _, other) = sign_up(&h, "other", "a-fourth-long-pass").await;
    let other = other.unwrap();
    let mod_id = user_id(&h, "mod").await;
    let zjef = user_id(&h, "zjef").await;
    let mihai = user_id(&h, "mihai").await;

    let (code, _) = h.get("/api/admin/reports", Some(&moderator)).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (code, body, _) = h
        .put(
            &format!("/api/admin/users/{mod_id}"),
            json!({ "role": "moderator" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body["role"], json!("moderator"));
    let (_, status) = h.get("/api/auth/status", Some(&moderator)).await;
    assert_eq!(status["role"], json!("moderator"), "{status}");
    assert_eq!(status["is_moderator"], json!(true));
    assert_eq!(status["is_admin"], json!(false));

    // Still a member: the names kept for the site stay out of reach.
    let (code, body, _) = h
        .put(
            "/api/account/username",
            json!({ "username": "support", "password": "a-third-long-pass" }),
            Some(&moderator),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "{body}");

    // They are told of a report, and see whom it is about.
    h.post(
        "/api/profiles/zjef/report",
        json!({ "reason": "abuse", "note": "rude" }),
        Some(&other),
    )
    .await;
    let (_, feed) = h.get("/api/notifications", Some(&moderator)).await;
    assert!(feed.to_string().contains("\"report\""), "{feed}");
    let (code, reports) = h.get("/api/admin/reports", Some(&moderator)).await;
    assert_eq!(code, StatusCode::OK);
    let report = &reports["reports"][0];
    assert_eq!(report["about_id"], json!(zjef), "{report}");
    assert_eq!(report["about_role"], json!("user"));
    assert_eq!(report["warnings"], json!(0));

    // Members by name, and never an email address, shown or searched.
    let (code, users) = h.get("/api/admin/users", Some(&moderator)).await;
    assert_eq!(code, StatusCode::OK);
    assert!(!users.to_string().contains('@'), "{users}");
    let (_, users) = h
        .get("/api/admin/users?q=example.com", Some(&moderator))
        .await;
    assert_eq!(users["users"], json!([]));

    // Warn, clear, switch off and on again.
    let (code, body, _) = h
        .post(
            &format!("/api/admin/users/{zjef}/warn"),
            json!({ "message": "Please keep it kind." }),
            Some(&moderator),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let (_, feed) = h.get("/api/notifications", Some(&member)).await;
    assert!(feed.to_string().contains("Please keep it kind."), "{feed}");
    assert!(!feed.to_string().contains("\"mod\""), "{feed}");
    let (_, reports) = h.get("/api/admin/reports", Some(&moderator)).await;
    assert_eq!(reports["reports"][0]["warnings"], json!(1));
    let (code, _, _) = h
        .post(
            &format!("/api/admin/users/{zjef}/clear-profile"),
            json!({}),
            Some(&moderator),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
    for disabled in [true, false] {
        let (code, body, _) = h
            .put(
                &format!("/api/admin/users/{zjef}"),
                json!({ "disabled": disabled }),
                Some(&moderator),
            )
            .await;
        assert_eq!(code, StatusCode::OK, "{body}");
    }

    // Nothing above them, and no roles.
    for (id, change) in [
        (mihai, json!({ "disabled": true })),
        (zjef, json!({ "role": "moderator" })),
    ] {
        let (code, _, _) = h
            .put(&format!("/api/admin/users/{id}"), change, Some(&moderator))
            .await;
        assert_eq!(code, StatusCode::FORBIDDEN);
    }
    for path in [
        "/api/admin/log",
        "/api/admin/instance",
        "/api/admin/server",
        "/api/admin/badges",
        "/api/admin/events",
        "/api/admin/sign-up-blocks",
    ] {
        let (code, _) = h.get(path, Some(&moderator)).await;
        assert_eq!(code, StatusCode::FORBIDDEN, "{path}");
    }
    let (code, _, _) = h
        .delete(&format!("/api/admin/users/{zjef}"), Some(&moderator))
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (code, _, _) = h
        .put(
            &format!("/api/admin/users/{zjef}/email"),
            json!({ "email": "new@example.com" }),
            Some(&moderator),
        )
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN);

    // One moderator does not act on another; an administrator does.
    promote(&h, &owner, "other").await;
    let (code, _, _) = h
        .put(
            &format!("/api/admin/users/{mod_id}"),
            json!({ "disabled": true }),
            Some(&other),
        )
        .await;
    assert_eq!(code, StatusCode::OK);
}

/// Whatever is done from Administration is written down, by whom and to
/// whom, and a name goes with its account.
#[tokio::test]
async fn the_log_says_who_did_what() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;
    promote(&h, &owner, "zjef").await;
    let zjef = user_id(&h, "zjef").await;
    // Nothing changed, nothing written.
    promote(&h, &owner, "zjef").await;
    sign_up(&h, "gone", "a-third-long-pass").await;
    let gone = user_id(&h, "gone").await;
    h.put(
        &format!("/api/admin/users/{gone}/email"),
        json!({ "email": "secret@example.com" }),
        Some(&owner),
    )
    .await;
    h.delete(&format!("/api/admin/users/{gone}"), Some(&owner))
        .await;

    let (code, log) = h.get("/api/admin/log", Some(&owner)).await;
    assert_eq!(code, StatusCode::OK);
    let lines = log["lines"].as_array().unwrap();
    let said: Vec<_> = lines
        .iter()
        .map(|l| (l["action"].as_str().unwrap(), &l["about"], &l["detail"]))
        .collect();
    assert_eq!(
        said,
        [
            ("deleted", &Value::Null, &json!("gone")),
            ("email_set", &Value::Null, &Value::Null),
            ("role", &json!("zjef"), &json!("admin")),
        ],
        "{log}"
    );
    assert_eq!(lines[0]["by"], json!("mihai"));
    assert!(!log.to_string().contains('@'), "{log}");
    assert_eq!(log["more"], json!(false));

    // Thirty a page, and the next one from the last line read.
    for n in 0..31 {
        let on = n % 2 == 0;
        h.put(
            &format!("/api/admin/users/{zjef}"),
            json!({ "disabled": on }),
            Some(&owner),
        )
        .await;
    }
    let (_, first) = h.get("/api/admin/log", Some(&owner)).await;
    assert_eq!(first["lines"].as_array().unwrap().len(), 30);
    assert_eq!(first["more"], json!(true));
    let last = first["lines"][29]["id"].as_i64().unwrap();
    let (_, second) = h
        .get(&format!("/api/admin/log?before={last}"), Some(&owner))
        .await;
    assert_eq!(second["lines"].as_array().unwrap().len(), 4, "{second}");
}

/// One announcement at a time, for visitors too, gone when its time is up.
#[tokio::test]
async fn an_announcement_reaches_everyone_until_it_ends() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    let say = |text: &str, ends_at: Value| json!({ "text": text, "ends_at": ends_at });
    let (code, _, _) = h
        .put(
            "/api/admin/announcement",
            say("Hi", Value::Null),
            Some(&member),
        )
        .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (code, body, _) = h
        .put(
            "/api/admin/announcement",
            say("Down for an hour tonight", Value::Null),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let first = body["announcement"]["id"].as_i64().unwrap();
    for who in [None, Some(member.as_str())] {
        let (_, status) = h.get("/api/auth/status", who).await;
        assert_eq!(
            status["announcement"]["text"],
            json!("Down for an hour tonight"),
            "{status}"
        );
    }
    let (_, unread) = h.get("/api/notifications/unread", Some(&member)).await;
    assert_eq!(unread["announcement"]["id"], json!(first));

    let later = (chrono::Utc::now() + chrono::Duration::hours(1)).to_rfc3339();
    let (_, body, _) = h
        .put(
            "/api/admin/announcement",
            say("Back at ten", json!(later)),
            Some(&owner),
        )
        .await;
    assert!(body["announcement"]["id"].as_i64().unwrap() > first);
    sqlx::query("UPDATE site_notice SET ends_at = '2020-01-01T00:00:00Z'")
        .execute(&h.state.pool)
        .await
        .unwrap();
    let (_, status) = h.get("/api/auth/status", None).await;
    assert_eq!(status["announcement"], Value::Null);

    h.put(
        "/api/admin/announcement",
        say("Again", Value::Null),
        Some(&owner),
    )
    .await;
    h.delete("/api/admin/announcement", Some(&owner)).await;
    let (_, status) = h.get("/api/auth/status", None).await;
    assert_eq!(status["announcement"], Value::Null);
}

/// A blocked domain takes everything under it, for a new account and for a
/// member's new address, and lifting the block lets it in again.
#[tokio::test]
async fn sign_ups_can_be_refused_by_domain() {
    let h = Harness::new().await;
    let (owner, member) = two_accounts(&h).await;
    let join = |name: &str, email: &str| json!({ "username": name, "email": email, "password": "a-long-enough-pass" });
    let (code, body, _) = h
        .post(
            "/api/admin/sign-up-blocks",
            json!({ "value": "@Spam.Example" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(body["block"]["value"], json!("spam.example"));
    let id = body["block"]["id"].as_i64().unwrap();
    for email in ["a@spam.example", "a@mail.spam.example"] {
        let (code, body, _) = h.post("/api/auth/signup", join("bot", email), None).await;
        assert_eq!(code, StatusCode::BAD_REQUEST, "{email} {body}");
    }
    let (code, _, _) = h
        .post("/api/auth/signup", join("fine", "a@notspam.example"), None)
        .await;
    assert_eq!(code, StatusCode::OK);
    let (code, _, _) = h
        .put(
            "/api/account/email",
            json!({ "email": "z@spam.example", "password": "another-long-pass" }),
            Some(&member),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST);

    h.delete(&format!("/api/admin/sign-up-blocks/{id}"), Some(&owner))
        .await;
    let (code, body, _) = h
        .post("/api/auth/signup", join("bot", "a@spam.example"), None)
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");

    // An address is compared by its network, and only then.
    frog::sign_up_blocks::add(&h.state.pool, "203.0.113.9")
        .await
        .unwrap();
    let check = |client: &'static str| frog::sign_up_blocks::check_address(&h.state.pool, client);
    assert!(check("203.0.113.9").await.is_err());
    assert!(check("::ffff:203.0.113.9").await.is_err());
    assert!(check("203.0.113.10").await.is_ok());
    assert!(check("unknown").await.is_ok());
}

/// Whatever is wrong with a request, the API answers the guide's
/// `{ "error": … }`, never axum's plain text naming Rust types.
#[tokio::test]
async fn every_api_error_is_json_in_plain_words() {
    let h = Harness::new().await;
    let (owner, _) = two_accounts(&h).await;

    let (code, body, _) = h
        .post(
            "/api/library/bulk",
            json!({ "action": "nonsense" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "{body}");
    let words = body["error"].as_str().unwrap();
    assert!(words.starts_with("The body does not fit"), "{words}");

    let (code, body) = h.get("/api/t/abc", Some(&owner)).await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "{body}");
    assert!(!body["error"].as_str().unwrap().contains("i64"));

    let long = "a".repeat(201);
    let (code, body) = h.get(&format!("/api/search?q={long}"), Some(&owner)).await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"], json!("Search for at most 200 characters."));
}

/// Waits for the emails sent to `to`, which go out behind the request.
async fn letters_to(outbox: &frog::mail::Outbox, to: &str, count: usize) -> Vec<frog::mail::Sent> {
    for _ in 0..100 {
        let sent: Vec<_> = outbox
            .lock()
            .unwrap()
            .iter()
            .filter(|m| m.to == to)
            .cloned()
            .collect();
        if sent.len() >= count {
            return sent;
        }
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    panic!("{count} emails never reached {to}");
}

#[tokio::test]
async fn a_notification_email_carries_the_cover_and_the_person_inside_it() {
    let mut h = Harness::new().await;
    let (owner, _guest) = two_accounts(&h).await;
    let zjef = account_id(&h, "zjef").await;
    let (code, body, frank) = sign_up(&h, "frank", "a-third-long-pass").await;
    assert_eq!(code, StatusCode::OK, "{body:?}");
    let frank = frank.expect("signing up signs you in");
    let (mail, outbox) = frog::mail::Mail::outbox();
    h.state.mail = Some(std::sync::Arc::new(mail));
    let h = &h;
    let pool = &h.state.pool;

    // The owner made at setup has no address; give it one so it may write.
    sqlx::query(
        "UPDATE app_user SET email = 'mihai@example.com', email_verified_at = '2026-01-01T00:00:00Z'
          WHERE username = 'mihai'",
    )
    .execute(pool)
    .await
    .unwrap();
    // Zjef asks for everything by email.
    sqlx::query(
        "INSERT INTO app_setting (user_id, key, value, updated_at)
         VALUES (?, 'notify_email', ?, '2026-01-01T00:00:00Z')",
    )
    .bind(zjef)
    .bind(json!(frog::inbox::Wants::default()).to_string())
    .execute(pool)
    .await
    .unwrap();
    // Frank has a picture; Severance has a cover the server already keeps.
    sqlx::query(
        "INSERT INTO user_image (user_id, kind, mime, bytes, updated_at)
         SELECT id, 'avatar', 'image/png', x'89504e47', '2026-01-01T00:00:00Z'
           FROM app_user WHERE username = 'frank'",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, overview, poster_path)
         VALUES (1, 'tv', 11, 'Severance', 'Mark leads a team of office workers whose memories have been surgically divided between their work and personal lives. When a mysterious colleague appears outside of work, it begins a journey to discover the truth about their jobs.', '/severance.jpg')",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO image_cache (path, content_type, bytes, fetched_at, served_at, size)
         VALUES ('w342/severance.jpg', 'image/jpeg', x'ffd8ffe0', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', 4)",
    )
    .execute(pool)
    .await
    .unwrap();

    // A follower: their picture, round, above the words.
    let (code, _, _) = h
        .put("/api/profiles/zjef/follow", json!({}), Some(&frank))
        .await;
    assert_eq!(code, StatusCode::OK);
    let sent = letters_to(&outbox, "zjef@example.com", 1).await;
    let followed = &sent[0];
    assert_eq!(followed.subject, "frank followed you");
    assert!(
        followed.inline.contains(&"face".to_string()),
        "{:?}",
        followed.inline
    );
    assert!(followed.html.contains("cid:face"));
    assert!(
        !followed.html.contains("cid:cover"),
        "a follow is about no title"
    );

    // A recommendation: who sent what in the subject, the cover beside the
    // words, and a little of what the title is about.
    let (code, body, _) = h
        .post(
            "/api/t/1/recommend",
            json!({ "to": [zjef], "note": "You will love it" }),
            Some(&owner),
        )
        .await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let sent = letters_to(&outbox, "zjef@example.com", 2).await;
    let recommended = &sent[1];
    assert_eq!(recommended.subject, "mihai recommends Severance");
    assert!(recommended.inline.contains(&"cover".to_string()));
    assert!(recommended.html.contains("cid:cover"));
    assert!(recommended.body.contains("You will love it"));
    assert!(recommended
        .body
        .contains("Mark leads a team of office workers"));
    assert!(
        recommended.body.contains('…'),
        "a long overview is cut short"
    );
}

#[tokio::test]
async fn an_undo_names_only_people_the_account_may_name() {
    let h = Harness::new().await;
    let (_, guest) = two_accounts(&h).await;
    let (code, body, _) = sign_up(&h, "piet", "one-more-long-pass").await;
    assert_eq!(code, StatusCode::OK, "{body:?}");
    let mihai = account_id(&h, "mihai").await;
    let zjef = account_id(&h, "zjef").await;
    let piet = account_id(&h, "piet").await;
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, release_date) VALUES
            (1, 'movie', 11, 'Undone Film', '2001-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    // An undo written by hand, naming a friend and someone who follows
    // nobody. By its number any account at all could be named this way, and
    // the library then answered with that account's name, private or not.
    let forged = json!({ "action": "restore", "entries": [{
        "title_id": 1, "status": "completed", "rating": null, "favourite": false, "notes": null,
        "started_at": null, "finished_at": null, "rewatch_count": 0,
        "added_at": "2000-01-01", "updated_at": "2000-01-01", "notify": true, "progress": null,
        "watches": [{ "season": null, "episode": null, "watched_at": "2021-05-01T12:00:00Z",
                      "is_rewatch": false, "source": "manual", "undated": false,
                      "with": [mihai, piet] }]
    }] });
    bulk(&h, forged, &guest).await;
    let named: Vec<(i64,)> =
        sqlx::query_as("SELECT with_user_id FROM watch_with WHERE user_id = ?")
            .bind(zjef)
            .fetch_all(&h.state.pool)
            .await
            .unwrap();
    assert_eq!(
        named,
        vec![(mihai,)],
        "the friend stays, the stranger does not"
    );
}

#[tokio::test]
async fn a_books_length_takes_a_moderator_once_someone_else_is_reading_it() {
    let h = Harness::new().await;
    let (owner, guest) = two_accounts(&h).await;
    let mihai = account_id(&h, "mihai").await;
    sqlx::query(
        "INSERT INTO title_seed (id, kind, tmdb_id, name, release_date) VALUES
            (1, 'book', 11, 'Shared Book', '2001-01-01')",
    )
    .execute(&h.state.pool)
    .await
    .unwrap();

    // Nobody is in it yet: any reader may count its chapters.
    let (code, body, _) = h
        .put("/api/t/1/chapters", json!({ "chapters": 40 }), Some(&guest))
        .await;
    assert_eq!(code, StatusCode::OK, "{body:?}");

    bulk(
        &h,
        json!({ "action": "add", "status": "watching", "title_ids": [1] }),
        &owner,
    )
    .await;
    sqlx::query("UPDATE library_entry SET progress = 12 WHERE user_id = ? AND title_id = 1")
        .bind(mihai)
        .execute(&h.state.pool)
        .await
        .unwrap();

    // One chapter and then none sent every reader back to the start.
    for (path, body) in [
        ("/api/t/1/chapters", json!({ "chapters": 1 })),
        ("/api/t/1/chapters", json!({ "chapters": null })),
        ("/api/t/1/pages", json!({ "pages": 9 })),
    ] {
        let (code, _, _) = h.put(path, body, Some(&guest)).await;
        assert_eq!(code, StatusCode::FORBIDDEN, "{path}");
    }
    let (progress,): (Option<i64>,) =
        sqlx::query_as("SELECT progress FROM library_entry WHERE user_id = ? AND title_id = 1")
            .bind(mihai)
            .fetch_one(&h.state.pool)
            .await
            .unwrap();
    assert_eq!(progress, Some(12), "the reader's place stands");

    // Whoever reads it alone, or a moderator and up, still may.
    let (code, body, _) = h
        .put("/api/t/1/chapters", json!({ "chapters": 45 }), Some(&owner))
        .await;
    assert_eq!(code, StatusCode::OK, "{body:?}");
}

#[tokio::test]
async fn a_signed_in_account_gets_only_a_few_guesses_at_its_password() {
    let h = Harness::new().await;
    let (_, guest) = two_accounts(&h).await;
    let wrong = json!({ "current": "not-the-password", "password": "a-new-long-pass" });
    for _ in 0..8 {
        let (code, _, _) = h
            .put("/api/account/password", wrong.clone(), Some(&guest))
            .await;
        assert_eq!(code, StatusCode::BAD_REQUEST);
    }
    // A session is not the password: the ninth try waits, right or wrong.
    let right = json!({ "current": "another-long-pass", "password": "a-new-long-pass" });
    let (code, _, _) = h.put("/api/account/password", right, Some(&guest)).await;
    assert_eq!(code, StatusCode::TOO_MANY_REQUESTS);
}
