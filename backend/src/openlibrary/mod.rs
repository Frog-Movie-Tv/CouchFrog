//! Open Library: where Frog's books come from.
//!
//! A book is an Open Library *work* (`OL82563W`), the book itself rather than
//! one printing of it. Frog keeps books in English only: a work is shown and
//! kept only when Open Library has an English edition of it, and that edition
//! gives the book its name and cover when the work's own are in another
//! script. Everything is read in TMDB's shape (`detail`, `search`), so the
//! title page, the library and Stats treat a book like any other title.
//!
//! Open Library needs no key. It asks callers to say who they are and allows
//! one call a second, three for a caller that names a contact
//! (`FROG_CONTACT`), so calls are spaced across the whole process and every
//! answer is kept a week in the shared cache. Its data is CC0.
//!
//! What Open Library does not know, Frog does not make up: it has no chapter
//! counts (a book's readers set those, `catalog::set_chapters`), and many
//! works have no description.

pub mod subjects;

use crate::timing::Timed;
use std::time::{Duration, Instant};

use chrono::Utc;
use reqwest::header::USER_AGENT;
use serde_json::{json, Value};

use crate::clock::Stamp;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::tmdb::models::SearchItem;

/// One call a second for a caller that names nobody; a contact allows three.
const SPACING: Duration = Duration::from_millis(1_050);
const SPACING_NAMED: Duration = Duration::from_millis(350);

/// Tries of one call before it counts as failed.
const ATTEMPTS: u32 = 3;

/// How long an answer is kept. Books change slowly.
const KEEP_DAYS: i64 = 7;

/// What a search keeps of each work: enough for a card and for `detail`.
const FIELDS: &str = "key,title,author_name,author_key,first_publish_year,cover_i,\
    number_of_pages_median,subject,ratings_average,ratings_count,readinglog_count,\
    edition_count,language,editions,editions.key,editions.title,editions.language,\
    editions.cover_i,editions.isbn,editions.publisher,editions.format,editions.edition_name";

/// Results a search asks for. Open Library ranks them itself.
const SEARCH_LIMIT: usize = 24;

static GATE: tokio::sync::Mutex<Option<Instant>> = tokio::sync::Mutex::const_new(None);

/// Who is asking, as Open Library and Wikidata like to be told: Frog, where
/// it comes from, and the instance's contact when it has one.
pub fn user_agent(state: &AppState) -> String {
    let base = concat!(
        env!("BRAND_NAME"),
        "/",
        env!("CARGO_PKG_VERSION"),
        " (+",
        env!("BRAND_REPOSITORY")
    );
    match state.config.books.contact.as_deref() {
        Some(contact) => format!("{base}; {contact})"),
        None => format!("{base})"),
    }
}

/// Wait for this process's turn to call Open Library.
async fn turn(state: &AppState) {
    let spacing = if state.config.books.contact.is_some() {
        SPACING_NAMED
    } else {
        SPACING
    };
    let mut last = GATE.lock().await;
    if let Some(at) = *last {
        let since = at.elapsed();
        if since < spacing {
            tokio::time::sleep(spacing - since).await;
        }
    }
    *last = Some(Instant::now());
}

fn fail(detail: impl Into<String>) -> AppError {
    AppError::Books(detail.into())
}

/// One call, paced and tried again on a dropped connection, a server error
/// or a request to slow down. `None` when Open Library has no such thing.
async fn get(state: &AppState, path: &str) -> AppResult<Option<Value>> {
    let url = format!(
        "{}{path}",
        state.config.books.openlibrary_url.trim_end_matches('/')
    );
    let mut last = String::from("no answer");
    for attempt in 0..ATTEMPTS {
        turn(state).await;
        let res = match state
            .http
            .get(&url)
            .header(USER_AGENT, user_agent(state))
            .timed("openlibrary")
            .await
        {
            Ok(res) => res,
            Err(e) => {
                last = e.without_url().to_string();
                tokio::time::sleep(Duration::from_secs(1 << attempt)).await;
                continue;
            }
        };
        let status = res.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
            last = status.to_string();
            tokio::time::sleep(Duration::from_secs(2 << attempt)).await;
            continue;
        }
        if !status.is_success() {
            return Err(fail(format!("Open Library answered {status}")));
        }
        return res
            .json::<Value>()
            .await
            .map(Some)
            .map_err(|e| fail(format!("Open Library: {}", e.without_url())));
    }
    Err(fail(format!("Open Library: {last}")))
}

