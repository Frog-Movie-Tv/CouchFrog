//! Which film or show was made from which book or manga, both ways.
//!
//! A book's page shows what was made from it, and a film's page the book it
//! is based on. The pairs come from Wikidata (`wikidata.rs`) for books and
//! for live-action films of manga, and from AniList's own relations for manga
//! and anime. They are kept in `adaptation` by the providers' ids, so a pair
//! is shown before anyone on this Frog has opened the other side, and a title
//! is asked about once a month at most (`adaptation_checked`).
//!
//! A member may link two titles Frog already holds by hand, or take a link
//! away. A taken-away link stays as `removed`, so the next look at Wikidata
//! or AniList does not bring it back.

use std::collections::HashSet;

use chrono::Utc;
use futures_util::StreamExt;
use serde_json::Value;
use sqlx::SqlitePool;

use crate::catalog::{self, ExternalId};
use crate::clock::Stamp;
use crate::error::{AppError, AppResult};
use crate::ranking;
use crate::state::AppState;
use crate::tmdb::models::SearchItem;
use crate::wikidata::{self, Found, Screen, Source};

/// How long a look at Wikidata or AniList holds.
const RECHECK_DAYS: i64 = 30;

/// The most of either side a page lists.
const MOST: usize = 12;

/// The most TMDB titles and the most AniList ones read to choose those from.
/// A long-running story has more: One Piece's manga is paired with eleven
/// small AniList specials and nine of TMDB's, and taking the first twelve
/// left out both its shows. AniList answers one title at a time, so fewer.
const LOOK_TMDB: usize = 30;
const LOOK_ANILIST: usize = 12;

/// The most films and shows a source's page is sent: small covers, five
/// drawn until the rest are asked for.
const MADE: usize = 24;

/// One pair, by the providers' ids as `title_external` writes them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Pair {
    pub source: (String, String),
    pub screen: (String, String),
}

impl Pair {
    fn new(source: &ExternalId, screen: &ExternalId) -> Self {
        Self {
            source: (source.provider().to_string(), source.key()),
            screen: (screen.provider().to_string(), screen.key()),
        }
    }
}

/// What a title was made from and what was made from it.
#[derive(Debug, Default, serde::Serialize)]
pub struct Adaptations {
    pub based_on: Vec<SearchItem>,
    pub adapted_as: Vec<SearchItem>,
    /// For a film or show: the other films and shows made from what it was
    /// made from (the 2024 anime film of Look Back beside the 2026 one).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<SearchItem>,
    /// The light novels AniList ties to a manga, an anime or another light
    /// novel: what they were drawn from, stories beside them, later parts.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub light_novels: Vec<SearchItem>,
    /// For a light novel: the manga drawn from it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub manga: Vec<SearchItem>,
    /// Still being looked up: the page asks again shortly.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pending: bool,
}

/// How long a page waits for a lookup before it is answered with what is
/// kept and told to ask again. Wikidata can take many seconds.
const WAIT: std::time::Duration = std::time::Duration::from_millis(1500);

/// Whether a kind of title is written (a source) or watched (a screen).
pub fn is_source(kind: &str) -> bool {
    matches!(kind, "book" | "manga" | "comic")
}

/// The ids a title goes by on either side of a pair.
fn sides(kind: &str, external: &catalog::Externals) -> Vec<ExternalId> {
    let mut out: Vec<ExternalId> = Vec::new();
    if kind == "book" {
        out.extend(
            external
                .openlibrary
                .iter()
                .map(|w| ExternalId::OpenLibrary(*w)),
        );
    } else {
        if let Some(t) = &external.tmdb {
            out.push(ExternalId::tmdb(&t.kind, t.id));
        }
        out.extend(external.anilist.iter().map(|a| ExternalId::AniList(*a)));
    }
    out
}

// --- storage -----------------------------------------------------------------------

/// The pairs that name any of `ids` on the side a title of `kind` stands.
async fn pairs_of(pool: &SqlitePool, kind: &str, ids: &[ExternalId]) -> AppResult<Vec<Pair>> {
    let (provider_col, id_col) = if is_source(kind) {
        ("source_provider", "source_id")
    } else {
        ("screen_provider", "screen_id")
    };
    let mut out: Vec<Pair> = Vec::new();
    for id in ids {
        let sql = format!(
            "SELECT source_provider, source_id, screen_provider, screen_id FROM adaptation
              WHERE {provider_col} = ? AND {id_col} = ? AND removed = 0
              ORDER BY added_at"
        );
        let rows: Vec<(String, String, String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(id.provider())
            .bind(id.key())
            .fetch_all(pool)
            .await?;
        for (sp, si, cp, ci) in rows {
            let pair = Pair {
                source: (sp, si),
                screen: (cp, ci),
            };
            if !out.contains(&pair) {
                out.push(pair);
            }
        }
    }
    Ok(out)
}

/// Keep pairs a provider gave. One a member took away stays away.
async fn keep(pool: &SqlitePool, pairs: &[Pair], origin: &str) -> AppResult<()> {
    let now = Utc::now().stamp();
    for p in pairs {
        sqlx::query(
            "INSERT OR IGNORE INTO adaptation
                (source_provider, source_id, screen_provider, screen_id, origin, added_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&p.source.0)
        .bind(&p.source.1)
        .bind(&p.screen.0)
        .bind(&p.screen.1)
        .bind(origin)
        .bind(&now)
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// Whether `id` was looked up within the month.
async fn checked_lately(pool: &SqlitePool, id: &ExternalId) -> AppResult<bool> {
    let since = (Utc::now() - chrono::Duration::days(RECHECK_DAYS)).stamp();
    let row: Option<(String,)> = sqlx::query_as(
        "SELECT checked_at FROM adaptation_checked
          WHERE provider = ? AND external_id = ? AND checked_at > ?",
    )
    .bind(id.provider())
    .bind(id.key())
    .bind(since)
    .fetch_optional(pool)
    .await?;
    Ok(row.is_some())
}

async fn mark_checked(pool: &SqlitePool, id: &ExternalId) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO adaptation_checked (provider, external_id, checked_at) VALUES (?, ?, ?)
         ON CONFLICT (provider, external_id) DO UPDATE SET checked_at = excluded.checked_at",
    )
    .bind(id.provider())
    .bind(id.key())
    .bind(Utc::now().stamp())
    .execute(pool)
    .await?;
    Ok(())
}

/// Link two titles by hand, or bring back a link taken away.
pub async fn link(pool: &SqlitePool, source: &ExternalId, screen: &ExternalId) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO adaptation
            (source_provider, source_id, screen_provider, screen_id, origin, added_at)
         VALUES (?, ?, ?, ?, 'member', ?)
         ON CONFLICT (source_provider, source_id, screen_provider, screen_id)
         DO UPDATE SET removed = 0",
    )
    .bind(source.provider())
    .bind(source.key())
    .bind(screen.provider())
    .bind(screen.key())
    .bind(Utc::now().stamp())
    .execute(pool)
    .await?;
    Ok(())
}

