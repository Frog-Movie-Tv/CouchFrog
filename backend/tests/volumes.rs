//! Telling Hardcover's books from its comics and manga, and a manga's
//! volumes, against what Hardcover really answered.
//!
//! `fixtures/hardcover` holds answers recorded from its API on 2026-12-20,
//! cut to the fields Frog reads: `comics-search` is its book search
//! narrowed to comics and manga for eight names (`hardcover::forms` tells
//! which is which; Frog's comics come from Metron, never from here),
//! `series-search` its series search for "berserk" and "vagabond", and
//! `series-sets` five series with the entries of their first three places.
//! No call is made: the answers are read from disk.

use frog::hardcover::forms::{self, Kind};
use frog::volumes::{self, Manga};
use serde_json::Value;

fn recorded(file: &str) -> Value {
    let path = format!(
        "{}/tests/fixtures/hardcover/{file}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The documents Hardcover's comics search gave for a name.
fn searched(term: &str) -> Vec<Value> {
    recorded("comics-search")[term]
        .as_array()
        .unwrap_or_else(|| panic!("no search recorded for {term}"))
        .clone()
}

/// The names of the recorded hits for `term` that are of `kind`.
fn of_kind(term: &str, kind: Kind) -> Vec<String> {
    searched(term)
        .iter()
        .filter(|doc| forms::kind(&forms::hit(doc)) == kind)
        .filter_map(|doc| doc["title"].as_str().map(str::to_string))
        .collect()
}

#[test]
fn a_comic_is_one_by_its_category_or_its_genre() {
    // Every volume of The Walking Dead, half of them filed as plain books.
    let walking = searched("the walking dead");
    assert!(walking
        .iter()
        .any(|d| d["book_category_id"].as_i64() == Some(1)));
    assert_eq!(
        of_kind("the walking dead", Kind::Comic).len(),
        walking.len()
    );
    // Collected editions, single volumes and a compendium alike.
    let saga = of_kind("saga", Kind::Comic);
    for name in ["Saga, Vol. 1", "Saga, Book One", "Saga, Compendium One"] {
        assert!(
            saga.iter().any(|n| n == name),
            "{name} is a comic: {saga:?}"
        );
    }
    let batman = of_kind("batman", Kind::Comic);
    assert!(batman.iter().any(|n| n == "Batman: The Killing Joke"));
    assert!(batman.iter().any(|n| n == "Batman, Vol. 1: I Am Gotham"));
    assert_eq!(of_kind("spider-man", Kind::Manga), Vec::<String>::new());
    assert_eq!(of_kind("spider-man", Kind::Prose), Vec::<String>::new());
}

#[test]
fn a_novel_filed_under_comics_is_not_a_comic() {
    // Stanisław Lem's novel was the first answer for "invincible".
    assert_eq!(of_kind("invincible", Kind::Prose), ["The Invincible"]);
    assert_eq!(of_kind("invincible", Kind::Manga), Vec::<String>::new());
    // The prose retelling, which has an audiobook and no artist.
    assert_eq!(of_kind("batman", Kind::Prose), ["Batman: No Man's Land"]);
}

#[test]
fn manga_is_told_apart_from_comics() {
    // Every Berserk volume carries the comics marks and the genre "Manga".
    assert_eq!(of_kind("berserk", Kind::Comic), Vec::<String>::new());
    assert_eq!(
        of_kind("berserk", Kind::Manga).len(),
        searched("berserk").len()
    );
    // One manga among Saga's volumes; "Anime & Manga", one of ten genres
    // readers gave Saga's sixth, does not make it one.
    assert!(searched("saga").iter().any(|d| d["title"] == "Saga, Vol. 6"
        && d["genres"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("Anime & Manga"))));
    assert_eq!(
        of_kind("saga", Kind::Manga),
        ["Vinland Saga (2‐in‐1 Omnibus), Vol. 1"]
    );
    // By its name ("… Manga, Vol. 1"), its series' name ("Lycoris Recoil
    // (Manga)") or Hardcover's light-novel category.
    let spider = of_kind("spider man", Kind::Manga);
    for name in [
        "So I'm a Spider, So What? Manga, Vol. 1",
        "Lycoris Recoil, Vol. 3",
        "So I'm a Spider, So What?, Vol. 3 (Light Novel)",
    ] {
        assert!(
            spider.iter().any(|n| n == name),
            "{name} is manga: {spider:?}"
        );
    }
    assert!(of_kind("spider man", Kind::Comic)
        .iter()
        .any(|n| n == "Marvel Knights Spider-Man"));
}

/// The series Hardcover's series search gave for a name.
fn series_found(term: &str) -> Vec<volumes::Series> {
    recorded("series-search")[term]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(volumes::series)
        .collect()
}

#[test]
fn a_mangas_series_are_its_volumes_and_its_other_printings() {
    let berserk = Manga {
        names: vec!["Berserk".into()],
        // AniList's spelling; Hardcover writes Kentaro Miura.
        authors: vec!["Kentarou Miura".into()],
    };
    let found = series_found("berserk");
    let chosen = volumes::choose(&found, &berserk);
    let name = |id: &i64| found.iter().find(|s| s.id == *id).unwrap().name.as_str();
    let chosen_names: Vec<&str> = chosen.iter().map(name).collect();
    // Its volumes first, then its printings, the most read first.
    assert_eq!(chosen_names[..2], ["Berserk", "Berserk Deluxe Edition"]);
    for other in &chosen_names[2..] {
        assert!(other.starts_with("Berserk "), "{other}");
    }
    // Not another work that starts with its name, nor a namesake.
    for name in [
        "Berserk of Gluttony (Manga)",
        "Berserk of Gluttony (Light Novel)",
        "Berserk of Gluttony",
        "Berserk (Paweł Majka)",
        "Berserker",
        "Berserk Meio-Tanko",
    ] {
        assert!(!chosen_names.contains(&name), "{name}: {chosen_names:?}");
    }

    let vagabond = Manga {
        names: vec!["Vagabond".into()],
        authors: vec!["Takehiko Inoue".into()],
    };
    let found = series_found("vagabond");
    let chosen = volumes::choose(&found, &vagabond);
    let name = |id: &i64| found.iter().find(|s| s.id == *id).unwrap().name.as_str();
    let chosen_names: Vec<&str> = chosen.iter().map(name).collect();
    // "Vagabond Definitive Edition" is two series there and one set here;
    // "Vagabond Deluxe" holds no book.
    assert_eq!(
        chosen_names,
        [
            "Vagabond",
            "Vagabond Omnibus",
            "Vagabond (2-in-1 Omnibus)",
            "Vagabond VIZBIG Omnibus Edition",
            "Vagabond Definitive Edition"
        ]
    );
    assert_eq!(chosen[0], 7414);

    // Somebody else's Berserk is nobody's volumes.
    let other = Manga {
        names: vec!["Berserk".into()],
        authors: vec!["Somebody Else".into()],
    };
    assert_eq!(
        volumes::choose(&series_found("berserk"), &other)
            .iter()
            .filter(|id| **id == 3408)
            .count(),
        0
    );
}

#[test]
fn a_set_lists_one_book_for_each_place_with_its_own_cover() {
    let data = recorded("series-sets");
    // 999 is a series Hardcover did not answer for.
    let sets = volumes::sets(&data, &[3408, 29179, 999, 7414, 306565]);
    let set_names: Vec<&str> = sets.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        set_names,
        [
            "Berserk",
            "Berserk Deluxe Edition",
            "Vagabond",
            "Vagabond VIZBIG Omnibus Edition"
        ]
    );

    // Berserk's first place holds volume 1, the Deluxe Edition's first
    // book (volumes 1 to 3) and two German omnibuses: volume 1 stands.
    let berserk = &sets[0];
    let book_names: Vec<&str> = berserk.books.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(
        book_names,
        ["Berserk, Vol. 1", "Berserk, Vol. 2", "Berserk, Vol. 3"]
    );
    let first = &berserk.books[0];
    assert_eq!(first.position, 1.0);
    assert_eq!(first.hardcover_id, 813620);
    assert_eq!(first.year, Some(1990));
    assert!(first.cover.starts_with("/hardcover/editions/30823333/"));
    // Each volume has a cover of its own.
    assert_ne!(berserk.books[0].cover, berserk.books[1].cover);

    // In its own series the Deluxe Edition's first book is place 1, and
    // the box of all eleven is not.
    let deluxe = &sets[1];
    assert_eq!(deluxe.books[0].name, "Berserk Deluxe Edition, Vol. 1");
    assert_eq!(deluxe.books[0].hardcover_id, 584889);
    assert_eq!(deluxe.books.len(), 3);

    assert_eq!(sets[2].books[0].name, "Vagabond, Vol. 1");
    // A set keeps the places Hardcover has: this one holds only the 7th.
    assert_eq!(sets[3].books.len(), 1);
    assert_eq!(sets[3].books[0].position, 7.0);

    // As the page gets it.
    let sent = serde_json::to_value(&sets[0].books[0]).unwrap();
    let mut keys: Vec<&str> = sent
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, ["cover", "hardcover_id", "name", "position", "year"]);
}

