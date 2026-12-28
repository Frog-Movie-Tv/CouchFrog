//! Hardcover: asked first for books when this Frog has its key.
//!
//! Hardcover is a reading tracker with a GraphQL API. Its search forgives
//! typos and knows series and a book's other titles, which Open Library's
//! does not, so with a key (`HARDCOVER_TOKEN`) a book is looked for here
//! first and on Open Library only when Hardcover finds nothing, fails or is
//! slow. Without a key this module is never reached.
//!
//! A book is Hardcover's book (`hardcover`, its number), in TMDB's shape
//! like Open Library's (`as_item`, `shape`), so the rest of Frog treats it
//! like any other title. Its ISBNs are kept beside it, so an import or an
//! Open Library search lands on the same title.
//!
//! It is asked for books only: comics are Metron's and manga AniList's
//! (`forms` tells them apart). One more thing is read from it: a manga's
//! volumes, which it keeps as the books of a series, shown only on the
//! manga's own page (`crate::volumes`, through `series_named` and
//! `series_sets` here).
//!
//! The API is in beta: Hardcover says it may change and that it may reset
//! keys. Every call that fails here falls back to Open Library, and the
//! cause is logged as `hardcover`.
//!
//! Its rules for a public site: no reviews, lists or anyone's library, only
//! totals named as Hardcover's (its average rating, its readers). Covers are
//! uploaded by its users, which is why the About page names who to write to
//! about a picture.

use std::time::Duration;

use chrono::Utc;
use reqwest::header::{RETRY_AFTER, USER_AGENT};
use serde_json::{json, Value};

use crate::clock::Stamp;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::timing::Timed;
use crate::tmdb::models::SearchItem;

pub mod forms;
pub mod pace;
pub mod places;

/// How long an answer is kept. Books change slowly.
const KEEP_DAYS: i64 = 7;

/// Results a search asks for.
const SEARCH_LIMIT: i64 = 40;

/// The longest a "slow down" is waited out before the call counts as failed
/// and Open Library is asked instead.
const LONGEST_WAIT: Duration = Duration::from_secs(3);

/// Hardcover's ratings at which its average means something.
const RATED_ENOUGH: i64 = 5;

/// Where Hardcover's authors start among person ids. Open Library's start
/// at a million million (`openlibrary::author_id`); Hardcover's past them.
const AUTHOR_BASE: i64 = 2_000_000_000_000;

fn fail(detail: impl Into<String>) -> AppError {
    AppError::Books(detail.into())
}

/// Whether this Frog asks Hardcover at all.
pub fn enabled(state: &AppState) -> bool {
    state.config.books.hardcover.is_some()
}

/// One GraphQL call, tried again once after a "slow down" or a server
/// error. Gives the answer's `data`. For what somebody waits on; the rest
/// goes through `post_behind`.
async fn post(state: &AppState, query: &str, variables: Value) -> AppResult<Value> {
    send(state, query, variables, true).await
}

/// `post` for work nobody waits on: it leaves room for a search (`pace`).
async fn post_behind(state: &AppState, query: &str, variables: Value) -> AppResult<Value> {
    send(state, query, variables, false).await
}

async fn send(state: &AppState, query: &str, variables: Value, hurried: bool) -> AppResult<Value> {
    let Some(key) = state.config.books.hardcover.as_ref() else {
        return Err(fail("Hardcover has no key here"));
    };
    let body = json!({ "query": query, "variables": variables });
    let mut last = String::from("no answer");
    for attempt in 0..2 {
        if !pace::turn(hurried).await {
            return Err(fail("Hardcover's last calls of the day are for searches"));
        }
        let res = match state
            .http
            .post(&key.api_url)
            .bearer_auth(&key.token)
            .header(USER_AGENT, crate::openlibrary::user_agent(state))
            .json(&body)
            .timed("hardcover")
            .await
        {
            Ok(res) => res,
            Err(e) => {
                last = e.without_url().to_string();
                continue;
            }
        };
        pace::heard(res.headers());
        let status = res.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            // A key that expired or was reset: books come from Open Library
            // until a new one is set.
            tracing::warn!(%status, "Hardcover refused the key; set a new HARDCOVER_TOKEN");
            return Err(fail(format!("Hardcover refused the key ({status})")));
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
            last = status.to_string();
            let wait = res
                .headers()
                .get(RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<u64>().ok())
                .map_or(Duration::from_secs(1), Duration::from_secs);
            if attempt == 0 && wait <= LONGEST_WAIT {
                tracing::info!(%status, ms = wait.as_millis() as u64, "Hardcover asked for a pause");
                tokio::time::sleep(wait).await;
                continue;
            }
            break;
        }
        if !status.is_success() {
            return Err(fail(format!("Hardcover answered {status}")));
        }
        let answer: Value = res
            .json()
            .await
            .map_err(|e| fail(format!("Hardcover: {}", e.without_url())))?;
        if let Some(first) = answer["errors"].as_array().and_then(|e| e.first()) {
            // Most often the API changed under Frog: a field was renamed.
            let message = first["message"].as_str().unwrap_or("an error");
            tracing::warn!(message, "Hardcover refused a query");
            return Err(fail(format!("Hardcover: {message}")));
        }
        return Ok(answer["data"].clone());
    }
    Err(fail(format!("Hardcover: {last}")))
}

/// What the shared cache keeps under `key`, while it lasts.
pub async fn kept(state: &AppState, key: &str) -> AppResult<Option<Value>> {
    let kept: Option<(Vec<u8>,)> =
        sqlx::query_as("SELECT body FROM tmdb_cache WHERE cache_key = ? AND expires_at > ?")
            .bind(format!("hardcover:{key}"))
            .bind(Utc::now().stamp())
            .fetch_optional(&state.pool)
            .await?;
    Ok(kept.and_then(|(b,)| crate::tmdb::unpack(&b)))
}

pub async fn keep(state: &AppState, key: &str, body: &Value) -> AppResult<()> {
    let now = Utc::now();
    sqlx::query(
        "INSERT INTO tmdb_cache (cache_key, body, fetched_at, expires_at) VALUES (?, ?, ?, ?)
         ON CONFLICT (cache_key) DO UPDATE SET
            body = excluded.body, fetched_at = excluded.fetched_at,
            expires_at = excluded.expires_at",
    )
    .bind(format!("hardcover:{key}"))
    .bind(crate::tmdb::pack(body))
    .bind(now.stamp())
    .bind((now + chrono::Duration::days(KEEP_DAYS)).stamp())
    .execute(&state.pool)
    .await?;
    Ok(())
}

// --- reading its answers ---------------------------------------------------------

/// A number Hardcover sends as a number or as text (its search does).
pub fn number(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
        .filter(|n| *n > 0)
}

/// A person's name as it was meant: some records carry "China MiÃ©ville
/// (author)", UTF-8 once read as Latin-1 with the credit left on.
fn person_name(name: &str) -> String {
    let name = name.strip_suffix("(author)").unwrap_or(name).trim();
    if !name.contains(['Ã', 'Â']) {
        return name.to_string();
    }
    let bytes: Option<Vec<u8>> = name.chars().map(|c| u8::try_from(c as u32).ok()).collect();
    bytes
        .and_then(|b| String::from_utf8(b).ok())
        .unwrap_or_else(|| name.to_string())
}

/// A field that is a list of names, or of objects that carry one under
/// `field`, as the names.
fn names_in(v: &Value, field: &str) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item.as_str().or_else(|| item[field].as_str()))
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .collect()
}

/// A cover address as an image path Frog serves (`images`): Hardcover's
/// pictures are on one host, so the path after it is enough.
pub fn cover_path(url: Option<&str>) -> Option<String> {
    let url = url?.trim();
    let after_scheme = url.split_once("://")?.1;
    let path = after_scheme.split_once('/')?.1;
    (!path.is_empty() && !path.contains("..")).then(|| format!("/hardcover/{path}"))
}

/// Hardcover's average, out of five, as TMDB's out of ten, when enough
/// people gave one.
fn score(rating: &Value, count: &Value) -> Option<f64> {
    let votes = count.as_i64().unwrap_or(0);
    rating
        .as_f64()
        .or_else(|| rating.as_str().and_then(|s| s.parse().ok()))
        .filter(|r| *r > 0.0 && votes >= RATED_ENOUGH)
        .map(|r| (r * 20.0).round() / 10.0)
}

/// A Hardcover author (its id) as a person id in Stats.
pub fn author_id(author: i64) -> i64 {
    -(AUTHOR_BASE + author)
}

