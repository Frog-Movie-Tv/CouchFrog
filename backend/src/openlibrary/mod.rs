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
//! answer is kept a week in the shared cache. Its data is CC0. A search by
//! name does not wait for it: the books Frog has seen are kept (`index`),
//! and answer first.
//!
//! What Open Library does not know, Frog does not make up: it has no chapter
//! counts (a book's readers set those, `catalog::set_chapters`), and many
//! works have no description.

pub mod index;
pub mod series;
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
    editions.cover_i,editions.isbn,editions.publisher,editions.format,editions.edition_name,\
    series_name,series_position";

/// Results a search asks for. Open Library ranks them itself, and the book
/// meant is not always near the top: Cormac McCarthy's *The Passenger* was
/// the 26th answer for its own name.
const SEARCH_LIMIT: usize = 40;

static GATE: tokio::sync::Mutex<Option<Instant>> = tokio::sync::Mutex::const_new(None);

/// The name each account asked for last. Calls wait their turn a second
/// apart, so a name typed letter by letter queued a call per pause, and the
/// one for the whole name came last. A queued search whose account has since
/// asked for another name gives up its turn.
static NEWEST: std::sync::Mutex<Vec<(i64, String)>> = std::sync::Mutex::new(Vec::new());

/// What a search that gave up its turn fails with (`search_docs` reads it).
const SUPERSEDED: &str = "a newer search took this one's turn";

/// Who a call is for, and what they asked: a call for nobody in particular
/// is always made.
struct Asker<'a>(Option<(i64, &'a str)>);

impl Asker<'_> {
    /// Say that this is now what the account is looking for.
    fn asks(&self) {
        let Some((account, term)) = self.0 else {
            return;
        };
        if let Ok(mut newest) = NEWEST.lock() {
            newest.retain(|(a, _)| *a != account);
            newest.push((account, term.to_string()));
        }
    }

    /// Whether the account is still looking for this.
    fn still_asks(&self) -> bool {
        let Some((account, term)) = self.0 else {
            return true;
        };
        NEWEST
            .lock()
            .map(|n| !n.iter().any(|(a, t)| *a == account && t != term))
            .unwrap_or(true)
    }
}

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

/// Wait for this process's turn to call Open Library. `false` when the
/// asker has moved on by the time the turn comes: the turn is left for the
/// next call.
async fn turn(state: &AppState, asker: &Asker<'_>) -> bool {
    let spacing = if state.config.books.contact.is_some() {
        SPACING_NAMED
    } else {
        SPACING
    };
    let mut last = GATE.lock().await;
    if !asker.still_asks() {
        return false;
    }
    if let Some(at) = *last {
        let since = at.elapsed();
        if since < spacing {
            tokio::time::sleep(spacing - since).await;
        }
    }
    *last = Some(Instant::now());
    true
}

fn fail(detail: impl Into<String>) -> AppError {
    AppError::Books(detail.into())
}