/// `get`, kept in the shared cache under `key`. A miss is kept too, for a
/// day, so a work Open Library lacks is not asked about on every open.
async fn cached(state: &AppState, key: &str, path: &str) -> AppResult<Option<Value>> {
    let key = format!("openlibrary:{key}");
    let kept: Option<(Vec<u8>,)> =
        sqlx::query_as("SELECT body FROM tmdb_cache WHERE cache_key = ? AND expires_at > ?")
            .bind(&key)
            .bind(Utc::now().stamp())
            .fetch_optional(&state.pool)
            .await?;
    if let Some(body) = kept.and_then(|(b,)| crate::tmdb::unpack(&b)) {
        return Ok((!body.is_null()).then_some(body));
    }
    let found = get(state, path).await?;
    let now = Utc::now();
    let keep = if found.is_some() {
        chrono::Duration::days(KEEP_DAYS)
    } else {
        chrono::Duration::days(1)
    };
    sqlx::query(
        "INSERT INTO tmdb_cache (cache_key, body, fetched_at, expires_at) VALUES (?, ?, ?, ?)
         ON CONFLICT (cache_key) DO UPDATE SET
            body = excluded.body, fetched_at = excluded.fetched_at,
            expires_at = excluded.expires_at",
    )
    .bind(&key)
    .bind(crate::tmdb::pack(found.as_ref().unwrap_or(&Value::Null)))
    .bind(now.stamp())
    .bind((now + keep).stamp())
    .execute(&state.pool)
    .await?;
    Ok(found)
}

// --- ids ---------------------------------------------------------------------------

/// The number in an Open Library key: `/works/OL82563W` and `OL82563W` are
/// 82563 when `suffix` is 'W'; editions end in 'M', authors in 'A'.
pub fn key_number(key: &str, suffix: char) -> Option<i64> {
    key.rsplit('/')
        .next()?
        .strip_prefix("OL")?
        .strip_suffix(suffix)?
        .parse()
        .ok()
        .filter(|n: &i64| *n > 0)
}

/// An ISBN as ISBN-13 digits, from either form, with or without hyphens,
/// spaces or the `="…"` Goodreads wraps them in. `None` unless its check digit
/// holds, so a stray number never finds a book.
pub fn isbn13(raw: &str) -> Option<String> {
    let chars: Vec<char> = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == 'X' || *c == 'x')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let digit = |c: char| c.to_digit(10).map(i64::from);
    match chars.len() {
        13 => {
            let sum: i64 = chars
                .iter()
                .enumerate()
                .map(|(i, c)| Some(digit(*c)? * if i % 2 == 0 { 1 } else { 3 }))
                .sum::<Option<i64>>()?;
            (sum % 10 == 0
                && (chars.starts_with(&['9', '7', '8']) || chars.starts_with(&['9', '7', '9'])))
            .then(|| chars.iter().collect())
        }
        10 => {
            let mut sum = 0;
            for (i, c) in chars.iter().enumerate() {
                let v = match (i, c) {
                    (9, 'X') => 10,
                    (_, c) => digit(*c)?,
                };
                sum += v * (10 - i as i64);
            }
            if sum % 11 != 0 {
                return None;
            }
            let body: String = std::iter::once("978".to_string())
                .chain(chars[..9].iter().map(char::to_string))
                .collect();
            let check: i64 = body
                .chars()
                .enumerate()
                .map(|(i, c)| {
                    i64::from(c.to_digit(10).unwrap_or(0)) * if i % 2 == 0 { 1 } else { 3 }
                })
                .sum();
            Some(format!("{body}{}", (10 - check % 10) % 10))
        }
        _ => None,
    }
}

// --- English -----------------------------------------------------------------------

/// Whether a list of Open Library language codes holds English.
fn has_english(list: &Value) -> bool {
    list.as_array()
        .is_some_and(|l| l.iter().any(|c| c.as_str() == Some("eng")))
}

