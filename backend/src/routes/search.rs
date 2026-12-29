use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::Viewer;
use crate::catalog::ExternalId;
use crate::error::{AppError, AppResult};
use crate::shelves::{self, Rules};
use crate::state::AppState;
use crate::text::{self, Closeness};
use crate::tmdb::models::{self, SearchItem};

/// The genres Frog stores (`crate::genres`: the film words for films and
/// shows alike), with TMDB's ids for each in its film list and its show list.
/// TMDB keeps two lists, and one show genre can stand for two of these
/// (Sci-Fi & Fantasy is Science Fiction and Fantasy).
pub const GENRES: [(&str, &[i64], &[i64]); 24] = [
    ("Action", &[28], &[10759]),
    ("Adventure", &[12], &[10759]),
    ("Animation", &[16], &[16]),
    ("Comedy", &[35], &[35]),
    ("Crime", &[80], &[80]),
    ("Documentary", &[99], &[99]),
    ("Drama", &[18], &[18]),
    ("Family", &[10751], &[10751, 10762]),
    ("Fantasy", &[14], &[10765]),
    ("History", &[36], &[]),
    ("Horror", &[27], &[]),
    ("Music", &[10402], &[]),
    ("Mystery", &[9648], &[9648]),
    ("News", &[], &[10763]),
    ("Politics", &[], &[10768]),
    ("Reality", &[], &[10764]),
    ("Romance", &[10749], &[]),
    ("Science Fiction", &[878], &[10765]),
    ("Soap", &[], &[10766]),
    ("Talk", &[], &[10767]),
    ("Thriller", &[53], &[]),
    ("TV Movie", &[10770], &[]),
    ("War", &[10752], &[10768]),
    ("Western", &[37], &[37]),
];

fn genre_ids(name: &str) -> Vec<i64> {
    GENRES
        .iter()
        .find(|g| g.0 == name)
        .map(|g| g.1.iter().chain(g.2.iter()).copied().collect())
        .unwrap_or_default()
}

/// The genres to offer: the one vocabulary every title is stored in.
pub async fn genres(_: Viewer) -> Json<Value> {
    let names: Vec<&str> = GENRES.iter().map(|g| g.0).collect();
    Json(json!({ "genres": names }))
}

#[derive(Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default = "first_page")]
    pub page: u32,
    /// movie | tv
    pub kind: Option<String>,
    /// Any of these, comma separated.
    pub genres: Option<String>,
    pub from_year: Option<i32>,
    pub to_year: Option<i32>,
    /// What the title's own provider scores it, 0-100.
    pub min_score: Option<f64>,
    /// Any of these library statuses, comma separated; `none` is not in the
    /// library.
    pub statuses: Option<String>,
    /// popular | rating | newest | oldest; best match when absent.
    pub sort: Option<String>,
    /// Where it comes from: one ISO 3166 code.
    pub country: Option<String>,
}

fn first_page() -> u32 {
    1
}

/// A search's filters, the same ones a smart shelf has where they mean the
/// same thing.
#[derive(Debug, Default, PartialEq, Clone)]
struct Filters {
    kind: Option<String>,
    genres: Vec<String>,
    from_year: Option<i32>,
    to_year: Option<i32>,
    min_score: Option<f64>,
    statuses: Vec<String>,
    sort: Option<String>,
    country: Option<String>,
}