/// Take a link away, wherever it came from, for good.
pub async fn unlink(pool: &SqlitePool, pair: &Pair) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO adaptation
            (source_provider, source_id, screen_provider, screen_id, origin, removed, added_at)
         VALUES (?, ?, ?, ?, 'member', 1, ?)
         ON CONFLICT (source_provider, source_id, screen_provider, screen_id)
         DO UPDATE SET removed = 1",
    )
    .bind(&pair.source.0)
    .bind(&pair.source.1)
    .bind(&pair.screen.0)
    .bind(&pair.screen.1)
    .bind(Utc::now().stamp())
    .execute(pool)
    .await?;
    Ok(())
}

// --- looking up --------------------------------------------------------------------

/// A film or show from Wikidata as the id Frog keeps it by.
fn screen_id(screen: &Screen) -> ExternalId {
    ExternalId::tmdb(screen.kind, screen.tmdb_id)
}

/// An AniList anime as the id Frog keeps it by: TMDB's, when the anime
/// lists say which, so the pair meets the title the page shows.
async fn anime_id(state: &AppState, media_id: i64) -> AppResult<ExternalId> {
    Ok(
        match crate::anilist::tmdb_of(&state.pool, media_id).await? {
            Some((kind, id)) => ExternalId::tmdb(&kind, id),
            None => ExternalId::AniList(media_id),
        },
    )
}

/// AniList's own relations of one media: what it was adapted from
/// (`SOURCE`) or into (`ADAPTATION`), as (relation, id, type, format).
fn relations(media: &Value) -> Vec<(&str, i64, &str, &str)> {
    media["relations"]["edges"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            Some((
                e["relationType"].as_str()?,
                e["node"]["id"].as_i64()?,
                e["node"]["type"].as_str()?,
                e["node"]["format"].as_str().unwrap_or(""),
            ))
        })
        .collect()
}

/// How far back through earlier seasons an anime is followed to its source.
const CLIMB: usize = 4;

/// What AniList says an anime was made from when the anime itself is not
/// original: anything written.
const WRITTEN: &[&str] = &[
    "MANGA",
    "LIGHT_NOVEL",
    "NOVEL",
    "WEB_NOVEL",
    "DOUJINSHI",
    "COMIC",
    "PICTURE_BOOK",
];

/// What an anime was made from, among the written works (a manga, a light
/// novel, a one-shot) AniList relates it to. `SOURCE` says so outright. AniList
/// also files many a source as `ADAPTATION`, the word it uses as well for a
/// manga made from an original anime, so that counts only when the anime's own
/// `source` says it came from something written.
fn sources(media: &Value) -> Vec<i64> {
    let related = relations(media);
    let written = |kind: &str| kind == "MANGA";
    let stated: Vec<i64> = related
        .iter()
        .filter(|(relation, _, kind, _)| *relation == "SOURCE" && written(kind))
        .map(|(_, id, _, _)| *id)
        .collect();
    if !stated.is_empty() {
        return stated;
    }
    let from_writing = media["source"]
        .as_str()
        .is_some_and(|s| WRITTEN.contains(&s));
    if !from_writing {
        return Vec::new();
    }
    related
        .iter()
        .filter(|(relation, _, kind, _)| *relation == "ADAPTATION" && written(kind))
        .map(|(_, id, _, _)| *id)
        .collect()
}

/// Where to look when an anime names no source: a later season or a film
/// leaves that to the series it follows, its parent or its prequel.
fn earlier(media: &Value) -> Option<i64> {
    let related = relations(media);
    ["PARENT", "PREQUEL"].iter().find_map(|wanted| {
        related
            .iter()
            .find(|(relation, _, kind, _)| relation == wanted && *kind == "ANIME")
            .map(|(_, id, _, _)| *id)
    })
}

