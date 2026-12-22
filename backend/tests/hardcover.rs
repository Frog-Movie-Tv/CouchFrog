//! Books with Hardcover's key: Hardcover is asked first, Open Library only
//! when Hardcover has nothing or refuses, and a book Frog already keeps
//! from Open Library is not made twice. Both sites are stand-ins here.

mod common;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use frog::config::{BookSources, Config, Hardcover};
use frog::state::AppState;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

/// What each stand-in was asked, and whether Hardcover refuses the key.
#[derive(Clone, Default)]
struct Sites {
    asked: Arc<Mutex<Vec<String>>>,
    refuse: Arc<AtomicBool>,
}

impl Sites {
    fn heard(&self, what: String) {
        self.asked.lock().unwrap().push(what);
    }

    fn asked(&self, prefix: &str) -> usize {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|a| a.starts_with(prefix))
            .count()
    }
}

/// Hardcover's search document for Fourth Wing.
fn fourth_wing_found() -> Value {
    json!({
        "id": "1001",
        "title": "Fourth Wing",
        "author_names": ["Rebecca Yarros"],
        "release_year": 2023,
        "image": { "url": "https://assets.hardcover.app/edition/1/fw.jpg" },
        "rating": 4.2,
        "ratings_count": 30000,
        "users_count": 90000,
        "genres": ["Fantasy", "Romance"],
        "series_names": ["The Empyrean"],
        "compilation": false
    })
}

/// The series sold as one, which Hardcover marks a compilation.
fn empyrean_set() -> Value {
    json!({
        "id": "1003",
        "title": "The Empyrean Series Box Set",
        "author_names": ["Rebecca Yarros"],
        "users_count": 400,
        "ratings_count": 20,
        "compilation": true
    })
}

fn book_row(id: i64) -> Option<Value> {
    match id {
        1001 => Some(json!({
            "id": 1001, "title": "Fourth Wing", "description": "Dragon riders.",
            "release_date": "2023-05-02", "release_year": 2023, "pages": 498,
            "rating": 4.2, "ratings_count": 30000, "editions_count": 40,
            "cached_image": { "url": "https://assets.hardcover.app/edition/1/fw.jpg" },
            "cached_tags": { "Genre": [{ "tag": "Fantasy" }] },
            "contributions": [{ "author": { "id": 77, "name": "Rebecca Yarros" } }],
            "featured_book_series": { "position": 1, "series": { "name": "The Empyrean" } },
            "default_physical_edition": { "isbn_13": "9781649377371", "publisher": { "name": "Entangled" } },
            "editions": [{ "isbn_13": "9781649377371" }]
        })),
        1002 => Some(json!({
            "id": 1002, "title": "Project Hail Mary", "release_year": 2021, "pages": 476,
            "rating": 4.6, "ratings_count": 9000,
            "contributions": [{ "author": { "id": 78, "name": "Andy Weir" } }],
            "default_physical_edition": { "isbn_13": "9780593135204" },
            "editions": []
        })),
        _ => None,
    }
}

async fn graphql(State(sites): State<Sites>, Json(body): Json<Value>) -> Response {
    if sites.refuse.load(Ordering::SeqCst) {
        sites.heard("hardcover:refused".into());
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "invalid_token" })),
        )
            .into_response();
    }
    let query = body["query"].as_str().unwrap_or_default();
    let vars = &body["variables"];
    if query.contains("FrogSearch") {
        let q = vars["q"].as_str().unwrap_or_default().to_string();
        sites.heard(format!("hardcover:search:{q}"));
        // Only that name: "the fourth wing" is one it does not know.
        let docs = if q == "fourth wing" {
            vec![fourth_wing_found(), empyrean_set()]
        } else {
            Vec::new()
        };
        let hits: Vec<Value> = docs.into_iter().map(|d| json!({ "document": d })).collect();
        return Json(json!({ "data": { "search": { "results": { "hits": hits } } } }))
            .into_response();
    }
    if query.contains("FrogEditions") {
        let asked = vars["isbns"].to_string();
        sites.heard("hardcover:editions".into());
        let editions: Vec<Value> = asked
            .contains("9781649377371")
            .then(
                || json!({ "book": { "id": 1001, "title": "Fourth Wing", "users_count": 90000 } }),
            )
            .into_iter()
            .collect();
        return Json(json!({ "data": { "editions": editions } })).into_response();
    }
    let id = vars["id"].as_i64().unwrap_or(0);
    sites.heard(format!("hardcover:book:{id}"));
    let books: Vec<Value> = book_row(id).into_iter().collect();
    Json(json!({ "data": { "books": books } })).into_response()
}