/// One call, paced and tried again on a dropped connection, a server error
/// or a request to slow down. `None` when Open Library has no such thing.
async fn get(state: &AppState, path: &str, asker: &Asker<'_>) -> AppResult<Option<Value>> {
    let url = format!(
        "{}{path}",
        state.config.books.openlibrary_url.trim_end_matches('/')
    );
    let mut last = String::from("no answer");
    for attempt in 0..ATTEMPTS {
        if !turn(state, asker).await {
            return Err(fail(SUPERSEDED));
        }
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

/// What the shared cache keeps under `key`, while it lasts: the answer, or
/// null for a miss that was kept.
async fn kept(state: &AppState, key: &str) -> AppResult<Option<Value>> {
    let kept: Option<(Vec<u8>,)> =
        sqlx::query_as("SELECT body FROM tmdb_cache WHERE cache_key = ? AND expires_at > ?")
            .bind(format!("openlibrary:{key}"))
            .bind(Utc::now().stamp())
            .fetch_optional(&state.pool)
            .await?;
    Ok(kept.and_then(|(b,)| crate::tmdb::unpack(&b)))
}

/// `get`, kept in the shared cache under `key`. A miss is kept too, for a
/// day, so a work Open Library lacks is not asked about on every open.
async fn cached(state: &AppState, key: &str, path: &str) -> AppResult<Option<Value>> {
    cached_for(state, key, path, &Asker(None)).await
}

/// `cached`, for a call that is only worth making while its asker waits.
async fn cached_for(
    state: &AppState,
    key: &str,
    path: &str,
    asker: &Asker<'_>,
) -> AppResult<Option<Value>> {
    cached_days(state, key, path, asker, KEEP_DAYS).await
}

/// `cached_for`, kept `days` when Open Library answered.
async fn cached_days(
    state: &AppState,
    key: &str,
    path: &str,
    asker: &Asker<'_>,
    days: i64,
) -> AppResult<Option<Value>> {
    if let Some(body) = kept(state, key).await? {
        return Ok((!body.is_null()).then_some(body));
    }
    let key = format!("openlibrary:{key}");
    let found = get(state, path, asker).await?;
    let now = Utc::now();
    let keep = if found.is_some() {
        chrono::Duration::days(days)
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
pub fn latin(text: &str) -> bool {
    text.chars()
        .filter(|c| c.is_alphabetic())
        .all(|c| (c as u32) < 0x0250)
}

/// The edition Open Library picks as the best English one, when it has one.
pub(crate) fn english_edition(doc: &Value) -> Option<&Value> {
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

/// Words that say nothing of whether two names are the same book's.
const NAME_SMALL: [&str; 14] = [
    "a", "an", "and", "of", "the", "to", "in", "de", "la", "le", "het", "der", "die", "das",
];

/// Names an edition has when it is several works bound together. Such an
/// edition does not name any one of them.
const BOUND_TOGETHER: [&str; 12] = [
    "works",
    "novels",
    "plays",
    "poems",
    "stories",
    "selected",
    "collected",
    "complete",
    "omnibus",
    "trilogy",
    "volume",
    "vol",
];

/// Whether the English edition goes by another name altogether. Open Library
/// files a translated work under the name it was written with (*Księgi
/// Jakubowe*, *En attendant Godot*, *De aanslag*), and its English edition
/// carries the name English readers look for (*The Books of Jacob*, *Waiting
/// for Godot*, *The Assault*). Another name: fewer than half of the work's
/// own words are in it, small words aside. The same holds for a book renamed
/// for another market (*Northern Lights*, *The Golden Compass*). An edition
/// that is several works bound together ("Three Novels") names none of them.
/// A name that is a number keeps it: the edition "Nineteen Eighty-Four" is
/// the work "1984" spelt out, and the number is what people type.
fn renamed(own: &str, edition: &str) -> bool {
    let telling = |name: &str| -> Vec<String> {
        crate::text::words(name)
            .into_iter()
            .filter(|w| !NAME_SMALL.contains(&w.as_str()))
            .collect()
    };
    let (own, edition) = (telling(own), telling(edition));
    if own.is_empty() || edition.is_empty() {
        return false;
    }
    if own.iter().all(|w| w.chars().all(|c| c.is_ascii_digit())) {
        return false;
    }
    if edition.iter().any(|w| BOUND_TOGETHER.contains(&w.as_str())) {
        return false;
    }
    let shared = own.iter().filter(|w| edition.contains(w)).count();
    shared * 2 < own.len()
}

/// Words in a bracket after a name that say which series or printing.
const BRACKET_WORDS: [&str; 20] = [
    "book",
    "books",
    "series",
    "edition",
    "collection",
    "trilogy",
    "saga",
    "novel",
    "volume",
    "vol",
    "classics",
    "classic",
    "paperback",
    "hardcover",
    "cycle",
    "chronicles",
    "duology",
    "quartet",
    "library",
    "exclusive",
];

/// A name without what a record adds around it: quote marks around the
/// whole of it (`"Heaven"`), a sign left at its end ("The fourth century ="),
/// and a closing bracket that says which series or printing ("Fourth Wing
/// (The Empyrean Book 1)", "The Traitor Baru Cormorant (Baru Cormorant #1)").
/// A bracket that is part of the name stays.
pub fn tidy(name: &str) -> String {
    // A record pasted from a shop's page carries the lines under the name.
    let mut name = name.trim().lines().next().unwrap_or("").trim();
    loop {
        let before = name;
        name = name.trim_end_matches(['=', '/', ':', ';', ',']).trim();
        for (open, close) in [('"', '"'), ('“', '”'), ('«', '»')] {
            if let Some(inner) = name.strip_prefix(open).and_then(|n| n.strip_suffix(close)) {
                if !inner.contains(open) && !inner.contains(close) {
                    name = inner.trim();
                }
            }
        }
        for (open, close) in [('(', ')'), ('[', ']')] {
            let Some(at) = name.strip_suffix(close).and_then(|n| n.rfind(open)) else {
                continue;
            };
            let inside = &name[at + open.len_utf8()..name.len() - close.len_utf8()];
            let says_which = inside.chars().any(|c| c.is_ascii_digit())
                || crate::text::words(inside)
                    .iter()
                    .any(|w| BRACKET_WORDS.contains(&w.as_str()));
            if says_which && !name[..at].trim().is_empty() {
                name = name[..at].trim();
            }
        }
        if name == before {
            break;
        }
    }
    name.to_string()
}

/// The name a book goes by here: the work's own, unless that is in another
/// script and the English edition's is not, the English edition's says more
/// of it (`says_more`), or the English edition goes by another name
/// (`renamed`). Tidied (`tidy`) either way.
pub fn english_name(doc: &Value) -> Option<String> {
    let own = doc["title"].as_str().map(tidy).filter(|t| !t.is_empty());
    let edition = english_edition(doc)
        .and_then(|e| e["title"].as_str())
        .map(tidy)
        .filter(|t| !t.is_empty());
    match (own, edition) {
        (Some(own), Some(edition)) if !latin(&own) && latin(&edition) => Some(edition),
        (Some(own), Some(edition)) if says_more(&own, &edition) => Some(edition),
        (Some(own), Some(edition)) if renamed(&own, &edition) => Some(edition),
        (Some(own), _) => Some(own),
        (None, edition) => edition,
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
pub(crate) fn cover_of(doc: &Value) -> Option<String> {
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
        "around": crate::literature::around(&as_book(doc)),
        "series": series_of(doc),
    }))
}

/// The series a work is part of and its place in each: Open Library's own
/// (`series_name`, `series_position`, side by side), and what Wikidata
/// says where Open Library says nothing (`series::attach` writes it into the
/// same fields).
fn series_of(doc: &Value) -> Value {
    let names = strings(&doc["series_name"]);
    let places = strings(&doc["series_position"]);
    let mut out: Vec<Value> = Vec::new();
    for (at, name) in names.iter().enumerate() {
        let name = name.trim();
        if name.is_empty() || out.iter().any(|s| s["name"] == name) {
            continue;
        }
        let place = places.get(at).and_then(|p| p.trim().parse::<f64>().ok());
        out.push(json!({ "name": name, "place": place }));
    }
    Value::Array(out)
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
        .map(tidy)
        .filter(|t| *t != name && !says_more(t, &name));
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

/// Several works as search documents, in one call, for the index
/// (`series::look_up`). Not kept in the cache: the index is where they go.
pub(crate) async fn docs_of_works(state: &AppState, works: &[i64]) -> AppResult<Vec<Value>> {
    let mut docs = Vec::new();
    for chunk in works.chunks(50) {
        let keys: Vec<String> = chunk.iter().map(|w| format!("/works/OL{w}W")).collect();
        let q = format!("key:({})", keys.join(" OR "));
        let found = get(state, &search_path(&q, chunk.len()), &Asker(None)).await?;
        docs.extend(docs_of(found));
    }
    Ok(docs)
}

/// The work a work now is: Open Library merges copies of a work into one
/// and leaves the old key pointing on (Dune's `OL893527W` leads through
/// `OL893415W` to `OL893414W`), and a search knows only the last. Wikidata
/// often still holds an old key.
pub async fn current_work(state: &AppState, work: i64) -> AppResult<i64> {
    let mut at = work;
    for _ in 0..5 {
        let found = cached(
            state,
            &format!("work:1:{at}"),
            &format!("/works/OL{at}W.json"),
        )
        .await?;
        match found.as_ref().and_then(moved_to) {
            Some(next) if next != at => at = next,
            _ => break,
        }
    }
    Ok(at)
}

/// Where a merged work's record points.
fn moved_to(record: &Value) -> Option<i64> {
    (record["type"]["key"].as_str() == Some("/type/redirect"))
        .then(|| record["location"].as_str())
        .flatten()
        .and_then(|l| key_number(l, 'W'))
}

/// A book by its work as a card, `None` when it is not one Frog keeps. A
/// merged work answers as the work it became.
pub async fn item(state: &AppState, work: i64) -> AppResult<Option<SearchItem>> {
    let mut doc = work_doc(state, work).await?;
    if doc.is_none() {
        let now = current_work(state, work).await?;
        if now != work {
            doc = work_doc(state, now).await?;
        }
    }
    Ok(doc
        .as_ref()
        .and_then(as_item)
        .and_then(|v| SearchItem::from_value(&v, Some("book"))))
}

/// A work's own record: its description and all of its subjects.
async fn work_itself(state: &AppState, work: i64) -> AppResult<Option<Value>> {
    let path = format!("/works/OL{work}W.json");
    cached(state, &format!("work:1:{work}"), &path).await
}

/// What a work says of itself.
pub async fn described(state: &AppState, work: i64) -> AppResult<Option<String>> {
    let found = work_itself(state, work).await?;
    Ok(found.and_then(|w| description(&w["description"])))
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
    let work_json = match work_itself(state, work).await {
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

/// The ways a name is asked for, in order: as typed, then without "the",
/// "a" or "an" in front. Open Library wants every word typed to be in the
/// record, so "the melting lize spit" found nothing: the book is *Melting*.
fn forms(term: &str) -> Vec<String> {
    let mut forms = vec![term.to_string()];
    for article in ["the ", "a ", "an "] {
        if let Some(rest) = term.strip_prefix(article).filter(|r| !r.is_empty()) {
            forms.push(rest.to_string());
        }
    }
    forms
}

fn search_key(form: &str) -> String {
    format!("search:5:{form}")
}

fn docs_of(found: Option<Value>) -> Vec<Value> {
    found
        .and_then(|f| f["docs"].as_array().cloned())
        .unwrap_or_default()
}

/// Open Library's answer for a name, as its documents, in its order: the
/// works whose name or author holds the words. Asked in any language, since
/// asking for English ones leaves out every record that lists no language,
/// which newer books often do (*The Traitor Baru Cormorant* was not found);
/// `is_english` decides afterwards. `None` when `asker` (an account) asked
/// for another name before this call's turn came. What is found is kept in
/// the index.
pub async fn search_docs(
    state: &AppState,
    term: &str,
    asker: Option<i64>,
) -> AppResult<Option<Vec<Value>>> {
    let term = plain(term);
    if term.is_empty() {
        return Ok(Some(Vec::new()));
    }
    let asker = Asker(asker.map(|account| (account, term.as_str())));
    asker.asks();
    let mut docs = Vec::new();
    for form in forms(&term) {
        let found = cached_for(
            state,
            &search_key(&form),
            &search_path(&form, SEARCH_LIMIT),
            &asker,
        )
        .await;
        docs = match found {
            Ok(found) => docs_of(found),
            Err(AppError::Books(why)) if why == SUPERSEDED => return Ok(None),
            Err(e) => return Err(e),
        };
        if !docs.is_empty() {
            break;
        }
    }
    if let Err(e) = index::keep(&state.pool, &docs).await {
        tracing::warn!(error = %e, "books not kept in the index");
    }
    Ok(Some(docs))
}

/// `search_docs` from what is kept, without asking: `None` when Open
/// Library has not answered this name in the last week.
pub async fn kept_search(state: &AppState, term: &str) -> AppResult<Option<Vec<Value>>> {
    let term = plain(term);
    for form in forms(&term) {
        let Some(found) = kept(state, &search_key(&form)).await? else {
            return Ok(None);
        };
        let docs = docs_of(Some(found));
        if !docs.is_empty() {
            return Ok(Some(docs));
        }
    }
    Ok(Some(Vec::new()))
}

/// One page of a hundred of the best read works that answer `q`, for the
/// index to read ahead (`index::fill`), and how many works answer in all.
/// Not kept in the cache: the index is where they go.
pub(crate) async fn page_of_best_read(
    state: &AppState,
    q: &str,
    page: i64,
) -> AppResult<(Vec<Value>, i64)> {
    let path = format!(
        "/search.json?q={}&sort=readinglog&lang=en&fields={FIELDS}&limit=100&page={page}",
        urlencoding::encode(q)
    );
    let found = get(state, &path, &Asker(None)).await?;
    let in_all = found
        .as_ref()
        .and_then(|f| f["numFound"].as_i64().or_else(|| f["num_found"].as_i64()))
        .unwrap_or(0);
    Ok((docs_of(found), in_all))
}

/// What Open Library's readers logged most in the last seven days, as
/// cards, English works only, in its order. The list is kept a day. It
/// carries no readers or subjects, which the literature rules read (every
/// book would be unread), so each work is read as a search document: from
/// the index, else in one search for all the rest, which the index keeps.
pub async fn trending(state: &AppState) -> AppResult<Vec<SearchItem>> {
    let found = cached_days(
        state,
        "trending:weekly:1",
        "/trending/weekly.json?limit=60",
        &Asker(None),
        1,
    )
    .await?;
    let works: Vec<i64> = found
        .as_ref()
        .and_then(|f| f["works"].as_array())
        .map(|w| {
            w.iter()
                .filter_map(|d| d["key"].as_str().and_then(|k| key_number(k, 'W')))
                .collect()
        })
        .unwrap_or_default();
    let mut docs = index::docs(&state.pool, &works).await?;
    let missing = index::missing(&state.pool, &works).await?;
    if !missing.is_empty() {
        let keys: Vec<String> = missing.iter().map(|w| format!("/works/OL{w}W")).collect();
        let q = format!("key:({})", keys.join(" OR "));
        // Kept a day, under the works asked for: the index keeps only what
        // a search would list, so a work it turns away (no cover, not
        // English) stayed missing and was asked of Open Library again on
        // every open of the tab. A failure leaves the list with what the
        // index has, rather than no list at all.
        let asked = missing
            .iter()
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(".");
        match cached_days(
            state,
            &format!("trending:docs:1:{asked}"),
            &search_path(&q, missing.len()),
            &Asker(None),
            1,
        )
        .await
        {
            Ok(found) => {
                let more = docs_of(found);
                if let Err(e) = index::keep(&state.pool, &more).await {
                    tracing::warn!(error = %e, "books not kept in the index");
                }
                docs.extend(more);
            }
            Err(e) => tracing::warn!(error = %e, "trending books not read in full"),
        }
    }
    let at = |d: &Value| {
        d["key"]
            .as_str()
            .and_then(|k| key_number(k, 'W'))
            .and_then(|w| works.iter().position(|x| *x == w))
            .unwrap_or(usize::MAX)
    };
    docs.sort_by_key(at);
    Ok(listed(&docs))
}

/// The books in a search answer, in its order, each work once.
pub fn items(found: &Value) -> Vec<SearchItem> {
    listed(found["docs"].as_array().map_or(&[], Vec::as_slice))
}

/// Open Library's documents as cards, in their order, each work once.
pub fn listed(docs: &[Value]) -> Vec<SearchItem> {
    let mut out: Vec<SearchItem> = Vec::new();
    for doc in docs {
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
    // In any language, as a search by name is (`search_docs`).
    let mut q = format!("title:({})", plain(name));
    if let Some(author) = author.map(plain).filter(|a| !a.is_empty()) {
        q.push_str(&format!(" author:({author})"));
    }
    let found = cached(state, &format!("find:4:{q}"), &search_path(&q, 12))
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

/// Every ISBN of a work's editions, as many as one page lists. Not kept: it
/// is read once, to find the book at Hardcover (`older_books`).
pub async fn isbns_of_work(state: &AppState, work: i64) -> AppResult<Vec<String>> {
    let path = format!("/works/OL{work}W/editions.json?limit=200");
    let found = get(state, &path, &Asker(None)).await?.unwrap_or_default();
    let mut out: Vec<String> = Vec::new();
    for edition in found["entries"].as_array().into_iter().flatten() {
        let listed = ["isbn_13", "isbn_10"].map(|k| edition[k].as_array());
        for isbn in listed.into_iter().flatten().flatten() {
            if let Some(isbn) = isbn.as_str().and_then(isbn13) {
                if !out.contains(&isbn) {
                    out.push(isbn);
                }
            }
        }
    }
    Ok(out)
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

    #[test]
    fn a_merged_work_points_on() {
        let merged = json!({"type": {"key": "/type/redirect"}, "location": "/works/OL893414W"});
        assert_eq!(moved_to(&merged), Some(893414));
        let work = json!({"type": {"key": "/type/work"}, "title": "Dune"});
        assert_eq!(moved_to(&work), None);
    }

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
        // Several works bound together name none of them.
        assert_eq!(name("Molloy", "Three Novels"), "Molloy");
        assert_eq!(name("The Hamlet", "Snopes: A Trilogy"), "The Hamlet");
    }

    #[test]
    fn a_translated_work_goes_by_its_english_editions_name() {
        let name = |own: &str, edition: &str| {
            english_name(&json!({ "title": own, "editions": { "docs": [
                { "title": edition, "language": ["eng"] }
            ] } }))
            .unwrap()
        };
        assert_eq!(name("Księgi Jakubowe", "Books of Jacob"), "Books of Jacob");
        assert_eq!(
            name("En attendant Godot", "Waiting For Godot"),
            "Waiting For Godot"
        );
        assert_eq!(name("De aanslag", "The Assault"), "The Assault");
        assert_eq!(name("De ansatte", "The Employees"), "The Employees");
        assert_eq!(name("Rayuela", "Hopscotch"), "Hopscotch");
        // Renamed for another market: the name its edition carries.
        assert_eq!(
            name("Northern Lights", "The Golden Compass"),
            "The Golden Compass"
        );
        // A number spelt out is the same name, and the number is typed.
        assert_eq!(name("1984", "Nineteen Eighty-Four"), "1984");
        assert_eq!(name("2666", "Twenty-Six Sixty-Six"), "2666");
        // Most of the name shared is the same name.
        assert_eq!(
            name(
                "Harry Potter and the Philosopher's Stone",
                "Harry Potter and the Sorcerer's Stone"
            ),
            "Harry Potter and the Philosopher's Stone"
        );
        assert_eq!(name("Dune", "Frank Herbert's Dune"), "Dune");
        // The work's own name is shown beside it.
        let doc = json!({ "key": "/works/OL1W", "title": "De aanslag", "editions": { "docs": [
            { "title": "The Assault", "language": ["eng"] }
        ] } });
        assert_eq!(
            shape(&doc, None).unwrap()["original_name"],
            json!("De aanslag")
        );
    }

    #[test]
    fn a_name_loses_what_a_record_adds_around_it() {
        assert_eq!(tidy("Fourth Wing (The Empyrean Book 1)"), "Fourth Wing");
        assert_eq!(
            tidy("The Traitor Baru Cormorant (Baru Cormorant #1)"),
            "The Traitor Baru Cormorant"
        );
        assert_eq!(
            tidy("Fourth Wing (Wing and Claw Collection)"),
            "Fourth Wing"
        );
        assert_eq!(tidy("\"Heaven\""), "Heaven");
        assert_eq!(tidy("The fourth century ="), "The fourth century");
        assert_eq!(tidy("Emma [Penguin Classics]"), "Emma");
        // A bracket that is the name, or part of it, stays.
        assert_eq!(tidy("(Un)arranged Marriage"), "(Un)arranged Marriage");
        assert_eq!(
            tidy("Rita Hayworth and Shawshank Redemption (Different Seasons)"),
            "Rita Hayworth and Shawshank Redemption (Different Seasons)"
        );
        assert_eq!(tidy("(1984)"), "(1984)");
        assert_eq!(
            tidy("\"Surely You're Joking\" and Other Stories"),
            "\"Surely You're Joking\" and Other Stories"
        );
    }

    #[test]
    fn a_name_is_asked_for_as_typed_and_then_without_its_article() {
        assert_eq!(
            forms("the melting lize spit"),
            ["the melting lize spit", "melting lize spit"]
        );
        assert_eq!(forms("dune"), ["dune"]);
        assert_eq!(forms("the"), ["the"]);
    }

    #[test]
    fn a_queued_search_gives_way_to_the_accounts_newer_one() {
        // Nobody in particular: always asked.
        assert!(Asker(None).still_asks());
        let first = Asker(Some((-77, "fourth")));
        first.asks();
        assert!(first.still_asks());
        let second = Asker(Some((-77, "fourth wing")));
        second.asks();
        assert!(!first.still_asks());
        assert!(second.still_asks());
        // Another account's search is its own.
        let other = Asker(Some((-78, "dune")));
        other.asks();
        assert!(second.still_asks() && other.still_asks());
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