/// Whether text is in the Latin alphabet, as an English title is.
fn latin(text: &str) -> bool {
    text.chars()
        .filter(|c| c.is_alphabetic())
        .all(|c| (c as u32) < 0x0250)
}

/// The edition Open Library picks as the best English one, when it has one.
fn english_edition(doc: &Value) -> Option<&Value> {
    doc["editions"]["docs"]
        .as_array()?
        .iter()
        .find(|e| has_english(&e["language"]))
}

/// Whether Frog keeps this work: Open Library lists an English edition, or
/// lists no languages at all for a work whose name is in the Latin alphabet,
/// which older English records often are.
pub fn is_english(doc: &Value) -> bool {
    if has_english(&doc["language"]) || english_edition(doc).is_some() {
        return true;
    }
    let listed = doc["language"].as_array().is_some_and(|l| !l.is_empty());
    !listed && doc["title"].as_str().is_some_and(latin)
}

/// Words an edition adds to a name that say which printing, not which book.
const PRINTING_WORDS: [&str; 24] = [
    "edition",
    "deluxe",
    "absolute",
    "anniversary",
    "illustrated",
    "annotated",
    "unabridged",
    "abridged",
    "complete",
    "collector",
    "collectors",
    "special",
    "hardcover",
    "paperback",
    "classics",
    "classic",
    "original",
    "novel",
    "book",
    "volume",
    "vol",
    "set",
    "collection",
    "large",
];

/// Whether the edition's name is the work's with more of the book's own
/// name on it. Open Library files *Batman: Year One* as the work "Batman"
/// with an edition "Batman Year One": the edition's is the name people know
/// and search by. Not when the extra words are about the printing ("Deluxe
/// Edition", "(Penguin Classics)", "Book 1").
fn says_more(own: &str, edition: &str) -> bool {
    if edition.contains('(') || edition.contains('[') {
        return false;
    }
    let (own, edition) = (crate::text::words(own), crate::text::words(edition));
    edition.len() > own.len()
        && edition.starts_with(&own)
        && edition[own.len()..].iter().all(|w| {
            !PRINTING_WORDS.contains(&w.as_str()) && !w.chars().all(|c| c.is_ascii_digit())
        })
}

/// The name a book goes by here: the work's own, unless that is in another
/// script and the English edition's is not, or the English edition's says
/// more of it (`says_more`).
pub fn english_name(doc: &Value) -> Option<String> {
    let own = doc["title"]
        .as_str()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let edition = english_edition(doc)
        .and_then(|e| e["title"].as_str())
        .map(str::trim)
        .filter(|t| !t.is_empty());
    match (own, edition) {
        (Some(own), Some(edition)) if !latin(own) && latin(edition) => Some(edition.to_string()),
        (Some(own), Some(edition)) if says_more(own, edition) => Some(edition.to_string()),
        (Some(own), _) => Some(own.to_string()),
        (None, edition) => edition.map(str::to_string),
    }
}

// --- shape -------------------------------------------------------------------------

/// Where book authors' ids start, as people are counted in `title_person`:
/// TMDB's people are positive and AniList's are their id made negative, so
/// an Open Library author is theirs made negative past every AniList id.
const AUTHOR_BASE: i64 = 1_000_000_000_000;

/// An Open Library author (`OL23919A` is 23919) as a person id in Stats.
pub fn author_id(author: i64) -> i64 {
    -(AUTHOR_BASE + author)
}

/// Whether a person id is a book's author (`author_id`).
pub fn is_author_id(id: i64) -> bool {
    id <= -AUTHOR_BASE
}

/// A cover as an image path Frog serves (`images::cached_image`).
pub fn cover_path(cover: Option<i64>) -> Option<String> {
    cover
        .filter(|c| *c > 0)
        .map(|c| format!("/openlibrary/{c}"))
}

/// The English edition's cover, else the work's. An edition made for
/// another way of reading wears a cover nobody knows the book by (Project
/// Hail Mary came up as its large print), so the work's own stands in for
/// it, and that edition's only when there is no other.
fn cover_of(doc: &Value) -> Option<String> {
    let has = |v: &Value| v["cover_i"].as_i64().filter(|c| *c > 0);
    let edition = english_edition(doc);
    cover_path(
        edition
            .filter(|e| !special_edition(e))
            .and_then(has)
            .or_else(|| has(doc))
            .or_else(|| edition.and_then(has)),
    )
}

