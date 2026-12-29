//! Searching for more than films and shows: people, characters, studios and
//! manga, and a page for each studio. Members are searched in the browser from the profiles list,
//! which already holds only the people who chose to be seen.

use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::time::timeout;

use crate::anilist;
use crate::auth::Viewer;
use crate::catalog::ExternalId;
use crate::error::{AppError, AppResult};
use crate::routes::search::annotate_library;
use crate::state::AppState;
use crate::studios;
use crate::text::{self, Closeness};
use crate::tmdb::models::{self, SearchItem};

#[derive(Deserialize)]
pub struct MoreQuery {
    pub q: String,
}

#[derive(Deserialize)]
pub struct BooksQuery {
    pub q: String,
    /// Only what is kept here: Open Library is not asked. `1` or `true`.
    pub kept: Option<String>,
}

/// How long a search waits for AniList's manga and characters, asked in one
/// call. AniList is asked a couple of seconds apart, so this covers one turn
/// in the queue behind a sync, and no more.
const ANILIST_WAIT: Duration = Duration::from_millis(3500);

/// How long the people, studios and characters of a search wait for AniList.
/// It answers in about 0.4 s; busy, it held them all for seconds (2.8 s on
/// average and 7.6 at worst on the live site, 2026-12-28).
const MORE_WAIT: Duration = Duration::from_millis(1000);

/// How long Books waits for AniList's manga, to leave them out: Books is
/// already the slowest list, and a miss only shows a volume or two.
const MANGA_FOR_BOOKS: Duration = Duration::from_millis(1500);

/// The same wait when books Frog already keeps are answered at once, with
/// Open Library still to come: long enough for an answer AniList gave
/// before, which is kept a day, and no longer.
const MANGA_FOR_BOOKS_NOW: Duration = Duration::from_millis(120);

/// People, characters, studios and manga for one search, each list on its own
/// so a slow or failing source leaves the others standing.
pub async fn more(
    viewer: Viewer,
    State(state): State<AppState>,
    Query(q): Query<MoreQuery>,
) -> AppResult<Json<Value>> {
    let term = crate::routes::search::checked_term(&q.q)?;
    if term.is_empty() {
        return Err(AppError::BadRequest(
            "give me something to search for".into(),
        ));
    }
    // A printing typed ("vagabond omnibus") finds its manga: AniList knows
    // the work, and Hardcover's printings show only on its page.
    let work = text::work_named(term);
    let user_id = viewer.user_id();
    let (people, studios, named) = tokio::join!(
        people(&state, term),
        studios(&state, term),
        by_name_within(&state, &work, MORE_WAIT)
    );
    // AniList slow or busy: what TMDB found shows now, and the page asks
    // again for the rest, which finishes behind and is kept.
    let asks = state.config.anilist.is_some() && work.chars().count() >= 2;
    let mut pending = named.is_none() && asks;
    let named = named.unwrap_or(Value::Null);
    let (characters, mut manga, mut anime) = tokio::join!(
        characters(&state, term, &named),
        manga(&state, user_id, &work, &named),
        anime(&state, user_id, term, &named)
    );
    // Neither answers the words typed: most likely a slip (`spelling`).
    let none = |r: &AppResult<Vec<Value>>| r.as_ref().is_ok_and(Vec::is_empty);
    if !named.is_null() && none(&manga) && none(&anime) {
        if let Some(meant) = crate::spelling::corrected(&state, &work, &["anime", "manga"]).await {
            let named = by_name_within(&state, &meant, MORE_WAIT).await;
            pending = named.is_none();
            let named = named.unwrap_or(Value::Null);
            (manga, anime) = tokio::join!(
                self::manga(&state, user_id, &meant, &named),
                self::anime(&state, user_id, &meant, &named)
            );
        }
    }
    let quiet = |r: AppResult<Vec<Value>>, what: &str| {
        r.unwrap_or_else(|e| {
            tracing::warn!(error = %e, what, "search source failed");
            Vec::new()
        })
    };
    Ok(Json(json!({
        "people": quiet(people, "people"),
        "studios": quiet(studios, "studios"),
        "characters": quiet(characters, "characters"),
        "manga": quiet(manga, "manga"),
        "anime": quiet(anime, "anime"),
        "pending": pending,
    })))
}

/// Manga for one search, on its own request. AniList answers in about
/// 0.4 s; inside `more` its manga waited for TMDB's people and studios and
/// for the faces of the anime, a second or more (measured 2026-12-19: 1.0
/// to 1.6 s for a new name). `more` still carries them, for a page loaded
/// before this route was.
pub async fn manga_alone(
    viewer: Viewer,
    State(state): State<AppState>,
    Query(q): Query<MoreQuery>,
) -> AppResult<Json<Value>> {
    let term = crate::routes::search::checked_term(&q.q)?;
    if term.is_empty() {
        return Ok(Json(json!({ "manga": [] })));
    }
    let work = text::work_named(term);
    let named = by_name(&state, &work).await;
    // AniList slow or busy: the search finishes behind and is kept a day, so
    // the page asks again rather than reading it as no manga.
    let pending = named.is_none() && state.config.anilist.is_some() && work.chars().count() >= 2;
    let quiet = |r: AppResult<Vec<Value>>| {
        r.unwrap_or_else(|e| {
            tracing::warn!(error = %e, "manga search failed");
            Vec::new()
        })
    };
    let answered = named.is_some();
    let named = named.unwrap_or(Value::Null);
    let mut found = quiet(manga(&state, viewer.user_id(), &work, &named).await);
    // No manga by that name: most likely a slip (`spelling`).
    let mut spelled = None;
    if answered && found.is_empty() {
        if let Some(meant) = crate::spelling::corrected(&state, &work, &["manga"]).await {
            let named = by_name(&state, &meant).await.unwrap_or(Value::Null);
            found = quiet(manga(&state, viewer.user_id(), &meant, &named).await);
            spelled = (!found.is_empty()).then_some(meant);
        }
    }
    Ok(Json(
        json!({ "manga": found, "pending": pending, "spelled": spelled }),
    ))
}

/// AniList's manga and characters for a name, in one call, or nothing when
/// AniList is not set up, too slow or failing: the rest of the search stands.
async fn by_name(state: &AppState, term: &str) -> Option<Value> {
    by_name_within(state, term, ANILIST_WAIT).await
}

