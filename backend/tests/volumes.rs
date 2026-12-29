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
        novel: false,
        ..Manga::default()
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
        novel: false,
        ..Manga::default()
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
        novel: false,
        ..Manga::default()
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
    assert_eq!(first.hardcover_id, Some(813620));
    assert_eq!(first.year, Some(1990));
    assert!(first
        .cover
        .as_deref()
        .is_some_and(|c| c.starts_with("/hardcover/editions/30823333/")));
    // Each volume has a cover of its own.
    assert_ne!(berserk.books[0].cover, berserk.books[1].cover);

    // In its own series the Deluxe Edition's first book is place 1, and
    // the box of all eleven is not.
    let deluxe = &sets[1];
    assert_eq!(deluxe.books[0].name, "Berserk Deluxe Edition, Vol. 1");
    assert_eq!(deluxe.books[0].hardcover_id, Some(584889));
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
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use axum::body::Body;
    use axum::extract::{Query, State};
    use axum::http::{Request, StatusCode};
    use axum::routing::{get, post};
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
            if name.eq_ignore_ascii_case("invincible") {
                let doc = |id: i64, name: &str| json!({ "id": id, "name": name, "author_name": "Robert Kirkman", "readers_count": 100, "books_count": 25 });
                let docs = json!([
                    doc(5194, "Invincible (Collected Editions)"),
                    doc(14911, "Invincible (Single Issues)"),
                ]);
                json!({ "search": results(&docs) })
            } else {
                json!({ "search": results(&recorded("series-search")[name]) })
            }
        } else if query.contains("FrogSeriesSets") {
            let wanted: Vec<i64> = asked["ids"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_i64)
                .collect();
            let (manga, comics) = (recorded("series-sets"), recorded("comic-sets"));
            // The comics' recording first: the manga's holds three books of
            // Invincible, as a namesake.
            let series: Vec<Value> = wanted
                .iter()
                .filter_map(|id| {
                    [&comics, &manga]
                        .into_iter()
                        .filter_map(|r| r["series"].as_array())
                        .flatten()
                        .find(|s| s["id"].as_i64() == Some(*id))
                        .cloned()
                })
                .collect();
            json!({ "series": series })
        } else {
            json!({})
        };
        Json(json!({ "data": data }))
    }

    /// The answer for a title with nothing to list.
    fn none() -> Value {
        json!({ "pending": false, "sets": [], "novels": [], "edition": 0 })
    }

    /// Wikipedia with one page, a list of Berserk's five volumes of ten
    /// chapters, slow enough that others ask while it is being read; or one
    /// that asks to be left alone.
    async fn wikipedia(
        State(wiki): State<Wiki>,
        Query(asked): Query<HashMap<String, String>>,
    ) -> Result<Json<Value>, StatusCode> {
        wiki.calls.fetch_add(1, Ordering::SeqCst);
        if wiki.busy {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        let title = "List of Berserk chapters";
        let mut pages = Vec::new();
        if asked["titles"].split('|').any(|t| t == title) {
            let mut text =
                String::from("The manga ''[[Berserk (manga)|Berserk]]'' is by Kentaro Miura.\n");
            for volume in 1..=5 {
                let first = (volume - 1) * 10 + 1;
                let names: String = (0..10).map(|n| format!("# \"Name {n}\"\n")).collect();
                text += &format!(
                    "{{{{Graphic novel list\n | VolumeNumber = {volume}\n | OriginalRelDate = May 1, 2001\n | ChapterList = {{{{Numbered list|start={first}\n|{}}}}}\n}}}}\n",
                    names.replace("# ", "|").trim_start_matches('|')
                );
            }
            pages.push(json!({
                "title": title,
                "revisions": [{ "slots": { "main": { "content": text } } }]
            }));
        }
        Ok(Json(json!({ "query": { "pages": pages } })))
    }

    #[derive(Clone, Default)]
    struct Wiki {
        calls: Arc<AtomicUsize>,
        busy: bool,
    }

    struct Harness {
        state: AppState,
        calls: Arc<AtomicUsize>,
        _dir: tempfile::TempDir,
    }

    impl Harness {
        /// A Frog with Hardcover's key, or without one.
        async fn new(with_key: bool) -> Self {
            Self::beside(with_key, "http://127.0.0.1:9".into()).await
        }

        /// One that reads chapter lists from `wiki`.
        async fn with_lists(wiki: &Wiki) -> Self {
            let app = Router::new()
                .route("/w", get(wikipedia))
                .with_state(wiki.clone());
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}/w", listener.local_addr().unwrap());
            tokio::spawn(async move { axum::serve(listener, app).await });
            let h = Self::beside(true, url).await;
            // AniList's Berserk as a page once read it: chapter lists are
            // read only for a manga whose own record is at hand.
            let media = json!({
                "id": 30002, "type": "MANGA", "format": "MANGA", "status": "RELEASING",
                "title": { "english": "Berserk", "romaji": "Berserk", "native": "ベルセルク" },
                "startDate": { "year": 1989, "month": 8, "day": 25 }, "countryOfOrigin": "JP",
                "staff": { "edges": [{
                    "role": "Story & Art",
                    "node": { "id": 96868, "name": { "full": "Kentarou Miura" } }
                }] }
            });
            sqlx::query("INSERT INTO tmdb_cache (cache_key, body, fetched_at, expires_at) VALUES ('anilist:media:5:30002', ?, '2026-12-01T00:00:00Z', '2099-01-01T00:00:00Z')")
                .bind(frog::tmdb::pack(&media))
                .execute(&h.state.pool)
                .await
                .unwrap();
            sqlx::query("INSERT INTO title_external (title_id, provider, external_id, is_primary, added_at) VALUES (9001, 'anilist', '30002', 1, '2026-12-01T00:00:00Z')")
                .execute(&h.state.pool)
                .await
                .unwrap();
            h
        }

        async fn beside(with_key: bool, wikipedia_url: String) -> Self {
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
                    wikipedia_url,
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
            self.send("GET", path, None, Value::Null).await
        }

        /// The answer once nothing is being looked up behind it.
        async fn settled(&self, path: &str, cookie: Option<&str>) -> Value {
            for _ in 0..60 {
                let (status, body) = self.send("GET", path, cookie, Value::Null).await;
                assert_eq!(status, StatusCode::OK, "{body}");
                if body["pending"] != json!(true) {
                    return body;
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
            panic!("{path} stayed pending");
        }

        /// A session for an account of its own.
        async fn sign_in(&self, name: &str) -> String {
            let user: (i64,) = sqlx::query_as(
                "INSERT INTO app_user (username, password_hash, created_at) VALUES (?, 'x', '2026-12-01T00:00:00Z') RETURNING id",
            )
            .bind(name)
            .fetch_one(&self.state.pool)
            .await
            .unwrap();
            let token = frog::auth::create_session(&self.state.pool, user.0, 7, None)
                .await
                .unwrap();
            format!("frog_session={token}")
        }

        async fn send(
            &self,
            method: &str,
            path: &str,
            cookie: Option<&str>,
            body: Value,
        ) -> (StatusCode, Value) {
            let mut req = Request::builder()
                .method(method)
                .uri(path)
                .header("content-type", "application/json");
            if let Some(cookie) = cookie {
                req = req.header("cookie", cookie);
            }
            let req = req.body(Body::from(body.to_string())).unwrap();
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
        let body = h.settled("/api/t/9001/volumes", None).await;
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
        // The series by name, who made it (their other printings), the books and
        // the novels: four calls, then none.
        assert_eq!(h.asked(), 4);
        let again = h.settled("/api/t/9001/volumes", None).await;
        assert_eq!(again, body);
        assert_eq!(h.asked(), 4);

        // A film of the same name has no volumes, and Hardcover is not asked.
        let (status, body) = h.get("/api/t/9002/volumes").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, none());
        assert_eq!(h.asked(), 4);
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
        assert_eq!(body, none());
        assert_eq!(h.asked(), 0);
    }

    #[tokio::test]
    async fn eight_readers_at_once_read_the_chapter_lists_once() {
        let wiki = Wiki::default();
        let h = Harness::with_lists(&wiki).await;
        let path = "/api/t/9001/volumes";
        let ask = || h.settled(path, None);
        let all = tokio::join!(ask(), ask(), ask(), ask(), ask(), ask(), ask(), ask());
        let volume = |body: &Value| body["sets"][0]["books"][1]["chapters"].clone();
        assert_eq!(volume(&all.0), json!([11, 20]), "{}", all.0);
        assert_eq!(volume(&all.7), json!([11, 20]));
        // One look-up for all of them, then what it kept.
        let once = wiki.calls.load(Ordering::SeqCst);
        h.settled(path, None).await;
        assert_eq!(wiki.calls.load(Ordering::SeqCst), once);
        assert!(once <= 4, "{once} calls for one manga");
    }

    #[tokio::test]
    async fn a_busy_wikipedia_is_left_alone_and_the_books_still_list() {
        let wiki = Wiki {
            busy: true,
            ..Wiki::default()
        };
        let h = Harness::with_lists(&wiki).await;
        for _ in 0..3 {
            let body = h.settled("/api/t/9001/volumes", None).await;
            assert_eq!(
                body["sets"][0]["books"][0]["name"],
                json!("Berserk, Vol. 1")
            );
            assert!(body["sets"][0]["books"][0].get("chapters").is_none());
        }
        assert_eq!(wiki.calls.load(Ordering::SeqCst), 1);
    }

    /// Chapters finish the manga's own volumes; another printing's books
    /// only for the one account that says it reads that printing.
    #[tokio::test]
    async fn a_printing_is_followed_only_by_who_chose_it() {
        let wiki = Wiki::default();
        let h = Harness::with_lists(&wiki).await;
        let sets = h.settled("/api/t/9001/volumes", None).await["sets"].clone();
        assert_eq!(sets[0]["edition"], json!(0));
        assert_eq!(sets[0]["ticks"], json!(true));
        // What the Deluxe Edition's books hold is not said: ticked by hand.
        assert_eq!(sets[1]["name"], json!("Berserk Deluxe Edition"));
        assert_eq!(sets[1]["by_hand"], json!(true));
        assert_eq!(sets[0]["by_hand"], json!(false));
        assert!(sets[1]["books"][0].get("chapters").is_none());

        // Another printing, two volumes to a book.
        for (volume, first, last) in [(1, 1, 20), (2, 21, 40)] {
            sqlx::query("INSERT INTO manga_volume VALUES (9001, 77, ?, ?, ?)")
                .bind(volume)
                .bind(first)
                .bind(last)
                .execute(&h.state.pool)
                .await
                .unwrap();
        }
        sqlx::query("INSERT INTO manga_edition (title_id, edition, name) VALUES (9001, 77, 'Berserk Omnibus')")
            .execute(&h.state.pool)
            .await
            .unwrap();

        let (one, two) = (h.sign_in("one").await, h.sign_in("two").await);
        let follow = "/api/t/9001/edition";
        // One the manga has no such printing of is refused.
        let (status, _) = h
            .send("PUT", follow, Some(&one), json!({ "edition": 5 }))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        // Following one puts the manga in the library.
        let (status, body) = h
            .send("PUT", follow, Some(&one), json!({ "edition": 29179 }))
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        sqlx::query(
            "INSERT OR IGNORE INTO library_entry (user_id, title_id, status, added_at, updated_at)
             SELECT id, 9001, 'watching', '2026-12-01T00:00:00Z', '2026-12-01T00:00:00Z' FROM app_user",
        )
        .execute(&h.state.pool)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE library_entry SET progress = 25,
                    edition = CASE WHEN edition = 29179 THEN 77 ELSE 0 END",
        )
        .execute(&h.state.pool)
        .await
        .unwrap();

        let volume = |body: &Value| body["items"][0]["volume"].clone();
        let shelf = "/api/library?shelf=read";
        let (_, mine) = h.send("GET", shelf, Some(&one), Value::Null).await;
        assert_eq!(
            volume(&mine),
            json!({ "number": 1, "of": 2, "edition": "Berserk Omnibus" }),
            "{mine}"
        );
        let (_, theirs) = h.send("GET", shelf, Some(&two), Value::Null).await;
        assert_eq!(volume(&theirs), json!({ "number": 2, "of": 5 }));
        assert_eq!(
            h.settled("/api/t/9001/volumes", Some(&one)).await["edition"],
            json!(77)
        );
        assert_eq!(
            h.settled("/api/t/9001/volumes", Some(&two)).await["edition"],
            json!(0)
        );
    }

    /// The library shows the volume a reader is on, in the printing they
    /// read; the title keeps its own picture for everyone else.
    #[tokio::test]
    async fn the_cover_is_the_volume_its_reader_is_on() {
        let wiki = Wiki::default();
        let h = Harness::with_lists(&wiki).await;
        let sets = h.settled("/api/t/9001/volumes", None).await["sets"].clone();
        let cover = |set: usize, book: usize| sets[set]["books"][book]["cover"].clone();
        let end = |book: usize| sets[0]["books"][book]["chapters"][1].as_i64().unwrap();
        let me = h.sign_in("one").await;
        sqlx::query(
            "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at)
             SELECT id, 9001, 'planned', '2026-12-01T00:00:00Z', '2026-12-01T00:00:00Z'
               FROM app_user",
        )
        .execute(&h.state.pool)
        .await
        .unwrap();
        let shown = async |set: &'static str| {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE library_entry SET {set}"
            )))
            .execute(&h.state.pool)
            .await
            .unwrap();
            let shelf = "/api/library?shelf=read";
            let (_, mine) = h.send("GET", shelf, Some(&me), Value::Null).await;
            let (_, page) = h.send("GET", "/api/t/9001", Some(&me), Value::Null).await;
            let poster = mine["items"][0]["poster_path"].clone();
            assert_eq!(
                poster, page["item"]["poster_path"],
                "its page says the same"
            );
            poster
        };
        // On the watchlist it is the manga's own picture.
        let own = shown("status = 'planned'").await;
        assert!(own != cover(0, 0) && own != cover(0, 1), "{own}");
        assert_eq!(shown("status = 'watching'").await, cover(0, 0));
        // The first is read: the second takes its place.
        let first = Box::leak(format!("progress = {}", end(0)).into_boxed_str());
        assert_eq!(shown(first).await, cover(0, 1));
        // In another printing, read by hand, nothing says which book it is.
        let deluxe = Box::leak(format!("edition = {}", sets[1]["edition"]).into_boxed_str());
        assert_eq!(shown(deluxe).await, own);
        // All of it read: the first of that printing.
        assert_eq!(shown("status = 'completed'").await, cover(1, 0));
        let (_, everyones) = h.get("/api/t/9001").await;
        assert_eq!(everyones["item"]["poster_path"], own);
    }

    /// A manga nobody has listed the chapters of, read by its volumes alone:
    /// into the library, through it, and finished with the last.
    #[tokio::test]
    async fn volumes_ticked_by_hand_finish_the_manga() {
        let h = Harness::new(true).await;
        sqlx::query("UPDATE title SET tmdb_status = 'Ended', season_count = 3, episode_count = 30 WHERE id = 9001")
            .execute(&h.state.pool)
            .await
            .unwrap();
        let me = h.sign_in("one").await;
        let sets = h.settled("/api/t/9001/volumes", None).await["sets"].clone();
        assert_eq!(sets[0]["by_hand"], json!(true), "{sets}");

        let press = |volume: i64, read: bool| {
            let body = json!({ "edition": 0, "volume": volume, "read": read });
            h.send("PUT", "/api/t/9001/volume", Some(&me), body)
        };
        let (status, body) = press(1, true).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["before"], json!([]), "it was not in the library");
        assert_eq!(body["item"]["entry"]["status"], json!("watching"));
        assert_eq!(
            body["item"]["volume"],
            json!({ "number": 1, "of": 3, "by_hand": true })
        );
        let (_, home) = h.send("GET", "/api/home", Some(&me), Value::Null).await;
        assert_eq!(home["reading"][0]["item"]["id"], json!(9001), "{home}");

        // The last one, and so the manga.
        let (_, body) = press(3, true).await;
        assert_eq!(
            body["item"]["entry"]["status"],
            json!("completed"),
            "{body} {sets}"
        );
        let before = body["before"].clone();
        let (_, diary) = h.send("GET", "/api/diary", Some(&me), Value::Null).await;
        assert_eq!(diary["entries"][0]["volumes"], json!([1, 2, 3]), "{diary}");

        // Undo is as it was, volume and all.
        let undo = json!({ "action": "unmark", "entries": before });
        let (status, said) = h.send("POST", "/api/library/bulk", Some(&me), undo).await;
        assert_eq!(status, StatusCode::OK, "{said}");
        let shelf = "/api/library?shelf=read";
        let (_, mine) = h.send("GET", shelf, Some(&me), Value::Null).await;
        assert_eq!(mine["items"][0]["entry"]["status"], json!("watching"));
        assert_eq!(mine["items"][0]["volume"]["number"], json!(1), "{mine}");

        // Taken back from a finished one: reading again, the rest still read.
        press(3, true).await;
        let (_, body) = press(3, false).await;
        assert_eq!(body["item"]["entry"]["status"], json!("watching"));
        assert_eq!(body["item"]["volume"]["number"], json!(2), "{body}");
        // One it does not have is refused.
        assert_eq!(press(99, true).await.0, StatusCode::BAD_REQUEST);
    }

    /// The last volume finishes a manga by its chapters too, though it holds
    /// fewer than AniList counts.
    #[tokio::test]
    async fn the_last_volume_finishes_a_manga_known_by_its_chapters() {
        let wiki = Wiki::default();
        let h = Harness::with_lists(&wiki).await;
        let sets = h.settled("/api/t/9001/volumes", None).await["sets"].clone();
        let last = sets[0]["books"].as_array().unwrap().last().unwrap().clone();
        let place = last["position"].as_f64().unwrap() as i64;
        let end = last["chapters"][1].as_i64().unwrap();
        // The manga ends there, two chapters past its last volume.
        let key = "anilist:media:5:30002";
        let (kept,): (Vec<u8>,) = sqlx::query_as("SELECT body FROM tmdb_cache WHERE cache_key = ?")
            .bind(key)
            .fetch_one(&h.state.pool)
            .await
            .unwrap();
        let mut media = frog::tmdb::unpack(&kept).unwrap();
        media["status"] = json!("FINISHED");
        media["volumes"] = json!(place);
        media["chapters"] = json!(end + 2);
        sqlx::query("UPDATE tmdb_cache SET body = ? WHERE cache_key = ?")
            .bind(frog::tmdb::pack(&media))
            .bind(key)
            .execute(&h.state.pool)
            .await
            .unwrap();
        let me = h.sign_in("one").await;
        let body = json!({ "volume": place, "read": true });
        let (status, body) = h.send("PUT", "/api/t/9001/volume", Some(&me), body).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(
            body["item"]["entry"]["status"],
            json!("completed"),
            "{body} {sets}"
        );
        assert_eq!(body["item"]["watched_episodes"], json!(end + 2));
    }

    /// Volumes someone kept as books of their own become the manga, every
    /// one of them ticked and not only the first; a book that shares the
    /// name and is none of the manga's own stays a book.
    #[tokio::test]
    async fn volumes_kept_as_books_join_their_manga() {
        let h = Harness::new(true).await;
        let pool = &h.state.pool;
        sqlx::query("UPDATE title SET tmdb_status = 'Ended', season_count = 3, episode_count = 30, search_name = 'berserk' WHERE id = 9001")
            .execute(pool)
            .await
            .unwrap();
        h.sign_in("one").await;
        let sets = h.settled("/api/t/9001/volumes", None).await["sets"].clone();
        assert_eq!(sets[0]["by_hand"], json!(true), "{sets}");
        let mut kept: Vec<(i64, String)> = sets[0]["books"]
            .as_array()
            .unwrap()
            .iter()
            .take(3)
            .enumerate()
            .map(|(n, b)| (9101 + n as i64, b["hardcover_id"].to_string()))
            .collect();
        // A novel of the name with a volume word, which Hardcover does not
        // file under the manga.
        kept.push((9200, "987654321".into()));
        for (id, hardcover) in &kept {
            for sql in [
                "INSERT INTO title (id, kind, name, search_name, genres_json) VALUES (?, 'book', 'Berserk, Vol. 1', 'berserk, vol. 1', '[]')",
                "INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at) VALUES (1, ?, 'completed', '2026-12-01T00:00:00Z', '2026-12-01T00:00:00Z')",
            ] {
                sqlx::query(sql).bind(id).execute(pool).await.unwrap();
            }
            sqlx::query("INSERT INTO title_external (title_id, provider, external_id, is_primary, added_at) VALUES (?, 'hardcover', ?, 1, '2026-12-01T00:00:00Z')")
                .bind(id)
                .bind(hardcover)
                .execute(pool)
                .await
                .unwrap();
        }

        let count = |sql: &'static str| async move {
            sqlx::query_as::<_, (i64,)>(sql)
                .fetch_one(pool)
                .await
                .unwrap()
                .0
        };
        let ticked = "SELECT COUNT(*) FROM volume_read WHERE user_id = 1 AND title_id = 9001";
        let left = "SELECT COUNT(*) FROM library_entry WHERE user_id = 1 AND title_id IN (9101, 9102, 9103)";
        // A manga still being looked up waits for the next pass, as it
        // does for the worker, so the volumes go over in any order: the
        // third may be ticked before the first.
        for _ in 0..50 {
            frog::volumes::gather_strays(&h.state).await.unwrap();
            if count(left).await == 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert_eq!(
            count(left).await,
            0,
            "the volumes are no books of their own"
        );
        assert_eq!(count(ticked).await, 3, "each volume read is ticked");
        let finished = "SELECT COUNT(*) FROM library_entry WHERE user_id = 1 AND title_id = 9001 AND status = 'completed'";
        assert_eq!(count(finished).await, 1, "and the last finished the manga");
        let joined =
            "SELECT COUNT(*) FROM title WHERE id IN (9101, 9102, 9103) AND merged_into = 9001";
        assert_eq!(count(joined).await, 3);
        let novel = "SELECT COUNT(*) FROM library_entry l JOIN title t ON t.id = l.title_id
                      WHERE l.user_id = 1 AND l.title_id = 9200 AND l.status = 'completed'
                        AND t.merged_into IS NULL";
        assert_eq!(count(novel).await, 1, "a name alone joins nothing");
    }

    /// A Frog that keeps the comic Invincible, its 144 issues read before.
    async fn with_a_comic() -> Harness {
        let h = Harness::new(true).await;
        let pool = &h.state.pool;
        for sql in [
            "INSERT INTO title (id, kind, name, search_name, genres_json, tmdb_status, episode_count) VALUES (9300, 'comic', 'Invincible', 'invincible', '[]', 'Ended', 144)",
            "INSERT INTO title_external (title_id, provider, external_id, is_primary, added_at) VALUES (9300, 'metron', '2186', 1, '2026-12-01T00:00:00Z')",
        ] {
            sqlx::query(sql).execute(pool).await.unwrap();
        }
        let issues: Vec<Value> = (1..=144)
            .map(|n| json!({ "id": n, "number": n.to_string(), "issue": format!("Invincible (2003) #{n}") }))
            .collect();
        sqlx::query("INSERT INTO tmdb_cache (cache_key, body, fetched_at, expires_at) VALUES ('metron:issues:1:2186', ?, '2026-12-01T00:00:00Z', '2099-01-01T00:00:00Z')")
            .bind(frog::tmdb::pack(&json!(issues)))
            .execute(pool)
            .await
            .unwrap();
        h
    }

    #[tokio::test]
    async fn a_comics_volume_reads_the_issues_in_it() {
        let h = with_a_comic().await;
        let me = h.sign_in("one").await;
        let body = h.settled("/api/t/9300/volumes", Some(&me)).await;
        assert_eq!(body["sets"].as_array().unwrap().len(), 1, "{body}");
        assert_eq!(body["sets"][0]["edition"], json!(0));
        assert_eq!(body["sets"][0]["books"][5]["chapters"], json!([25, 30]));

        let press = |volume: i64, read: bool| {
            let body = json!({ "volume": volume, "read": read });
            h.send("PUT", "/api/t/9300/volume", Some(&me), body)
        };
        let (status, body) = press(6, true).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["item"]["watched_episodes"], json!(30));
        assert_eq!(body["item"]["entry"]["status"], json!("watching"));
        assert_eq!(
            body["item"]["volume"],
            json!({ "number": 6, "of": 25 }),
            "named by its number, not by Hardcover's series"
        );
        // An earlier one pressed again takes nothing back.
        assert_eq!(
            press(3, true).await.1["item"]["watched_episodes"],
            json!(30)
        );
        assert_eq!(
            press(6, false).await.1["item"]["watched_episodes"],
            json!(24)
        );
        let (_, body) = press(25, true).await;
        assert_eq!(body["item"]["entry"]["status"], json!("completed"));
        assert_eq!(body["item"]["watched_episodes"], json!(144));
    }

    /// A comic's volume kept as a book, or as a comic of its own, becomes
    /// the comic, read as far as that volume; a novel of the name does not.
    #[tokio::test]
    async fn volumes_kept_on_their_own_join_their_comic() {
        let h = with_a_comic().await;
        let pool = &h.state.pool;
        h.sign_in("one").await;
        h.settled("/api/t/9300/volumes", None).await;
        for (id, kind, name, hardcover) in [
            (9301, "comic", "Invincible, Vol. 1: Family Matters", 476461),
            (9302, "book", "Invincible, Vol. 2: Eight Is Enough", 1807432),
            (9303, "book", "Invincible, Vol. 1", 987654321),
        ] {
            sqlx::query("INSERT INTO title (id, kind, name, search_name, genres_json) VALUES (?, ?, ?, lower(?), '[]')")
                .bind(id).bind(kind).bind(name).bind(name)
                .execute(pool).await.unwrap();
            sqlx::query("INSERT INTO library_entry (user_id, title_id, status, added_at, updated_at) VALUES (1, ?, 'completed', '2026-12-01T00:00:00Z', '2026-12-01T00:00:00Z')")
                .bind(id).execute(pool).await.unwrap();
            sqlx::query("INSERT INTO title_external (title_id, provider, external_id, is_primary, added_at) VALUES (?, 'hardcover', ?, 1, '2026-12-01T00:00:00Z')")
                .bind(id).bind(hardcover.to_string()).execute(pool).await.unwrap();
        }
        // As for a manga above: one still being looked up waits for the
        // next pass.
        let mut kept: Vec<(i64, String, i64)> = Vec::new();
        for _ in 0..50 {
            frog::volumes::gather_strays(&h.state).await.unwrap();
            kept = sqlx::query_as(
                "SELECT title_id, status, progress FROM library_entry WHERE user_id = 1 ORDER BY title_id",
            )
            .fetch_all(pool)
            .await
            .unwrap();
            if kept.len() == 2 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert_eq!(kept.len(), 2, "{kept:?}");
        assert_eq!(kept[0], (9300, "watching".into(), 8));
        assert_eq!(kept[1].0, 9303);
        // Its address leads to the comic now.
        let (_, body) = h.get("/api/titles/hardcover/476461").await;
        assert_eq!(body["item"]["id"], json!(9300), "{body}");
    }

    /// Open Library being down costs a comic only what it would have added:
    /// Hardcover's volumes stand, and it is not asked again on every look.
    #[tokio::test]
    async fn a_comic_has_its_volumes_while_open_library_is_down() {
        let mut h = with_a_comic().await;
        let mut config = (*h.state.config).clone();
        config.books.openlibrary_url = "http://127.0.0.1:9".into();
        h.state.config = Arc::new(config);
        let mut body = Value::Null;
        for _ in 0..300 {
            body = h.get("/api/t/9300/volumes").await.1;
            if body["pending"] != json!(true) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert_ne!(body["pending"], json!(true), "{body}");
        assert_eq!(body["sets"][0]["books"].as_array().unwrap().len(), 25);
    }

    /// A volume is its manga, wherever it is asked for by name.
    #[tokio::test]
    async fn a_volume_is_never_a_book_of_its_own() {
        let h = Harness::new(true).await;
        sqlx::query("UPDATE title SET search_name = 'berserk'")
            .execute(&h.state.pool)
            .await
            .unwrap();
        let of =
            |name: &'static str, drawn| frog::volumes::manga_of_book(&h.state.pool, name, drawn);
        for name in [
            "Berserk, Vol. 1",
            "Berserk Deluxe Edition 3",
            "Berserk (2-in-1 Omnibus)",
        ] {
            assert_eq!(of(name, false).await.unwrap(), Some(9001), "{name}");
        }
        assert_eq!(of("Berserk", true).await.unwrap(), Some(9001));
        // Prose of the name, and another work, are books.
        assert_eq!(of("Berserk", false).await.unwrap(), None);
        assert_eq!(of("Berserk of Gluttony, Vol. 1", true).await.unwrap(), None);
    }
}