/// The written works an anime was made from, as AniList says. The anime is
/// the title's own AniList entry, else the ones the anime lists give its
/// TMDB id, first season first; each is followed back through the seasons
/// before it until one names a source.
async fn anime_source(state: &AppState, ids: &[ExternalId]) -> AppResult<Vec<i64>> {
    let mut anime: Vec<i64> = ids
        .iter()
        .filter_map(|i| match i {
            ExternalId::AniList(m) => Some(*m),
            _ => None,
        })
        .collect();
    for id in ids {
        if let ExternalId::Tmdb { kind, id } = id {
            for m in crate::anilist::anilist_of(&state.pool, kind, *id).await? {
                if !anime.contains(&m) {
                    anime.push(m);
                }
            }
        }
    }
    let mut seen: HashSet<i64> = HashSet::new();
    for start in anime.into_iter().take(3) {
        let mut at = start;
        for _ in 0..=CLIMB {
            if !seen.insert(at) {
                break;
            }
            let media = crate::anilist::media::fetch(state, at).await?;
            let found = sources(&media);
            if !found.is_empty() {
                return Ok(found);
            }
            match earlier(&media) {
                Some(next) => at = next,
                None => break,
            }
        }
    }
    Ok(Vec::new())
}

/// The written works AniList ties to a title.
#[derive(Default)]
struct Written {
    /// The light novel a manga was drawn from.
    source: Vec<SearchItem>,
    light_novels: Vec<SearchItem>,
    manga: Vec<SearchItem>,
}

/// The light novels AniList relates to a manga or an anime, and for a light
/// novel the manga drawn from it and the light novels beside it, the best
/// known first. An anime's are those of its first few entries.
async fn written_beside(
    state: &AppState,
    kind: &str,
    novel: bool,
    ids: &[ExternalId],
) -> AppResult<Written> {
    let mut entries: Vec<i64> = Vec::new();
    for id in ids {
        match id {
            ExternalId::AniList(m) => entries.push(*m),
            ExternalId::Tmdb { kind, id } => {
                entries.extend(crate::anilist::anilist_of(&state.pool, kind, *id).await?)
            }
            _ => {}
        }
    }
    let mut seen: HashSet<i64> = entries.iter().copied().collect();
    let own: Vec<i64> = {
        let mut once = HashSet::new();
        entries.into_iter().filter(|e| once.insert(*e)).collect()
    };
    let mut out = Written::default();
    for entry in own.into_iter().take(3) {
        let media = crate::anilist::media::fetch(state, entry).await?;
        for edge in media["relations"]["edges"].as_array().into_iter().flatten() {
            let (node, relation) = (&edge["node"], edge["relationType"].as_str().unwrap_or(""));
            let is_novel = crate::anilist::media::is_novel(node);
            let wanted = is_novel || (novel && node["type"].as_str() == Some("MANGA"));
            // Another story that only shares a character is no part of it,
            // unless it is named for this one: AniList files *Berserk: The
            // Flame Dragon Knight* under Berserk by its character.
            if !wanted
                || (relation == "CHARACTER"
                    && !(is_novel && crate::anilist::media::named_for(node, &media)))
            {
                continue;
            }
            if !node["id"].as_i64().is_some_and(|id| seen.insert(id)) {
                continue;
            }
            let Some(item) = crate::anilist::media::as_item(state, node)
                .await?
                .and_then(|v| SearchItem::from_value(&v, None))
                .filter(|i| i.poster_path.is_some())
            else {
                continue;
            };
            match (is_novel, relation) {
                (true, "SOURCE") if kind == "manga" && !novel => out.source.push(item),
                (true, _) => out.light_novels.push(item),
                _ => out.manga.push(item),
            }
        }
    }
    for list in [&mut out.source, &mut out.light_novels, &mut out.manga] {
        *list = best_known(std::mem::take(list), ALSO);
    }
    Ok(out)
}

/// Ask Wikidata and AniList about one title and keep what they say. Each
/// side fails alone: Wikidata down still keeps AniList's answer.
/// The book or manga Wikidata names, as Frog knows it. An Open Library key
/// is followed to the work it is now and checked against the name Wikidata
/// gives the work, since Wikidata sometimes holds another language's copy
/// (The Fellowship of the Ring once led to an Italian edition); a work with
/// no id, or a copy whose name does not answer, is looked for by its name
/// and author, and only a book of exactly that name is taken.
///
/// Answers the work chosen, if any, and, when it differs, the one Wikidata
/// gave, whose pair a lookup before this one may have kept. A copy whose
/// name does not answer, with nothing better found, is no source at all.
async fn source_of(
    state: &AppState,
    found: &Found,
) -> AppResult<(Option<ExternalId>, Option<ExternalId>)> {
    let work = match &found.source {
        Source::AniListManga(m) => return Ok((Some(ExternalId::AniList(*m)), None)),
        Source::OpenLibrary(key) if key.ends_with('M') => {
            match crate::openlibrary::key_number(key, 'M') {
                Some(e) => crate::openlibrary::work_of_edition(state, e).await?,
                None => None,
            }
        }
        Source::OpenLibrary(key) => crate::openlibrary::key_number(key, 'W'),
        Source::Named => None,
    };
    let given = work.map(ExternalId::OpenLibrary);
    let work = match work {
        Some(w) => Some(crate::openlibrary::current_work(state, w).await?),
        None => None,
    };
    let chosen = |w: Option<i64>| {
        let id = w.map(ExternalId::OpenLibrary);
        let replaced = given.clone().filter(|g| Some(g) != id.as_ref());
        (id, replaced)
    };
    let Some(name) = found.name.as_deref() else {
        return Ok(chosen(work));
    };
    let wanted = crate::text::words(name);
    // One record may carry a subtitle or lack one. Of several records under
    // one work, only one of exactly that name is the book: the others have
    // been sequels (Dune Messiah under Dune).
    let answers = |item: &SearchItem| {
        if found.several {
            return crate::text::closeness(&item.name, &wanted) == crate::text::Closeness::Exact;
        }
        crate::text::closeness(&item.name, &wanted) <= crate::text::Closeness::AllWords
            || crate::text::closeness(name, &crate::text::words(&item.name))
                <= crate::text::Closeness::AllWords
    };
    if let Some(w) = work {
        match crate::openlibrary::item(state, w).await? {
            Some(item) if answers(&item) => return Ok(chosen(Some(w))),
            Some(_) => {}
            // Open Library keeps no copy of it Frog lists: look for one by name.
            None => {}
        }
    }
    let named = crate::openlibrary::find(state, name, found.author.as_deref()).await?;
    let exact = named.iter().find(|i| {
        i.left_out.is_none()
            && crate::text::closeness(&i.name, &wanted) == crate::text::Closeness::Exact
    });
    Ok(chosen(exact.and_then(|i| i.openlibrary_id)))
}