async fn by_name_within(state: &AppState, term: &str, wait: Duration) -> Option<Value> {
    if term.chars().count() < 2 || state.config.anilist.is_none() {
        return None;
    }
    // The answer is kept a day, so a search past the wait still finishes
    // behind the page: the same name typed again answers at once rather than
    // running out of time the same way every time.
    let (owned, typed) = (state.clone(), term.to_string());
    let asked = tokio::spawn(async move { anilist::media::search_by_name(&owned, &typed).await });
    match timeout(wait, asked).await {
        Ok(Ok(Ok(data))) => Some(data),
        Ok(Err(e)) => {
            tracing::warn!(error = %e, "AniList name search stopped");
            None
        }
        Ok(Ok(Err(e))) => {
            tracing::warn!(error = %e, "AniList name search failed");
            None
        }
        Err(_) => {
            tracing::debug!("AniList name search skipped: too slow");
            None
        }
    }
}

/// Anime by name from AniList, by any of its names, marked with what is in
/// the library already and held to the same listing rules as TMDB's.
async fn anime(state: &AppState, user_id: i64, term: &str, named: &Value) -> AppResult<Vec<Value>> {
    if named.is_null() {
        return Ok(Vec::new());
    }
    let mut found = anilist::media::anime_found(state, named, term).await?;
    as_tmdb_draws_it(state, &mut found).await;
    crate::routes::search::listed(state, user_id, &mut found, term).await?;
    crate::quality::one_each(&mut found);
    crate::ranking::mark(&mut found, term);
    Ok(found
        .into_iter()
        .map(|m| serde_json::to_value(m).unwrap_or(Value::Null))
        .collect())
}

/// How long AniList's anime wait for TMDB to say how its titles look.
const FACES_WAIT: Duration = Duration::from_millis(1200);

/// An AniList anime the anime lists link to a TMDB title is that title, so
/// it is drawn as TMDB draws it: TMDB's name, poster and year, where
/// AniList's cover and romaji name made a second card beside TMDB's own.
/// AniList still says that it is anime and where it ranks, and its score
/// and popularity stay what the listing rules judge it by. TMDB's plain
/// detail is kept a day; past `FACES_WAIT` a card keeps AniList's look
/// rather than hold the search up.
pub(crate) async fn as_tmdb_draws_it(state: &AppState, found: &mut [SearchItem]) {
    let asks = found.iter().map(|item| {
        let ask = item
            .tmdb_id
            .filter(|_| matches!(item.kind.as_str(), "tv" | "movie"))
            .map(|id| format!("/{}/{id}", item.kind));
        async move {
            match ask {
                Some(path) => state
                    .tmdb
                    .get(&path, &[], chrono::Duration::hours(24))
                    .await
                    .ok(),
                None => None,
            }
        }
    });
    let Ok(details) = timeout(FACES_WAIT, futures_util::future::join_all(asks)).await else {
        tracing::debug!("TMDB was slow to draw AniList's anime; they keep AniList's look");
        return;
    };
    for (item, detail) in found.iter_mut().zip(details) {
        let Some(face) = detail.and_then(|d| SearchItem::from_value(&d, Some(&item.kind))) else {
            continue;
        };
        item.name = face.name;
        item.poster_path = face.poster_path.or(item.poster_path.take());
        item.backdrop_path = face.backdrop_path.or(item.backdrop_path.take());
        item.year = face.year.or(item.year);
    }
}

/// Manga by name from AniList, marked with what is in the library already.
async fn manga(state: &AppState, user_id: i64, term: &str, named: &Value) -> AppResult<Vec<Value>> {
    if named.is_null() {
        return Ok(Vec::new());
    }
    let mut found = anilist::media::manga_found(state, named, term).await?;
    crate::routes::search::listed(state, user_id, &mut found, term).await?;
    crate::ranking::mark(&mut found, term);
    Ok(found
        .into_iter()
        .map(|m| serde_json::to_value(m).unwrap_or(Value::Null))
        .collect())
}

/// English books by name, marked with what is on the bookshelf already. Its
/// own request: Open Library is slower than TMDB, and the rest of a search
/// does not wait for it.
///
/// With Hardcover's key, Hardcover answers first (`from_hardcover`), and
/// all that follows is only for a name it has no books for.
///
/// The books Frog keeps (`openlibrary::index`) answer first, in
/// milliseconds. When Open Library has answered this name in the last week
/// the two are one list and that is all. Otherwise it is asked behind the
/// answer: with kept books to show, they go out at once marked `pending`,
/// and the page asks again for the whole list; with none, the request waits
/// `BOOKS_WAIT` for Open Library as it always did.
///
/// `kept` asks for what is here and nothing more, which the page does on
/// every key, as it does for films: no provider is reached, so a name typed
/// letter by letter costs Open Library and AniList nothing.
pub async fn books(
    viewer: Viewer,
    State(state): State<AppState>,
    Query(q): Query<BooksQuery>,
) -> AppResult<Json<Value>> {
    let term = crate::routes::search::checked_term(&q.q)?;
    if term.chars().count() < 2 {
        return Ok(Json(json!({ "books": [] })));
    }
    let user_id = viewer.user_id();
    let kept_only = matches!(q.kept.as_deref(), Some("1" | "true"));
    if crate::hardcover::enabled(&state) {
        match from_hardcover(&state, user_id, term, kept_only).await {
            Hardcover::Found(found, pending) => {
                return Ok(Json(json!({ "books": found, "pending": pending })))
            }
            // Hardcover is still looking: its answer is kept as it comes, and
            // the page asks again. Open Library's list in its place was the
            // weaker answer, and the page settled on it.
            Hardcover::Slow => return Ok(Json(json!({ "books": [], "pending": true }))),
            Hardcover::Unanswered if kept_only => {
                // Hardcover not yet asked about this name: nothing stands in
                // for it while someone types, and the page asks again. Open
                // Library's kept books used to, and a list of its records
                // was swapped for Hardcover's a moment later.
                let unasked = crate::hardcover::kept_search(&state, term)
                    .await
                    .ok()
                    .flatten()
                    .is_none();
                if unasked {
                    return Ok(Json(json!({ "books": [], "pending": true })));
                }
            }
            Hardcover::Unanswered => {}
        }
    }
    let (found, pending) = books_for(&state, user_id, term, &q).await?;
    // Nothing answers the words as typed: they are likely misspelt.
    let answered =
        found.iter().any(|b| b.anilist_id.is_some()) || crate::sift::any_book_answers(&found, term);
    if !answered {
        if let Some((spelled, found)) = respelled(&state, user_id, term).await? {
            return Ok(Json(
                json!({ "books": found, "pending": pending, "spelled": spelled }),
            ));
        }
    }
    Ok(Json(json!({ "books": found, "pending": pending })))
}

