//! Books: found on Open Library in English only, kept on a bookshelf apart
//! from the library, read by the chapter, and paired with the films made
//! from them through Wikidata. Open Library and Wikidata are stand-ins here.

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{header, Request, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use frog::config::{BookSources, Config};
use frog::state::AppState;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

/// Every SPARQL query Wikidata was asked, and every search Open Library
/// was, as `search:` and its words.
type Asked = Arc<Mutex<Vec<String>>>;

/// The whole Empyrean series sold as one, which Open Library lists beside
/// the novel: a set is not a book.
fn empyrean_set() -> Value {
    json!({
        "key": "/works/OL40000001W",
        "title": "Empyrean Series, 3 Books Collection Set, Fourth Wing, Iron Flame, Onyx Storm",
        "author_name": ["Rebecca Yarros"],
        "author_key": ["OL7825177A"],
        "first_publish_year": 2025,
        "cover_i": 14999999,
        "subject": ["book_set"],
        "readinglog_count": 53,
        "edition_count": 1,
        "language": ["eng"],
        "editions": { "docs": [{
            "key": "/books/OL60000001M",
            "title": "Empyrean Series, 3 Books Collection Set, Fourth Wing, Iron Flame, Onyx Storm",
            "language": ["eng"], "publisher": ["Generic"]
        }]}
    })
}

/// A translated novel, filed the way Open Library files them: under the
/// name it was written with, its English edition beside it.
fn books_of_jacob() -> Value {
    json!({
        "key": "/works/OL20000001W",
        "title": "Księgi Jakubowe",
        "author_name": ["Olga Tokarczuk"],
        "author_key": ["OL2700000A"],
        "first_publish_year": 2014,
        "cover_i": 12000001,
        "subject": ["Fiction", "Historical fiction"],
        "ratings_average": 4.1,
        "ratings_count": 9,
        "readinglog_count": 120,
        "edition_count": 10,
        "language": ["eng", "spa", "pol"],
        "editions": { "docs": [{
            "key": "/books/OL50000001M", "title": "The Books of Jacob", "cover_i": 12000002,
            "language": ["eng"], "publisher": ["Fitzcarraldo Editions"]
        }]}
    })
}

fn fourth_wing() -> Value {
    json!({
        "key": "/works/OL29226517W",
        "title": "Fourth Wing",
        "author_name": ["Rebecca Yarros"],
        "author_key": ["OL7825177A"],
        "first_publish_year": 2023,
        "cover_i": 14407898,
        "number_of_pages_median": 522,
        "subject": ["Fantasy", "Romance"],
        "ratings_average": 4.3,
        "ratings_count": 120,
        "edition_count": 15,
        "language": ["eng"],
        "editions": { "docs": [{
            "key": "/books/OL53388405M", "title": "Fourth Wing", "cover_i": 15209786,
            "language": ["eng"], "isbn": ["9781649377371"]
        }]}
    })
}

fn iron_flame() -> Value {
    json!({
        "key": "/works/OL35000000W",
        "title": "Iron Flame",
        "author_name": ["Rebecca Yarros"],
        "author_key": ["OL7825177A"],
        "first_publish_year": 2023,
        "cover_i": 14500000,
        "subject": ["Fantasy", "Romance"],
        "readinglog_count": 80,
        "edition_count": 8,
        "language": ["eng"]
    })
}

async fn search(
    State(heard): State<Asked>,
    Query(q): Query<HashMap<String, String>>,
) -> Json<Value> {
    let asked = q.get("q").cloned().unwrap_or_default();
    heard.lock().unwrap().push(format!("search:{asked}"));
    // A German work that must never come back.
    let german = json!({ "key": "/works/OL5W", "title": "Kein Buch", "language": ["ger"] });
    if asked.contains("OL35000000W") {
        return Json(json!({ "docs": [iron_flame()] }));
    }
    if asked.contains("OL29226517W") {
        return Json(json!({ "docs": [fourth_wing()] }));
    }
    if asked.to_lowercase().contains("fourth") {
        return Json(json!({ "docs": [fourth_wing(), empyrean_set(), german] }));
    }
    if asked.to_lowercase().contains("jacob") {
        return Json(json!({ "docs": [books_of_jacob(), german] }));
    }
    Json(json!({ "docs": [german] }))
}

async fn work() -> Json<Value> {
    Json(json!({ "description": "Enter the brutal world of dragon riders." }))
}

async fn isbn(axum::extract::Path(isbn): axum::extract::Path<String>) -> axum::response::Response {
    use axum::response::IntoResponse;
    if isbn == "9781649377371.json" {
        return Json(json!({ "works": [{ "key": "/works/OL29226517W" }] })).into_response();
    }
    StatusCode::NOT_FOUND.into_response()
}

async fn sparql(
    State(asked): State<Asked>,
    Query(q): Query<HashMap<String, String>>,
) -> Json<Value> {
    let query = q.get("query").cloned().unwrap_or_default();
    asked.lock().unwrap().push(query.clone());
    let literal = |v: &str| json!({ "type": "literal", "value": v });
    let uri = |v: &str| json!({ "type": "uri", "value": v });
    let rows = if query.contains("COUNT(DISTINCT ?member)") && query.contains("\"OL29226517W\"") {
        // The series the book is part of.
        vec![json!({
            "series": uri("http://www.wikidata.org/entity/Q120000000"),
            "label": literal("The Empyrean"),
            "size": literal("2")
        })]
    } else if query.contains("wd:Q120000000") {
        // Its books, in order.
        vec![
            json!({ "series": uri("http://www.wikidata.org/entity/Q120000000"),
                    "ol": literal("OL29226517W"), "place": literal("1") }),
            json!({ "series": uri("http://www.wikidata.org/entity/Q120000000"),
                    "ol": literal("OL35000000W"), "place": literal("2") }),
        ]
    } else if query.contains("P4947 \"671\"") {
        // What the film is based on.
        vec![json!({ "ol": literal("OL29226517W") })]
    } else if query.contains("\"OL29226517W\"") {
        // What was made from the book.
        vec![json!({ "movie": literal("671") })]
    } else {
        Vec::new()
    };
    Json(json!({ "results": { "bindings": rows } }))
}

struct Harness {
    state: AppState,
    asked: Asked,
    _dir: tempfile::TempDir,
}

impl Harness {
    async fn new() -> Self {
        let asked: Asked = Arc::default();
        let app = Router::new()
            .route("/search.json", get(search))
            .route("/works/{key}", get(work))
            .route("/isbn/{isbn}", get(isbn))
            .route("/sparql", get(sparql))
            .with_state(asked.clone());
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
                hardcover: None,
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
            asked,
            _dir: dir,
        }
    }

    async fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        cookie: Option<&str>,
    ) -> (StatusCode, Value, Option<String>) {
        let mut req = Request::builder().uri(path).method(method);
        if let Some(c) = cookie {
            req = req.header(header::COOKIE, c);
        }
        let req = match body {
            Some(b) => req
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let res = frog::routes::router(self.state.clone())
            .oneshot(req)
            .await
            .unwrap();
        let status = res.status();
        let set = res
            .headers()
            .get(header::SET_COOKIE)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.split(';').next().unwrap_or(v).to_string());
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            set,
        )
    }

    async fn signed_in(&self) -> String {
        let (_, _, cookie) = self
            .send(
                "POST",
                "/api/auth/setup",
                Some(json!({ "username": "reader", "password": "a-long-enough-pass" })),
                None,
            )
            .await;
        cookie.expect("a session")
    }

    async fn film(&self, id: i64, tmdb: i64) {
        sqlx::query(
            "INSERT INTO title_seed (id, kind, tmdb_id, name) VALUES (?, 'movie', ?, 'A Film')",
        )
        .bind(id)
        .bind(tmdb)
        .execute(&self.state.pool)
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn a_book_is_found_in_english_kept_on_the_bookshelf_and_read_by_the_chapter() {
    let h = Harness::new().await;
    let me = h.signed_in().await;
    let me = Some(me.as_str());

    // Search: the English book, never the German one. A search that takes
    // longer than the wait answers pending and finishes behind, so ask again
    // as the page does.
    let mut tries = 0;
    let (status, found) = loop {
        let (status, found, _) = h
            .send("GET", "/api/search/books?q=fourth%20wing", None, me)
            .await;
        tries += 1;
        if found["pending"] != json!(true) || tries == 10 {
            break (status, found);
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    };
    assert_eq!(status, StatusCode::OK, "{found}");
    // The novel alone: Open Library also sent the series sold as one set.
    let books = found["books"].as_array().unwrap();
    assert_eq!(books.len(), 1, "{found}");
    assert_eq!(books[0]["name"], json!("Fourth Wing"));
    assert_eq!(books[0]["kind"], json!("book"));
    assert_eq!(books[0]["openlibrary_id"], json!(29226517));
    assert_eq!(books[0]["authors"], json!(["Rebecca Yarros"]));

    // Opened by Open Library's address, it is Frog's own title.
    let (status, page, _) = h
        .send("GET", "/api/titles/openlibrary/29226517", None, me)
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let id = page["item"]["id"].as_i64().unwrap();
    assert_eq!(page["item"]["kind"], json!("book"));
    assert_eq!(page["item"]["pages"], json!(522), "{page}");
    assert_eq!(page["authors"], json!(["Rebecca Yarros"]));
    assert_eq!(page["external"]["primary"], json!("openlibrary"));

    // No bookshelf before the first book.
    let (_, shelf, _) = h.send("GET", "/api/bookshelf", None, me).await;
    assert_eq!(
        shelf,
        json!({ "count": 0, "hidden": false, "shown": false })
    );

    let (status, _, _) = h
        .send(
            "POST",
            "/api/library/bulk",
            Some(json!({ "action": "add", "status": "watching", "title_ids": [id] })),
            me,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, shelf, _) = h.send("GET", "/api/bookshelf", None, me).await;
    assert_eq!(shelf["shown"], json!(true), "{shelf}");

    // On the bookshelf, and not in the library.
    let (_, library, _) = h.send("GET", "/api/library", None, me).await;
    assert!(library["items"].as_array().unwrap().is_empty(), "{library}");
    let (_, books, _) = h.send("GET", "/api/library?kind=book", None, me).await;
    assert_eq!(books["items"][0]["id"], json!(id), "{books}");

    // Its readers say how many chapters it has; only a book's are said so.
    let chapters = format!("/api/t/{id}/chapters");
    let (status, set, _) = h
        .send("PUT", &chapters, Some(json!({ "chapters": 45 })), me)
        .await;
    assert_eq!(status, StatusCode::OK, "{set}");
    assert_eq!(set["chapters"], json!(45));
    let (status, _, _) = h
        .send("PUT", &chapters, Some(json!({ "chapters": 5000 })), me)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    h.film(900, 671).await;
    let (status, _, _) = h
        .send(
            "PUT",
            "/api/t/900/chapters",
            Some(json!({ "chapters": 3 })),
            me,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Read by the chapter, which a fresh look at Open Library leaves alone.
    let (status, tracked, _) = h
        .send(
            "PUT",
            &format!("/api/t/{id}/library"),
            Some(json!({ "progress": 12 })),
            me,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{tracked}");
    let (_, page, _) = h.send("GET", &format!("/api/t/{id}"), None, me).await;
    assert_eq!(page["item"]["watched_episodes"], json!(12), "{page}");
    assert_eq!(page["item"]["total_episodes"], json!(45), "{page}");

    // Hidden, the bookshelf is gone from the profile too.
    let (_, shelf, _) = h
        .send("PUT", "/api/bookshelf", Some(json!({ "hidden": true })), me)
        .await;
    assert_eq!(shelf["shown"], json!(false));
    let (status, _, _) = h
        .send("GET", "/api/profiles/reader/bookshelf", None, me)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = h
        .send("GET", "/api/profiles/reader/library?kind=book", None, me)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    h.send(
        "PUT",
        "/api/bookshelf",
        Some(json!({ "hidden": false })),
        me,
    )
    .await;
    let (status, shared, _) = h
        .send("GET", "/api/profiles/reader/bookshelf", None, me)
        .await;
    assert_eq!(status, StatusCode::OK, "{shared}");
    assert_eq!(shared["items"][0]["id"], json!(id), "{shared}");
}

/// A title's adaptations once the lookup behind them is done. The route
/// waits only a moment for Wikidata and answers `pending` otherwise, and the
/// page asks again; so does this. Wikidata's queries go a second apart, so
/// on a busy machine one ask is not always enough.
async fn adaptations(h: &Harness, title: i64, cookie: Option<&str>) -> (StatusCode, Value) {
    let path = format!("/api/t/{title}/adaptations");
    for _ in 0..80 {
        let (status, body, _) = h.send("GET", &path, None, cookie).await;
        if status != StatusCode::OK || body["pending"] != json!(true) {
            return (status, body);
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    panic!("the adaptations of title {title} were still being looked up after twenty seconds");
}

#[tokio::test]
async fn a_film_and_the_book_it_is_based_on_find_each_other_and_a_member_can_part_them() {
    let h = Harness::new().await;
    let me = h.signed_in().await;
    let me = Some(me.as_str());
    let (_, page, _) = h
        .send("GET", "/api/titles/openlibrary/29226517", None, me)
        .await;
    let book = page["item"]["id"].as_i64().unwrap();

    // The book's side: Wikidata names the film by its TMDB id. TMDB is not
    // reachable here, so no card is drawn, but the pair is kept.
    let (status, _) = adaptations(&h, book, me).await;
    assert_eq!(status, StatusCode::OK);
    let (pairs,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM adaptation
          WHERE source_provider = 'openlibrary' AND source_id = 'OL29226517W'
            AND screen_provider = 'tmdb' AND screen_id = 'movie/671'",
    )
    .fetch_one(&h.state.pool)
    .await
    .unwrap();
    assert_eq!(pairs, 1);

    // The film's side: based on the book, as Open Library shows it.
    h.film(900, 671).await;
    let (status, film) = adaptations(&h, 900, me).await;
    assert_eq!(status, StatusCode::OK, "{film}");
    assert_eq!(film["based_on"][0]["name"], json!("Fourth Wing"), "{film}");
    assert_eq!(film["based_on"][0]["openlibrary_id"], json!(29226517));

    // Asked again within the month, Wikidata is not.
    let asked = h.asked.lock().unwrap().len();
    h.send("GET", "/api/t/900/adaptations", None, me).await;
    assert_eq!(h.asked.lock().unwrap().len(), asked);

    // Taken away, it stays away, even when Wikidata is asked again.
    let (status, film, _) = h
        .send(
            "DELETE",
            "/api/t/900/adaptations?provider=openlibrary&key=OL29226517W",
            None,
            me,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{film}");
    assert!(film["based_on"].as_array().unwrap().is_empty(), "{film}");
    sqlx::query("DELETE FROM adaptation_checked")
        .execute(&h.state.pool)
        .await
        .unwrap();
    let (_, film) = adaptations(&h, 900, me).await;
    assert!(film["based_on"].as_array().unwrap().is_empty(), "{film}");

    // A member can link the two again by hand.
    let (status, film, _) = h
        .send(
            "POST",
            "/api/t/900/adaptations",
            Some(json!({ "title_id": book })),
            me,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{film}");
    assert_eq!(film["based_on"][0]["openlibrary_id"], json!(29226517));

    // Two films are no adaptation of each other.
    h.film(901, 672).await;
    let (status, _, _) = h
        .send(
            "POST",
            "/api/t/900/adaptations",
            Some(json!({ "title_id": 901 })),
            me,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_goodreads_shelf_is_matched_by_isbn_then_by_name_and_lands_on_the_bookshelf() {
    let h = Harness::new().await;
    let me = h.signed_in().await;
    let me = Some(me.as_str());

    let (status, matched, _) = h
        .send(
            "POST",
            "/api/import/match",
            Some(json!({ "items": [
                { "key": "a", "title": "Fourth Wing (The Empyrean, #1)", "kind": "book",
                  "isbn": "=\"9781649377371\"", "author": "Rebecca Yarros",
                  "year": null, "imdb_id": null, "tmdb_id": null, "rating": null,
                  "status": null, "watched_at": null, "season": null, "progress": null,
                  "episode_total": null, "prefer": null, "season_name": null },
                { "key": "b", "title": "Fourth Wing", "kind": "book", "author": "Rebecca Yarros",
                  "year": null, "imdb_id": null, "tmdb_id": null, "rating": null,
                  "status": null, "watched_at": null, "season": null, "progress": null,
                  "episode_total": null, "prefer": null, "season_name": null },
                { "key": "c", "title": "Nothing Like It", "kind": "book",
                  "year": null, "imdb_id": null, "tmdb_id": null, "rating": null,
                  "status": null, "watched_at": null, "season": null, "progress": null,
                  "episode_total": null, "prefer": null, "season_name": null }
            ]})),
            me,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{matched}");
    let results = matched["results"].as_array().unwrap();
    // By ISBN: exact, with nothing to point out.
    assert_eq!(
        results[0]["matched"]["openlibrary_id"],
        json!(29226517),
        "{matched}"
    );
    assert_eq!(results[0]["note"], Value::Null);
    // By name and author.
    assert_eq!(
        results[1]["matched"]["openlibrary_id"],
        json!(29226517),
        "{matched}"
    );
    assert_eq!(results[2]["matched"], Value::Null, "{matched}");

    let (status, applied, _) = h
        .send(
            "POST",
            "/api/import/apply",
            Some(json!({ "on_conflict": "overwrite", "items": [
                { "kind": "book", "tmdb_id": null, "openlibrary_id": 29226517,
                  "status": "completed", "rating": 80, "watched_at": "2024-03-01T20:00:00Z",
                  "season": null, "progress": null, "episode_total": null }
            ]})),
            me,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{applied}");
    assert_eq!(applied["added"], json!(1), "{applied}");
    let (_, books, _) = h.send("GET", "/api/library?kind=book", None, me).await;
    assert_eq!(
        books["items"][0]["entry"]["status"],
        json!("completed"),
        "{books}"
    );
    assert_eq!(books["items"][0]["entry"]["rating"], json!(80.0), "{books}");

    // A backup names it by its work, which is how it comes back.
    let (status, backup, _) = h.send("GET", "/api/export/library.json", None, me).await;
    assert_eq!(status, StatusCode::OK);
    let book = &backup["titles"][0];
    assert_eq!(book["kind"], json!("book"), "{backup}");
    assert_eq!(book["ids"]["openlibrary"], json!([29226517]), "{backup}");

    // Matched again, it is already there.
    let (_, matched, _) = h
        .send(
            "POST",
            "/api/import/match",
            Some(json!({ "items": [
                { "key": "a", "title": "Fourth Wing", "kind": "book", "isbn": "9781649377371",
                  "year": null, "imdb_id": null, "tmdb_id": null, "rating": null,
                  "status": null, "watched_at": null, "season": null, "progress": null,
                  "episode_total": null, "prefer": null, "season_name": null }
            ]})),
            me,
        )
        .await;
    assert_eq!(
        matched["results"][0]["already_tracked"],
        json!("completed"),
        "{matched}"
    );
}

/// How often Open Library's search was asked.
fn searches(h: &Harness) -> usize {
    h.asked
        .lock()
        .unwrap()
        .iter()
        .filter(|q| q.starts_with("search:"))
        .count()
}

#[tokio::test]
async fn a_book_seen_before_answers_at_once_without_asking_open_library() {
    let h = Harness::new().await;

    // Nothing is kept yet: the quick question finds nothing, says more may
    // come, and reaches nobody.
    let (status, quick, _) = h
        .send(
            "GET",
            "/api/search/books?q=books%20of%20jacob&kept=1",
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{quick}");
    assert_eq!(quick["books"], json!([]), "{quick}");
    assert_eq!(quick["pending"], json!(true), "{quick}");
    assert_eq!(searches(&h), 0);

    // The whole question asks Open Library, which files the novel under its
    // Polish name: it is listed by the name its English edition carries.
    let mut tries = 0;
    let found = loop {
        let (_, found, _) = h
            .send("GET", "/api/search/books?q=books%20of%20jacob", None, None)
            .await;
        tries += 1;
        if found["pending"] != json!(true) || tries == 10 {
            break found;
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    };
    let books = found["books"].as_array().unwrap();
    assert_eq!(books.len(), 1, "{found}");
    assert_eq!(books[0]["name"], json!("The Books of Jacob"), "{found}");
    assert_eq!(books[0]["authors"], json!(["Olga Tokarczuk"]));
    let asked = searches(&h);
    assert!(asked >= 1);

    // Typed again letter by letter, or by its author, the kept book answers
    // every time, more may still come, and Open Library hears none of it.
    for typed in ["books%20of%20ja", "jacob%20tok", "tokarczuk", "ksiegi"] {
        let (_, quick, _) = h
            .send(
                "GET",
                &format!("/api/search/books?q={typed}&kept=1"),
                None,
                None,
            )
            .await;
        assert_eq!(
            quick["books"][0]["name"],
            json!("The Books of Jacob"),
            "{typed}: {quick}"
        );
        assert_eq!(quick["pending"], json!(true), "{typed}: {quick}");
    }
    assert_eq!(searches(&h), asked);

    // The name Open Library answered is whole: nothing more is coming.
    let (_, quick, _) = h
        .send(
            "GET",
            "/api/search/books?q=books%20of%20jacob&kept=1",
            None,
            None,
        )
        .await;
    assert_eq!(quick["books"].as_array().unwrap().len(), 1, "{quick}");
    assert_eq!(quick["pending"], json!(false), "{quick}");
    assert_eq!(searches(&h), asked);

    // A whole question for a name only the index knows shows the kept book
    // at once and asks Open Library behind it.
    let (_, first, _) = h
        .send("GET", "/api/search/books?q=tokarczuk", None, None)
        .await;
    assert_eq!(
        first["books"][0]["name"],
        json!("The Books of Jacob"),
        "{first}"
    );
    assert_eq!(first["pending"], json!(true), "{first}");
}

/// Ask for the whole answer until nothing more is coming. Open Library is
/// asked once a second for the whole process, so a test beside another that
/// asks it too waits its turn: ten seconds, not three.
async fn settled(h: &Harness, path: &str) -> Value {
    let mut tries = 0;
    loop {
        let (_, found, _) = h.send("GET", path, None, None).await;
        tries += 1;
        if found["pending"] != json!(true) || tries == 33 {
            return found;
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
}

#[tokio::test]
async fn a_misspelt_name_is_put_right_by_the_books_kept_here() {
    let h = Harness::new().await;
    let found = settled(&h, "/api/search/books?q=books%20of%20jacob").await;
    assert_eq!(
        found["books"][0]["name"],
        json!("The Books of Jacob"),
        "{found}"
    );
    assert_eq!(found.get("spelled"), None, "{found}");

    // A letter wrong: nothing answers the words, so the kept words answer.
    for path in [
        "/api/search/books?q=books%20of%20jakob&kept=1",
        "/api/search/books?q=bokks%20of%20jacob",
    ] {
        let found = settled(&h, path).await;
        assert_eq!(found["spelled"], json!("books of jacob"), "{path}: {found}");
        assert_eq!(
            found["books"][0]["name"],
            json!("The Books of Jacob"),
            "{path}: {found}"
        );
    }

    // A word nothing here is close to is left as typed.
    let found = settled(&h, "/api/search/books?q=septology").await;
    assert_eq!(found["books"], json!([]), "{found}");
    assert_eq!(found.get("spelled"), None, "{found}");
}

#[tokio::test]
async fn a_series_name_finds_its_books_in_order() {
    let h = Harness::new().await;
    // Open Library files no series for Fourth Wing: once a search lists it,
    // Wikidata is asked, and the series' other book is kept as well.
    let found = settled(&h, "/api/search/books?q=fourth%20wing").await;
    assert_eq!(found["books"][0]["name"], json!("Fourth Wing"), "{found}");
    let mut tries = 0;
    let kept = loop {
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM book_series")
            .fetch_one(&h.state.pool)
            .await
            .unwrap();
        tries += 1;
        if count == 2 || tries == 20 {
            break count;
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    };
    assert_eq!(kept, 2);

    // The series' name lists both, first book first, from what is kept.
    for path in [
        "/api/search/books?q=the%20empyrean&kept=1",
        "/api/search/books?q=empyrean",
    ] {
        let found = settled(&h, path).await;
        let names: Vec<&str> = found["books"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|b| b["name"].as_str())
            .collect();
        assert!(names.len() >= 2, "{path}: {found}");
        assert_eq!(names[..2], ["Fourth Wing", "Iron Flame"], "{path}: {found}");
        assert_eq!(
            found["books"][0]["series"][0]["name"],
            json!("The Empyrean")
        );
    }
}