/// Looks a title's pairs up and keeps them. False when a provider stumbled,
/// so the title is asked about again next time rather than in a month.
async fn look_up(
    state: &AppState,
    title_id: i64,
    kind: &str,
    ids: &[ExternalId],
) -> AppResult<bool> {
    let pool = &state.pool;
    let mut whole = true;
    let mut found: Vec<(Pair, &'static str)> = Vec::new();
    // Pairs an earlier lookup kept by a book's old or wrong copy.
    let mut superseded: Vec<Pair> = Vec::new();
    let anilist = state.config.anilist.is_some();
    match kind {
        "book" => {
            // Wikidata may keep the book under another of Open Library's
            // copies of the work, so its English name and author ask too.
            let named = match catalog::load(state, title_id).await {
                Ok((row, detail)) => detail["authors"][0]
                    .as_str()
                    .map(|a| (row.name.clone(), a.to_string())),
                Err(_) => None,
            };
            let keys: Vec<String> = ids.iter().map(ExternalId::key).collect();
            let work = wikidata::Work {
                openlibrary: &keys,
                anilist_manga: None,
                named: named.as_ref().map(|(n, a)| (n.as_str(), a.as_str())),
            };
            for screen in wikidata::screens_of(state, &work).await? {
                for id in ids {
                    found.push((Pair::new(id, &screen_id(&screen)), "wikidata"));
                }
            }
        }
        "manga" => {
            for id in ids {
                let ExternalId::AniList(media_id) = id else {
                    continue;
                };
                let work = wikidata::Work {
                    openlibrary: &[],
                    anilist_manga: Some(*media_id),
                    named: None,
                };
                match wikidata::screens_of(state, &work).await {
                    Ok(screens) => found.extend(
                        screens
                            .iter()
                            .map(|s| (Pair::new(id, &screen_id(s)), "wikidata")),
                    ),
                    Err(e) => {
                        tracing::debug!(title_id, error = %e, "Wikidata not read");
                        whole = false;
                    }
                }
                if !anilist {
                    continue;
                }
                let media = crate::anilist::media::fetch(state, *media_id).await?;
                for (relation, other, kind, _) in relations(&media) {
                    if relation == "ADAPTATION" && kind == "ANIME" {
                        let screen = anime_id(state, other).await?;
                        found.push((Pair::new(id, &screen), "anilist"));
                    }
                }
            }
        }
        _ => {
            for id in ids {
                let ExternalId::Tmdb { kind, id: tmdb_id } = id else {
                    continue;
                };
                // What Wikidata said of this film or show before, all of
                // which a whole answer now replaces.
                let before = pairs_of(pool, "movie", std::slice::from_ref(id)).await?;
                let screen = Screen {
                    kind: if kind == "movie" { "movie" } else { "tv" },
                    tmdb_id: *tmdb_id,
                };
                let sources = match wikidata::sources_of(state, &screen).await {
                    Ok(sources) => sources,
                    Err(e) => {
                        tracing::debug!(title_id, error = %e, "Wikidata not read");
                        whole = false;
                        continue;
                    }
                };
                let mut answered: Vec<Pair> = Vec::new();
                let mut every = true;
                for found_source in sources {
                    match source_of(state, &found_source).await {
                        Ok((source, given)) => {
                            if let Some(source) = source {
                                answered.push(Pair::new(&source, id));
                                found.push((Pair::new(&source, id), "wikidata"));
                            }
                            if let Some(given) = given {
                                superseded.push(Pair::new(&given, id));
                            }
                        }
                        Err(e) => {
                            tracing::debug!(title_id, error = %e, "a source not found");
                            whole = false;
                            every = false;
                        }
                    }
                }
                if every {
                    superseded.extend(before.into_iter().filter(|p| !answered.contains(p)));
                }
            }
            if anilist {
                // The page's title is TMDB's when it has one.
                let screen = ids
                    .iter()
                    .find(|i| matches!(i, ExternalId::Tmdb { .. }))
                    .unwrap_or(&ids[0]);
                for source in anime_source(state, ids).await? {
                    found.push((Pair::new(&ExternalId::AniList(source), screen), "anilist"));
                }
            }
        }
    }
    for origin in ["wikidata", "anilist"] {
        let pairs: Vec<Pair> = found
            .iter()
            .filter(|(_, o)| *o == origin)
            .map(|(p, _)| p.clone())
            .collect();
        keep(pool, &pairs, origin).await?;
    }
    forget(pool, &superseded).await?;
    Ok(whole)
}

/// Drop Wikidata's pairs that a newer, whole answer no longer gives: a book
/// by a copy it no longer is (a work Open Library merged, another language's
/// edition), or one that was never a book (the Avengers as a team). One a
/// member made or took away stays.
async fn forget(pool: &SqlitePool, superseded: &[Pair]) -> AppResult<()> {
    for pair in superseded {
        sqlx::query(
            "DELETE FROM adaptation
              WHERE source_provider = ? AND source_id = ? AND screen_provider = ?
                AND screen_id = ? AND origin = ? AND removed = 0",
        )
        .bind(&pair.source.0)
        .bind(&pair.source.1)
        .bind(&pair.screen.0)
        .bind(&pair.screen.1)
        .bind("wikidata")
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// A title on the other side of a pair as a card, `None` when its provider
/// no longer knows it.
async fn card(state: &AppState, provider: &str, key: &str) -> Option<SearchItem> {
    let id = ExternalId::parse(provider, key)?;
    let found = match &id {
        ExternalId::Tmdb { kind, id } => {
            let detail = if kind == "movie" {
                state.tmdb.movie(*id).await
            } else {
                state.tmdb.tv(*id).await
            };
            detail
                .ok()
                .and_then(|d| SearchItem::from_value(&d, Some(kind)))
        }
        ExternalId::AniList(media_id) => crate::anilist::media::search_item(state, *media_id)
            .await
            .ok(),
        ExternalId::OpenLibrary(work) => {
            let item = crate::openlibrary::item(state, *work).await.ok().flatten();
            // A book Frog keeps already (a Hardcover book linked to this work
            // by its ISBN) is drawn as Frog keeps it: Open Library's work
            // can carry another language's name ("Marsjanin" for The Martian).
            match kept_book(state, &id).await {
                Some(kept) => Some(match item {
                    Some(mut i) => {
                        i.name = kept.name;
                        i.poster_path = kept.poster_path.or(i.poster_path);
                        i.hardcover_id = kept.hardcover_id.or(i.hardcover_id);
                        i.id = Some(kept.id);
                        i
                    }
                    None => kept.into_item(*work),
                }),
                None => item,
            }
        }
        _ => None,
    };
    if found.is_none() {
        tracing::debug!(provider, key, "an adaptation's other side was not found");
    }
    found
}

/// A book Frog keeps, as much of it as a card needs.
struct KeptBook {
    id: i64,
    name: String,
    poster_path: Option<String>,
    year: Option<i32>,
    hardcover_id: Option<i64>,
}

impl KeptBook {
    fn into_item(self, work: i64) -> SearchItem {
        SearchItem {
            kind: "book".into(),
            openlibrary_id: Some(work),
            hardcover_id: self.hardcover_id,
            id: Some(self.id),
            name: self.name,
            poster_path: self.poster_path,
            year: self.year,
            ..SearchItem::default()
        }
    }
}

async fn kept_book(state: &AppState, id: &ExternalId) -> Option<KeptBook> {
    let title_id = catalog::find(&state.pool, id).await.ok()??;
    let row = catalog::get_title(&state.pool, title_id).await.ok()?;
    if row.kind != "book" {
        return None;
    }
    let hardcover_id = catalog::externals(&state.pool, title_id)
        .await
        .ok()?
        .hardcover
        .first()
        .copied();
    Some(KeptBook {
        id: row.id,
        year: row
            .release_date
            .as_deref()
            .and_then(|d| d.get(..4))
            .and_then(|y| y.parse().ok()),
        name: row.name,
        poster_path: row.poster_path,
        hardcover_id,
    })
}

/// What a title was made from and what was made from it, looked up when it
/// has not been this month.
pub async fn of(state: &AppState, title_id: i64) -> AppResult<Adaptations> {
    let row = catalog::get_title(&state.pool, title_id).await?;
    let external = catalog::externals(&state.pool, title_id).await?;
    let ids = sides(&row.kind, &external);
    if ids.is_empty() {
        return Ok(Adaptations::default());
    }
    let mut stale = false;
    for id in &ids {
        if !checked_lately(&state.pool, id).await? {
            stale = true;
        }
    }
    // The lookup runs on its own, so a page that leaves never cuts it short
    // and the next ask finds it kept; the page waits only a moment for it.
    let mut pending = false;
    if stale {
        let first = state
            .looking_up
            .lock()
            .map(|mut set| set.insert(title_id))
            .unwrap_or(false);
        if first {
            let state = state.clone();
            let kind = row.kind.clone();
            let ids = ids.clone();
            let task = tokio::spawn(async move {
                match look_up(&state, title_id, &kind, &ids).await {
                    Ok(false) => {
                        tracing::info!(
                            title_id,
                            "adaptations looked up in part; asked again next time"
                        )
                    }
                    Ok(true) => {
                        for id in &ids {
                            if let Err(e) = mark_checked(&state.pool, id).await {
                                tracing::warn!(title_id, error = %e, "adaptations not marked");
                            }
                        }
                    }
                    // Asked again next time; what is kept still shows.
                    Err(e) => tracing::info!(title_id, error = %e, "adaptations not looked up"),
                }
                if let Ok(mut set) = state.looking_up.lock() {
                    set.remove(&title_id);
                }
            });
            pending = tokio::time::timeout(WAIT, task).await.is_err();
        } else {
            pending = true;
        }
    }
    let pairs = pairs_of(&state.pool, &row.kind, &ids).await?;
    let mut out = Adaptations {
        pending,
        ..Adaptations::default()
    };
    let written = is_source(&row.kind);
    let others = pairs
        .into_iter()
        .map(|p| if written { p.screen } else { p.source })
        .collect();
    let found = cards(state, others).await;
    if written {
        out.adapted_as = best_known(one_per_screen(found), MADE);
    } else {
        out.based_on = found.into_iter().take(MOST).collect();
    }
    // The work a title was made from leads: of a manga and its one-shots,
    // the one most people know, then the oldest.
    out.based_on.sort_by(|a, b| {
        b.popularity
            .unwrap_or(0.0)
            .total_cmp(&a.popularity.unwrap_or(0.0))
            .then(a.year.unwrap_or(9999).cmp(&b.year.unwrap_or(9999)))
    });
    out.based_on = without_side_works(one_per_story(std::mem::take(&mut out.based_on)));
    if !is_source(&row.kind) {
        let also = also_made(state, &ids, &pairs_of(&state.pool, &row.kind, &ids).await?).await?;
        let year = row
            .release_date
            .as_deref()
            .and_then(|d| d.get(..4))
            .and_then(|y| y.parse().ok());
        let also = not_itself(one_per_screen(also), &row.kind, year, &row.name);
        out.also = best_known(also, ALSO);
    }
    if row.kind != "book" && row.kind != "comic" && state.config.anilist.is_some() {
        let (owned, kind) = (state.clone(), row.kind.clone());
        let novel = row.light_novel;
        // On its own, as the lookup is: AniList's answer is kept, so a page
        // that asks again has it.
        let task = tokio::spawn(async move { written_beside(&owned, &kind, novel, &ids).await });
        match tokio::time::timeout(WAIT, task).await {
            Ok(Ok(Ok(written))) => {
                out.based_on.extend(written.source);
                out.light_novels = written.light_novels;
                out.light_novels
                    .retain(|n| !out.based_on.iter().any(|b| b.same_as(n)));
                out.manga = written.manga;
            }
            Ok(Ok(Err(e))) => tracing::info!(title_id, error = %e, "light novels not read"),
            Ok(Err(e)) => tracing::warn!(title_id, error = %e, "light novels lookup stopped"),
            Err(_) => out.pending = true,
        }
    }
    Ok(out)
}

/// What else was made from a story, without the page's own title: a TMDB
/// show the anime lists know as an AniList entry is paired under that
/// entry's id, which the title does not carry, and THE ONE PIECE (2027)
/// listed itself among the One Piece manga's other screens.
fn not_itself(list: Vec<SearchItem>, kind: &str, year: Option<i32>, name: &str) -> Vec<SearchItem> {
    let own = crate::text::words(name).concat();
    list.into_iter()
        .filter(|i| i.kind != kind || i.year != year || crate::text::words(&i.name).concat() != own)
        .collect()
}

/// The cards of the titles on the other side, each once, in the order given.
async fn cards(state: &AppState, others: Vec<(String, String)>) -> Vec<SearchItem> {
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let (mut tmdb, mut anilist) = (0, 0);
    let wanted: Vec<(String, String)> = others
        .into_iter()
        .filter(|other| {
            let room = match other.0.as_str() {
                "tmdb" => Some((&mut tmdb, LOOK_TMDB)),
                "anilist" => Some((&mut anilist, LOOK_ANILIST)),
                _ => None,
            };
            if !seen.insert(other.clone()) {
                return false;
            }
            match room {
                Some((taken, most)) => {
                    *taken += 1;
                    *taken <= most
                }
                None => true,
            }
        })
        .collect();
    let found: Vec<Option<SearchItem>> = futures_util::stream::iter(wanted)
        .map(|(provider, key)| async move { card(state, &provider, &key).await })
        .buffered(8)
        .collect()
        .await;
    let mut out: Vec<SearchItem> = Vec::new();
    for item in found.into_iter().flatten() {
        if !out.iter().any(|i| i.same_as(&item)) {
            out.push(item);
        }
    }
    out
}

/// The `most` best known of a list, the best known first: a page draws a few
/// covers, and the show everyone means is among them.
fn best_known(mut list: Vec<SearchItem>, most: usize) -> Vec<SearchItem> {
    list.sort_by(|a, b| {
        ranking::reach(b)
            .total_cmp(&ranking::reach(a))
            .then(a.year.unwrap_or(9999).cmp(&b.year.unwrap_or(9999)))
    });
    list.truncate(most);
    list
}

/// The most other screens of a story sent to a page, which leaves out those
/// its watch order already lists.
const ALSO: usize = 24;

/// The other films and shows paired with the sources of `own`'s pairs.
async fn also_made(
    state: &AppState,
    own: &[ExternalId],
    pairs: &[Pair],
) -> AppResult<Vec<SearchItem>> {
    let mine: Vec<(String, String)> = own
        .iter()
        .map(|i| (i.provider().to_string(), i.key()))
        .collect();
    let mut others: Vec<(String, String)> = Vec::new();
    for pair in pairs {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT screen_provider, screen_id FROM adaptation
              WHERE source_provider = ? AND source_id = ? AND removed = 0
              ORDER BY added_at",
        )
        .bind(&pair.source.0)
        .bind(&pair.source.1)
        .fetch_all(&state.pool)
        .await?;
        others.extend(rows.into_iter().filter(|other| !mine.contains(other)));
    }
    Ok(cards(state, others).await)
}

/// One card per story: Open Library also keeps the English editions of many
/// manga as books, so Look Back was "based on" its manga and its book. The
/// manga stays; a book of the same name goes.
fn one_per_story(list: Vec<SearchItem>) -> Vec<SearchItem> {
    let manga: Vec<String> = list
        .iter()
        .filter(|i| i.kind == "manga")
        .map(|i| crate::text::words(&i.name).concat())
        .collect();
    list.into_iter()
        .filter(|i| i.kind != "book" || !manga.contains(&crate::text::words(&i.name).concat()))
        .collect()
}

/// How many times better known one manga is than another for the second to
/// be a side work of it.
const SIDE_WORK: f64 = 20.0;

/// A show's sources without the side works AniList files beside the real
/// one: One Piece was "based on" its manga (239,785 readers), and on Oda's
/// short stories (6,496), a one-shot and a novel of one of its arcs. Pure.
fn without_side_works(mut list: Vec<SearchItem>) -> Vec<SearchItem> {
    let known = |i: &SearchItem| i.popularity.unwrap_or(0.0);
    let best = list
        .iter()
        .filter(|i| i.kind == "manga")
        .map(known)
        .fold(0.0, f64::max);
    list.retain(|i| i.kind != "manga" || known(i) * SIDE_WORK >= best);
    list
}

/// One card per film or show: AniList and TMDB each name an anime made from
/// a manga, and a film TMDB keeps came a second time as AniList's own entry
/// ("Chainsaw Man – The Movie: Reze Arc" beside "Chainsaw Man - The Movie:
/// Reze Arc"). An AniList-only card goes when a TMDB card of the same kind,
/// year and name, its punctuation aside, is listed.
fn one_per_screen(list: Vec<SearchItem>) -> Vec<SearchItem> {
    let key = |i: &SearchItem| (i.kind.clone(), i.year, crate::text::words(&i.name).concat());
    let tmdb: Vec<_> = list
        .iter()
        .filter(|i| i.tmdb_id.is_some())
        .map(key)
        .collect();
    list.into_iter()
        .filter(|i| i.tmdb_id.is_some() || !tmdb.contains(&key(i)))
        .collect()
}

/// The id a title of Frog's stands by in a pair: its book or manga id for a
/// source, its TMDB (else AniList) id for a screen.
async fn pair_id(pool: &SqlitePool, title_id: i64) -> AppResult<(String, ExternalId)> {
    let row = catalog::get_title(pool, title_id).await?;
    let external = catalog::externals(pool, title_id).await?;
    let id = sides(&row.kind, &external)
        .into_iter()
        .next()
        .ok_or_else(|| AppError::BadRequest("This title can't be linked.".into()))?;
    Ok((row.kind, id))
}

/// The pair two of Frog's titles make: one written, one watched.
pub async fn pair_of(pool: &SqlitePool, a: i64, b: i64) -> AppResult<Pair> {
    let (kind_a, id_a) = pair_id(pool, a).await?;
    let (kind_b, id_b) = pair_id(pool, b).await?;
    match (is_source(&kind_a), is_source(&kind_b)) {
        (true, false) => Ok(Pair::new(&id_a, &id_b)),
        (false, true) => Ok(Pair::new(&id_b, &id_a)),
        _ => Err(AppError::BadRequest(
            "Link a book or manga to a film or show.".into(),
        )),
    }
}

/// Link two of Frog's titles by hand.
pub async fn link_titles(pool: &SqlitePool, a: i64, b: i64) -> AppResult<()> {
    let pair = pair_of(pool, a, b).await?;
    let source = ExternalId::parse(&pair.source.0, &pair.source.1)
        .ok_or_else(|| AppError::BadRequest("This title can't be linked.".into()))?;
    let screen = ExternalId::parse(&pair.screen.0, &pair.screen.1)
        .ok_or_else(|| AppError::BadRequest("This title can't be linked.".into()))?;
    link(pool, &source, &screen).await
}

/// Take away the link between a title of Frog's and a card on its page,
/// named by its provider's id.
pub async fn unlink_card(pool: &SqlitePool, title_id: i64, other: &ExternalId) -> AppResult<()> {
    let kind = catalog::get_title(pool, title_id).await?.kind;
    let external = catalog::externals(pool, title_id).await?;
    // Every id the title goes by, so a pair found through any of them goes.
    for own in sides(&kind, &external) {
        let pair = if is_source(&kind) {
            Pair::new(&own, other)
        } else {
            Pair::new(other, &own)
        };
        unlink(pool, &pair).await?;
    }
    Ok(())
}

#[cfg(test)]
mod story_tests {
    use super::*;

    fn item(kind: &str, name: &str) -> SearchItem {
        SearchItem {
            kind: kind.into(),
            name: name.into(),
            ..SearchItem::default()
        }
    }

    #[test]
    fn anilists_copy_of_a_film_tmdb_lists_goes() {
        let film = |name: &str, tmdb: Option<i64>, anilist: Option<i64>, year: i32| SearchItem {
            kind: "movie".into(),
            name: name.into(),
            tmdb_id: tmdb,
            anilist_id: anilist,
            year: Some(year),
            ..SearchItem::default()
        };
        let kept = one_per_screen(vec![
            film(
                "Chainsaw Man – The Movie: Reze Arc",
                None,
                Some(171627),
                2025,
            ),
            film(
                "Chainsaw Man - The Movie: Reze Arc",
                Some(1218925),
                None,
                2025,
            ),
            film("Chainsaw Man: Shikaku-hen", None, Some(204429), 2027),
        ]);
        let names: Vec<_> = kept.iter().map(|i| (i.tmdb_id, i.anilist_id)).collect();
        assert_eq!(names, vec![(Some(1218925), None), (None, Some(204429))]);
    }

    #[test]
    fn a_show_is_based_on_the_manga_not_on_its_side_works() {
        let known = |kind: &str, name: &str, readers: f64| SearchItem {
            popularity: Some(readers),
            ..item(kind, name)
        };
        let names = |list: Vec<SearchItem>| -> Vec<String> {
            without_side_works(list)
                .into_iter()
                .map(|i| i.name)
                .collect()
        };
        assert_eq!(
            names(vec![
                known("manga", "One Piece", 239_785.0),
                known("manga", "Wanted!", 6_496.0),
                known("manga", "Romance Dawn", 1_614.0),
            ]),
            ["One Piece"]
        );
        // The novel a manga was drawn from, and a book, whose readers are
        // counted elsewhere.
        assert_eq!(
            names(vec![
                known("manga", "Overlord", 90_000.0),
                known("manga", "Overlord (Novel)", 60_000.0),
                known("book", "Overlord", 40.0),
            ])
            .len(),
            3
        );
    }

    #[test]
    fn the_shows_everyone_means_come_before_small_specials() {
        // One Piece's own numbers, in the order the pairs were kept.
        let special = |name: &str, members: f64| SearchItem {
            kind: "tv".into(),
            name: name.into(),
            anilist_id: Some(1),
            popularity: Some(members),
            ..SearchItem::default()
        };
        let show = |name: &str, votes: i64| SearchItem {
            kind: "tv".into(),
            name: name.into(),
            tmdb_id: Some(1),
            vote_count: Some(votes),
            ..SearchItem::default()
        };
        let mut list: Vec<_> = (0..11).map(|_| special("Special", 15_000.0)).collect();
        list.push(show("One Piece", 5_000));
        list.push(show("ONE PIECE", 3_000));
        let kept = best_known(list, 12);
        assert_eq!(kept.len(), 12);
        assert_eq!(kept[0].name, "One Piece");
        assert_eq!(kept[1].name, "ONE PIECE");
    }

    #[test]
    fn a_title_is_not_among_its_own_storys_other_screens() {
        let show = |name: &str, year: i32| SearchItem {
            kind: "tv".into(),
            name: name.into(),
            year: Some(year),
            ..SearchItem::default()
        };
        let kept = not_itself(
            vec![
                show("One Piece Log: Fish-Man Island Saga", 2024),
                show("THE ONE PIECE", 2027),
                show("The One Piece", 2015),
            ],
            "tv",
            Some(2027),
            "The One Piece",
        );
        let names: Vec<_> = kept.iter().map(|i| (i.name.as_str(), i.year)).collect();
        assert_eq!(
            names,
            vec![
                ("One Piece Log: Fish-Man Island Saga", Some(2024)),
                ("The One Piece", Some(2015))
            ]
        );
    }

    #[test]
    fn a_manga_and_its_english_book_are_one_story() {
        let kept = one_per_story(vec![
            item("manga", "Look Back"),
            item("book", "Look Back"),
            item("book", "Look Back in Anger"),
        ]);
        let names: Vec<(&str, &str)> = kept
            .iter()
            .map(|i| (i.kind.as_str(), i.name.as_str()))
            .collect();
        assert_eq!(
            names,
            vec![("manga", "Look Back"), ("book", "Look Back in Anger")]
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn books_and_manga_are_written_and_the_rest_watched() {
        assert!(is_source("book") && is_source("manga"));
        assert!(!is_source("movie") && !is_source("tv"));
    }

    #[test]
    fn a_pair_names_each_side_by_its_providers_id() {
        let p = Pair::new(
            &ExternalId::OpenLibrary(82563),
            &ExternalId::tmdb("movie", 671),
        );
        assert_eq!(p.source, ("openlibrary".into(), "OL82563W".into()));
        assert_eq!(p.screen, ("tmdb".into(), "movie/671".into()));
    }

    #[test]
    fn anilists_relations_are_read_with_their_kind() {
        let media = json!({ "relations": { "edges": [
            { "relationType": "ADAPTATION", "node": { "id": 1, "type": "ANIME", "format": "TV" } },
            { "relationType": "SOURCE", "node": { "id": 2, "type": "MANGA", "format": "NOVEL" } },
            { "relationType": "SEQUEL", "node": { "id": 3, "type": "MANGA" } },
            { "node": { "id": 4 } }
        ]}});
        assert_eq!(
            relations(&media),
            vec![
                ("ADAPTATION", 1, "ANIME", "TV"),
                ("SOURCE", 2, "MANGA", "NOVEL"),
                ("SEQUEL", 3, "MANGA", ""),
            ]
        );
    }

    #[test]
    fn an_adaptation_counts_as_the_source_only_of_what_came_from_writing() {
        let edges = json!([
            { "relationType": "ADAPTATION", "node": { "id": 144946, "type": "MANGA", "format": "MANGA" } },
            { "relationType": "SEQUEL", "node": { "id": 204436, "type": "ANIME", "format": "TV" } }
        ]);
        let from_manga = json!({ "source": "MANGA", "relations": { "edges": edges } });
        assert_eq!(sources(&from_manga), vec![144946]);
        // Cowboy Bebop is original: the manga were made from it.
        let original = json!({ "source": "ORIGINAL", "relations": { "edges": edges } });
        assert!(sources(&original).is_empty());
        let unsaid = json!({ "relations": { "edges": edges } });
        assert!(sources(&unsaid).is_empty());
    }

    #[test]
    fn a_light_novel_is_a_source_like_a_manga() {
        let media = json!({ "relations": { "edges": [
            { "relationType": "SOURCE", "node": { "id": 2, "type": "MANGA", "format": "NOVEL" } },
            { "relationType": "ADAPTATION", "node": { "id": 5, "type": "MANGA", "format": "MANGA" } },
            { "relationType": "SOURCE", "node": { "id": 6, "type": "ANIME", "format": "TV" } }
        ]}});
        assert_eq!(sources(&media), vec![2]);
    }

    #[test]
    fn a_later_season_is_followed_to_its_parent_before_its_prequel() {
        let season = json!({ "relations": { "edges": [
            { "relationType": "PREQUEL", "node": { "id": 10, "type": "ANIME", "format": "TV" } },
            { "relationType": "PARENT", "node": { "id": 11, "type": "ANIME", "format": "TV" } },
            { "relationType": "PREQUEL", "node": { "id": 12, "type": "MANGA", "format": "MANGA" } }
        ]}});
        assert_eq!(earlier(&season), Some(11));
        let first = json!({ "relations": { "edges": [
            { "relationType": "SEQUEL", "node": { "id": 13, "type": "ANIME", "format": "TV" } }
        ]}});
        assert_eq!(earlier(&first), None);
    }
}