/// The books for a name as typed, and whether Open Library is still being
/// asked behind them (`books`).
async fn books_for(
    state: &AppState,
    user_id: i64,
    term: &str,
    q: &BooksQuery,
) -> AppResult<(Vec<SearchItem>, bool)> {
    let kept = match crate::openlibrary::index::named(&state.pool, term).await {
        Ok(kept) => kept,
        Err(e) => {
            tracing::warn!(error = %e, "book index not read");
            Vec::new()
        }
    };
    let asked = crate::openlibrary::kept_search(state, term).await?;
    if matches!(q.kept.as_deref(), Some("1" | "true")) {
        let pending = asked.is_none();
        let docs = merged(asked.unwrap_or_default(), kept);
        let found = shown(state, user_id, term, docs, None).await?;
        return Ok((found, pending));
    }
    if let Some(asked) = asked {
        let named = manga_named(state, term, MANGA_FOR_BOOKS).await;
        let found = shown(state, user_id, term, merged(asked, kept), named).await?;
        return Ok((found, false));
    }
    if !kept.is_empty() {
        // Open Library is asked behind this answer, and kept.
        let asking = asking_books(state, term, user_id);
        let named = manga_named(state, term, MANGA_FOR_BOOKS_NOW).await;
        let found = shown(state, user_id, term, kept.clone(), named).await?;
        if !found.is_empty() {
            return Ok((found, true));
        }
        // Nothing kept answers after all: wait as for a name never seen.
        let (asked, named) = tokio::join!(
            waited(asking, term),
            manga_named(state, term, MANGA_FOR_BOOKS)
        );
        let Some(asked) = asked? else {
            return Ok((Vec::new(), true));
        };
        let found = shown(state, user_id, term, merged(asked, kept), named).await?;
        return Ok((found, false));
    }
    // Open Library lists manga too, often a card a volume: those are
    // AniList's, and go to Manga. Its name search is kept a day, so this is
    // most often the answer `more` already had.
    let (asked, named) = tokio::join!(
        waited(asking_books(state, term, user_id), term),
        manga_named(state, term, MANGA_FOR_BOOKS)
    );
    let Some(asked) = asked? else {
        return Ok((Vec::new(), true));
    };
    let found = shown(state, user_id, term, asked, named).await?;
    Ok((found, false))
}

/// The books for the name with its misspelt words put right by the words
/// the index knows, and that name, when anything answers it. Only what is
/// kept here is read: Open Library is never asked for a name nobody typed.
async fn respelled(
    state: &AppState,
    user_id: i64,
    term: &str,
) -> AppResult<Option<(String, Vec<SearchItem>)>> {
    let spelled =
        match crate::openlibrary::index::spelled(&state.pool, &state.book_words, term).await {
            Ok(Some(spelled)) => spelled,
            Ok(None) => return Ok(None),
            Err(e) => {
                tracing::warn!(error = %e, "book index words not read");
                return Ok(None);
            }
        };
    let kept = crate::openlibrary::index::named(&state.pool, &spelled).await?;
    let asked = crate::openlibrary::kept_search(state, &spelled).await?;
    let docs = merged(asked.unwrap_or_default(), kept);
    if docs.is_empty() {
        return Ok(None);
    }
    let named = manga_named(state, &spelled, MANGA_FOR_BOOKS_NOW).await;
    let found = shown(state, user_id, &spelled, docs, named).await?;
    if !crate::sift::any_book_answers(&found, &spelled) {
        return Ok(None);
    }
    Ok(Some((spelled, found)))
}

/// Hardcover's books for a name, listed as Open Library's are. `None` sends
/// the search on to Open Library: an error (a reset key, a changed API), or
/// no answer within `BOOKS_WAIT`;
/// a slow search goes on behind and is kept for the next ask. With
/// `kept_only` Hardcover is not asked, only last week's answer read.
/// What Hardcover says about a book search.
enum Hardcover {
    /// Its books under AniList's light novels, none included when all it had
    /// were comics or manga, and whether AniList is still being asked.
    Found(Vec<SearchItem>, bool),
    /// Still asking after `BOOKS_WAIT`; the search finishes behind.
    Slow,
    /// Not asked yet (`kept`), failed, or knew nothing of the name: Open
    /// Library answers.
    Unanswered,
}

async fn from_hardcover(state: &AppState, user_id: i64, term: &str, kept_only: bool) -> Hardcover {
    match hardcover_books(state, user_id, term, kept_only).await {
        Ok(Some((found, pending))) => Hardcover::Found(found, pending),
        Ok(None) => Hardcover::Unanswered,
        Err(Slow) => Hardcover::Slow,
    }
}

/// Hardcover took longer than `BOOKS_WAIT`.
struct Slow;