// --- the two routes, against a stand-in Hardcover -------------------------------

mod routes {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use axum::body::Body;
    use axum::extract::State;
    use axum::http::{Request, StatusCode};
    use axum::routing::post;
    use axum::{Json, Router};
    use frog::config::{BookSources, Config, Hardcover};
    use frog::state::AppState;
    use http_body_util::BodyExt;
    use serde_json::{json, Value};
    use tower::ServiceExt;

    use super::recorded;

    /// Hardcover's GraphQL, answering from the recorded files: a series
    /// search by name, series by id.
    async fn graphql(
        State(calls): State<Arc<AtomicUsize>>,
        Json(body): Json<Value>,
    ) -> Json<Value> {
        calls.fetch_add(1, Ordering::SeqCst);
        let query = body["query"].as_str().unwrap_or_default();
        let asked = &body["variables"];
        let results = |docs: &Value| {
            let hits: Vec<Value> = docs
                .as_array()
                .into_iter()
                .flatten()
                .map(|doc| json!({ "document": doc }))
                .collect();
            json!({ "results": { "hits": hits } })
        };
        let data = if query.contains("FrogSeriesNamed") {
            let name = asked["q"].as_str().unwrap_or_default();
            json!({ "search": results(&recorded("series-search")[name]) })
        } else if query.contains("FrogSeriesSets") {
            let wanted: Vec<i64> = asked["ids"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_i64)
                .collect();
            let series: Vec<Value> = recorded("series-sets")["series"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|s| s["id"].as_i64().is_some_and(|id| wanted.contains(&id)))
                .cloned()
                .collect();
            json!({ "series": series })
        } else {
            json!({})
        };
        Json(json!({ "data": data }))
    }