/// What marks an edition as not the ordinary book, in its publisher, form,
/// edition or name.
const SPECIAL_EDITIONS: [&str; 9] = [
    "large print",
    "audio",
    "braille",
    "boxed",
    "box set",
    "sampler",
    "coloring",
    "colouring",
    "annotated",
];

fn special_edition(edition: &Value) -> bool {
    let said = |field: &str| match &edition[field] {
        Value::String(one) => one.to_lowercase(),
        Value::Array(many) => many
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase(),
        _ => String::new(),
    };
    ["publisher", "format", "edition_name", "title"]
        .iter()
        .any(|field| {
            let text = said(field);
            SPECIAL_EDITIONS.iter().any(|mark| text.contains(mark))
        })
}

fn authors_of(doc: &Value) -> Vec<(Option<i64>, String)> {
    let names = doc["author_name"].as_array().cloned().unwrap_or_default();
    let keys = doc["author_key"].as_array().cloned().unwrap_or_default();
    let mut out: Vec<(Option<i64>, String)> = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let Some(name) = name.as_str().map(str::trim).filter(|n| !n.is_empty()) else {
            continue;
        };
        if out.iter().any(|(_, n)| n == name) {
            continue;
        }
        let id = keys
            .get(i)
            .and_then(Value::as_str)
            .and_then(|k| key_number(k, 'A'));
        out.push((id, name.to_string()));
    }
    out
}

/// Open Library's average, out of five, as TMDB's out of ten, when enough
/// people gave one for it to mean something.
fn score_of(doc: &Value) -> Option<f64> {
    let votes = doc["ratings_count"].as_i64().unwrap_or(0);
    doc["ratings_average"]
        .as_f64()
        .filter(|_| votes >= 5)
        .map(|a| (a * 20.0).round() / 10.0)
}

/// A work from a search as a list item in TMDB's shape, marked as Open
/// Library's, or `None` when it is not one Frog keeps.
pub fn as_item(doc: &Value) -> Option<Value> {
    let work = doc["key"].as_str().and_then(|k| key_number(k, 'W'))?;
    if !is_english(doc) {
        return None;
    }
    let name = english_name(doc)?;
    let authors: Vec<String> = authors_of(doc).into_iter().map(|(_, n)| n).collect();
    Some(json!({
        "id": work,
        "media_type": "book",
        "source": "openlibrary",
        "name": name,
        "release_date": doc["first_publish_year"].as_i64().map(|y| y.to_string()),
        "poster_path": cover_of(doc),
        "vote_average": score_of(doc),
        "vote_count": doc["ratings_count"].as_i64(),
        "popularity": doc["readinglog_count"].as_f64().or_else(|| doc["edition_count"].as_f64()),
        "authors": authors,
        "left_out": crate::literature::judge(&as_book(doc)).map(crate::literature::Why::as_str),
    }))
}