fn list(raw: &Option<String>) -> Vec<String> {
    raw.as_deref()
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

impl Filters {
    fn from_query(q: &SearchQuery) -> AppResult<Self> {
        let kind = q.kind.clone().filter(|k| !k.is_empty());
        if kind.as_deref().is_some_and(|k| k != "movie" && k != "tv") {
            return Err(AppError::BadRequest("That isn't a film or a show.".into()));
        }
        let sort = q.sort.clone().filter(|s| !s.is_empty());
        if sort
            .as_deref()
            .is_some_and(|s| !matches!(s, "popular" | "rating" | "newest" | "oldest"))
        {
            return Err(AppError::BadRequest("Search can't sort by that.".into()));
        }
        let statuses = list(&q.statuses);
        if statuses
            .iter()
            .any(|s| s != "none" && !crate::store::STATUSES.contains(&s.as_str()))
        {
            return Err(AppError::BadRequest("That isn't a status.".into()));
        }
        let country = q
            .country
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(str::to_ascii_uppercase);
        if country
            .as_deref()
            .is_some_and(|c| c.len() != 2 || !c.bytes().all(|b| b.is_ascii_uppercase()))
        {
            return Err(AppError::BadRequest("That isn't a country.".into()));
        }
        Ok(Self {
            country,
            kind,
            genres: list(&q.genres),
            from_year: q.from_year,
            to_year: q.to_year,
            min_score: q.min_score.filter(|s| *s > 0.0),
            statuses,
            sort,
        })
    }

    fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether only what is in the library can match.
    fn library_only(&self) -> bool {
        !self.statuses.is_empty() && !self.statuses.iter().any(|s| s == "none")
    }

    fn matches(&self, item: &SearchItem) -> bool {
        if self.kind.as_deref().is_some_and(|k| k != item.kind) {
            return false;
        }
        if self
            .country
            .as_ref()
            .is_some_and(|c| !item.countries.contains(c))
        {
            return false;
        }
        if self.from_year.is_some() || self.to_year.is_some() {
            let Some(year) = item.year else { return false };
            if self.from_year.is_some_and(|y| year < y) || self.to_year.is_some_and(|y| year > y) {
                return false;
            }
        }
        if let Some(min) = self.min_score {
            if item.vote.unwrap_or(0.0) * 10.0 < min {
                return false;
            }
        }
        self.genres.is_empty()
            || self
                .genres
                .iter()
                .any(|g| genre_ids(g).iter().any(|id| item.genre_ids.contains(id)))
    }

    /// Whether films (or shows) can match the chosen genres at all. Talk is
    /// only a show's genre and Horror only a film's; asking for Talk must
    /// leave films out, not bring them back unfiltered.
    fn fits_kind(&self, kind: &str) -> bool {
        self.genres.is_empty()
            || self.genres.iter().any(|g| {
                GENRES
                    .iter()
                    .find(|x| x.0 == g)
                    .is_some_and(|x| !if kind == "movie" { x.1 } else { x.2 }.is_empty())
            })
    }

    /// Both "not in my library" and some library status: the library part is
    /// read from the library, since TMDB's pages hold only a little of it.
    fn library_and_beyond(&self) -> bool {
        self.statuses.iter().any(|s| s == "none") && self.statuses.iter().any(|s| s != "none")
    }

    /// After `annotate_library`: which results the status filter keeps.
    fn matches_status(&self, item: &SearchItem) -> bool {
        self.statuses.is_empty()
            || match &item.in_library {
                Some(status) => self.statuses.contains(status),
                None => self.statuses.iter().any(|s| s == "none"),
            }
    }

    fn sorted(&self, items: &mut [SearchItem]) {
        let date = |i: &SearchItem| i.year.unwrap_or(0);
        match self.sort.as_deref() {
            Some("popular") => items.sort_by(|a, b| {
                b.popularity
                    .unwrap_or(0.0)
                    .total_cmp(&a.popularity.unwrap_or(0.0))
            }),
            Some("rating") => {
                items.sort_by(|a, b| b.vote.unwrap_or(0.0).total_cmp(&a.vote.unwrap_or(0.0)))
            }
            Some("newest") => items.sort_by_key(|i| std::cmp::Reverse(date(i))),
            Some("oldest") => items.sort_by_key(|i| {
                let year = date(i);
                if year == 0 {
                    i32::MAX
                } else {
                    year
                }
            }),
            _ => {}
        }
    }

    /// TMDB's own parameters for these filters.
    fn discover_params(&self, kind: &str) -> Vec<(&'static str, String)> {
        let dated = if kind == "movie" {
            "primary_release_date"
        } else {
            "first_air_date"
        };
        let mut params: Vec<(&'static str, String)> = Vec::new();
        let (gte, lte) = if kind == "movie" {
            ("primary_release_date.gte", "primary_release_date.lte")
        } else {
            ("first_air_date.gte", "first_air_date.lte")
        };
        if let Some(y) = self.from_year {
            params.push((gte, format!("{y}-01-01")));
        }
        if let Some(y) = self.to_year {
            params.push((lte, format!("{y}-12-31")));
        }
        if let Some(min) = self.min_score {
            params.push(("vote_average.gte", format!("{:.1}", min / 10.0)));
        }
        if let Some(country) = &self.country {
            params.push(("with_origin_country", country.clone()));
        }
        let mut ids: Vec<String> = Vec::new();
        for g in self
            .genres
            .iter()
            .filter_map(|g| GENRES.iter().find(|x| x.0 == g))
        {
            for id in if kind == "movie" { g.1 } else { g.2 } {
                let id = id.to_string();
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
        if !ids.is_empty() {
            // A pipe is any of them, as on a shelf.
            params.push(("with_genres", ids.join("|")));
        }
        let sort = match self.sort.as_deref() {
            Some("rating") => "vote_average.desc".to_string(),
            Some("newest") => format!("{dated}.desc"),
            Some("oldest") => format!("{dated}.asc"),
            _ => "popularity.desc".to_string(),
        };
        // Top rated means rated by enough people to say so; and the very
        // oldest and newest entries are mostly empty ones.
        let votes = if self.sort.is_some() { 50 } else { 5 };
        params.push(("vote_count.gte", votes.to_string()));
        params.push(("sort_by", sort));
        params
    }
}

/// How many of TMDB's pages one filtered search reads. TMDB can only filter
/// when there is no name, so a name and filters are matched here.
const FILTERED_PAGES: u32 = 3;

/// The most a search may say. Titles run long, but nothing anyone types is
/// longer, and the providers answer a longer one with an error.
pub const TERM_MAX: usize = 200;

/// The words searched for, trimmed, or a 400 when they run past `TERM_MAX`.
pub fn checked_term(q: &str) -> AppResult<&str> {
    let term = q.trim();
    if term.chars().count() > TERM_MAX {
        return Err(AppError::BadRequest(format!(
            "Search for at most {TERM_MAX} characters."
        )));
    }
    Ok(term)
}

pub async fn search(
    viewer: Viewer,
    State(state): State<AppState>,
    Query(q): Query<SearchQuery>,
) -> AppResult<Json<Value>> {
    let term = checked_term(&q.q)?;
    let filters = Filters::from_query(&q)?;
    if term.is_empty() && filters.is_empty() {
        return Err(AppError::BadRequest(
            "give me something to search for".into(),
        ));
    }
    if filters.library_only() {
        let items = from_library(&state, viewer.user_id(), term, &filters).await?;
        let items = in_country(&state, &filters, items).await;
        return Ok(Json(
            json!({ "page": 1, "next_page": null, "results": items }),
        ));
    }

    let page = q.page.clamp(1, 500);
    let first = page == 1 && !term.is_empty();
    let (mut items, mut next_page) = found(&state, viewer.user_id(), term, &filters, page).await?;
    let person_first = first && names_a_person(&state, term).await;
    // Nothing carries the words typed: most likely a slip, so the known name
    // nearest to them is searched for instead, and the answer says so.
    let mut spelled = None;
    if first && !person_first && crate::spelling::unanswered(&items, term) {
        if let Some(meant) =
            crate::spelling::corrected(&state, term, &["movie", "tv", "anime"]).await
        {
            let again = found(&state, viewer.user_id(), &meant, &filters, page).await?;
            if !again.0.is_empty() {
                (items, next_page) = again;
                spelled = Some(meant);
            }
        }
    }
    let term = spelled.as_deref().unwrap_or(term);
    crate::quality::one_each(&mut items);
    items.retain(|i| filters.matches_status(i));
    if page == 1 && filters.library_and_beyond() {
        let mine = Filters {
            statuses: filters
                .statuses
                .iter()
                .filter(|s| *s != "none")
                .cloned()
                .collect(),
            sort: filters.sort.clone(),
            ..filters.clone()
        };
        let owned = from_library(&state, viewer.user_id(), term, &mine).await?;
        let mut owned = in_country(&state, &filters, owned).await;
        items.retain(|i| i.id.is_none() || !owned.iter().any(|o| o.id == i.id));
        owned.append(&mut items);
        items = owned;
    }
    filters.sorted(&mut items);
    // After the library is known, which counts (`ranking::score`).
    crate::ranking::mark(&mut items, term);

    Ok(Json(json!({
        "page": page,
        "next_page": next_page,
        "person_first": person_first,
        "spelled": spelled,
        "results": items,
    })))
}

/// One page of titles for a name, or for filters alone, with what Frog
/// keeps of that name among them, held to the listing rules.
async fn found(
    state: &AppState,
    user_id: i64,
    term: &str,
    filters: &Filters,
    page: u32,
) -> AppResult<(Vec<SearchItem>, Option<u32>)> {
    let (mut items, next_page) = if term.is_empty() {
        discovered(state, filters, page).await?
    } else {
        named(state, term, filters, page).await?
    };
    if page == 1 && !term.is_empty() {
        let mut known = known_titles(state, user_id, term).await?;
        if filters.country.is_some() {
            with_countries(state, &mut known).await;
        }
        let known = known.into_iter().filter(|i| filters.matches(i)).collect();
        items = merge_known(items, known, term);
    }
    listed(state, user_id, &mut items, term).await?;
    Ok((items, next_page))
}

/// Whether someone typed a person's whole name and no title's. TMDB's mixed
/// search already says, so the page knows the order of its sections before
/// the people themselves arrive, and nothing moves when they do.
async fn names_a_person(state: &AppState, term: &str) -> bool {
    let Ok(raw) = state.tmdb.search_multi(term, 1).await else {
        return false;
    };
    let typed = text::words(term);
    let mut person = false;
    for r in raw["results"].as_array().into_iter().flatten() {
        let name = r["title"].as_str().or(r["name"].as_str()).unwrap_or("");
        if text::closeness(name, &typed) == Closeness::Exact {
            if r["media_type"].as_str() != Some("person") {
                return false;
            }
            person = true;
        }
    }
    person
}

/// A tag typed with its words apart, as one word: "#like me" is #LikeMe.
/// TMDB finds a name written as one word only by that word, so a tag is
/// asked for both ways.
fn run_together(term: &str) -> Option<String> {
    if !term.trim_start().starts_with(['#', '@']) {
        return None;
    }
    let words = text::words(term);
    (words.len() > 1).then(|| words.concat())
}

/// Titles by name from TMDB, ranked. With filters, as many of TMDB's pages
/// as it takes to have something to show, each matched here.
async fn named(
    state: &AppState,
    term: &str,
    filters: &Filters,
    page: u32,
) -> AppResult<(Vec<SearchItem>, Option<u32>)> {
    let pages = if filters.is_empty() {
        1
    } else {
        FILTERED_PAGES
    };
    // Films and shows asked for apart, side by side: the mixed search shares
    // its twenty a page with people, so after the quality gate a page could
    // hold no films at all, and each Show more added one or two.
    let mut items = Vec::new();
    let mut last = page;
    let mut total = page;
    for n in page..page + pages {
        let (films, shows) = tokio::join!(
            state.tmdb.search_kind("movie", term, n),
            state.tmdb.search_kind("tv", term, n)
        );
        let (films, shows) = (films?, shows?);
        let pages_of = |raw: &Value| raw["total_pages"].as_i64().unwrap_or(1) as u32;
        total = pages_of(&films).max(pages_of(&shows));
        items.extend(collect(&films, Some("movie")));
        items.extend(collect(&shows, Some("tv")));
        if n == 1 {
            if let Some(joined) = run_together(term) {
                // Extra, so its failing takes nothing from the search itself.
                let (films, shows) = tokio::join!(
                    state.tmdb.search_kind("movie", &joined, 1),
                    state.tmdb.search_kind("tv", &joined, 1)
                );
                items.extend(films.iter().flat_map(|raw| collect(raw, Some("movie"))));
                items.extend(shows.iter().flat_map(|raw| collect(raw, Some("tv"))));
            }
        }
        last = n;
        if n >= total {
            break;
        }
    }
    if filters.country.is_some() {
        // Asking where each title comes from costs a call apiece, so only
        // for what every other filter keeps.
        let rest = Filters {
            country: None,
            ..filters.clone()
        };
        items.retain(|i| rest.matches(i));
        with_countries(state, &mut items).await;
    }
    items.retain(|i| filters.matches(i));
    rank(&mut items, term);
    Ok((items, (last < total).then_some(last + 1)))
}

/// What the library holds from the filter's country, when one is chosen.
async fn in_country(
    state: &AppState,
    filters: &Filters,
    items: Vec<SearchItem>,
) -> Vec<SearchItem> {
    if filters.country.is_none() {
        return items;
    }
    let mut items = items;
    with_countries(state, &mut items).await;
    items.retain(|i| filters.matches(i));
    items
}

/// Where each title comes from, where its result did not say: TMDB's film
/// results carry no country. A kept title's own countries first, else its
/// detail, which TMDB's cache usually has.
async fn with_countries(state: &AppState, items: &mut [SearchItem]) {
    use futures_util::stream::{self, StreamExt};
    let wanted: Vec<(usize, Option<i64>, String, Option<i64>)> = items
        .iter()
        .enumerate()
        .filter(|(_, i)| i.countries.is_empty())
        .map(|(n, i)| (n, i.id, i.kind.clone(), i.tmdb_id))
        .collect();
    let found: Vec<(usize, Vec<String>)> = stream::iter(wanted)
        .map(|(n, id, kind, tmdb)| async move { (n, countries_of(state, id, &kind, tmdb).await) })
        .buffer_unordered(8)
        .collect()
        .await;
    for (n, countries) in found {
        items[n].countries = countries;
    }
}

async fn countries_of(
    state: &AppState,
    id: Option<i64>,
    kind: &str,
    tmdb: Option<i64>,
) -> Vec<String> {
    if let Some(id) = id {
        match crate::catalog::countries(&state.pool, id).await {
            Ok(kept) if !kept.is_empty() => return kept,
            Ok(_) => {}
            Err(e) => tracing::warn!(error = %e, "a title's countries could not be read"),
        }
    }
    let Some(tmdb) = tmdb else {
        return Vec::new();
    };
    let key = (kind == "movie", tmdb);
    if let Some(known) = ORIGINS.lock().ok().and_then(|m| m.get(&key).cloned()) {
        return known;
    }
    let detail = match kind {
        "movie" => state.tmdb.movie(tmdb).await,
        "tv" => state.tmdb.tv(tmdb).await,
        _ => return Vec::new(),
    };
    let Ok(detail) = detail else {
        return Vec::new();
    };
    let countries = crate::catalog::origin(&detail).0;
    if let Ok(mut known) = ORIGINS.lock() {
        if known.len() >= ORIGINS_MOST {
            known.clear();
        }
        known.insert(key, countries.clone());
    }
    countries
}

/// Where TMDB titles come from, by (is a film, TMDB id), as their details
/// said: a detail is large to read again for two letters, and where a title
/// comes from does not change.
static ORIGINS: std::sync::LazyLock<std::sync::Mutex<Origins>> =
    std::sync::LazyLock::new(Default::default);

/// Countries by (is a film, TMDB id).
type Origins = HashMap<(bool, i64), Vec<String>>;

/// Forgotten whole past this many, which is a few hundred kilobytes.
const ORIGINS_MOST: usize = 20_000;

/// Titles by filters alone, from TMDB's browse. Films and shows together are
/// two lists; they are told apart by their badges and merged by popularity.
async fn discovered(
    state: &AppState,
    filters: &Filters,
    page: u32,
) -> AppResult<(Vec<SearchItem>, Option<u32>)> {
    let kinds: &[&str] = match filters.kind.as_deref() {
        Some("movie") => &["movie"],
        Some(_) => &["tv"],
        None => &["movie", "tv"],
    };
    let mut items = Vec::new();
    let mut more = false;
    for kind in kinds.iter().filter(|k| filters.fits_kind(k)) {
        let params = filters.discover_params(kind);
        let raw = state.tmdb.discover(kind, &params, page).await?;
        more |= raw["total_pages"].as_i64().unwrap_or(1) > i64::from(page);
        items.extend(collect(&raw, Some(kind)));
    }
    if let Some(country) = &filters.country {
        // TMDB chose them by it, and its film results do not say.
        for item in items.iter_mut().filter(|i| i.countries.is_empty()) {
            item.countries.push(country.clone());
        }
    }
    if filters.sort.is_none() {
        items.sort_by(|a, b| {
            b.popularity
                .unwrap_or(0.0)
                .total_cmp(&a.popularity.unwrap_or(0.0))
        });
    }
    Ok((items, more.then_some(page + 1)))
}

/// The library, through the same rules a smart shelf uses.
async fn from_library(
    state: &AppState,
    user_id: i64,
    term: &str,
    filters: &Filters,
) -> AppResult<Vec<SearchItem>> {
    let rules = Rules {
        kind: filters.kind.clone(),
        statuses: filters.statuses.clone(),
        genres: filters.genres.clone(),
        from_year: filters.from_year,
        to_year: filters.to_year,
        sort: Some(
            match filters.sort.as_deref() {
                Some("newest") | Some("oldest") => "release",
                Some("rating") => "rating",
                _ => "updated",
            }
            .to_string(),
        ),
        order: Some(if filters.sort.as_deref() == Some("oldest") {
            "asc".to_string()
        } else {
            "desc".to_string()
        }),
        ..Rules::default()
    };
    let typed = text::words(term);
    let rows = shelves::evaluate(&state.pool, user_id, &rules).await?;
    // Every provider id and status of this library, once.
    let known = crate::store::library_sources(&state.pool, user_id).await?;
    let known: HashMap<i64, (String, Option<ExternalId>)> = known
        .into_iter()
        .map(|(id, status, provider, key)| {
            let source = provider
                .zip(key)
                .and_then(|(p, k)| ExternalId::parse(&p, &k));
            (id, (status, source))
        })
        .collect();

    let mut items: Vec<SearchItem> = rows
        .into_iter()
        .filter(|r| typed.is_empty() || text::closeness(&r.name, &typed) != Closeness::Loose)
        .filter(|r| {
            filters
                .min_score
                .is_none_or(|min| r.tmdb_vote.unwrap_or(0.0) * 10.0 >= min)
        })
        .map(|r| {
            let (status, source) = known.get(&r.id).cloned().unwrap_or_default();
            SearchItem {
                // A library row carries no original name, so only an AniList
                // link says anime here.
                anime: r.kind != "manga" && matches!(source, Some(ExternalId::AniList(_))),
                kind: r.kind,
                tmdb_id: source.as_ref().and_then(ExternalId::tmdb_id),
                anilist_id: match source {
                    Some(ExternalId::AniList(a)) => Some(a),
                    _ => None,
                },
                openlibrary_id: match source {
                    Some(ExternalId::OpenLibrary(w)) => Some(w),
                    _ => None,
                },
                hardcover_id: match source {
                    Some(ExternalId::Hardcover(b)) => Some(b),
                    _ => None,
                },
                metron_id: match source {
                    Some(ExternalId::Metron(m)) => Some(m),
                    _ => None,
                },
                hardcover_series_id: match source {
                    Some(ExternalId::HardcoverSeries(s)) => Some(s),
                    _ => None,
                },
                authors: Vec::new(),
                left_out: None,
                novel: false,
                maybe_anilists: false,
                around: false,
                series: Vec::new(),
                rank: None,
                id: Some(r.id),
                name: r.name,
                poster_path: r.poster_path,
                backdrop_path: r.backdrop_path,
                year: r
                    .release_date
                    .as_deref()
                    .and_then(|d| d.get(..4))
                    .and_then(|y| y.parse().ok()),
                overview: None,
                vote: r.tmdb_vote,
                popularity: None,
                vote_count: None,
                genre_ids: Vec::new(),
                in_library: Some(status).filter(|s| !s.is_empty()),
                countries: Vec::new(),
                format: None,
            }
        })
        .collect();
    if !typed.is_empty() {
        items.sort_by_key(|i| text::closeness(&i.name, &typed));
    }
    Ok(items)
}

#[derive(Deserialize)]
pub struct DiscoverQuery {
    #[serde(default)]
    page: Option<u32>,
    /// `trending` (this week) or `top` (best rated of all time).
    #[serde(default)]
    list: Option<String>,
    /// `anime`, `manga`, `books` or `comics` for theirs; films and shows otherwise.
    #[serde(default)]
    kind: Option<String>,
}

/// TMDB answers at most 500 pages of anything.
const LAST_PAGE: u32 = 500;

fn next_page(raw: &Value, page: u32) -> Option<u32> {
    let total = raw["total_pages"].as_u64().unwrap_or(0) as u32;
    (page < total.min(LAST_PAGE)).then_some(page + 1)
}

/// The books read most this week: Hardcover's, or Open Library's when this
/// Frog has no key for it or it does not answer.
async fn books_of_the_week(state: &AppState) -> AppResult<Vec<SearchItem>> {
    if crate::hardcover::enabled(state) {
        // Hardcover's calls wait their turn with no end of their own: past
        // this the page is Open Library's rather than a queue of waiting.
        // Asked in a task of its own, so a slow answer is still kept for
        // the next visitor instead of being dropped with this request.
        let wait = std::time::Duration::from_secs(4);
        let theirs = state.clone();
        let asked = tokio::spawn(async move { crate::hardcover::trending(&theirs).await });
        match tokio::time::timeout(wait, asked).await {
            Ok(Ok(Ok(books))) if !books.is_empty() => return Ok(books),
            Ok(Ok(Ok(_))) => {}
            Ok(Ok(Err(e))) => {
                tracing::info!(error = %e, "the week's books not read from Hardcover");
            }
            Ok(Err(e)) => tracing::warn!(error = %e, "the week's books: the task stopped"),
            Err(_) => tracing::info!("the week's books: Hardcover took too long"),
        }
    }
    crate::openlibrary::trending(state).await
}

/// What Search shows before anything is typed: this week's trending titles,
/// or the best rated of all time, films and shows together, page by page.
pub async fn trending(
    viewer: Viewer,
    State(state): State<AppState>,
    Query(q): Query<DiscoverQuery>,
) -> AppResult<Json<Value>> {
    let page = q.page.unwrap_or(1).clamp(1, LAST_PAGE);
    let top = q.list.as_deref() == Some("top");
    // Anime, manga, books and comics are one page each: forty to a hundred, which
    // is more than a list to look through needs.
    let read = match q.kind.as_deref() {
        Some("anime") => {
            let mut found = crate::anilist::media::anime_list(&state, top).await?;
            crate::routes::browse::as_tmdb_draws_it(&state, &mut found).await;
            Some(found)
        }
        Some("manga") => Some(crate::anilist::media::manga_list(&state, top).await?),
        Some("books") => Some(books_of_the_week(&state).await?),
        Some("comics") => Some(crate::comics::popular(&state).await?),
        _ => None,
    };
    if let Some(found) = read {
        // A comic has neither, nor has a book.
        let books = !matches!(q.kind.as_deref(), Some("anime" | "manga"));
        // Books are one card per work already (`openlibrary::listed`), and
        // `unique_items` tells cards apart by TMDB and AniList ids, which
        // a book has neither of.
        let mut items = if books {
            found
        } else {
            models::unique_items(found)
        };
        listed(&state, viewer.user_id(), &mut items, "").await?;
        // A book's rules are for books: a comic is Metron's or a graphic
        // novel already told apart (`comics::popular`).
        if q.kind.as_deref() == Some("books") {
            crate::literature::screen(&mut items, "");
        }
        if q.kind.as_deref() == Some("comics") {
            // Two comics may share a name; the list has told them apart.
            return Ok(Json(
                serde_json::json!({ "results": items, "next_page": null }),
            ));
        }
        crate::quality::one_each(&mut items);
        return Ok(Json(
            serde_json::json!({ "results": items, "next_page": null }),
        ));
    }
    let (items, next) = if top {
        let (films, shows) = tokio::join!(
            state.tmdb.top_rated("movie", page),
            state.tmdb.top_rated("tv", page)
        );
        let (films, shows) = (films?, shows?);
        let mut items = collect(&films, Some("movie"));
        items.extend(collect(&shows, Some("tv")));
        items.sort_by(|a, b| b.vote.unwrap_or(0.0).total_cmp(&a.vote.unwrap_or(0.0)));
        (items, next_page(&films, page).or(next_page(&shows, page)))
    } else {
        let raw = state.tmdb.trending(page).await?;
        (collect(&raw, None), next_page(&raw, page))
    };
    let mut items = models::unique_items(items);
    listed(&state, viewer.user_id(), &mut items, "").await?;
    crate::quality::one_each(&mut items);
    Ok(Json(
        serde_json::json!({ "results": items, "next_page": next }),
    ))
}

/// Titles this Frog already knows whose name starts with what was typed, or
/// has a word that does. TMDB matches whole words only, so "inter" never
/// finds Interstellar there; typing a few letters of something you track
/// should. Your own library first. Names are compared folded, so "pokemon"
/// finds Pokémon, and "&" finds "and".
async fn known_titles(state: &AppState, user_id: i64, term: &str) -> AppResult<Vec<SearchItem>> {
    if term.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let clean = |s: &str| s.replace(['\\', '%', '_'], "");
    let pattern = clean(&text::fold(term));
    let alternative = clean(&text::fold(&term.replace('&', "and")));
    let rows = crate::store::known_by_name(&state.pool, user_id, &pattern, &alternative).await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            // The catalogue holds whatever anyone ever opened. Only what is
            // in the asking account's library skips the search's own rules.
            if !row.mine
                && row
                    .original_name
                    .as_deref()
                    .is_some_and(crate::sift::explicit)
            {
                return None;
            }
            let source = row
                .provider
                .zip(row.external_id)
                .and_then(|(p, k)| ExternalId::parse(&p, &k));
            let names: Vec<String> = serde_json::from_str(&row.genres_json).unwrap_or_default();
            let anime = crate::awards::facts::is_anime(
                &row.kind,
                &names,
                row.original_name.as_deref(),
                matches!(source, Some(ExternalId::AniList(_))),
            ) && row.kind != "book";
            let item = SearchItem {
                anime,
                kind: row.kind,
                tmdb_id: source.as_ref().and_then(ExternalId::tmdb_id),
                anilist_id: match source {
                    Some(ExternalId::AniList(a)) => Some(a),
                    _ => None,
                },
                openlibrary_id: match source {
                    Some(ExternalId::OpenLibrary(w)) => Some(w),
                    _ => None,
                },
                hardcover_id: match source {
                    Some(ExternalId::Hardcover(b)) => Some(b),
                    _ => None,
                },
                metron_id: match source {
                    Some(ExternalId::Metron(m)) => Some(m),
                    _ => None,
                },
                hardcover_series_id: match source {
                    Some(ExternalId::HardcoverSeries(s)) => Some(s),
                    _ => None,
                },
                authors: Vec::new(),
                left_out: None,
                novel: false,
                maybe_anilists: false,
                around: false,
                series: Vec::new(),
                rank: None,
                id: Some(row.id),
                name: row.name,
                poster_path: row.poster_path,
                backdrop_path: row.backdrop_path,
                year: row
                    .release_date
                    .as_deref()
                    .and_then(|d| d.get(..4))
                    .and_then(|y| y.parse().ok()),
                overview: None,
                vote: row.tmdb_vote,
                popularity: None,
                vote_count: None,
                genre_ids: names.iter().flat_map(|n| genre_ids(n)).collect(),
                in_library: None,
                countries: Vec::new(),
                format: None,
            };
            (row.mine || !crate::sift::adult(&item)).then_some(item)
        })
        .collect())
}

/// Exact names first, wherever they came from; then what this Frog knows;
/// then the rest of TMDB's results, each title once.
fn merge_known(tmdb: Vec<SearchItem>, known: Vec<SearchItem>, term: &str) -> Vec<SearchItem> {
    let typed = text::words(term);
    let exact = |i: &SearchItem| text::closeness(&i.name, &typed) == Closeness::Exact;
    let mut out: Vec<SearchItem> = Vec::new();
    let push = |item: SearchItem, out: &mut Vec<SearchItem>| {
        if !out.iter().any(|o| o.same_as(&item)) {
            out.push(item);
        }
    };
    let (exact_known, other_known): (Vec<_>, Vec<_>) = known.into_iter().partition(|i| exact(i));
    let (exact_tmdb, other_tmdb): (Vec<_>, Vec<_>) = tmdb.into_iter().partition(|i| exact(i));
    for item in exact_tmdb
        .into_iter()
        .chain(exact_known)
        .chain(other_known)
        .chain(other_tmdb)
    {
        push(item, &mut out);
    }
    out
}

/// Put the thing you almost certainly meant at the top.
///
/// TMDB's own relevance ordering surfaces a lot of one-minute shorts and
/// unreleased fan projects that happen to share a word with the query, and
/// its popularity swings with the week. How closely the name answers comes
/// first (`text::closeness`); within that, popularity, damped by how few
/// people have rated it so obscure entries sink.
fn rank(items: &mut [SearchItem], term: &str) {
    let typed = text::words(term);
    items.sort_by(|a, b| score(b, &typed).total_cmp(&score(a, &typed)));
}

fn score(item: &SearchItem, typed: &[String]) -> f64 {
    let close = crate::ranking::points(text::closeness(&item.name, typed));

    let votes = item.vote_count.unwrap_or(0) as f64;
    // Fifty ratings is roughly where a title stops being a curiosity.
    let confidence = (votes / (votes + 50.0)).clamp(0.05, 1.0);
    let popularity = item.popularity.unwrap_or(0.0).min(500.0);

    // A result with no artwork at all is rarely the one meant, and a wall
    // that opens on empty cards looks broken; it goes below the rest.
    let art = if item.poster_path.is_some() {
        0.0
    } else if item.backdrop_path.is_some() {
        -150.0
    } else {
        -400.0
    };

    // Two titles with the same name: the one people have heard of. Ratings
    // say that more steadily than this week's popularity.
    close + 100.0 * confidence + popularity * confidence + art
}

pub fn collect(raw: &Value, force_kind: Option<&str>) -> Vec<SearchItem> {
    raw.get("results")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| SearchItem::from_value(v, force_kind))
                .collect()
        })
        .unwrap_or_default()
}