/// A book from Hardcover's search as the listing rules read it.
fn as_book<'a>(doc: &'a Value, genres: &'a [String]) -> crate::literature::Book<'a> {
    crate::literature::Book {
        names: doc["title"].as_str().into_iter().collect(),
        authors: doc["author_names"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect(),
        subjects: genres.iter().map(String::as_str).collect(),
        publishers: Vec::new(),
        formats: Vec::new(),
        readers: doc["users_count"].as_i64().unwrap_or(0),
        rated: doc["ratings_count"].as_i64().unwrap_or(0),
        // Hardcover's search does not count editions.
        editions: 0,
    }
}

/// Under this many of Hardcover's readers a book with no rating there is a
/// record nobody uses.
const READ_AT_ALL: i64 = 2;

fn nobody_reads(doc: &Value) -> bool {
    doc["users_count"].as_i64().unwrap_or(0) < READ_AT_ALL
        && doc["ratings_count"].as_i64().unwrap_or(0) == 0
}

/// Whether a name is an audio drama's: "Fourth Wing (Part 1 of 2)
/// [Dramatized Adaptation]".
fn audio_drama(name: &str) -> bool {
    let name = name.to_lowercase();
    name.contains("dramatized adaptation")
        || name.contains("dramatised adaptation")
        || name.contains("full cast")
        || name.contains("audible original")
        || name.contains("audio drama")
}

/// Whether a book is someone else's summary of a book: "Sapiens" by "Book
/// Summary", "The Body Keeps the Score" by "Summary Station".
fn a_summary(name: &str, authors: &[String]) -> bool {
    let says = |t: &str| {
        let words = crate::text::words(t);
        words.iter().any(|w| w == "summary" || w == "summaries")
    };
    authors.iter().any(|a| says(a))
        || crate::text::words(name)
            .first()
            .is_some_and(|w| w == "summary")
}

/// A series' books in reading order, one for each place in it. Hardcover
/// lists every edition it holds under a series (translations, audio dramas,
/// box sets, a book 4 nobody has seen yet), so each place keeps its most
/// read book that is a real one with a cover.
fn series_books(listed: &Value) -> Vec<Value> {
    let mut out: Vec<(f64, i64, Value)> = Vec::new();
    for entry in listed.as_array().into_iter().flatten() {
        let book = &entry["book"];
        let (Some(position), Some(id), Some(name)) = (
            entry["position"].as_f64().filter(|p| *p > 0.0),
            number(&book["id"]),
            book["title"].as_str().map(crate::openlibrary::tidy),
        ) else {
            continue;
        };
        let Some(poster) = cover_path(book["cached_image"]["url"].as_str()) else {
            continue;
        };
        let readers = book["users_count"].as_i64().unwrap_or(0);
        if audio_drama(&name) || book["compilation"].as_bool() == Some(true) || readers < 1 {
            continue;
        }
        // A comic's issues are Metron's, under Comics.
        let roles: Vec<&str> = book["cached_contributors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["contribution"].as_str())
            .collect();
        if forms::issue_named(&name) || forms::drawn_credits(&roles, false) {
            continue;
        }
        let card = json!({
            "hardcover_id": id,
            "name": name,
            "position": position,
            "year": number(&book["release_year"]),
            "poster_path": poster,
        });
        match out.iter_mut().find(|(p, _, _)| *p == position) {
            Some(kept) if kept.1 < readers => *kept = (position, readers, card),
            Some(_) => {}
            None => out.push((position, readers, card)),
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, _, card)| card).collect()
}

/// Whether a series entry covers more than its own place: Hardcover marks
/// it (`compilation`), or writes the places out ("1-9" for *Invincible,
/// Compendium Vol. 1*, "4-5" for an Ultimate Collection it left unmarked).
pub fn spans(entry: &Value) -> bool {
    if entry["compilation"].as_bool() == Some(true) {
        return true;
    }
    let Some((from, to)) = entry["details"]
        .as_str()
        .and_then(|d| d.trim().split_once('-'))
    else {
        return false;
    };
    let number = |text: &str| text.trim().parse::<f64>().ok();
    matches!((number(from), number(to)), (Some(a), Some(b)) if b > a)
}

/// A book from Hardcover's search (a Typesense document) as a list item in
/// TMDB's shape, marked as Hardcover's.
pub fn as_item(doc: &Value) -> Option<Value> {
    let id = number(&doc["id"])?;
    let name = doc["title"]
        .as_str()
        .map(crate::openlibrary::tidy)
        .filter(|t| !t.is_empty())?;
    let series = &doc["featured_series"]["series"];
    let alone = series["primary_books_count"].as_i64() == Some(1);
    let name = whole_name(name, series, alone);
    let mut genres = names_in(&doc["genres"], "tag");
    genres.extend(names_in(&doc["tags"], "tag"));
    let authors: Vec<String> = names_in(&doc["author_names"], "name")
        .into_iter()
        .map(|a| person_name(&a))
        .fold(Vec::new(), |mut out, a| {
            if !out.contains(&a) && out.len() < 3 {
                out.push(a);
            }
            out
        });
    let novel = forms::novel(&forms::hit(doc));
    // Several books in one (an omnibus, a box set) are not one book, and an
    // audio drama of one, which Hardcover lists beside it, is not the book.
    let left_out = if doc["compilation"].as_bool() == Some(true) {
        Some(crate::literature::Why::Set)
    } else if doc["title"].as_str().is_some_and(audio_drama)
        || doc["series_names"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .any(audio_drama)
    {
        Some(crate::literature::Why::NotABook)
    } else if a_summary(&name, &authors) {
        Some(crate::literature::Why::Companion)
    } else {
        // A novel made from a manga carries the manga's subjects.
        crate::literature::not_literature(&as_book(doc, &genres))
            .filter(|why| {
                !(novel
                    && matches!(
                        why,
                        crate::literature::Why::Comic | crate::literature::Why::Manga
                    ))
            })
            .or_else(|| nobody_reads(doc).then_some(crate::literature::Why::Unread))
    };
    // The series it is filed under first, and its place there: what puts
    // a series' books in order when its name is what was typed.
    let series: Vec<Value> = doc["featured_series"]["series"]["name"]
        .as_str()
        .map(|name| json!({ "name": name, "place": doc["featured_series"]["position"].as_f64() }))
        .into_iter()
        .collect();
    Some(json!({
        "id": id,
        "media_type": "book",
        "source": "hardcover",
        "name": name,
        "release_date": number(&doc["release_year"]).map(|y| y.to_string()),
        "poster_path": cover_path(doc["image"]["url"].as_str()),
        "vote_average": score(&doc["rating"], &doc["ratings_count"]),
        "vote_count": doc["ratings_count"].as_i64(),
        "popularity": doc["users_count"].as_f64(),
        "authors": authors,
        "series": series,
        "left_out": left_out.map(crate::literature::Why::as_str),
        "novel": novel,
        "manga": novel
            || crate::quality::volume_of(&name).is_some()
            || forms::may_be_anilists(doc["book_category_id"].as_i64(), &genres),
    }))
}

/// The series a search's words name, by its Hardcover id: the featured
/// series of the best read book whose series answers the words whole or
/// from their start ("hunger games", "the hunger g"). Hardcover's search
/// answers by title, so for a series' name it lists the first book and
/// then guides and songbooks, never *Catching Fire*.
pub fn series_asked(docs: &[Value], term: &str) -> Option<i64> {
    docs.iter()
        .filter(|doc| doc["compilation"].as_bool() != Some(true) && forms::is_book(doc))
        .filter_map(|doc| {
            let series = &doc["featured_series"]["series"];
            let name = series["name"].as_str().filter(|n| !audio_drama(n))?;
            let close = crate::ranking::names(name, term);
            (close <= crate::text::Closeness::Starts
                && series["primary_books_count"].as_i64().unwrap_or(0) >= 2)
                .then(|| {
                    (
                        number(&series["id"]),
                        doc["users_count"].as_i64().unwrap_or(0),
                    )
                })
        })
        .max_by_key(|(_, readers)| *readers)
        .and_then(|(id, _)| id)
}

/// A series' books as search cards, one for each place in it: the most
/// read real book with a cover, as `series_books` picks them for a title's
/// page. Each carries the series and its place, so they list in order.
pub fn series_listed(data: &Value) -> Vec<SearchItem> {
    let series = &data["series"][0];
    let Some(series_name) = series["name"].as_str().filter(|n| !audio_drama(n)) else {
        return Vec::new();
    };
    let mut out: Vec<(f64, i64, Value)> = Vec::new();
    for entry in series["books"].as_array().into_iter().flatten() {
        let book = &entry["book"];
        let (Some(position), Some(id), Some(name)) = (
            entry["position"].as_f64().filter(|p| *p >= 0.0),
            number(&book["id"]),
            book["title"].as_str().map(crate::openlibrary::tidy),
        ) else {
            continue;
        };
        let Some(poster) = cover_path(book["cached_image"]["url"].as_str()) else {
            continue;
        };
        let readers = book["users_count"].as_i64().unwrap_or(0);
        if audio_drama(&name) || book["compilation"].as_bool() == Some(true) || readers < 1 {
            continue;
        }
        let roles: Vec<&str> = book["cached_contributors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["contribution"].as_str())
            .collect();
        if forms::issue_named(&name) || forms::drawn_credits(&roles, false) {
            continue;
        }
        let authors: Vec<&str> = book["cached_contributors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["contribution"].is_null() || c["contribution"].as_str() == Some("Author"))
            .filter_map(|c| c["author"]["name"].as_str())
            .take(3)
            .collect();
        let card = json!({
            "id": id,
            "media_type": "book",
            "source": "hardcover",
            "name": name,
            "release_date": number(&book["release_year"]).map(|y| y.to_string()),
            "poster_path": poster,
            "vote_average": score(&book["rating"], &book["ratings_count"]),
            "vote_count": book["ratings_count"].as_i64(),
            "popularity": readers as f64,
            "authors": authors,
            "series": [{ "name": series_name, "place": position }],
        });
        match out.iter_mut().find(|(p, _, _)| *p == position) {
            Some(kept) if kept.1 < readers => *kept = (position, readers, card),
            Some(_) => {}
            None => out.push((position, readers, card)),
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter()
        .filter_map(|(_, _, card)| SearchItem::from_value(&card, Some("book")))
        .collect()
}

/// The documents in a search answer, in its order. Its `results` are
/// Typesense's answer, sent as an object (or, once, as text).
///
/// A book search also asks for comics and manga by the same words
/// (`drawn`, `forms::DRAWN_ONLY`). A book in a series those are read in
/// more than its books is a comic's volume filed as a book: Saga's third
/// volume, Maus II, a Batman miniseries. A series of novels that holds a
/// few comic adaptations (Dune, The Witcher, A Song of Ice and Fire) is
/// read far more as books and keeps them.
pub fn documents(data: &Value) -> Vec<Value> {
    let books = hits(&data["search"]["results"]);
    let drawn = hits(&data["drawn"]["results"]);
    let readers_by_series = |docs: &[Value]| {
        let mut by: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();
        for doc in docs {
            for series in series_ids(doc) {
                *by.entry(series).or_default() += doc["users_count"].as_i64().unwrap_or(0).max(1);
            }
        }
        by
    };
    let (as_books, as_drawn) = (readers_by_series(&books), readers_by_series(&drawn));
    let a_comics = |series: &i64| {
        as_drawn.get(series).copied().unwrap_or(0) > as_books.get(series).copied().unwrap_or(0)
    };
    // A novel filed among the graphic ones comes from their side.
    let misfiled = drawn.iter().filter(|doc| forms::is_book(doc)).cloned();
    books
        .into_iter()
        .filter(|doc| forms::novel(&forms::hit(doc)) || !series_ids(doc).iter().any(a_comics))
        .chain(misfiled)
        .collect()
}

fn series_ids(doc: &Value) -> Vec<i64> {
    doc["series_ids"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(number)
        .collect()
}

/// The documents of one search's `results`.
fn hits(results: &Value) -> Vec<Value> {
    let parsed;
    let results = match results.as_str() {
        Some(text) => {
            parsed = serde_json::from_str::<Value>(text).unwrap_or(Value::Null);
            &parsed
        }
        None => results,
    };
    results["hits"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|hit| hit["document"].clone())
        .filter(|doc| doc.is_object())
        .collect()
}

/// Hardcover's documents as the cards a search lists, each book once:
/// books only, never a comic or manga (`forms`).
pub fn listed(docs: &[Value]) -> Vec<SearchItem> {
    let mut out: Vec<SearchItem> = Vec::new();
    for doc in docs.iter().filter(|doc| forms::is_book(doc)) {
        let Some(item) = as_item(doc).and_then(|v| SearchItem::from_value(&v, Some("book"))) else {
            continue;
        };
        if !out.iter().any(|o| o.same_as(&item)) {
            out.push(item);
        }
    }
    out
}

/// The graphic novels among search documents, as comics' cards.
pub fn graphic_novels(docs: &[Value]) -> Vec<SearchItem> {
    let mut out: Vec<SearchItem> = Vec::new();
    for doc in docs.iter().filter(|d| forms::graphic_novel(&forms::hit(d))) {
        let Some(item) = as_item(doc).and_then(|v| SearchItem::from_value(&v, Some("comic")))
        else {
            continue;
        };
        // What leaves a comic out of Books is no reason here; an audio
        // drama or a summary of one still is.
        let mut item = item;
        if matches!(item.left_out.as_deref(), Some("not-a-book" | "companion")) {
            continue;
        }
        item.left_out = None;
        if !out.iter().any(|o| o.same_as(&item)) {
            out.push(item);
        }
    }
    out
}

/// A search document's book id.
pub fn doc_id(doc: &Value) -> Option<i64> {
    number(&doc["id"])
}

/// The series a graphic novel is one volume of, by its id, when Hardcover
/// counts two or more in it.
pub fn volume_in(doc: &Value) -> Option<i64> {
    let series = &doc["featured_series"]["series"];
    (series["primary_books_count"].as_i64().unwrap_or(0) >= 2)
        .then(|| number(&series["id"]))
        .flatten()
}

/// Whether a contribution is for making the work: a manga's is often filed
/// under "Creator" or "Mangaka", and beside it whoever brought it over.
fn made(contribution: Option<&str>) -> bool {
    let Some(role) = contribution else {
        return true;
    };
    let words = crate::text::words(role);
    let has = |of: &[&str]| words.iter().any(|w| of.contains(&w.as_str()));
    has(&[
        "author",
        "writer",
        "artist",
        "illustrator",
        "creator",
        "mangaka",
        "story",
        "art",
        "penciller",
        "cartoonist",
    ]) && !has(&["cover", "translator", "letterer", "editor", "assistant"])
}

/// Who wrote and drew a book, from the contributors kept with it.
fn makers_of(book: &Value) -> Vec<(Option<i64>, String)> {
    let mut out: Vec<(Option<i64>, String)> = Vec::new();
    for c in book["cached_contributors"].as_array().into_iter().flatten() {
        let name = c["author"]["name"].as_str().map(str::trim).unwrap_or("");
        if made(c["contribution"].as_str())
            && !name.is_empty()
            && !out.iter().any(|(_, n)| n == name)
        {
            out.push((number(&c["author"]["id"]), name.to_string()));
        }
    }
    out.truncate(4);
    out
}

/// A comic series' volumes, first to last, when Hardcover holds all of it:
/// every place from 1 to the last with a volume that came out in English,
/// has a cover and was read by someone. `None` for one with a gap, which
/// nobody could finish, and for a series that is not drawn (novels with one
/// comic among them) or is a manga, which is AniList's.
pub fn whole_series(series: &Value) -> Option<Vec<&Value>> {
    let last = series["primary_books_count"].as_i64().filter(|n| *n >= 2)?;
    let entries = series["books"].as_array()?;
    let mut volumes = Vec::new();
    let mut drawn = 0;
    for place in 1..=last {
        let entry = entries
            .iter()
            .filter(|e| e["position"].as_f64() == Some(place as f64))
            .filter(|e| {
                let book = &e["book"];
                book["editions"].as_array().is_some_and(|e| !e.is_empty())
                    && number(&book["canonical_id"]).is_none()
                    && cover_path(book["cached_image"]["url"].as_str()).is_some()
                    && !book["title"].as_str().is_none_or(audio_drama)
            })
            .max_by_key(|e| {
                let book = &e["book"];
                let alone = !spans(e) && book["compilation"].as_bool() != Some(true);
                (alone, book["users_count"].as_i64().unwrap_or(0))
            })?;
        let genres = names_in(&entry["book"]["cached_tags"], "tag");
        match forms::kind(&forms::Hit {
            names: vec![entry["book"]["title"].as_str()?, series["name"].as_str()?],
            genres: genres.iter().map(String::as_str).collect(),
            category: entry["book"]["book_category_id"].as_i64(),
            ..forms::Hit::default()
        }) {
            forms::Kind::Manga => return None,
            forms::Kind::Comic => drawn += 1,
            forms::Kind::Prose => {}
        }
        volumes.push(entry);
    }
    (drawn * 2 >= last).then_some(volumes)
}

/// A comic series' name without what says which printing it is: "Paper Girls
/// (Single Issues)", "The Sandman TPBs".
pub fn without_printing(name: &str) -> &str {
    let name = name.split(" (").next().unwrap_or(name).trim();
    name.strip_suffix(" TPBs").unwrap_or(name)
}

/// The name of a book that is all of its series, without the number that
/// makes it look like the first of several: "Upgrade Soul, Vol. 1" is the
/// whole of *Upgrade Soul*.
fn whole_name(name: String, series: &Value, alone: bool) -> String {
    let Some(of) = series["name"].as_str().map(str::trim) else {
        return name;
    };
    let first = name.strip_prefix(of).is_some_and(|rest| {
        let rest = rest.trim_start_matches([',', ':', ' ']).to_lowercase();
        matches!(
            rest.as_str(),
            "vol. 1" | "vol 1" | "volume 1" | "book 1" | "#1"
        )
    });
    if alone && first {
        of.to_string()
    } else {
        name
    }
}

/// A whole comic series as its search card.
pub fn comic_card(series: &Value) -> Option<SearchItem> {
    let volumes = whole_series(series)?;
    let first = &volumes.first()?["book"];
    SearchItem::from_value(
        &json!({
            "id": number(&series["id"])?,
            "source": "hardcover-series",
            "name": series["name"]
                .as_str()
                .map(|n| crate::openlibrary::tidy(without_printing(n)))?,
            "release_date": first["release_date"].as_str(),
            "poster_path": cover_path(first["cached_image"]["url"].as_str()),
            "popularity": volumes.iter().filter_map(|v| v["book"]["users_count"].as_f64())
                .fold(0.0, f64::max),
            "authors": makers_of(first).into_iter().map(|(_, n)| n).collect::<Vec<_>>(),
        }),
        Some("comic"),
    )
}

/// A whole comic series' volumes as a comic's page lists them.
pub fn comic_volumes(series: &Value) -> Vec<Value> {
    whole_series(series)
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .filter_map(|(at, entry)| {
            let book = &entry["book"];
            Some(json!({
                "id": number(&book["id"])?,
                "place": at + 1,
                "number": (at + 1).to_string(),
                "name": book["title"].as_str().map(crate::openlibrary::tidy),
                "cover_date": book["release_date"].as_str(),
                "store_date": Value::Null,
                "image": cover_path(book["cached_image"]["url"].as_str()),
            }))
        })
        .collect()
}

/// Years since its last volume after which a comic series counts as
/// finished, when Hardcover does not say.
const QUIET_YEARS: i64 = 4;

/// A whole comic series in the shape of a TMDB detail answer.
fn comic_shape(series: &Value, this_year: i64) -> Option<Value> {
    let volumes = whole_series(series)?;
    let id = number(&series["id"])?;
    let books: Vec<&Value> = volumes.iter().map(|v| &v["book"]).collect();
    let first = books.first()?;
    let mut dates: Vec<&str> = books
        .iter()
        .filter_map(|b| b["release_date"].as_str())
        .collect();
    dates.sort_unstable();
    let last_year = dates
        .last()
        .and_then(|d| d.get(..4))
        .and_then(|y| y.parse::<i64>().ok());
    let over = series["is_completed"].as_bool() == Some(true)
        || last_year.is_none_or(|y| this_year - y > QUIET_YEARS);
    let mut subjects: Vec<String> = Vec::new();
    for book in &books {
        for genre in names_in(&book["cached_tags"], "tag") {
            if !subjects.contains(&genre) {
                subjects.push(genre);
            }
        }
    }
    let genres: Vec<Value> = crate::openlibrary::subjects::genres(&subjects)
        .into_iter()
        .take(4)
        .enumerate()
        .map(|(i, g)| json!({ "id": i, "name": g }))
        .collect();
    let votes: i64 = books
        .iter()
        .filter_map(|b| b["ratings_count"].as_i64())
        .sum();
    let sum: f64 = books
        .iter()
        .filter_map(|b| Some(b["rating"].as_f64()? * b["ratings_count"].as_f64()?))
        .sum();
    let makers = makers_of(first);
    let about = [&series["description"], &first["description"]]
        .into_iter()
        .find_map(|d| d.as_str().map(str::trim).filter(|d| !d.is_empty()));
    Some(json!({
        "id": id,
        "source": "hardcover-series",
        "name": series["name"].as_str().map(crate::openlibrary::tidy)?,
        "original_name": Value::Null,
        "overview": about,
        "poster_path": cover_path(first["cached_image"]["url"].as_str()),
        "first_air_date": dates.first(),
        "last_air_date": dates.last(),
        "status": if over { "Ended" } else { "Returning Series" },
        "genres": genres,
        "vote_average": score(&json!(sum / (votes.max(1) as f64)), &json!(votes)),
        "vote_count": votes,
        "number_of_episodes": books.len(),
        "credits": { "cast": [], "crew": [] },
        "created_by": makers
            .iter()
            .filter_map(|(id, name)| Some(json!({ "id": author_id((*id)?), "name": name })))
            .collect::<Vec<_>>(),
        "authors": makers.iter().map(|(_, n)| n.clone()).collect::<Vec<_>>(),
        "series_type": "Volumes",
    }))
}

/// Whether a book's own row says graphic novel (`forms::graphic_novel`).
fn drawn_row(book: &Value) -> bool {
    let tags = &book["cached_tags"];
    let mut genres = names_in(&tags["Genre"], "tag");
    genres.extend(names_in(&tags["Tag"], "tag"));
    forms::graphic_novel(&forms::Hit {
        names: book["title"]
            .as_str()
            .into_iter()
            .chain(book["featured_book_series"]["series"]["name"].as_str())
            .collect(),
        genres: genres.iter().map(String::as_str).collect(),
        category: book["book_category_id"].as_i64(),
        audiobook: !book["default_audio_edition_id"].is_null(),
        ..forms::Hit::default()
    })
}

/// A Hardcover book (one row of its `books`) in the shape of a TMDB detail
/// answer, as `openlibrary::shape` makes one.
pub fn shape(book: &Value) -> Option<Value> {
    let id = number(&book["id"])?;
    let name = book["title"]
        .as_str()
        .map(crate::openlibrary::tidy)
        .filter(|t| !t.is_empty())?;
    let series = &book["featured_book_series"]["series"];
    // Its translations stand in the same place.
    let alone = series["books"].as_array().is_some_and(|books| {
        !books.is_empty() && books.iter().all(|b| b["position"].as_f64() == Some(1.0))
    });
    let name = whole_name(name, series, alone);
    // Who wrote it: the contributions marked as the author's, else the
    // contributors Hardcover keeps with the book.
    let mut authors: Vec<(Option<i64>, String)> = Vec::new();
    let from_contributions = book["contributions"].as_array().into_iter().flatten();
    let from_cache = book["cached_contributors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["contribution"].is_null() || c["contribution"].as_str() == Some("Author"));
    for c in from_contributions.chain(from_cache) {
        let author = &c["author"];
        let Some(name) = author["name"]
            .as_str()
            .map(str::trim)
            .filter(|n| !n.is_empty())
        else {
            continue;
        };
        if !authors.iter().any(|(_, n)| n == name) {
            authors.push((number(&author["id"]), name.to_string()));
        }
    }
    // Nobody filed as its author: whoever else made it.
    if authors.is_empty() {
        authors = makers_of(book);
    }
    // Its genres, as Frog's (`openlibrary::subjects::genres` reads any
    // free-text subject).
    let tags = &book["cached_tags"];
    let mut subjects = names_in(&tags["Genre"], "tag");
    subjects.extend(names_in(&tags["Tag"], "tag"));
    let genres: Vec<Value> = crate::openlibrary::subjects::genres(&subjects)
        .into_iter()
        .enumerate()
        .map(|(i, g)| json!({ "id": i, "name": g }))
        .collect();
    let edition = &book["default_physical_edition"];
    let mut isbns: Vec<String> = Vec::new();
    let listed = edition["isbn_13"].as_str().into_iter().chain(
        book["editions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| e["isbn_13"].as_str()),
    );
    for isbn in listed.filter_map(crate::openlibrary::isbn13) {
        if !isbns.contains(&isbn) {
            isbns.push(isbn);
        }
    }
    let series = &book["featured_book_series"];
    let series = series["series"]["name"].as_str().map(|name| {
        json!({
            "name": name,
            "position": series["position"].as_f64(),
            "books": series_books(&series["series"]["books"]),
        })
    });
    let release = book["release_date"]
        .as_str()
        .filter(|d| d.len() >= 4)
        .map(str::to_string)
        .or_else(|| number(&book["release_year"]).map(|y| y.to_string()));
    // A graphic novel is a comic of one issue: itself.
    let comic = drawn_row(book);
    Some(json!({
        "id": id,
        "source": "hardcover",
        "comic": comic,
        // It may be a manga's volume or a light novel, which AniList has.
        "manga": crate::quality::volume_of(&name).is_some()
            || forms::may_be_anilists(book["book_category_id"].as_i64(), &subjects),
        "number_of_episodes": comic.then_some(1),
        "series_type": comic.then_some("Graphic novel"),
        "name": name,
        "original_name": Value::Null,
        "overview": book["description"].as_str().map(str::trim).filter(|d| !d.is_empty()),
        "poster_path": cover_path(book["cached_image"]["url"].as_str()),
        "release_date": release,
        // Published: a book that is out is finished, for `release::counted_status`.
        "status": "Ended",
        "genres": genres,
        "vote_average": score(&book["rating"], &book["ratings_count"]),
        "vote_count": book["ratings_count"].as_i64(),
        "number_of_pages": number(&book["pages"]).or_else(|| number(&edition["pages"])),
        "credits": { "cast": [], "crew": [] },
        "created_by": authors
            .iter()
            .filter_map(|(id, name)| Some(json!({ "id": author_id((*id)?), "name": name })))
            .collect::<Vec<_>>(),
        "authors": authors.iter().map(|(_, n)| n.clone()).collect::<Vec<_>>(),
        "isbns": isbns,
        "editions": book["editions_count"].as_i64(),
        "publisher": edition["publisher"]["name"].as_str().map(str::trim).filter(|p| !p.is_empty()),
        "series": series,
        "hardcover_slug": book["slug"].as_str(),
        "canonical_id": number(&book["canonical_id"]),
    }))
}

// --- calls -------------------------------------------------------------------------

/// `named` asks for the words as one phrase, in quotes: a name of small
/// words repeated, *The City & the City*, drowns in every book of a city.
const SEARCH: &str =
    "query FrogSearch($q: String!, $p: String!, $n: Int!, $f: String!, $g: String!) {
  search(query: $q, query_type: \"Book\", per_page: $n, page: 1, filter_by: $f) { results }
  named: search(query: $p, query_type: \"Book\", per_page: 6, page: 1, filter_by: $f) { results }
  drawn: search(query: $q, query_type: \"Book\", per_page: $n, page: 1, filter_by: $g) { results }
}";

/// What a list asks of each book: enough to tell what it is and draw it.
macro_rules! listed_fields {
    () => {
        "id title release_year users_count ratings_count rating compilation
         book_category_id default_audio_edition_id cached_tags(path: \"Genre\")
         cached_image cached_contributors
         featured_book_series { position series { id name primary_books_count } }"
    };
}

const TRENDING: &str = "query FrogTrending($from: date!, $to: date!) {
  books_trending(from: $from, to: $to, limit: 100, offset: 0) { ids error }
}";

const LISTED: &str = concat!(
    "query FrogListed($ids: [Int!]!) {
  books(where: {id: {_in: $ids}, canonical_id: {_is_null: true}}) { ",
    listed_fields!(),
    " } }"
);

const DRAWN_MOST_READ: &str = concat!(
    "query FrogDrawnMostRead($category: Int!, $n: Int!) {
  books(where: {book_category_id: {_eq: $category}, canonical_id: {_is_null: true}},
    order_by: {users_count: desc}, limit: $n) { ",
    listed_fields!(),
    " } }"
);

/// A book of a list (`listed_fields`) as the document its search gives, so
/// both are read by the same rules.
fn as_document(book: &Value) -> Value {
    let credits = || book["cached_contributors"].as_array().into_iter().flatten();
    let authors: Vec<&Value> = credits()
        .filter(|c| matches!(c["contribution"].as_str(), None | Some("Author" | "Writer")))
        .map(|c| &c["author"]["name"])
        .collect();
    let roles: Vec<&str> = credits()
        .filter_map(|c| c["contribution"].as_str())
        .collect();
    let series = &book["featured_book_series"];
    json!({
        "id": book["id"],
        "title": book["title"],
        "release_year": book["release_year"],
        "users_count": book["users_count"],
        "ratings_count": book["ratings_count"],
        "rating": book["rating"],
        "compilation": book["compilation"],
        "book_category_id": book["book_category_id"],
        "has_audiobook": !book["default_audio_edition_id"].is_null(),
        "genres": names_in(&book["cached_tags"], "tag"),
        "author_names": authors,
        "contribution_types": roles,
        "image": { "url": book["cached_image"]["url"] },
        "series_names": series["series"]["name"].as_str().into_iter().collect::<Vec<_>>(),
        "featured_series": series,
    })
}

/// The books Hardcover's readers are on this week, most first, for Books
/// before anything is typed. The list is the day's, asked once.
pub async fn trending(state: &AppState) -> AppResult<Vec<SearchItem>> {
    static ASKING: crate::turns::Turns = crate::turns::Turns::new();
    let today = Utc::now().date_naive();
    let key = format!("trending:1:{today}");
    let _turn = ASKING.take(&key).await;
    let docs = match kept(state, &key).await? {
        Some(docs) => docs,
        None => {
            let from = today - chrono::Duration::days(7);
            let dates = json!({ "from": from.to_string(), "to": today.to_string() });
            let ids = post(state, TRENDING, dates).await?["books_trending"]["ids"].take();
            let books = post(state, LISTED, json!({ "ids": ids })).await?;
            let books = books["books"].as_array().cloned().unwrap_or_default();
            let docs: Vec<Value> = ids
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|id| books.iter().find(|b| b["id"] == *id))
                .map(as_document)
                .collect();
            let docs = json!(docs);
            keep(state, &key, &docs).await?;
            docs
        }
    };
    Ok(listed(docs.as_array().map_or(&[], Vec::as_slice)))
}

/// The graphic novels Hardcover's readers keep most, as search documents,
/// manga among them; for Comics before anything is typed.
pub async fn most_read_drawn(state: &AppState) -> AppResult<Vec<Value>> {
    let key = "drawn-most-read:1";
    let docs = match kept(state, key).await? {
        Some(docs) => docs,
        None => {
            let asked = json!({ "category": forms::GRAPHIC_NOVEL, "n": 200 });
            let found = post(state, DRAWN_MOST_READ, asked).await?;
            let books = found["books"].as_array().into_iter().flatten();
            let docs = json!(books.map(as_document).collect::<Vec<_>>());
            keep(state, key, &docs).await?;
            docs
        }
    };
    Ok(docs.as_array().cloned().unwrap_or_default())
}

const BOOK: &str = "query FrogBook($id: Int!) {
  books(where: {id: {_eq: $id}}, limit: 1) {
    id title subtitle slug description release_date release_year pages rating
    ratings_count users_count editions_count compilation canonical_id book_category_id
    default_audio_edition_id cached_image cached_tags cached_contributors
    contributions(where: {contributor_role: {slug: {_eq: \"author\"}}}) { author { id name } }
    featured_book_series { position series { name
      books: book_series(where: {position: {_is_null: false}},
        order_by: [{position: asc}, {book: {users_count: desc}}], limit: 80) {
        position book { id title release_year users_count compilation cached_image } } } }
    default_physical_edition { isbn_13 pages publisher { name } }
    editions(where: {isbn_13: {_is_null: false}}, order_by: {users_count: desc}, limit: 20) { isbn_13 }
  }
}";

const SERIES: &str = "query FrogSeries($id: Int!) {
  series(where: {id: {_eq: $id}}, limit: 1) {
    id name
    books: book_series(where: {position: {_is_null: false}},
      order_by: [{position: asc}, {book: {users_count: desc}}], limit: 120) {
      position book { id title release_year users_count ratings_count rating compilation
        cached_image cached_contributors } }
  }
}";

fn search_key(term: &str) -> String {
    format!("search:5:{term}")
}

fn series_key(id: i64) -> String {
    format!("series:1:{id}")
}

/// A series' books, asked or from the last week's answer; with `kept_only`
/// never asked, and `None` when Hardcover has not said yet.
pub async fn series(state: &AppState, id: i64, kept_only: bool) -> AppResult<Option<Value>> {
    if let Some(data) = kept(state, &series_key(id)).await? {
        return Ok(Some(data));
    }
    if kept_only {
        return Ok(None);
    }
    let data = post(state, SERIES, json!({ "id": id })).await?;
    keep(state, &series_key(id), &data).await?;
    Ok(Some(data))
}

/// A name as it is asked and kept: its words, in lower case.
fn plain(term: &str) -> String {
    crate::text::words(term).join(" ")
}

/// Hardcover's documents for a name, asked or from the last week's answer.
///
/// Books and Comics ask for the same name at the same moment, and a page
/// asks again while the answer is on its way: they share one call, in a task
/// of its own, so a request that stops waiting never throws away an answer
/// that is nearly there.
pub async fn search(state: &AppState, term: &str) -> AppResult<Vec<Value>> {
    static ASKING: crate::turns::Turns = crate::turns::Turns::new();
    let term = plain(term);
    if term.is_empty() {
        return Ok(Vec::new());
    }
    if let Some(data) = kept(state, &search_key(&term)).await? {
        return Ok(documents(&data));
    }
    let state = state.clone();
    let asked = tokio::spawn(async move {
        let _turn = ASKING.take(&term).await;
        if let Some(data) = kept(&state, &search_key(&term)).await? {
            return Ok(documents(&data));
        }
        let mut data = post(
            &state,
            SEARCH,
            json!({
                "q": term, "p": phrase(&term), "n": SEARCH_LIMIT,
                "f": forms::BOOKS_ONLY, "g": forms::DRAWN_ONLY,
            }),
        )
        .await?;
        lighten(&mut data);
        put_named_first(&mut data, &term);
        let docs = documents(&data);
        keep(&state, &search_key(&term), &data).await?;
        Ok(docs)
    });
    asked
        .await
        .map_err(|e| fail(format!("Hardcover search stopped: {e}")))?
}

/// The words that make a name, "and" aside: Hardcover's index reads the "&"
/// of a title as nothing.
fn name_words(name: &str) -> Vec<String> {
    let mut words = crate::text::words(name);
    words.retain(|w| w != "and");
    words
}

fn phrase(term: &str) -> String {
    format!("\"{}\"", name_words(term).join(" "))
}

/// Put the books of exactly the name typed, found by the phrase, before the
/// search's own answers when it missed them.
fn put_named_first(data: &mut Value, term: &str) {
    let wanted = name_words(term);
    let mut all = hits(&data["search"]["results"]);
    let had: Vec<Option<i64>> = all.iter().map(doc_id).collect();
    let mut missed: Vec<Value> = hits(&data["named"]["results"])
        .into_iter()
        .filter(|doc| !had.contains(&doc_id(doc)))
        .filter(|doc| {
            doc["title"]
                .as_str()
                .is_some_and(|t| name_words(t) == wanted)
        })
        .collect();
    if let Some(answer) = data.as_object_mut() {
        answer.remove("named");
    }
    if missed.is_empty() {
        return;
    }
    missed.append(&mut all);
    let listed: Vec<Value> = missed
        .into_iter()
        .map(|d| json!({ "document": d }))
        .collect();
    data["search"]["results"] = json!({ "hits": listed });
}

/// A search's answer without what Frog never reads: where the words stood
/// in each field, a third of its size, unpacked again by every key typed.
fn lighten(data: &mut Value) {
    for part in ["search", "named", "drawn"] {
        // Read by pointer: Hardcover also sends `results` as text, and
        // indexing into text to change it panics.
        let hits = data
            .pointer_mut(&format!("/{part}/results/hits"))
            .and_then(Value::as_array_mut);
        for hit in hits.into_iter().flatten().filter_map(Value::as_object_mut) {
            for unread in ["highlight", "highlights", "text_match", "text_match_info"] {
                hit.remove(unread);
            }
        }
    }
}

/// What Hardcover files as graphic novels under a name, manga among them:
/// the other half of `search`'s answer. `None` when it has not been asked
/// and `kept_only` says not to.
pub async fn drawn(state: &AppState, term: &str, kept_only: bool) -> AppResult<Option<Vec<Value>>> {
    if !kept_only {
        search(state, term).await?;
    }
    Ok(kept(state, &search_key(&plain(term)))
        .await?
        .map(|data| hits(&data["drawn"]["results"])))
}

/// `search` from what is kept, without asking: `None` when Hardcover has
/// not answered this name in the last week.
pub async fn kept_search(state: &AppState, term: &str) -> AppResult<Option<Vec<Value>>> {
    let term = plain(term);
    Ok(kept(state, &search_key(&term))
        .await?
        .map(|data| documents(&data)))
}

/// A name as Hardcover is asked for comics and series: as typed, in lower
/// case, single spaces. Its search keeps "Spider-Man" as one word, so the
/// name in plain words ("spider man") found 27 comics, mostly others, where
/// "spider-man" finds 1,368.
fn typed(term: &str) -> String {
    term.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

const SERIES_NAMED: &str = "query FrogSeriesNamed($q: String!, $n: Int!) {
  search(query: $q, query_type: \"Series\", per_page: $n, page: 1) { results }
}";

/// Several series with their books. Second records of a book and books
/// nobody has shelved are left out by Hardcover itself, so 500 entries
/// reach past Berserk's 43 places (75 entries so; 105 with them).
/// A book nobody has marked yet comes along while it is new: the next
/// volumes of a printing still coming out have no reader. So does one with an
/// English cover, which is what a gap is filled with. What a book came out
/// as in English, and whether only abroad, decides which stands at a place
/// (`places`).
const SERIES_SETS: &str = "query FrogSeriesSets($ids: [Int!]!, $new: Int!) {
  series(where: {id: {_in: $ids}}) {
    id name
    author { name }
    books: book_series(where: {position: {_is_null: false},
        book: {canonical_id: {_is_null: true},
          _or: [{users_count: {_gte: 1}}, {release_year: {_gte: $new}},
            {editions: {language: {code2: {_eq: \"en\"}}, image_id: {_is_null: false}}}]}},
      order_by: [{position: asc}, {book: {users_count: desc}}], limit: 500) {
      position compilation details
      book { id title description release_year release_date users_count ratings_count rating
        pages cached_image cached_contributors book_category_id cached_tags(path: \"Genre\")
        english: editions(where: {language: {code2: {_eq: \"en\"}}},
          order_by: {users_count: desc}, limit: 3) { title cached_image }
        foreign: editions(where: {language: {code2: {_nin: [\"en\", \"ja\", \"ko\", \"zh\"]}}},
          limit: 1) { id }
        original: editions(where: {language: {code2: {_in: [\"ja\", \"ko\", \"zh\"]}}},
          limit: 1) { id } } }
  }
}";

/// Hardcover's series for a name (its search's documents: name, author,
/// readers, how many books), asked or from the last week's answer.
pub async fn series_named(state: &AppState, name: &str) -> AppResult<Vec<Value>> {
    let name = typed(name);
    if name.is_empty() {
        return Ok(Vec::new());
    }
    let key = format!("named:1:{name}");
    if let Some(data) = kept(state, &key).await? {
        return Ok(documents(&data));
    }
    let data = post_behind(state, SERIES_NAMED, json!({ "q": name, "n": SEARCH_LIMIT })).await?;
    keep(state, &key, &data).await?;
    Ok(documents(&data))
}

const SERIES_MAKER: &str = "query FrogSeriesMaker($id: Int!) {
  series(where: {id: {_eq: $id}}) { author_id }
}";

const SERIES_BY: &str = "query FrogSeriesBy($by: Int!) {
  series(where: {author_id: {_eq: $by}, books_count: {_gte: 1}}, limit: 300) {
    id name books_count primary_books_count author { name } }
}";

/// Every series by the maker of one, in the shape the series search answers.
/// A search for a short name does not reach a manga's other printings:
/// "Monster" finds twenty-five other Monsters before the Perfect Edition.
pub async fn series_beside(state: &AppState, id: i64) -> AppResult<Vec<Value>> {
    let key = format!("beside:1:{id}");
    if let Some(data) = kept(state, &key).await? {
        return Ok(data.as_array().cloned().unwrap_or_default());
    }
    let maker = post_behind(state, SERIES_MAKER, json!({ "id": id })).await?;
    let mut found = Vec::new();
    if let Some(by) = maker["series"][0]["author_id"].as_i64() {
        let data = post_behind(state, SERIES_BY, json!({ "by": by })).await?;
        for mut series in data["series"].as_array().cloned().unwrap_or_default() {
            series["author_name"] = series["author"]["name"].clone();
            found.push(series);
        }
    }
    keep(state, &key, &json!(found)).await?;
    Ok(found)
}

/// Series by their ids, each with its books (`places::one_per_place` reads them),
/// asked in one call or from the last week's answer; with `kept_only`
/// never asked, and `None` when Hardcover has not said yet.
pub async fn series_sets(
    state: &AppState,
    ids: &[i64],
    kept_only: bool,
) -> AppResult<Option<Value>> {
    if ids.is_empty() {
        return Ok(None);
    }
    let listed: Vec<String> = ids.iter().map(i64::to_string).collect();
    let key = format!("sets:6:{}", listed.join(","));
    if let Some(data) = kept(state, &key).await? {
        return Ok(Some(data));
    }
    if kept_only {
        return Ok(None);
    }
    let new = chrono::Datelike::year(&Utc::now()) - 1;
    let data = post_behind(state, SERIES_SETS, json!({ "ids": ids, "new": new })).await?;
    keep(state, &key, &data).await?;
    Ok(Some(data))
}

const COMIC_SERIES: &str = "query FrogComicSeries($ids: [Int!]!) {
  series(where: {id: {_in: $ids}}) {
    id name slug description is_completed primary_books_count
    books: book_series(where: {position: {_is_null: false, _gte: 1},
        book: {users_count: {_gte: 1}}},
      order_by: [{position: asc}, {book: {users_count: desc}}], limit: 400) {
      position compilation details
      book { id title description release_date rating ratings_count users_count
        compilation canonical_id book_category_id cached_tags(path: \"Genre\")
        cached_contributors cached_image
        editions(where: {language: {code2: {_eq: \"en\"}}}, limit: 1) { id } } }
  }
}";

/// Comic series by their ids with every volume, each kept a week; with
/// `kept_only` never asked, and `None` when one is not kept.
pub async fn comic_series(
    state: &AppState,
    ids: &[i64],
    kept_only: bool,
) -> AppResult<Option<Vec<Value>>> {
    let key = |id: i64| format!("comic-series:1:{id}");
    let mut out = Vec::new();
    let mut missing = Vec::new();
    for id in ids {
        match kept(state, &key(*id)).await? {
            Some(series) => out.push(series),
            None => missing.push(*id),
        }
    }
    if missing.is_empty() {
        return Ok(Some(out));
    }
    if kept_only {
        return Ok(None);
    }
    let data = post(state, COMIC_SERIES, json!({ "ids": missing })).await?;
    for id in missing {
        // One it does not know is kept as nothing, so it is not asked again.
        let series = data["series"]
            .as_array()
            .and_then(|all| all.iter().find(|s| s["id"].as_i64() == Some(id)))
            .cloned()
            .unwrap_or(json!({}));
        keep(state, &key(id), &series).await?;
        out.push(series);
    }
    Ok(Some(out))
}

/// A comic Hardcover keeps as a series, in TMDB's shape.
pub async fn comic_detail(state: &AppState, id: i64) -> AppResult<Value> {
    use chrono::Datelike;
    comic_series(state, &[id], false)
        .await?
        .and_then(|s| comic_shape(s.first()?, i64::from(Utc::now().year())))
        .ok_or_else(|| AppError::NotFound("Hardcover has no such comic".into()))
}

const NOVELS: &str = "query FrogNovels($q: String!, $name: String!, $n: Int!) {
  search(query: $q, query_type: \"Book\", per_page: $n, page: 1,
    filter_by: \"book_category_id:!=4\") { results }
  light: search(query: $name, query_type: \"Book\", per_page: $n, page: 1,
    filter_by: \"book_category_id:=10\") { results }
}";

/// Books for a name that are not graphic novels, light novels among them:
/// where a manga's novels are looked for. Asked with "novel" after the
/// name, or its volumes' other printings fill the page, and by the name
/// alone among light novels, which seldom say so (*Death Note: Another
/// Note*). Kept a week.
pub async fn novels_named(state: &AppState, name: &str) -> AppResult<Vec<Value>> {
    let name = typed(name);
    if name.is_empty() {
        return Ok(Vec::new());
    }
    let key = format!("novels:2:{name}");
    let data = match kept(state, &key).await? {
        Some(data) => data,
        None => {
            let ask = json!({ "q": format!("{name} novel"), "name": name, "n": SEARCH_LIMIT });
            let data = post_behind(state, NOVELS, ask).await?;
            keep(state, &key, &data).await?;
            data
        }
    };
    let mut docs = hits(&data["search"]["results"]);
    docs.extend(hits(&data["light"]["results"]));
    Ok(docs)
}

const SINGLE: &str = "query FrogSingle($q: String!, $n: Int!) {
  search(query: $q, query_type: \"Book\", per_page: $n, page: 1) { results }
}";

/// Books of a name whatever they are filed as: where a manga of one volume
/// is looked for, which is in no series. Kept a week.
pub async fn single_named(state: &AppState, name: &str) -> AppResult<Vec<Value>> {
    let name = typed(name);
    if name.is_empty() {
        return Ok(Vec::new());
    }
    let key = format!("single:1:{name}");
    let data = match kept(state, &key).await? {
        Some(data) => data,
        None => {
            let ask = json!({ "q": name, "n": SEARCH_LIMIT });
            let data = post_behind(state, SINGLE, ask).await?;
            keep(state, &key, &data).await?;
            data
        }
    };
    Ok(hits(&data["search"]["results"]))
}

/// One book, as Hardcover's row for it, kept a week.
async fn book_row(state: &AppState, id: i64) -> AppResult<Option<Value>> {
    let key = format!("book:5:{id}");
    let data = match kept(state, &key).await? {
        Some(data) => data,
        None => {
            let data = post(state, BOOK, json!({ "id": id })).await?;
            keep(state, &key, &data).await?;
            data
        }
    };
    Ok(data["books"].as_array().and_then(|b| b.first()).cloned())
}

/// An edition carrying an ISBN that was asked for, as the book it is of.
pub struct Edition {
    pub book: i64,
    pub name: String,
    pub readers: i64,
    /// A graphic or light novel, by Hardcover's category.
    pub drawn: bool,
}

const EDITIONS: &str = "query FrogEditions($isbns: [String!]!) {
  editions(where: {isbn_13: {_in: $isbns}}, limit: 200) {
    book { id title users_count book_category_id }
  }
}";

/// Every edition here that carries one of `isbns`.
pub async fn by_isbns(state: &AppState, isbns: &[String]) -> AppResult<Vec<Edition>> {
    if isbns.is_empty() {
        return Ok(Vec::new());
    }
    let data = post_behind(state, EDITIONS, json!({ "isbns": isbns })).await?;
    Ok(data["editions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let book = &e["book"];
            Some(Edition {
                book: number(&book["id"])?,
                name: book["title"].as_str()?.to_string(),
                readers: book["users_count"].as_i64().unwrap_or(0),
                drawn: matches!(book["book_category_id"].as_i64(), Some(4 | 10)),
            })
        })
        .collect())
}

/// The kept answer that says a book from Open Library was looked up here.
/// `catalog::open_library_books` reads it by this name.
pub const LOOKED_UP: &str = "hardcover:older:";

pub async fn mark_looked_up(state: &AppState, title_id: i64) -> AppResult<()> {
    keep(state, &format!("older:{title_id}"), &Value::Null).await
}

/// A book by its Hardcover id, in TMDB's shape. A book Hardcover merged
/// into another (`canonical_id`) is that other one, followed once.
pub async fn detail(state: &AppState, id: i64) -> AppResult<Value> {
    let not_found = || AppError::NotFound("Hardcover has no such book".into());
    let row = book_row(state, id).await?.ok_or_else(not_found)?;
    let mut detail = shape(&row).ok_or_else(not_found)?;
    if let Some(canonical) = number(&detail["canonical_id"]).filter(|c| *c != id) {
        if let Some(found) = book_row(state, canonical).await?.as_ref().and_then(shape) {
            detail = found;
        }
    }
    Ok(detail)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_garbled_name_is_put_right() {
        assert_eq!(
            super::person_name("China MiÃ©ville (author)"),
            "China Miéville"
        );
        assert_eq!(super::person_name("SÃO PAULO"), "SÃO PAULO");
        assert_eq!(super::person_name("Neil Gaiman"), "Neil Gaiman");
    }

    #[test]
    fn a_comic_whole_in_one_book_has_no_number() {
        let named = |title: &str, series: &str, alone| {
            super::whole_name(title.into(), &serde_json::json!({ "name": series }), alone)
        };
        assert_eq!(
            named("Upgrade Soul, Vol. 1", "Upgrade Soul", true),
            "Upgrade Soul"
        );
        assert_eq!(named("Saga, Vol. 1", "Saga", false), "Saga, Vol. 1");
        assert_eq!(named("Maus I", "Maus", true), "Maus I");
        assert_eq!(
            super::without_printing("Paper Girls (Single Issues)"),
            "Paper Girls"
        );
        assert_eq!(super::without_printing("The Sandman TPBs"), "The Sandman");
    }

    use super::*;

    fn doc() -> Value {
        json!({
            "id": "382620",
            "title": "Project Hail Mary",
            "author_names": ["Andy Weir", "Ray Porter"],
            "release_year": 2021,
            "image": { "url": "https://assets.hardcover.app/edition/30613633/abc.jpeg" },
            "rating": 4.6,
            "ratings_count": 9000,
            "users_count": 41000,
            "genres": ["Science fiction", "Fiction"],
            "series_names": [],
            "compilation": false
        })
    }

    #[test]
    fn a_series_name_asks_for_the_series_and_lists_a_book_for_each_place() {
        let in_series = |id: i64, title: &str, readers: i64, place: f64| {
            json!({
                "id": id, "title": title, "users_count": readers, "compilation": false,
                "featured_series": { "position": place,
                    "series": { "id": 1015, "name": "The Hunger Games", "primary_books_count": 5 } }
            })
        };
        let docs = [
            in_series(1, "The Hunger Games", 15_186, 1.0),
            json!({ "id": 2, "title": "Alt om Hunger Games", "users_count": 5 }),
        ];
        assert_eq!(series_asked(&docs, "hunger games"), Some(1015));
        assert_eq!(series_asked(&docs, "the hunger g"), Some(1015));
        // A word of it, or another name altogether, asks for no series.
        assert_eq!(series_asked(&docs, "games"), None);
        assert_eq!(series_asked(&docs, "katniss"), None);
        assert_eq!(listed(&docs)[0].series[0].place, Some(1.0));

        let book = |id: i64, title: &str, readers: i64| {
            json!({ "id": id, "title": title, "release_year": 2009, "users_count": readers,
                "ratings_count": 10, "rating": 4.2, "compilation": false,
                "cached_image": { "url": "https://assets.hardcover.app/edition/1/a.jpeg" },
                "cached_contributors": [
                    { "author": { "id": 7, "name": "Suzanne Collins" }, "contribution": null },
                    { "author": { "id": 8, "name": "A Narrator" }, "contribution": "Narrator" }
                ] })
        };
        let mut boxed = book(9, "The Hunger Games Trilogy", 500);
        boxed["compilation"] = json!(true);
        let data = json!({ "series": [{ "id": 1015, "name": "The Hunger Games", "books": [
            { "position": 2.0, "book": book(11, "Catching Fire", 9_000) },
            { "position": 1.0, "book": book(10, "The Hunger Games", 15_186) },
            { "position": 1.0, "book": book(12, "Die Tribute von Panem", 40) },
            { "position": 1.0, "book": boxed },
            { "position": 3.0, "book": book(13, "Mockingjay", 8_000) }
        ] }] });
        let found = series_listed(&data);
        let names: Vec<&str> = found.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["The Hunger Games", "Catching Fire", "Mockingjay"]);
        assert_eq!(found[1].hardcover_id, Some(11));
        assert_eq!(found[1].series[0].name, "The Hunger Games");
        assert_eq!(found[1].series[0].place, Some(2.0));
        assert!(series_listed(&json!({ "series": [] })).is_empty());
    }

    #[test]
    fn a_search_document_is_a_card_marked_as_hardcovers() {
        let list = listed(&[doc(), doc()]);
        assert_eq!(list.len(), 1);
        let item = &list[0];
        assert_eq!(item.kind, "book");
        assert_eq!(item.hardcover_id, Some(382620));
        assert_eq!(item.openlibrary_id, None);
        assert_eq!(item.year, Some(2021));
        assert_eq!(item.vote, Some(9.2));
        assert_eq!(
            item.poster_path.as_deref(),
            Some("/hardcover/edition/30613633/abc.jpeg")
        );
        assert_eq!(
            item.external(),
            Some(crate::catalog::ExternalId::Hardcover(382620))
        );
    }

    #[test]
    fn an_omnibus_and_an_unread_record_are_left_out() {
        let mut omnibus = doc();
        omnibus["compilation"] = json!(true);
        assert_eq!(listed(&[omnibus])[0].left_out.as_deref(), Some("set"));
        let mut drama = doc();
        drama["title"] = json!("Fourth Wing (Part 1 of 2) [Dramatized Adaptation]");
        assert_eq!(listed(&[drama])[0].left_out.as_deref(), Some("not-a-book"));
        let mut nobody = doc();
        nobody["users_count"] = json!(0);
        nobody["ratings_count"] = json!(0);
        assert!(listed(&[nobody])[0].left_out.is_some());
    }

    #[test]
    fn results_are_read_as_an_object_or_as_text() {
        let hits = json!({ "hits": [{ "document": doc() }] });
        let as_object = json!({ "search": { "results": hits } });
        let as_text = json!({ "search": { "results": hits.to_string() } });
        assert_eq!(documents(&as_object).len(), 1);
        assert_eq!(documents(&as_text).len(), 1);
        assert!(documents(&json!({ "search": null })).is_empty());
    }

    #[test]
    fn a_cover_is_served_from_its_path_only() {
        assert_eq!(
            cover_path(Some("https://assets.hardcover.app/books/1/x.jpg")).as_deref(),
            Some("/hardcover/books/1/x.jpg")
        );
        assert_eq!(cover_path(Some("https://assets.hardcover.app/../x")), None);
        assert_eq!(cover_path(Some("not a url")), None);
        assert_eq!(cover_path(None), None);
    }

    #[test]
    fn a_book_reads_as_a_title_in_tmdb_shape() {
        let row = json!({
            "id": 382620,
            "title": "Project Hail Mary",
            "description": "  A lone astronaut must save the earth.  ",
            "release_date": "2021-05-04",
            "release_year": 2021,
            "pages": 476,
            "rating": "4.6",
            "ratings_count": 9000,
            "editions_count": 60,
            "cached_image": { "url": "https://assets.hardcover.app/edition/1/c.jpg" },
            "cached_tags": { "Genre": [{ "tag": "Science fiction" }, { "tag": "Fiction" }] },
            "contributions": [{ "author": { "id": 204214, "name": "Andy Weir" } }],
            "cached_contributors": [
                { "author": { "id": 204214, "name": "Andy Weir" }, "contribution": null },
                { "author": { "id": 9, "name": "Ray Porter" }, "contribution": "Narrator" }
            ],
            "featured_book_series": null,
            "default_physical_edition": {
                "isbn_13": "9780593135204", "pages": 496, "publisher": { "name": "Ballantine Books" }
            },
            "editions": [{ "isbn_13": "9780593135204" }, { "isbn_13": "978-0-593-13522-8" }]
        });
        let book = shape(&row).unwrap();
        assert_eq!(book["source"], json!("hardcover"));
        assert_eq!(book["name"], json!("Project Hail Mary"));
        assert_eq!(
            book["overview"],
            json!("A lone astronaut must save the earth.")
        );
        assert_eq!(book["poster_path"], json!("/hardcover/edition/1/c.jpg"));
        assert_eq!(book["release_date"], json!("2021-05-04"));
        assert_eq!(book["number_of_pages"], json!(476));
        assert_eq!(book["vote_average"], json!(9.2));
        assert_eq!(book["authors"], json!(["Andy Weir"]));
        assert_eq!(
            book["created_by"],
            json!([{ "id": author_id(204214), "name": "Andy Weir" }])
        );
        assert_eq!(book["isbns"], json!(["9780593135204", "9780593135228"]));
        assert_eq!(book["publisher"], json!("Ballantine Books"));
        assert!(crate::openlibrary::is_author_id(author_id(1)));

        let core = crate::tmdb::models::TitleCore::from_detail("book", &book).unwrap();
        assert_eq!(core.name, "Project Hail Mary");
        assert_eq!(core.pages, Some(476));
    }

    #[test]
    fn a_book_in_a_series_says_which_and_where() {
        let row = json!({
            "id": 1, "title": "The Well of Ascension",
            "featured_book_series": { "position": 2, "series": { "name": "Mistborn" } }
        });
        let book = shape(&row).unwrap();
        assert_eq!(
            book["series"],
            json!({ "name": "Mistborn", "position": 2.0, "books": [] })
        );
    }

    #[test]
    fn a_series_lists_each_place_once_with_its_best_read_book() {
        let cover = |n: &str| json!({ "url": format!("https://assets.hardcover.app/b/{n}.jpg") });
        let listed = json!([
            { "position": 1, "book": { "id": 10, "title": "Fourth Wing", "release_year": 2023, "users_count": 9589, "cached_image": cover("a") } },
            { "position": 1, "book": { "id": 11, "title": "Alas de sangre", "users_count": 3, "cached_image": cover("b") } },
            { "position": 1, "book": { "id": 12, "title": "The Empyrean Series 3 Book Set", "users_count": 40, "compilation": true, "cached_image": cover("c") } },
            { "position": 1.1, "book": { "id": 13, "title": "Fourth Wing (Part 1 of 2) [Dramatized Adaptation]", "users_count": 99, "cached_image": cover("d") } },
            { "position": 3.5, "book": { "id": 14, "title": "Threshing Day", "users_count": 1142, "cached_image": cover("e") } },
            { "position": 2, "book": { "id": 15, "title": "Iron Flame", "users_count": 5722, "cached_image": cover("f") } },
            { "position": 4, "book": { "id": 16, "title": "Untitled", "users_count": 405, "cached_image": null } }
        ]);
        let books = series_books(&listed);
        let ids: Vec<i64> = books
            .iter()
            .filter_map(|b| b["hardcover_id"].as_i64())
            .collect();
        assert_eq!(ids, [10, 15, 14]);
        assert_eq!(books[0]["poster_path"], "/hardcover/b/a.jpg");
        assert_eq!(books[2]["position"], 3.5);
    }
}