/// A field that is one string or a list of them, as the strings it holds.
fn strings(v: &Value) -> Vec<&str> {
    match v {
        Value::String(one) => vec![one.as_str()],
        Value::Array(many) => many.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

/// A search document as the listing rules read it (`literature::Book`): its
/// names, who wrote and published it, what it is filed under, and how many
/// people have logged it.
pub fn as_book(doc: &Value) -> crate::literature::Book<'_> {
    let edition = english_edition(doc);
    let from_edition = |field: &str| edition.map(|e| strings(&e[field])).unwrap_or_default();
    let mut names = strings(&doc["title"]);
    names.extend(from_edition("title"));
    crate::literature::Book {
        names,
        authors: strings(&doc["author_name"]),
        subjects: strings(&doc["subject"]),
        publishers: from_edition("publisher"),
        formats: from_edition("format"),
        readers: doc["readinglog_count"].as_i64().unwrap_or(0),
        rated: doc["ratings_count"].as_i64().unwrap_or(0),
        editions: doc["edition_count"].as_i64().unwrap_or(0),
    }
}

/// Open Library writes descriptions as plain text or `{type, value}`, often
/// with a source line and a ruled-off "see also" in Markdown: only the
/// description itself is kept.
pub fn description(raw: &Value) -> Option<String> {
    let text = raw.as_str().or_else(|| raw["value"].as_str())?;
    let text = text.split("\n----------").next().unwrap_or(text);
    let mut kept: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        // "([source][1])" and the link list under it.
        if line.starts_with("([source]") || line.starts_with("[1]:") || line.starts_with("[2]:") {
            continue;
        }
        kept.push(line.replace("([source][1])", "").trim_end().to_string());
    }
    let joined = kept.join("\n");
    let trimmed = joined.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// A book in the shape of a TMDB detail answer: the search's document for
/// the work, and the work itself for its description and subjects.
pub fn shape(doc: &Value, work_json: Option<&Value>) -> Option<Value> {
    let work = doc["key"].as_str().and_then(|k| key_number(k, 'W'))?;
    let name = english_name(doc)?;
    let mut subjects: Vec<String> = Vec::new();
    for list in [
        &doc["subject"],
        &work_json.map_or(Value::Null, |w| w["subjects"].clone()),
    ] {
        for s in list
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            subjects.push(s.to_string());
        }
    }
    let genres: Vec<Value> = subjects::genres(&subjects)
        .into_iter()
        .enumerate()
        .map(|(i, g)| json!({ "id": i, "name": g }))
        .collect();
    let authors = authors_of(doc);
    let isbns: Vec<String> = english_edition(doc)
        .and_then(|e| e["isbn"].as_array())
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(isbn13)
        .fold(Vec::new(), |mut out, i| {
            if !out.contains(&i) {
                out.push(i);
            }
            out
        });
    // The work's own name is worth a line when it is another name, not
    // when the edition's only says more of it ("Batman" under "Batman
    // Year One").
    let original = doc["title"]
        .as_str()
        .filter(|t| *t != name && !says_more(t, &name))
        .map(str::to_string);
    // Who published the edition shown, unless that is a large print or
    // audio house, whose name says nothing of the book.
    let publisher = english_edition(doc)
        .filter(|e| !special_edition(e))
        .and_then(|e| {
            strings(&e["publisher"])
                .first()
                .map(|p| p.trim().to_string())
        })
        .filter(|p| !p.is_empty());
    Some(json!({
        "id": work,
        "source": "openlibrary",
        "name": name,
        "original_name": original,
        "overview": work_json.and_then(|w| description(&w["description"])),
        "poster_path": cover_of(doc),
        "release_date": doc["first_publish_year"].as_i64().map(|y| y.to_string()),
        // Published: a book that is out is finished, for `release::counted_status`.
        "status": "Ended",
        "genres": genres,
        "vote_average": score_of(doc),
        "vote_count": doc["ratings_count"].as_i64(),
        "number_of_pages": doc["number_of_pages_median"].as_i64().filter(|n| *n > 0),
        "credits": { "cast": [], "crew": [] },
        // As a show's creators, which is what Stats ranks (`stat_credits`).
        "created_by": authors
            .iter()
            .filter_map(|(id, name)| Some(json!({ "id": author_id((*id)?), "name": name })))
            .collect::<Vec<_>>(),
        "authors": authors.iter().map(|(_, n)| n.clone()).collect::<Vec<_>>(),
        "isbns": isbns,
        "editions": doc["edition_count"].as_i64(),
        "publisher": publisher,
    }))
}