/// Mark results that are already tracked, so the grid can show their status
/// instead of offering to add them again.
/// Mark what is in the library, then leave out what is not worth listing
/// (`quality`), the same way for every list a person is shown.
pub async fn listed(
    state: &AppState,
    user_id: i64,
    items: &mut Vec<SearchItem>,
    term: &str,
) -> AppResult<()> {
    annotate_library(state, user_id, items).await?;
    crate::quality::screen(&state.pool, items, term).await
}

pub async fn annotate_library(
    state: &AppState,
    user_id: i64,
    items: &mut [SearchItem],
) -> AppResult<()> {
    if items.is_empty() {
        return Ok(());
    }

    let wanted: Vec<(String, String)> = items
        .iter()
        .filter_map(SearchItem::external)
        .map(|x| (x.provider().to_string(), x.key()))
        .collect();
    let rows = crate::store::library_ids(&state.pool, user_id, &wanted).await?;

    for item in items.iter_mut() {
        let Some(source) = item.external() else {
            continue;
        };
        let (provider, key) = (source.provider(), source.key());
        if let Some((_, _, title_id, status)) =
            rows.iter().find(|(p, k, _, _)| p == provider && *k == key)
        {
            item.in_library = Some(status.clone());
            item.id = Some(*title_id);
        }
    }

    // A title Frog keeps carries its own id in every answer, in a library or
    // not: TMDB's answer had it from the catalogue and AniList's did not, so
    // Steins;Gate 0 was two cards under Anime.
    let wanted: Vec<(String, String)> = items
        .iter()
        .filter(|i| i.id.is_none())
        .filter_map(SearchItem::external)
        .map(|x| (x.provider().to_string(), x.key()))
        .collect();
    let kept = crate::store::catalogue_ids(&state.pool, &wanted).await?;
    for item in items.iter_mut().filter(|i| i.id.is_none()) {
        let Some(source) = item.external() else {
            continue;
        };
        let (provider, key) = (source.provider(), source.key());
        if let Some((_, _, title_id)) = kept.iter().find(|(p, k, _)| p == provider && *k == key) {
            item.id = Some(*title_id);
        }
    }
    Ok(())
}