async fn hardcover_books(
    state: &AppState,
    user_id: i64,
    term: &str,
    kept_only: bool,
) -> Result<Option<(Vec<SearchItem>, bool)>, Slow> {
    let (docs, named) = if kept_only {
        let Some(docs) = crate::hardcover::kept_search(state, term)
            .await
            .ok()
            .flatten()
        else {
            return Ok(None);
        };
        // The manga AniList answered for these words, if it was asked: the
        // whole question asks it, and Books gives way to manga the same way
        // while someone types as after ("berserk" counted four novels).
        let named = anilist::media::kept_by_name(state, &work_of(term)).await;
        (docs, named)
    } else {
        // AniList is asked beside it, to tell which books are manga.
        let (asked, named) = tokio::join!(
            timeout(BOOKS_WAIT, crate::hardcover::search(state, term)),
            manga_named(state, term, MANGA_FOR_BOOKS)
        );
        match asked {
            Ok(Ok(docs)) => (docs, named),
            Ok(Err(e)) => {
                tracing::info!(error = %e, "Hardcover search failed; Open Library is asked");
                return Ok(None);
            }
            Err(_) => {
                tracing::info!("Hardcover search slow; the page asks again");
                return Err(Slow);
            }
        }
    };
    let mut found = crate::hardcover::listed(&docs);
    // A series named: its books, which a search by title does not bring.
    if let Some(series) = crate::hardcover::series_asked(&docs, term) {
        let asked = timeout(
            SERIES_WAIT,
            crate::hardcover::series(state, series, kept_only),
        )
        .await;
        match asked {
            Ok(Ok(Some(data))) => {
                for book in crate::hardcover::series_listed(&data) {
                    match found.iter_mut().find(|o| o.same_as(&book)) {
                        // The search's own card stands; it only learns its place.
                        Some(listed) if listed.series.is_empty() => listed.series = book.series,
                        Some(_) => {}
                        None => found.push(book),
                    }
                }
            }
            Ok(Ok(None)) => {}
            Ok(Err(e)) => tracing::info!(error = %e, series, "Hardcover series not read"),
            Err(_) => tracing::info!(series, "Hardcover series slow; listed without it"),
        }
    }
    let shown = shown_items(state, user_id, term, found, named.as_ref(), kept_only).await;
    let mut found = match shown {
        Ok(found) => found,
        Err(e) => {
            tracing::warn!(error = %e, "Hardcover's books not listed");
            return Ok(None);
        }
    };
    crate::sift::books_close(&mut found, term);
    crate::literature::without_translations(&mut found);
    crate::ranking::without_little_read(&mut found, term);
    if let Some(named) = &named {
        novels_first(state, user_id, term, named, &mut found).await;
    }
    let pending = !kept_only && named.is_none() && state.config.anilist.is_some();
    // A name Hardcover knows nothing of is asked of Open Library. One whose
    // answers were all a manga's volumes or comics is answered as none:
    // Open Library would only bring them back under Books.
    Ok((!found.is_empty() || !docs.is_empty()).then_some((found, pending)))
}

/// Comics by name (`crate::comics`): Metron's, one card per series, and the
/// graphic novels it lacks.
pub async fn comics(
    viewer: Viewer,
    State(state): State<AppState>,
    Query(q): Query<BooksQuery>,
) -> AppResult<Json<Value>> {
    let term = crate::routes::search::checked_term(&q.q)?;
    let kept_only = matches!(q.kept.as_deref(), Some("1" | "true"));
    let (found, pending) = crate::comics::search(&state, viewer.user_id(), term, kept_only).await;
    Ok(Json(json!({ "comics": found, "pending": pending })))
}

/// How long a book search waits for a series' books after Hardcover's own
/// answer: they are kept a week, so a second search has them at once.
const SERIES_WAIT: Duration = Duration::from_millis(1200);

/// AniList's answer for a name when it comes within `wait`, to tell which
/// books are manga.
async fn manga_named(state: &AppState, term: &str, wait: Duration) -> Option<Value> {
    timeout(wait, by_name(state, &work_of(term)))
        .await
        .ok()
        .flatten()
}

/// The name AniList is asked in Books: "overlord light novel" is Overlord.
fn work_of(term: &str) -> String {
    let words: Vec<&str> = term.split_whitespace().collect();
    let said = |at: usize, wanted: &[&str]| {
        words
            .get(at)
            .is_some_and(|w| wanted.contains(&w.to_lowercase().as_str()))
    };
    let n = words.len();
    let kept = if n > 2 && said(n - 2, &["light"]) && said(n - 1, &["novel", "novels"]) {
        n - 2
    } else if n > 1 && said(n - 1, &["ln"]) {
        n - 1
    } else {
        n
    };
    text::work_named(&words[..kept].join(" "))
}

/// AniList's light novels for a name, as Books lists them. Their own rules
/// are AniList's (a cover, not adult), so they never meet `quality`, which
/// keeps them out of every other list.
async fn light_novels(
    state: &AppState,
    user_id: i64,
    term: &str,
    named: &Value,
) -> Vec<SearchItem> {
    let work = work_of(term);
    let mut novels = anilist::media::novels_found(state, named, &work)
        .await
        .unwrap_or_default();
    if let Err(e) = crate::routes::search::annotate_library(state, user_id, &mut novels).await {
        tracing::warn!(error = %e, "light novels not marked");
    }
    crate::ranking::mark(&mut novels, &work);
    novels
}

/// AniList's light novels put above the books of any other source. One
/// hardly anyone follows (*Babel*, 267 readers), or one that only holds the
/// words when a book answers them better, stands among the books by its rank.
async fn novels_first(
    state: &AppState,
    user_id: i64,
    term: &str,
    named: &Value,
    books: &mut Vec<SearchItem>,
) {
    let novels = light_novels(state, user_id, term, named).await;
    let (first, among) = crate::ranking::novels_that_lead(novels, books, &work_of(term));
    for novel in among {
        let rank = novel.rank.unwrap_or(0.0);
        let at = books
            .iter()
            .position(|b| b.rank.unwrap_or(0.0) < rank)
            .unwrap_or(books.len());
        books.insert(at, novel);
    }
    books.splice(0..0, first);
}

/// Open Library's documents for a name with the kept ones it did not send
/// after them, each work once. Open Library's own are the newer.
fn merged(asked: Vec<Value>, kept: Vec<Value>) -> Vec<Value> {
    let mut docs = asked;
    for doc in kept {
        if !docs.iter().any(|d| d["key"] == doc["key"]) {
            docs.push(doc);
        }
    }
    docs
}

/// Open Library's documents as the cards a search lists, best answer first.
/// `named` is AniList's answer for the name, when there is one.
async fn shown(
    state: &AppState,
    user_id: i64,
    term: &str,
    docs: Vec<Value>,
    named: Option<Value>,
) -> AppResult<Vec<SearchItem>> {
    let mut docs = docs;
    // The series Wikidata knows, and the other books of one named.
    if let Err(e) = crate::openlibrary::series::attach(&state.pool, term, &mut docs).await {
        tracing::warn!(error = %e, "book series not read");
    }
    crate::openlibrary::series::look_up_soon(state, &docs);
    let found = crate::openlibrary::listed(&docs);
    let mut found =
        shown_items(state, user_id, term, found, named.as_ref(), named.is_none()).await?;
    if let Some(named) = &named {
        novels_first(state, user_id, term, named, &mut found).await;
    }
    Ok(found)
}