/// The ISBNs a book's detail carries, for linking them to it.
pub fn isbns(detail: &Value) -> Vec<String> {
    detail["isbns"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

// --- reads -------------------------------------------------------------------------

fn search_path(q: &str, limit: usize) -> String {
    format!(
        "/search.json?q={}&lang=en&fields={FIELDS}&limit={limit}",
        urlencoding::encode(q)
    )
}

/// One work, as a search document. Open Library's search answers with the
/// best English edition beside it (`lang=en`).
async fn work_doc(state: &AppState, work: i64) -> AppResult<Option<Value>> {
    let found = cached(
        state,
        &format!("doc:1:{work}"),
        &search_path(&format!("key:/works/OL{work}W"), 1),
    )
    .await?;
    Ok(found.and_then(|f| f["docs"].as_array().and_then(|d| d.first()).cloned()))
}

/// A book by its work as a card, `None` when it is not one Frog keeps.
pub async fn item(state: &AppState, work: i64) -> AppResult<Option<SearchItem>> {
    Ok(work_doc(state, work)
        .await?
        .as_ref()
        .and_then(as_item)
        .and_then(|v| SearchItem::from_value(&v, Some("book"))))
}

/// A book by its work, in TMDB's shape. A work with no English edition is
/// refused: Frog keeps books in English.
pub async fn detail(state: &AppState, work: i64) -> AppResult<Value> {
    let Some(doc) = work_doc(state, work).await? else {
        return Err(AppError::NotFound("Open Library has no such book".into()));
    };
    if !is_english(&doc) {
        return Err(AppError::BadRequest(format!(
            "{} keeps books in English.",
            crate::brand::NAME
        )));
    }
    // The description and the rest of the subjects; the page opens without them.
    let work_json = match cached(
        state,
        &format!("work:1:{work}"),
        &format!("/works/OL{work}W.json"),
    )
    .await
    {
        Ok(found) => found,
        Err(e) => {
            tracing::debug!(work, error = %e, "Open Library work not read");
            None
        }
    };
    shape(&doc, work_json.as_ref())
        .ok_or_else(|| AppError::NotFound("Open Library has no such book".into()))
}

/// A name as Open Library's search can read it: letters, digits and
/// apostrophes, in lower case. Its search is Solr's, where a colon names a
/// field, AND, OR and NOT are orders, and a bracket or quote left open
/// ("Go Set a Watchman (") answers nothing at all.
fn plain(term: &str) -> String {
    term.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '\''))
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// English books whose name or author answers `term`, as Open Library ranks
/// them. Works with no English edition are left out.
pub async fn search(state: &AppState, term: &str) -> AppResult<Vec<SearchItem>> {
    let term = plain(term);
    if term.is_empty() {
        return Ok(Vec::new());
    }
    let q = format!("{term} language:eng");
    let found = cached(
        state,
        &format!("search:3:{term}"),
        &search_path(&q, SEARCH_LIMIT),
    )
    .await?
    .unwrap_or(Value::Null);
    Ok(items(&found))
}

/// The books in a search answer, in its order, each work once.
pub fn items(found: &Value) -> Vec<SearchItem> {
    let mut out: Vec<SearchItem> = Vec::new();
    for doc in found["docs"].as_array().into_iter().flatten() {
        let Some(item) = as_item(doc).and_then(|v| SearchItem::from_value(&v, Some("book"))) else {
            continue;
        };
        if !out.iter().any(|o| o.same_as(&item)) {
            out.push(item);
        }
    }
    out
}

/// A book by its name and, when known, its author: what an import gives.
pub async fn find(
    state: &AppState,
    name: &str,
    author: Option<&str>,
) -> AppResult<Vec<SearchItem>> {
    let mut q = format!("title:({}) language:eng", plain(name));
    if let Some(author) = author.map(plain).filter(|a| !a.is_empty()) {
        q.push_str(&format!(" author:({author})"));
    }
    let found = cached(state, &format!("find:3:{q}"), &search_path(&q, 8))
        .await?
        .unwrap_or(Value::Null);
    Ok(items(&found))
}

/// The work an ISBN is an edition of.
pub async fn work_of_isbn(state: &AppState, isbn: &str) -> AppResult<Option<i64>> {
    let Some(isbn) = isbn13(isbn) else {
        return Ok(None);
    };
    let edition = cached(
        state,
        &format!("isbn:1:{isbn}"),
        &format!("/isbn/{isbn}.json"),
    )
    .await?;
    Ok(edition.as_ref().and_then(first_work))
}

/// The work an edition (`OL…M`) belongs to.
pub async fn work_of_edition(state: &AppState, edition: i64) -> AppResult<Option<i64>> {
    let found = cached(
        state,
        &format!("edition:1:{edition}"),
        &format!("/books/OL{edition}M.json"),
    )
    .await?;
    Ok(found.as_ref().and_then(first_work))
}

fn first_work(edition: &Value) -> Option<i64> {
    edition["works"]
        .as_array()?
        .iter()
        .find_map(|w| w["key"].as_str().and_then(|k| key_number(k, 'W')))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> Value {
        json!({
            "key": "/works/OL29226517W",
            "title": "Fourth Wing",
            "author_name": ["Rebecca Yarros", "Rebecca Yarros"],
            "author_key": ["OL7825177A", "OL7825177A"],
            "first_publish_year": 2023,
            "cover_i": 14407898,
            "number_of_pages_median": 522,
            "subject": ["Fantasy", "Romance", "nyt:combined-print-and-e-book-fiction=2023-05-21"],
            "ratings_average": 4.3083334,
            "ratings_count": 120,
            "edition_count": 15,
            "language": ["ger", "eng"],
            "editions": { "docs": [{
                "key": "/books/OL53388405M", "title": "Fourth WIng", "cover_i": 15209786,
                "language": ["eng"], "isbn": ["9781649377371", "1649377371"]
            }]}
        })
    }

    #[test]
    fn isbns_read_in_either_form_and_wrapped_as_goodreads_writes_them() {
        assert_eq!(
            isbn13("978-1-64937-737-1").as_deref(),
            Some("9781649377371")
        );
        assert_eq!(isbn13("1649377371").as_deref(), Some("9781649377371"));
        assert_eq!(isbn13("=\"0747532699\"").as_deref(), Some("9780747532699"));
        assert_eq!(isbn13("080442957X").as_deref(), Some("9780804429573"));
        // A wrong check digit, or a number that is no ISBN, finds nothing.
        assert_eq!(isbn13("9781649377372"), None);
        assert_eq!(isbn13("1649377372"), None);
        assert_eq!(isbn13("12345"), None);
        assert_eq!(isbn13(""), None);
    }

    #[test]
    fn keys_give_their_number_only_for_their_kind() {
        assert_eq!(key_number("/works/OL82563W", 'W'), Some(82563));
        assert_eq!(key_number("OL23919A", 'A'), Some(23919));
        assert_eq!(key_number("/books/OL1M", 'W'), None);
        assert_eq!(key_number("OLxW", 'W'), None);
    }

    #[test]
    fn a_book_reads_as_a_title_in_tmdb_shape() {
        let work = json!({ "description": {
            "type": "/type/text",
            "value": "Enter the brutal world of dragon riders.\n\n([source][1])\n\n----------\nSee also: [Onyx Storm][2]\n\n  [1]: https://example.org"
        }});
        let book = shape(&doc(), Some(&work)).unwrap();
        assert_eq!(book["id"], json!(29226517));
        assert_eq!(book["name"], json!("Fourth Wing"));
        assert_eq!(book["original_name"], Value::Null);
        assert_eq!(book["poster_path"], json!("/openlibrary/15209786"));
        assert_eq!(book["release_date"], json!("2023"));
        assert_eq!(book["number_of_pages"], json!(522));
        assert_eq!(book["vote_average"], json!(8.6));
        assert_eq!(
            book["overview"],
            json!("Enter the brutal world of dragon riders.")
        );
        assert_eq!(book["authors"], json!(["Rebecca Yarros"]));
        assert_eq!(
            book["created_by"],
            json!([{ "id": author_id(7825177), "name": "Rebecca Yarros" }])
        );
        assert!(is_author_id(author_id(1)) && !is_author_id(-200_000));
        assert_eq!(book["isbns"], json!(["9781649377371"]));
        let genres: Vec<&str> = book["genres"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|g| g["name"].as_str())
            .collect();
        assert_eq!(genres, vec!["Romance", "Fantasy"]);

        let core = crate::tmdb::models::TitleCore::from_detail("book", &book).unwrap();
        assert_eq!(core.name, "Fourth Wing");
        assert_eq!(core.pages, Some(522));
        assert_eq!(core.episode_count, None);
        assert_eq!(core.tmdb_status.as_deref(), Some("Ended"));
    }

    #[test]
    fn only_books_with_an_english_edition_are_kept() {
        assert!(is_english(&doc()));
        let mut german = doc();
        german["language"] = json!(["ger"]);
        german["editions"]["docs"][0]["language"] = json!(["ger"]);
        assert!(!is_english(&german));
        assert!(as_item(&german).is_none());
        // An old record that lists no language keeps a Latin name.
        let unlisted = json!({ "key": "/works/OL1W", "title": "Emma" });
        assert!(is_english(&unlisted));
        let unlisted = json!({ "key": "/works/OL2W", "title": "ノルウェイの森" });
        assert!(!is_english(&unlisted));
    }

    #[test]
    fn a_work_named_in_another_script_takes_its_english_editions_name() {
        let mut doc = doc();
        doc["title"] = json!("ノルウェイの森");
        doc["editions"]["docs"][0]["title"] = json!("Norwegian Wood");
        assert_eq!(english_name(&doc).as_deref(), Some("Norwegian Wood"));
        let book = shape(&doc, None).unwrap();
        assert_eq!(book["original_name"], json!("ノルウェイの森"));
    }

    #[test]
    fn a_search_lists_each_book_once_as_open_librarys() {
        let found = json!({ "docs": [doc(), doc(), { "key": "/works/OL5W", "title": "Kein", "language": ["ger"] }] });
        let list = items(&found);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].kind, "book");
        assert_eq!(list[0].openlibrary_id, Some(29226517));
        assert_eq!(list[0].tmdb_id, None);
        assert_eq!(list[0].year, Some(2023));
        assert_eq!(list[0].authors, vec!["Rebecca Yarros"]);
        assert_eq!(
            list[0].external(),
            Some(crate::catalog::ExternalId::OpenLibrary(29226517))
        );
    }

    #[test]
    fn a_search_reaches_open_library_without_its_operators() {
        assert_eq!(plain("Go Set a Watchman ("), "go set a watchman");
        assert_eq!(plain("Batman: Year One"), "batman year one");
        assert_eq!(plain("Ender's Game"), "ender's game");
        assert_eq!(plain("Pride AND Prejudice"), "pride and prejudice");
        assert_eq!(plain("?!"), "");
    }

    #[test]
    fn an_edition_that_says_more_of_the_name_names_the_book() {
        let doc = |own: &str, edition: &str| {
            json!({ "title": own, "editions": { "docs": [
                { "title": edition, "language": ["eng"] }
            ] } })
        };
        let name = |own: &str, edition: &str| english_name(&doc(own, edition)).unwrap();
        assert_eq!(name("Batman", "Batman Year One"), "Batman Year One");
        assert_eq!(
            name("Hamlet", "Hamlet, Prince of Denmark"),
            "Hamlet, Prince of Denmark"
        );
        // The printing is not the book's name.
        assert_eq!(name("Dune", "Dune: Deluxe Edition"), "Dune");
        assert_eq!(name("Emma", "Emma (Penguin Classics)"), "Emma");
        assert_eq!(name("Dune", "Dune Book 1"), "Dune");
        assert_eq!(name("1984", "1984 75"), "1984");
        // Another name altogether stays the work's.
        assert_eq!(name("The Hamlet", "Snopes"), "The Hamlet");
    }

    #[test]
    fn a_large_print_edition_does_not_lend_its_cover() {
        let book = |edition: Value| json!({ "cover_i": 11, "editions": { "docs": [edition] } });
        let plain = json!({ "language": ["eng"], "cover_i": 22, "publisher": ["Ballantine"] });
        assert_eq!(cover_of(&book(plain)).as_deref(), Some("/openlibrary/22"));
        let large = json!({
            "language": ["eng"], "cover_i": 22, "publisher": ["Random House Large Print"]
        });
        assert_eq!(cover_of(&book(large)).as_deref(), Some("/openlibrary/11"));
        let audio = json!({ "language": ["eng"], "cover_i": 22, "format": ["Audio CD"] });
        assert_eq!(
            cover_of(&book(audio.clone())).as_deref(),
            Some("/openlibrary/11")
        );
        // With no other cover, a special edition's is still a cover.
        let only = json!({ "editions": { "docs": [audio] } });
        assert_eq!(cover_of(&only).as_deref(), Some("/openlibrary/22"));
        // Open Library writes -1 for "no cover".
        let none = json!({ "cover_i": -1, "editions": { "docs": [] } });
        assert_eq!(cover_of(&none), None);
    }

    #[test]
    fn few_ratings_give_no_score() {
        let mut doc = doc();
        doc["ratings_count"] = json!(3);
        assert_eq!(score_of(&doc), None);
    }
}