/// Open Library's Fourth Wing, with the same ISBN as Hardcover's.
fn open_library_fourth_wing() -> Value {
    json!({
        "key": "/works/OL29226517W",
        "title": "Fourth Wing",
        "author_name": ["Rebecca Yarros"],
        "author_key": ["OL7825177A"],
        "first_publish_year": 2023,
        "cover_i": 14407898,
        "subject": ["Fantasy", "Romance"],
        "ratings_average": 4.3,
        "ratings_count": 120,
        "readinglog_count": 3000,
        "edition_count": 15,
        "language": ["eng"],
        "editions": { "docs": [{
            "key": "/books/OL53388405M", "title": "Fourth Wing",
            "language": ["eng"], "isbn": ["9781649377371"]
        }]}
    })
}

async fn ol_search(
    State(sites): State<Sites>,
    Query(q): Query<HashMap<String, String>>,
) -> Json<Value> {
    let asked = q.get("q").cloned().unwrap_or_default();
    sites.heard(format!("openlibrary:search:{asked}"));
    Json(json!({ "docs": [open_library_fourth_wing()] }))
}

async fn ol_work() -> Json<Value> {
    Json(json!({ "description": "From Open Library." }))
}

/// The editions of a work: Fourth Wing's in English.
async fn ol_editions(State(sites): State<Sites>, Path(key): Path<String>) -> Json<Value> {
    sites.heard(format!("openlibrary:editions:{key}"));
    let isbns = if key == "OL29226517W" {
        json!(["978-1-64937-737-1"])
    } else {
        json!([])
    };
    Json(json!({ "entries": [{ "isbn_13": isbns }] }))
}

async fn ol_isbn(State(sites): State<Sites>, Path(isbn): Path<String>) -> Response {
    sites.heard(format!("openlibrary:isbn:{isbn}"));
    if isbn == "9781649377371.json" {
        return Json(json!({ "works": [{ "key": "/works/OL29226517W" }] })).into_response();
    }
    StatusCode::NOT_FOUND.into_response()
}

/// A cover as a reader uploaded it: far larger than any card.
async fn cover(State(sites): State<Sites>) -> Response {
    sites.heard("hardcover:cover".into());
    let mut picture = image::RgbImage::new(1200, 1800);
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        *pixel = image::Rgb([(x % 251) as u8, (y % 241) as u8, ((x + y) % 239) as u8]);
    }
    let mut bytes = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90);
    picture.write_with_encoder(encoder).unwrap();
    ([(axum::http::header::CONTENT_TYPE, "image/jpeg")], bytes).into_response()
}

struct Harness {
    state: AppState,
    sites: Sites,
    _dir: tempfile::TempDir,
}

impl Harness {
    async fn new() -> Self {
        let sites = Sites::default();
        let app = Router::new()
            .route("/graphql", post(graphql))
            .route("/search.json", get(ol_search))
            .route("/works/{key}", get(ol_work))
            .route("/works/{key}/editions.json", get(ol_editions))
            .route("/isbn/{isbn}", get(ol_isbn))
            .route("/edition/7/cover.jpg", get(cover))
            .with_state(sites.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });

        let dir = tempfile::tempdir().unwrap();
        let url = format!(
            "sqlite:{}?mode=rwc",
            dir.path().join("t.db").to_string_lossy().replace('\\', "/")
        );
        let config = Config {
            tmdb_api_key: String::new(),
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
            books: BookSources {
                openlibrary_url: base.clone(),
                covers_url: base.clone(),
                wikidata_url: format!("{base}/sparql"),
                wikipedia_url: "http://127.0.0.1:9".into(),
                contact: None,
                hardcover: Some(Hardcover {
                    token: "test-token".into(),
                    api_url: format!("{base}/graphql"),
                    assets_url: base.clone(),
                }),
            },
            turnstile: None,
            extension_releases: "http://127.0.0.1:9".into(),
            mdblist: None,
        };
        let pool = frog::db::connect(&url).await.unwrap();
        let state = AppState::new(pool, config);
        common::add_title_seed(&state).await;
        Self {
            state,
            sites,
            _dir: dir,
        }
    }

    async fn get(&self, path: &str) -> (StatusCode, Value) {
        let req = Request::builder()
            .uri(path)
            .method("GET")
            .body(Body::empty())
            .unwrap();
        let res = frog::routes::router(self.state.clone())
            .oneshot(req)
            .await
            .unwrap();
        let status = res.status();
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    /// A book search as the page makes it: asked again while it is pending.
    async fn search_books(&self, typed: &str) -> Value {
        for _ in 0..10 {
            let (status, found) = self.get(&format!("/api/search/books?q={typed}")).await;
            assert_eq!(status, StatusCode::OK, "{found}");
            if found["pending"] != json!(true) {
                return found;
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
        panic!("the book search never finished");
    }
}

#[tokio::test]
async fn hardcover_answers_a_book_search_and_open_library_is_not_asked() {
    let h = Harness::new().await;
    let found = h.search_books("fourth%20wing").await;
    let books = found["books"].as_array().unwrap();
    // The novel alone: the box set is a compilation.
    assert_eq!(books.len(), 1, "{found}");
    assert_eq!(books[0]["name"], json!("Fourth Wing"));
    assert_eq!(books[0]["hardcover_id"], json!(1001));
    assert_eq!(
        books[0]["poster_path"],
        json!("/hardcover/edition/1/fw.jpg")
    );
    assert_eq!(h.sites.asked("openlibrary:search"), 0);

    // Asked again, the kept answer is given: Hardcover is not asked twice.
    let (_, kept) = h.get("/api/search/books?q=fourth%20wing&kept=1").await;
    assert_eq!(kept["books"][0]["hardcover_id"], json!(1001), "{kept}");
    assert_eq!(h.sites.asked("hardcover:search"), 1);
}

#[tokio::test]
async fn a_name_hardcover_does_not_know_is_asked_of_open_library() {
    let h = Harness::new().await;
    let found = h.search_books("the%20fourth%20wing").await;
    assert_eq!(h.sites.asked("hardcover:search"), 1);
    assert_eq!(h.sites.asked("openlibrary:search"), 1);
    assert_eq!(
        found["books"][0]["openlibrary_id"],
        json!(29226517),
        "{found}"
    );
}

#[tokio::test]
async fn a_refused_key_sends_the_search_to_open_library() {
    let h = Harness::new().await;
    h.sites.refuse.store(true, Ordering::SeqCst);
    let found = h.search_books("fourth%20wing").await;
    assert!(h.sites.asked("hardcover:refused") >= 1);
    assert_eq!(
        found["books"][0]["openlibrary_id"],
        json!(29226517),
        "{found}"
    );
}

#[tokio::test]
async fn a_book_opened_from_hardcover_is_hardcovers_and_finds_its_open_library_work() {
    let h = Harness::new().await;
    let (status, page) = h.get("/api/titles/hardcover/1001").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let id = page["item"]["id"].as_i64().unwrap();
    assert_eq!(page["item"]["kind"], json!("book"));
    assert_eq!(page["item"]["pages"], json!(498), "{page}");
    assert_eq!(page["authors"], json!(["Rebecca Yarros"]));
    assert_eq!(page["external"]["primary"], json!("hardcover"));

    // Its Open Library work is found by ISBN behind the call, for its films.
    let mut linked = Value::Null;
    for _ in 0..30 {
        let (_, page) = h.get(&format!("/api/t/{id}")).await;
        linked = page["external"]["openlibrary"].clone();
        if linked != Value::Null {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    assert_eq!(linked, json!([29226517]));

    // Open Library's address for that work is now the same title.
    let (_, same) = h.get("/api/titles/openlibrary/29226517").await;
    assert_eq!(same["item"]["id"], json!(id), "{same}");
}

#[tokio::test]
async fn a_book_kept_from_open_library_is_not_made_twice() {
    let h = Harness::new().await;
    let (status, first) = h.get("/api/titles/openlibrary/29226517").await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let id = first["item"]["id"].as_i64().unwrap();

    // Hardcover's Fourth Wing has the same ISBN: it is that title, still
    // Open Library's.
    let (status, again) = h.get("/api/titles/hardcover/1001").await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["item"]["id"], json!(id), "{again}");
    let (_, page) = h.get(&format!("/api/t/{id}")).await;
    assert_eq!(page["external"]["primary"], json!("openlibrary"), "{page}");
    assert_eq!(page["external"]["hardcover"], json!([1001]), "{page}");
}

#[tokio::test]
async fn an_older_book_moves_to_hardcover_and_keeps_its_readers_place() {
    let h = Harness::new().await;
    let pool = &h.state.pool;
    // Two books from Open Library: one Hardcover has, one it does not.
    for (id, name, work) in [
        (501, "Fourth Wing", "OL29226517W"),
        (502, "Rollin", "OL77W"),
    ] {
        sqlx::query(
            "INSERT INTO title (id, kind, name, pages, refreshed_at) VALUES (?, 'book', ?, 996, '')",
        )
        .bind(id)
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO title_external (title_id, provider, external_id, is_primary, added_at)
             VALUES (?, 'openlibrary', ?, 1, '')",
        )
        .bind(id)
        .bind(work)
        .execute(pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO app_user (id, username, password_hash, created_at) VALUES (9, 'reader', '', '')",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO library_entry (user_id, title_id, status, progress, added_at, updated_at)
         VALUES (9, 501, 'watching', 400, '', '')",
    )
    .execute(pool)
    .await
    .unwrap();

    assert_eq!(frog::older_books::move_due(&h.state).await, 2);
    let primary = |id: i64| async move {
        sqlx::query_as::<_, (String, String)>(
            "SELECT provider, external_id FROM title_external WHERE title_id = ? AND is_primary = 1",
        )
        .bind(id)
        .fetch_all(pool)
        .await
        .unwrap()
    };
    assert_eq!(primary(501).await, [("hardcover".into(), "1001".into())]);
    assert_eq!(primary(502).await, [("openlibrary".into(), "OL77W".into())]);
    // Hardcover's edition is half as long: page 400 of 996 is 200 of 498.
    let (pages, progress): (i64, i64) = sqlx::query_as(
        "SELECT t.pages, l.progress FROM title t JOIN library_entry l ON l.title_id = t.id
          WHERE t.id = 501 AND l.user_id = 9",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!((pages, progress), (498, 200));
    // Open Library's id still opens it, and neither is asked about again.
    let kept: Option<(i64,)> = sqlx::query_as(
        "SELECT title_id FROM title_external WHERE provider = 'openlibrary' AND external_id = 'OL29226517W'",
    )
    .fetch_optional(pool)
    .await
    .unwrap();
    assert_eq!(kept, Some((501,)));
    assert_eq!(frog::older_books::move_due(&h.state).await, 0);
}

#[tokio::test]
async fn a_book_hardcover_does_not_have_is_not_found() {
    let h = Harness::new().await;
    let (status, _) = h.get("/api/titles/hardcover/999").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_cover_comes_as_wide_as_it_was_asked_for() {
    let h = Harness::new().await;
    let ask = |path: &'static str| {
        let state = h.state.clone();
        async move {
            let req = Request::builder().uri(path).body(Body::empty()).unwrap();
            let res = frog::routes::router(state).oneshot(req).await.unwrap();
            assert_eq!(res.status(), StatusCode::OK, "{path}");
            res.into_body().collect().await.unwrap().to_bytes()
        }
    };
    let small = ask("/img/w185/hardcover/edition/7/cover.jpg").await;
    let card = image::load_from_memory(&small).unwrap();
    assert_eq!((card.width(), card.height()), (185, 277));

    let whole = ask("/img/original/hardcover/edition/7/cover.jpg").await;
    assert_eq!(image::load_from_memory(&whole).unwrap().width(), 1200);
    assert!(
        small.len() * 10 < whole.len(),
        "{} of {}",
        small.len(),
        whole.len()
    );

    // Kept at that width: asked for again, Hardcover is not.
    let before = h.sites.asked("hardcover:cover");
    ask("/img/w185/hardcover/edition/7/cover.jpg").await;
    assert_eq!(h.sites.asked("hardcover:cover"), before);
}