/// Book cards, from either source, as a search lists them: what is no book
/// left out, manga given to Manga, the best answer first.
async fn shown_items(
    state: &AppState,
    user_id: i64,
    term: &str,
    mut found: Vec<SearchItem>,
    named: Option<&Value>,
    kept_only: bool,
) -> AppResult<Vec<SearchItem>> {
    let work = work_of(term);
    let mut manga = match named {
        Some(named) => anilist::media::manga_found(state, named, &work)
            .await
            .unwrap_or_default(),
        None => Vec::new(),
    };
    // Only manga the Manga list shows and people follow: a book gives way to
    // the manga it is a record of, not to anything AniList has by that name.
    if crate::routes::search::listed(state, user_id, &mut manga, &work)
        .await
        .is_err()
    {
        manga.clear();
    }
    // The light novels above the books: another source's record of one goes.
    let mut novels_listed: Vec<i64> = Vec::new();
    if let Some(named) = named {
        let novels = light_novels(state, user_id, term, named).await;
        novels_listed.extend(novels.iter().filter_map(|n| n.anilist_id));
        manga.extend(novels);
    }
    manga.retain(crate::quality::books_give_way_to);
    crate::routes::search::listed(state, user_id, &mut found, term).await?;
    // What is no literature goes first, so a summary that carries the
    // book's name is not what decides which names answer.
    crate::literature::screen(&mut found, term);
    crate::sift::books_named(&mut found, term);
    crate::quality::books_without_manga(&mut found, &manga);
    let mut novels =
        without_anilists(state, user_id, &mut found, named, novels_listed, kept_only).await;
    // Comics as the Comics tab has them, if it has asked: Metron is slow and
    // counted, so Books never asks it.
    let (comics, _) = crate::comics::search(state, user_id, term, true).await;
    crate::quality::books_without_comics(&mut found, &comics);
    // Other printings of a comic, whether or not Comics lists it: one
    // Hardcover holds only half of belongs nowhere.
    let drawn = match crate::hardcover::drawn(state, term, true).await {
        Ok(Some(docs)) => crate::hardcover::graphic_novels(&docs),
        _ => Vec::new(),
    };
    crate::quality::books_without_printings(&mut found, &drawn, term);
    crate::ranking::mark(&mut found, term);
    crate::ranking::humble_namesakes(&mut found, term);
    crate::ranking::series_in_order(&mut found, term);
    // AniList's card stands where the book it is would have.
    novels.retain(|(_, book)| {
        let mut alone = vec![book.clone()];
        crate::sift::books_close(&mut alone, term);
        !alone.is_empty()
    });
    for (card, book) in &mut novels {
        crate::ranking::mark(std::slice::from_mut(book), term);
        card.rank = book.rank;
    }
    found.extend(novels.into_iter().map(|(card, _)| card));
    // Two sources in one list have no order of their own: the best answer
    // first, and for equals the order they came in.
    found.sort_by(|a, b| {
        b.rank
            .unwrap_or(0.0)
            .partial_cmp(&a.rank.unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(found)
}

/// The most books of one search AniList is asked about.
const ASKED_OF_ANILIST: usize = 12;

/// Leaves out the books that are a manga's or a light novel AniList has
/// (`anilist::theirs`): AniList's own card stands for it. First by what it
/// answered for the words typed, then by asking for each book that may be
/// one. A book AniList has not spoken of stays.
///
/// Answers the light novels that take a book's place, each with that book:
/// *Another MONSTER* is AniList's under a synonym that only starts with
/// "another monster", so its own answer for those words lists no card of it.
/// `listed` is the light novels that are listed for themselves.
async fn without_anilists(
    state: &AppState,
    user_id: i64,
    books: &mut Vec<SearchItem>,
    named: Option<&Value>,
    mut listed: Vec<i64>,
    kept_only: bool,
) -> Vec<(SearchItem, SearchItem)> {
    use crate::anilist::theirs::{self, Work};
    let work = |b: &SearchItem| Work {
        name: b.name.clone(),
        makers: b.authors.clone(),
        drawn: false,
    };
    let mut theirs: Vec<(SearchItem, i64, Option<Value>)> = Vec::new();
    if let Some(novels) = named.and_then(|n| n["novels"]["media"].as_array()) {
        books.retain(|b| {
            let Some(found) = theirs::behind(novels, &work(b)).filter(|_| b.in_library.is_none())
            else {
                return true;
            };
            let media = novels.iter().find(|m| m["id"] == found.id).cloned();
            theirs.push((b.clone(), found.id, media));
            false
        });
    }
    let people: Vec<String> = books
        .iter()
        .flat_map(|b| &b.authors)
        .map(|a| a.to_lowercase())
        .collect();
    let makers = crate::catalog::manga_makers_among(&state.pool, &people)
        .await
        .unwrap_or_default();
    let asked: Vec<Work> = books
        .iter()
        .filter(|b| {
            b.in_library.is_none()
                && (b.maybe_anilists
                    || b.authors.iter().any(|a| makers.contains(&a.to_lowercase())))
        })
        .take(ASKED_OF_ANILIST)
        .map(work)
        .collect();
    if !asked.is_empty() {
        let asking = theirs::with_media(state, &asked, kept_only, true);
        match timeout(MANGA_FOR_BOOKS, asking).await {
            Ok(Ok(found)) => {
                for (work, said) in asked.iter().zip(found) {
                    let Some(Some((found, media))) = said else {
                        continue;
                    };
                    let double = |b: &SearchItem| b.in_library.is_none() && b.name == work.name;
                    if let Some(book) = books.iter().find(|b| double(b)).cloned() {
                        books.retain(|b| !double(b));
                        theirs.push((book, found.id, found.novel.then_some(media)));
                    }
                }
            }
            Ok(Err(e)) => tracing::info!(error = %e, "books not checked with AniList"),
            Err(_) => tracing::info!("AniList slow; books listed unchecked"),
        }
    }
    let mut instead: Vec<(SearchItem, SearchItem)> = Vec::new();
    for (book, id, media) in theirs {
        let Some(media) = media.filter(|_| !listed.contains(&id)) else {
            continue;
        };
        listed.push(id);
        match anilist::media::novel_card(state, &media).await {
            Ok(Some(card)) => instead.push((card, book)),
            Ok(None) => {}
            Err(e) => tracing::warn!(error = %e, "a light novel's card not made"),
        }
    }
    let mut cards: Vec<SearchItem> = instead.iter().map(|(card, _)| card.clone()).collect();
    if let Err(e) = crate::routes::search::annotate_library(state, user_id, &mut cards).await {
        tracing::warn!(error = %e, "light novels not marked");
    }
    // One card may go as it is marked, never move.
    instead
        .into_iter()
        .filter_map(|(card, book)| {
            let marked = cards.iter().find(|c| c.anilist_id == card.anilist_id)?;
            Some((marked.clone(), book))
        })
        .collect()
}

/// How long a search waits to hear whether a studio has any titles.
const STUDIO_WAIT: Duration = Duration::from_millis(700);

/// How long a search waits for Open Library before answering "still
/// loading". The search goes on behind the answer and is kept, so asking
/// again a moment later is answered from what it found.
const BOOKS_WAIT: Duration = Duration::from_millis(1500);

/// Names Open Library is being asked about now, so asking again while one
/// runs waits for it rather than queueing a second call behind the first.
static ASKING_BOOKS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// A search of Open Library under way, or the wait for one someone else
/// started.
type Asking = tokio::task::JoinHandle<AppResult<Option<Vec<Value>>>>;

fn is_asking(key: &str) -> bool {
    ASKING_BOOKS
        .lock()
        .map(|a| a.iter().any(|k| k == key))
        .unwrap_or(false)
}

/// Ask Open Library for a name on a task of its own, which goes on whether
/// or not anyone waits for it, and keeps what it finds. When the name is
/// being asked about already, the task waits for that one to be kept
/// instead of queueing a second call. Its answer is `None` when the account
/// moved on to another name before Open Library was reached.
fn asking_books(state: &AppState, term: &str, user_id: i64) -> Asking {
    let key = term.to_lowercase();
    let running = is_asking(&key);
    if !running {
        if let Ok(mut asking) = ASKING_BOOKS.lock() {
            asking.push(key.clone());
        }
    }
    // A visitor's searches are nobody's in particular: each is made.
    let asker = (user_id != crate::auth::NOBODY).then_some(user_id);
    let (owned, typed) = (state.clone(), term.to_string());
    tokio::spawn(async move {
        if running {
            while is_asking(&key) {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            return crate::openlibrary::kept_search(&owned, &typed).await;
        }
        let found = crate::openlibrary::search_docs(&owned, &typed, asker).await;
        if let Ok(mut asking) = ASKING_BOOKS.lock() {
            asking.retain(|k| *k != key);
        }
        found
    })
}

/// Open Library's answer when it comes within `BOOKS_WAIT`, else `None`:
/// the search goes on behind.
async fn waited(asking: Asking, term: &str) -> AppResult<Option<Vec<Value>>> {
    match timeout(BOOKS_WAIT, asking).await {
        Ok(Ok(found)) => found,
        Ok(Err(e)) => {
            if let Ok(mut asking) = ASKING_BOOKS.lock() {
                asking.retain(|k| *k != term.to_lowercase());
            }
            Err(AppError::Books(format!("book search stopped: {e}")))
        }
        Err(_) => Ok(None),
    }
}

/// TMDB finds people by every name they have ever gone by, so "Tom & Jerry"
/// answers with two actors once credited that way. When the name is plainly
/// a title's, and a person's own name does not answer it, they go.
async fn names_a_title(state: &AppState, typed: &[String]) -> bool {
    let term = typed.join(" ");
    let Ok(raw) = state.tmdb.search_multi(&term, 1).await else {
        return false;
    };
    raw["results"].as_array().into_iter().flatten().any(|r| {
        models::str_at(r, "title")
            .or_else(|| models::str_at(r, "name"))
            .filter(|_| r["media_type"].as_str() != Some("person"))
            .is_some_and(|name| text::closeness(&name, typed) <= Closeness::Starts)
    })
}

/// How many times better known the best answer is before a person named
/// exactly what was typed stops leading the list.
const NAMESAKE_PERSON: f64 = 20.0;

async fn people(state: &AppState, term: &str) -> AppResult<Vec<Value>> {
    let raw = state.tmdb.search_person(term).await?;
    let typed = text::words(term);
    let mut found: Vec<(Closeness, usize, f64, Value)> = raw["results"]
        .as_array()
        .into_iter()
        .flatten()
        .take(20)
        .enumerate()
        .filter_map(|(i, p)| {
            // Someone TMDB marks adult, or known only for what search would
            // leave out, is not shown.
            if p["adult"].as_bool() == Some(true) {
                return None;
            }
            // (name, poster) of each title they are known for that search
            // would show.
            let known: Vec<(String, Option<String>)> = p["known_for"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|t| {
                    let name = models::str_at(t, "title").or_else(|| models::str_at(t, "name"))?;
                    if t["adult"].as_bool() == Some(true) || crate::sift::explicit(&name) {
                        return None;
                    }
                    // A film has a title and a show a name, when TMDB leaves
                    // out which it is.
                    let kind = models::str_at(t, "media_type").unwrap_or_else(|| {
                        if t["title"].is_string() {
                            "movie"
                        } else {
                            "tv"
                        }
                        .to_string()
                    });
                    let item = SearchItem::from_value(t, Some(&kind));
                    if item.as_ref().is_some_and(crate::sift::adult) {
                        return None;
                    }
                    Some((name, models::str_at(t, "poster_path")))
                })
                .take(3)
                .collect();
            // Someone with no photo borrows the poster of what they are known for.
            let stand_in = known.iter().find_map(|(_, poster)| poster.clone());
            let known: Vec<String> = known.into_iter().map(|(name, _)| name).collect();
            let name = models::str_at(p, "name")?;
            // Known for nothing: a page with no credits to show.
            if known.is_empty() {
                return None;
            }
            Some((
                text::closeness(&name, &typed),
                i,
                p["popularity"].as_f64().unwrap_or(0.0),
                json!({
                    "id": p["id"].as_i64()?,
                    "name": name,
                    "profile_path": models::str_at(p, "profile_path"),
                    "department": models::str_at(p, "known_for_department"),
                    "known_for": known,
                    "stand_in": stand_in,
                }),
            ))
        })
        .collect();
    let answered = found.iter().any(|f| f.0 < Closeness::Loose);
    if !answered && !found.is_empty() && names_a_title(state, &typed).await {
        found.clear();
    }
    if answered {
        // Someone by this name exists; aliases of others are noise.
        found.retain(|f| f.0 < Closeness::Loose);
    }
    // Someone named exactly what was typed but known twenty times less than
    // the best known answer is only a namesake, listed after the rest:
    // "nolan" listed two actors called Nolan, with no photo, over
    // Christopher Nolan.
    let best = found.iter().map(|f| f.2).fold(0.0, f64::max);
    for f in &mut found {
        if f.0 < Closeness::AllWords && f.2 * NAMESAKE_PERSON < best {
            f.0 = Closeness::Loose;
        }
    }
    // A surname answers a word as well as a first name does, so a name that
    // starts with the words and one that holds them all stand together, the
    // better known first: TMDB listed Nolan North, Nolan Gould and Nolan
    // Hemmings over Christopher Nolan.
    let tier = |c: Closeness| match c {
        Closeness::Starts => Closeness::AllWords,
        other => other,
    };
    found.sort_by(|a, b| {
        tier(a.0)
            .cmp(&tier(b.0))
            .then(b.2.total_cmp(&a.2))
            .then(a.1.cmp(&b.1))
    });
    Ok(found.into_iter().map(|f| f.3).collect())
}

/// One company's row, ready for ranking.
struct Studio {
    rank: (Closeness, bool),
    plain: String,
    order: usize,
    value: Value,
}

/// Studios from TMDB's company search and from the titles this Frog holds.
///
/// TMDB lists every shell company that ever shared a word with the query, and
/// several entries for one studio, usually only one of them with a logo: that
/// is why so many came up blank. Entries with the same name become one, the
/// one with a logo, and a logo-less one only stays if its name answers what
/// was typed. A studio with no logo anywhere is drawn by its name alone;
/// nothing is guessed.
async fn studios(state: &AppState, term: &str) -> AppResult<Vec<Value>> {
    let typed = text::words(term);
    let raw = state.tmdb.search_company(term).await?;
    let mut found: Vec<Studio> = Vec::new();
    let mut add = |id: i64, name: String, logo: Option<String>, country: Option<String>| {
        let close = text::closeness(&name, &typed);
        if logo.is_none() && close > Closeness::Starts {
            return;
        }
        let plain = anilist::plain(&name);
        if let Some(known) = found.iter_mut().find(|s| s.plain == plain) {
            if known.value["logo_path"].is_null() && logo.is_some() {
                known.value["logo_path"] = json!(logo);
                known.value["id"] = json!(id);
                known.rank.1 = false;
            }
            return;
        }
        let order = found.len();
        found.push(Studio {
            rank: (close, logo.is_none()),
            plain,
            order,
            value: json!({ "id": id, "name": name, "logo_path": logo, "country": country }),
        });
    };
    for c in raw["results"].as_array().into_iter().flatten() {
        let (Some(id), Some(name)) = (c["id"].as_i64(), models::str_at(c, "name")) else {
            continue;
        };
        add(
            id,
            name,
            models::str_at(c, "logo_path"),
            models::str_at(c, "origin_country").filter(|s| !s.is_empty()),
        );
    }
    let pattern = term.replace(['\\', '%', '_'], "");
    let known = studios::known(&state.pool, &pattern).await?;
    for (id, name, logo, _) in known {
        add(id, name, logo, None);
    }
    // A studio by this name exists: "A25" is not what "A24" was looking for.
    if found.iter().any(|s| s.rank.0 < Closeness::Loose) {
        found.retain(|s| s.rank.0 < Closeness::Loose);
    }
    found.sort_by_key(|s| (s.rank, s.order));
    found.truncate(20);

    // A studio with nothing to its name would open on an empty page: those
    // go, logo or not. One whose titles this Frog holds is kept without asking.
    let ids: Vec<i64> = found
        .iter()
        .filter_map(|s| s.value["id"].as_i64())
        .collect();
    let held = studios::held(&state.pool, &ids).await?;
    let checks = found.iter().map(|s| {
        let id = s.value["id"].as_i64().unwrap_or(0);
        let ask = !held.contains(&id);
        // A studio with no logo is asked about anyway, for a poster to wear.
        let bare = s.value["logo_path"].is_null();
        let owned = state.clone();
        async move {
            if !ask && !bare {
                return (true, None);
            }
            // Asked behind the answer, so a slow one is kept for next time.
            let asked = tokio::spawn(async move { titles_of(&owned, id).await });
            match timeout(STUDIO_WAIT, asked).await {
                Ok(Ok((has, poster))) => (!ask || has, poster),
                // Not known in time: a studio with a logo is given the benefit.
                _ => (!ask || !bare, None),
            }
        }
    });
    let answers = futures_util::future::join_all(checks).await;
    Ok(found
        .into_iter()
        .zip(answers)
        .filter_map(|(mut s, (keep, poster))| {
            if s.value["logo_path"].is_null() {
                s.value["stand_in"] = json!(poster);
            }
            keep.then_some(s.value)
        })
        .collect())
}

/// Whether TMDB has any film or show under a company, and the poster of its
/// most popular one. A failed answer keeps the company: better a page with
/// less than a search with gaps.
async fn titles_of(state: &AppState, id: i64) -> (bool, Option<String>) {
    let mut has = false;
    for kind in ["movie", "tv"] {
        match state.tmdb.by_company(kind, id, 1).await {
            Ok(r) if r["total_results"].as_i64().unwrap_or(0) > 0 => {
                has = true;
                let poster = r["results"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|t| SearchItem::from_value(t, Some(kind)))
                    .filter(|t| !crate::sift::adult(t))
                    .find_map(|t| t.poster_path);
                if poster.is_some() {
                    return (true, poster);
                }
            }
            Ok(_) => {}
            Err(_) => return (true, None),
        }
    }
    (has, None)
}

/// Characters from two places: the casts of every film and show this Frog
/// holds, and AniList's character search for anime, whose casts TMDB mostly
/// lists by voice actor alone.
async fn characters(state: &AppState, term: &str, named: &Value) -> AppResult<Vec<Value>> {
    let mut out = cast_characters(state, term).await?;
    if !named.is_null() {
        out.extend(anime_characters(state, term, named).await?);
    }
    Ok(out)
}

/// A character as search shows one: the character's own name and the title
/// they are from. Their picture is the title's poster, never the actor's
/// photo: a face belongs to a person, and People is where people are.
async fn cast_characters(state: &AppState, term: &str) -> AppResult<Vec<Value>> {
    let typed = text::words(term);
    if typed.is_empty() {
        return Ok(Vec::new());
    }
    let pattern = typed.join(" ").replace(['\\', '%', '_'], "");
    let rows = crate::catalog::characters_named(&state.pool, &pattern).await?;

    let mut out: Vec<(Closeness, Value)> = Vec::new();
    for (id, kind, provider, key, title, poster, character, actor, actor_id) in rows {
        let source = provider
            .zip(key)
            .and_then(|(p, k)| ExternalId::parse(&p, &k));
        let same = out.iter().any(|(_, o)| {
            o["name"].as_str() == Some(character.as_str()) && o["title"]["id"].as_i64() == Some(id)
        });
        if same {
            continue;
        }
        out.push((
            text::closeness(&character, &typed),
            json!({
                "name": character,
                "image": poster.as_ref().map(|p| json!({ "source": "tmdb", "path": p })),
                "actor": actor.map(|name| json!({ "id": actor_id, "name": name })),
                "title": {
                    "id": id,
                    "kind": kind,
                    "tmdb_id": source.as_ref().and_then(ExternalId::tmdb_id),
                    "name": title,
                    "poster_path": poster,
                },
            }),
        ));
    }
    out.sort_by_key(|(close, _)| *close);
    Ok(out.into_iter().take(20).map(|(_, v)| v).collect())
}

/// AniList's own CDN path for an image, which the image route fetches from
/// AniList and keeps, the way it does TMDB's.
fn anilist_image(url: &str) -> Option<String> {
    url.strip_prefix("https://s4.anilist.co/file/anilistcdn/")
        .map(str::to_string)
}

/// The characters in an AniList name search (`anilist::media::search_by_name`).
async fn anime_characters(state: &AppState, term: &str, data: &Value) -> AppResult<Vec<Value>> {
    // AniList matches loosely ("nolan" finds "Norland"); keep the characters
    // whose name, in any form, really holds what was typed.
    let needle = anilist::plain(term);
    let mut out = Vec::new();
    for c in data["characters"]["characters"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let Some(name) = c["name"]["full"].as_str() else {
            continue;
        };
        let names = [&c["name"]["full"], &c["name"]["native"]]
            .into_iter()
            .chain(c["name"]["alternative"].as_array().into_iter().flatten())
            .filter_map(Value::as_str);
        if !names.map(anilist::plain).any(|n| n.contains(&needle)) {
            continue;
        }
        let media = &c["media"]["nodes"][0];
        // A character from no anime has nothing to lead to.
        if media.is_null() {
            continue;
        }
        let show = media["title"]["english"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| media["title"]["romaji"].as_str());
        // Which TMDB title that is, if Fribb's list knows it.
        let placed = match media["id"].as_i64() {
            Some(id) => anilist::tmdb_of(&state.pool, id).await?,
            None => None,
        };
        let title = match placed {
            Some((kind, tmdb_id)) => {
                let poster =
                    crate::catalog::poster_of(&state.pool, &ExternalId::tmdb(&kind, tmdb_id))
                        .await?;
                json!({ "kind": kind, "tmdb_id": tmdb_id, "name": show,
                        "poster_path": poster })
            }
            // Not on TMDB: the page Frog makes from AniList.
            None => match media["id"].as_i64() {
                Some(id) => json!({
                    "kind": if media["format"].as_str() == Some("MOVIE") { "movie" } else { "tv" },
                    "tmdb_id": null,
                    "anilist_id": id,
                    "name": show,
                    "poster_path": anilist::media::image_path(media["coverImage"]["extraLarge"].as_str()),
                }),
                None => json!({ "kind": null, "tmdb_id": null, "name": show, "poster_path": null }),
            },
        };
        out.push(json!({
            "name": name,
            "image": c["image"]["medium"]
                .as_str()
                .and_then(anilist_image)
                .map(|p| json!({ "source": "anilist", "path": p })),
            "actor": null,
            "title": title,
        }));
    }
    Ok(out)
}

#[derive(Deserialize)]
pub struct PageQuery {
    #[serde(default)]
    page: Option<u32>,
}

/// A studio, and what it made, films and shows together, most popular first,
/// a page at a time: everything it made, not only the first page.
pub async fn studio(
    viewer: Viewer,
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<PageQuery>,
) -> AppResult<Json<Value>> {
    let page = q.page.unwrap_or(1).clamp(1, 500);
    // A studio AniList knows: the same page, from AniList.
    if id < 0 {
        let (mut header, mut items, more) = anilist::media::studio(&state, -id, page).await?;
        annotate_library(&state, viewer.user_id(), &mut items).await?;
        if let Some(name) = header["name"].as_str().map(str::to_string) {
            header["logo_path"] = json!(studios::logo(&state, &name).await);
        }
        header["titles"] = json!(items);
        header["next_page"] = json!(more.then_some(page + 1));
        return Ok(Json(header));
    }
    let raw = state.tmdb.company(id).await?;
    let (films, shows) = tokio::join!(
        state.tmdb.by_company("movie", id, page),
        state.tmdb.by_company("tv", id, page)
    );
    let mut items: Vec<SearchItem> = Vec::new();
    let mut more = false;
    for (kind, list) in [("movie", films), ("tv", shows)] {
        let Ok(list) = list else { continue };
        let total = list["total_pages"].as_u64().unwrap_or(0) as u32;
        more |= page < total.min(500);
        items.extend(
            list["results"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| SearchItem::from_value(v, Some(kind))),
        );
    }
    items.sort_by(|a, b| {
        b.popularity
            .unwrap_or(0.0)
            .total_cmp(&a.popularity.unwrap_or(0.0))
    });
    crate::routes::search::listed(&state, viewer.user_id(), &mut items, "").await?;
    for item in &mut items {
        item.overview = None;
    }

    Ok(Json(json!({
        "id": id,
        "name": models::str_at(&raw, "name"),
        "logo_path": models::str_at(&raw, "logo_path"),
        "description": models::str_at(&raw, "description").filter(|s| !s.is_empty()),
        "headquarters": models::str_at(&raw, "headquarters").filter(|s| !s.is_empty()),
        "country": models::str_at(&raw, "origin_country").filter(|s| !s.is_empty()),
        "homepage": models::str_at(&raw, "homepage").filter(|s| !s.is_empty()),
        "titles": items,
        "next_page": more.then_some(page + 1),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_light_novel_is_asked_for_by_its_name() {
        assert_eq!(work_of("overlord light novel"), work_of("overlord"));
        assert_eq!(work_of("re zero ln"), work_of("re zero"));
        assert_eq!(work_of("light novel"), text::work_named("light novel"));
    }
}