/// The most pictures one title offers as a banner.
const BACKDROPS_MOST: usize = 24;

/// Any film's or show's wide pictures, to choose a profile banner from. Read
/// through the TMDB client's cache, like a title page.
pub async fn backdrops(
    _viewer: Viewer,
    State(state): State<AppState>,
    Path((kind, tmdb_id)): Path<(String, i64)>,
) -> AppResult<Json<Value>> {
    let detail = match kind.as_str() {
        "movie" => state.tmdb.movie(tmdb_id).await?,
        "tv" => state.tmdb.tv(tmdb_id).await?,
        _ => return Err(AppError::BadRequest("Pick a film or a show.".into())),
    };
    Ok(Json(
        json!({ "backdrops": models::backdrops(&detail, BACKDROPS_MOST) }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: &str, name: &str, votes: i64, popularity: f64) -> SearchItem {
        SearchItem {
            kind: kind.into(),
            tmdb_id: Some(popularity as i64 + votes),
            anilist_id: None,
            openlibrary_id: None,
            hardcover_id: None,
            metron_id: None,
            hardcover_series_id: None,
            authors: Vec::new(),
            left_out: None,
            novel: false,
            maybe_anilists: false,
            around: false,
            series: Vec::new(),
            rank: None,
            id: None,
            name: name.into(),
            poster_path: Some("/p.jpg".into()),
            backdrop_path: None,
            year: Some(2021),
            overview: None,
            vote: Some(7.0),
            popularity: Some(popularity),
            vote_count: Some(votes),
            genre_ids: vec![35, 16],
            in_library: None,
            anime: false,
            countries: Vec::new(),
            format: None,
        }
    }

    #[test]
    fn the_title_you_named_comes_before_what_is_merely_popular() {
        // TMDB's own answer to "Tom & Jerry", in TMDB's order.
        let mut found = vec![
            item("tv", "Tom & Jerry Kids Show", 139, 52.4),
            item("tv", "The Tom and Jerry Show", 132, 69.9),
            item("movie", "Tom & Jerry", 2640, 10.1),
            item("tv", "Tom and Jerry", 7, 3.0),
            item("tv", "Tom & Jerry", 1, 9.2),
            item("tv", "Tom and Jerry Tales", 155, 18.4),
        ];
        rank(&mut found, "Tom & Jerry");
        let names: Vec<(&str, &str)> = found
            .iter()
            .map(|i| (i.kind.as_str(), i.name.as_str()))
            .collect();
        assert_eq!(names[0], ("movie", "Tom & Jerry"));
        assert!(names[..3]
            .iter()
            .all(|(_, n)| n.replace('&', "and") == "Tom and Jerry"));
        assert_eq!(names[3].1, "Tom & Jerry Kids Show");
        assert_eq!(names[5].1, "The Tom and Jerry Show");
    }

    #[test]
    fn a_country_keeps_only_what_comes_from_it() {
        let query = |country: &str| SearchQuery {
            q: String::new(),
            page: 1,
            kind: None,
            genres: None,
            from_year: None,
            to_year: None,
            min_score: None,
            statuses: None,
            sort: None,
            country: Some(country.into()),
        };
        let filters = Filters::from_query(&query(" kr ")).unwrap();
        assert_eq!(filters.country.as_deref(), Some("KR"));
        assert!(Filters::from_query(&query("KOR")).is_err());
        assert!(Filters::from_query(&query("1A")).is_err());
        assert!(Filters::from_query(&query("")).unwrap().is_empty());

        let show = SearchItem {
            countries: vec!["KR".into()],
            ..item("tv", "A show", 10, 1.0)
        };
        assert!(filters.matches(&show));
        assert!(!filters.matches(&SearchItem {
            countries: vec!["JP".into()],
            ..show.clone()
        }));
        // Not knowing where it comes from is not coming from there.
        assert!(!filters.matches(&SearchItem {
            countries: Vec::new(),
            ..show.clone()
        }));
        assert_eq!(
            filters.discover_params("movie").first(),
            Some(&("with_origin_country", "KR".to_string()))
        );
    }

    #[test]
    fn filters_combine_and_each_one_counts() {
        let filters = Filters {
            kind: Some("movie".into()),
            genres: vec!["Comedy".into(), "Horror".into()],
            from_year: Some(2020),
            to_year: Some(2022),
            min_score: Some(70.0),
            ..Filters::default()
        };
        let film = item("movie", "A film", 10, 1.0);
        assert!(filters.matches(&film));
        assert!(!filters.matches(&item("tv", "A show", 10, 1.0)));
        assert!(!filters.matches(&SearchItem {
            year: Some(2019),
            ..film.clone()
        }));
        assert!(!filters.matches(&SearchItem {
            year: None,
            ..film.clone()
        }));
        assert!(!filters.matches(&SearchItem {
            vote: Some(6.9),
            ..film.clone()
        }));
        assert!(!filters.matches(&SearchItem {
            genre_ids: vec![18],
            ..film
        }));
    }

    #[test]
    fn genres_use_the_id_each_list_gives_them() {
        let filters = Filters {
            genres: vec!["Science Fiction".into()],
            ..Filters::default()
        };
        let genres = |kind: &str| {
            filters
                .discover_params(kind)
                .into_iter()
                .find(|p| p.0 == "with_genres")
                .map(|p| p.1)
        };
        assert_eq!(genres("movie").as_deref(), Some("878"));
        assert_eq!(genres("tv").as_deref(), Some("10765"));
    }

    #[test]
    fn a_genre_only_one_side_has_leaves_the_other_side_out() {
        let talk = Filters {
            genres: vec!["Talk".into()],
            ..Filters::default()
        };
        assert!(talk.fits_kind("tv"));
        assert!(!talk.fits_kind("movie"));
        let horror_or_talk = Filters {
            genres: vec!["Horror".into(), "Talk".into()],
            ..Filters::default()
        };
        assert!(horror_or_talk.fits_kind("movie"));
        assert!(horror_or_talk.fits_kind("tv"));
        assert!(Filters::default().fits_kind("movie"));
    }

    #[test]
    fn a_tag_typed_apart_is_also_asked_for_as_one_word() {
        assert_eq!(run_together("#like me").as_deref(), Some("likeme"));
        assert_eq!(run_together("#likeme"), None);
        assert_eq!(run_together("like me"), None);
    }

    #[test]
    fn a_status_filter_decides_where_the_search_looks() {
        let only = Filters {
            statuses: vec!["watching".into()],
            ..Filters::default()
        };
        assert!(only.library_only());
        let open = Filters {
            statuses: vec!["watching".into(), "none".into()],
            ..Filters::default()
        };
        assert!(!open.library_only());
        let mut result = item("tv", "Show", 1, 1.0);
        assert!(open.matches_status(&result));
        assert!(!only.matches_status(&result));
        result.in_library = Some("watching".into());
        assert!(only.matches_status(&result));
    }
}