    struct Harness {
        state: AppState,
        calls: Arc<AtomicUsize>,
        _dir: tempfile::TempDir,
    }

    impl Harness {
        /// A Frog with Hardcover's key, or without one.
        async fn new(with_key: bool) -> Self {
            let calls = Arc::new(AtomicUsize::new(0));
            let app = Router::new()
                .route("/graphql", post(graphql))
                .with_state(calls.clone());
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
                    contact: None,
                    hardcover: with_key.then(|| Hardcover {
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
            // A manga and a film of one name, as Frog keeps them. Neither
            // has a provider row, so opening one asks no provider.
            for (id, kind) in [(9001, "manga"), (9002, "movie")] {
                sqlx::query("INSERT INTO title (id, kind, name, genres_json) VALUES (?, ?, 'Berserk', '[]')")
                    .bind(id)
                    .bind(kind)
                    .execute(&state.pool)
                    .await
                    .unwrap();
            }
            Self {
                state,
                calls,
                _dir: dir,
            }
        }

        async fn get(&self, path: &str) -> (StatusCode, Value) {
            let req = Request::builder().uri(path).body(Body::empty()).unwrap();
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

        fn asked(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    #[tokio::test]
    async fn a_manga_lists_its_volumes_by_set_and_a_film_lists_none() {
        let h = Harness::new(true).await;
        let (status, body) = h.get("/api/t/9001/volumes").await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["pending"], json!(false));
        let sets = body["sets"].as_array().unwrap();
        let names: Vec<&str> = sets.iter().filter_map(|s| s["name"].as_str()).collect();
        assert_eq!(names, ["Berserk", "Berserk Deluxe Edition"]);
        assert_eq!(
            sets[0]["books"][0],
            json!({
                "position": 1.0,
                "name": "Berserk, Vol. 1",
                "cover": "/hardcover/editions/30823333/615fe078-1fae-4358-a880-8c15fa18f758.jpg",
                "hardcover_id": 813620,
                "year": 1990
            })
        );
        // The series by name, then their books: two calls, then none.
        assert_eq!(h.asked(), 2);
        let (_, again) = h.get("/api/t/9001/volumes").await;
        assert_eq!(again, body);
        assert_eq!(h.asked(), 2);

        // A film of the same name has no volumes, and Hardcover is not asked.
        let (status, body) = h.get("/api/t/9002/volumes").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, json!({ "pending": false, "sets": [] }));
        assert_eq!(h.asked(), 2);
        let (status, _) = h.get("/api/t/424242/volumes").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn without_keys_comics_and_volumes_answer_empty() {
        let h = Harness::new(false).await;
        let (status, body) = h.get("/api/search/comics?q=invincible").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, json!({ "comics": [], "pending": false }));
        let (status, body) = h.get("/api/t/9001/volumes").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, json!({ "pending": false, "sets": [] }));
        assert_eq!(h.asked(), 0);
    }
}
