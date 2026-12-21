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
/// error. Gives the answer's `data`.
async fn post(state: &AppState, query: &str, variables: Value) -> AppResult<Value> {
    let Some(key) = state.config.books.hardcover.as_ref() else {
        return Err(fail("Hardcover has no key here"));
    };
    let body = json!({ "query": query, "variables": variables });
    let mut last = String::from("no answer");
    for attempt in 0..2 {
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
async fn kept(state: &AppState, key: &str) -> AppResult<Option<Value>> {
    let kept: Option<(Vec<u8>,)> =
        sqlx::query_as("SELECT body FROM tmdb_cache WHERE cache_key = ? AND expires_at > ?")
            .bind(format!("hardcover:{key}"))
            .bind(Utc::now().stamp())
            .fetch_optional(&state.pool)
            .await?;
    Ok(kept.and_then(|(b,)| crate::tmdb::unpack(&b)))
}

async fn keep(state: &AppState, key: &str, body: &Value) -> AppResult<()> {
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
fn number(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
        .filter(|n| *n > 0)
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
        // Hardcover's search does not count editions; it lists published
        // books, so a book nobody has shelved is judged by that alone.
        editions: 0,
    }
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
fn spans(entry: &Value) -> bool {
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

/// The entries of a series (`SERIES_SETS`' `books`), one for each place in
/// reading order, as (place, entry). Hardcover files every edition under a
/// place: for Berserk's first, volume 1 (798 readers), the Deluxe Edition's
/// first book, which holds volumes 1 to 3 (266), and two German omnibuses.
/// A place keeps the entry that is that place alone before one that spans
/// several, and of those the most read; a book needs a cover and a reader,
/// and is neither an audio drama nor a second record of another book.
pub fn one_per_place(entries: &Value) -> Vec<(f64, &Value)> {
    // (place, is this place alone, readers, entry)
    let mut out: Vec<(f64, bool, i64, &Value)> = Vec::new();
    for entry in entries.as_array().into_iter().flatten() {
        let book = &entry["book"];
        let (Some(place), Some(_), Some(name)) = (
            entry["position"].as_f64().filter(|p| *p >= 0.0),
            number(&book["id"]),
            book["title"].as_str().filter(|t| !t.trim().is_empty()),
        ) else {
            continue;
        };
        let readers = book["users_count"].as_i64().unwrap_or(0);
        if cover_path(book["cached_image"]["url"].as_str()).is_none()
            || audio_drama(name)
            || readers < 1
            || number(&book["canonical_id"]).is_some()
        {
            continue;
        }
        let own = !spans(entry);
        match out.iter_mut().find(|kept| kept.0 == place) {
            Some(kept) if (kept.1, kept.2) < (own, readers) => *kept = (place, own, readers, entry),
            Some(_) => {}
            None => out.push((place, own, readers, entry)),
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter()
        .map(|(place, _, _, entry)| (place, entry))
        .collect()
}

/// A book from Hardcover's search (a Typesense document) as a list item in
/// TMDB's shape, marked as Hardcover's.
pub fn as_item(doc: &Value) -> Option<Value> {
    let id = number(&doc["id"])?;
    let name = doc["title"]
        .as_str()
        .map(crate::openlibrary::tidy)
        .filter(|t| !t.is_empty())?;
    let mut genres = names_in(&doc["genres"], "tag");
    genres.extend(names_in(&doc["tags"], "tag"));
    let authors: Vec<String> =
        names_in(&doc["author_names"], "name")
            .into_iter()
            .fold(Vec::new(), |mut out, a| {
                if !out.contains(&a) && out.len() < 3 {
                    out.push(a);
                }
                out
            });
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
        crate::literature::judge(&as_book(doc, &genres))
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
    books
        .into_iter()
        .filter(|doc| !series_ids(doc).iter().any(a_comics))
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

/// A Hardcover book (one row of its `books`) in the shape of a TMDB detail
/// answer, as `openlibrary::shape` makes one.
pub fn shape(book: &Value) -> Option<Value> {
    let id = number(&book["id"])?;
    let name = book["title"]
        .as_str()
        .map(crate::openlibrary::tidy)
        .filter(|t| !t.is_empty())?;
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
    Some(json!({
        "id": id,
        "source": "hardcover",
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

const SEARCH: &str = "query FrogSearch($q: String!, $n: Int!, $f: String!, $g: String!) {
  search(query: $q, query_type: \"Book\", per_page: $n, page: 1, filter_by: $f) { results }
  drawn: search(query: $q, query_type: \"Book\", per_page: $n, page: 1, filter_by: $g) { results }
}";

const BOOK: &str = "query FrogBook($id: Int!) {
  books(where: {id: {_eq: $id}}, limit: 1) {
    id title subtitle slug description release_date release_year pages rating
    ratings_count users_count editions_count compilation canonical_id
    cached_image cached_tags cached_contributors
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
    format!("search:4:{term}")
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
pub async fn search(state: &AppState, term: &str) -> AppResult<Vec<Value>> {
    let term = plain(term);
    if term.is_empty() {
        return Ok(Vec::new());
    }
    if let Some(data) = kept(state, &search_key(&term)).await? {
        return Ok(documents(&data));
    }
    let data = post(
        state,
        SEARCH,
        json!({ "q": term, "n": SEARCH_LIMIT, "f": forms::BOOKS_ONLY, "g": forms::DRAWN_ONLY }),
    )
    .await?;
    keep(state, &search_key(&term), &data).await?;
    Ok(documents(&data))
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
/// nobody has shelved are left out by Hardcover itself, so 300 entries
/// reach past Berserk's 43 places (75 entries so; 105 with them).
const SERIES_SETS: &str = "query FrogSeriesSets($ids: [Int!]!) {
  series(where: {id: {_in: $ids}}) {
    id name
    author { name }
    books: book_series(where: {position: {_is_null: false},
        book: {users_count: {_gte: 1}, canonical_id: {_is_null: true}}},
      order_by: [{position: asc}, {book: {users_count: desc}}], limit: 300) {
      position compilation details
      book { id title release_year users_count ratings_count rating
        cached_image cached_contributors } }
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
    let data = post(state, SERIES_NAMED, json!({ "q": name, "n": SEARCH_LIMIT })).await?;
    keep(state, &key, &data).await?;
    Ok(documents(&data))
}

/// Series by their ids, each with its books (`one_per_place` reads them),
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
    let key = format!("sets:1:{}", listed.join(","));
    if let Some(data) = kept(state, &key).await? {
        return Ok(Some(data));
    }
    if kept_only {
        return Ok(None);
    }
    let data = post(state, SERIES_SETS, json!({ "ids": ids })).await?;
    keep(state, &key, &data).await?;
    Ok(Some(data))
}

/// One book, as Hardcover's row for it, kept a week.
async fn book_row(state: &AppState, id: i64) -> AppResult<Option<Value>> {
    let key = format!("book:3:{id}");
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
