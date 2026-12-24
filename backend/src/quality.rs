//! What is worth listing. TMDB holds everything anyone uploaded: student
//! shorts, music videos, making-ofs, talk-show episodes as shows, fan cuts.
//! One gate decides, from what a provider says about a title, whether it
//! belongs in a list (search, trending, top rated, recommendations, credits,
//! Airing). `judge` is pure and reads its numbers from `quality.json`, so a
//! threshold is tuned in one place and tested without a provider. Each source
//! is held to its own rules only (`Source`, docs/RULES.md): votes, overviews
//! and genres are asked of TMDB's titles and of nobody else's.
//!
//! A title Frog keeps has its verdict stored (`title.quality_tier`), worked
//! out from the provider's whole detail when it is written; a list item
//! nobody has opened is judged from what the list says about it. A title in
//! the viewer's own library is always shown to them. (`quality_override`
//! is a retired table, read by nothing since 2.0.)

use std::collections::HashMap;
use std::sync::OnceLock;

use chrono::{Datelike, Utc};
use serde::Deserialize;
use serde_json::Value;
use sqlx::SqlitePool;

use crate::error::AppResult;
use crate::text::{self, Closeness};
use crate::tmdb::models::{SearchItem, Source};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Listable,
    /// Left out of lists; its page still opens for a link.
    Hidden,
    /// Adult or a bare video: never listed, whatever the rules below would
    /// say about it.
    Blocked,
}

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Listable => "listable",
            Tier::Hidden => "hidden",
            Tier::Blocked => "blocked",
        }
    }

    pub fn parse(s: &str) -> Option<Tier> {
        match s {
            "listable" => Some(Tier::Listable),
            "hidden" => Some(Tier::Hidden),
            "blocked" => Some(Tier::Blocked),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Verdict {
    pub tier: Tier,
    /// Why, in a word or two, for Administration.
    pub reason: &'static str,
}

impl Verdict {
    const fn listable() -> Verdict {
        Verdict {
            tier: Tier::Listable,
            reason: "",
        }
    }
    const fn hidden(reason: &'static str) -> Verdict {
        Verdict {
            tier: Tier::Hidden,
            reason,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Thresholds {
    pub film: FilmRules,
    pub show: ShowRules,
    pub anilist: AniListRules,
    pub openlibrary: BookRules,
    pub hardcover: BookRules,
}

#[derive(Debug, Deserialize)]
pub struct Keyword {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct FilmRules {
    pub min_runtime: i64,
    /// Votes that make a short, or a film with a blocked keyword, notable
    /// enough to list anyway.
    pub notable_votes: i64,
    pub min_votes: i64,
    /// Fewer votes are enough when the title is exactly the name typed.
    pub exact_name_min_votes: i64,
    pub upcoming_min_popularity: f64,
    pub blocked_keywords: Vec<Keyword>,
}

#[derive(Debug, Deserialize)]
pub struct ShowRules {
    pub min_votes: i64,
    pub exact_name_min_votes: i64,
    pub upcoming_min_popularity: f64,
    pub blocked_types: Vec<String>,
    /// TMDB's genres for the same: a list item carries genres, not a type.
    pub blocked_genres: Vec<i64>,
    pub reality_types: Vec<String>,
    pub reality_genres: Vec<i64>,
    pub reality_min_votes: i64,
    pub min_episode_runtime: i64,
}

#[derive(Debug, Deserialize)]
pub struct AniListRules {
    pub hidden_formats: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct BookRules {
    pub needs_cover: bool,
    pub needs_author: bool,
}

/// The thresholds, from `backend/quality.json`, compiled in.
pub fn thresholds() -> &'static Thresholds {
    static RULES: OnceLock<Thresholds> = OnceLock::new();
    RULES.get_or_init(|| {
        serde_json::from_str(include_str!("../quality.json"))
            .expect("quality.json is the shape quality::Thresholds reads")
    })
}

/// What a provider says about a title, as far as it says it. `None` is
/// "not known", which never counts against a title: a list item has no
/// runtime, and a short is only hidden when one says so.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// movie, tv, manga or book.
    pub kind: String,
    /// Whose facts these are, and so whose rules apply.
    pub source: Source,
    pub adult: bool,
    pub video: bool,
    pub poster: bool,
    pub overview: Option<bool>,
    pub genres: Option<Vec<i64>>,
    /// A release or first-air date, or at least a year.
    pub dated: bool,
    /// Not out yet, or out so lately that few have voted: judged by how
    /// many are looking at it instead.
    pub fresh: bool,
    pub votes: Option<i64>,
    pub popularity: Option<f64>,
    /// Part of a collection, which is how a sequel still to come is known.
    pub collection: bool,
    pub keywords: Option<Vec<(i64, String)>>,
    /// A film's runtime in minutes.
    pub runtime: Option<i64>,
    /// A show's TMDB type: Scripted, Reality, Talk Show, News, …
    pub show_type: Option<String>,
    pub episodes: Option<i64>,
    pub episode_runtime: Option<i64>,
    /// Animation from Japan: short episodes are normal there.
    pub anime: bool,
    /// AniList's format: TV, MOVIE, OVA, MUSIC, MANGA, NOVEL, …
    pub format: Option<String>,
    pub authors: Option<usize>,
    /// The title is exactly the name typed into search.
    pub exact_name: bool,
}

const ANIMATION: i64 = 16;
const UPCOMING_STATUSES: &[&str] = &[
    "Rumored",
    "Planned",
    "In Production",
    "Post Production",
    "NOT_YET_RELEASED",
];

/// The one gate.
pub fn judge(f: &Facts, t: &Thresholds) -> Verdict {
    if f.adult {
        return Verdict {
            tier: Tier::Blocked,
            reason: "adult",
        };
    }
    if f.video {
        return Verdict {
            tier: Tier::Blocked,
            reason: "video release",
        };
    }
    match f.source {
        Source::Tmdb => match f.kind.as_str() {
            "movie" => judge_film(f, &t.film),
            "tv" => judge_show(f, &t.show),
            _ => Verdict::listable(),
        },
        Source::AniList => judge_anilist(f, &t.anilist),
        Source::OpenLibrary => judge_book(f, &t.openlibrary),
        Source::Hardcover => judge_book(f, &t.hardcover),
        // Metron's people check what goes in; only a blank card is left out.
        Source::Metron if !f.poster => Verdict::hidden("no cover"),
        Source::Metron => Verdict::listable(),
    }
}

fn judge_film(f: &Facts, t: &FilmRules) -> Verdict {
    let votes = f.votes.unwrap_or(0);
    let notable = votes >= t.notable_votes;
    if !notable {
        if let Some(words) = &f.keywords {
            let blocked = words.iter().any(|(id, name)| {
                t.blocked_keywords
                    .iter()
                    .any(|k| k.id == *id || k.name.eq_ignore_ascii_case(name))
            });
            if blocked {
                return Verdict::hidden("short, video or making-of");
            }
        }
        // TMDB writes 0 for a runtime nobody entered.
        if f.runtime.is_some_and(|r| r > 0 && r < t.min_runtime) {
            return Verdict::hidden("short film");
        }
    }
    if let Some(v) = basics(f) {
        return v;
    }
    if f.fresh && f.votes.unwrap_or(0) < t.min_votes {
        return upcoming(f, t.upcoming_min_popularity);
    }
    if !f.dated {
        return Verdict::hidden("no release date");
    }
    enough_votes(f, t.min_votes, t.exact_name_min_votes)
}

fn judge_show(f: &Facts, t: &ShowRules) -> Verdict {
    let votes = f.votes.unwrap_or(0);
    let typed = |list: &[String]| f.show_type.as_ref().is_some_and(|s| list.contains(s));
    let genre = |list: &[i64]| {
        f.genres
            .as_ref()
            .is_some_and(|g| g.iter().any(|id| list.contains(id)))
    };
    // Kept out of every list, but still found by its exact name: people do
    // follow The Daily Show.
    if (typed(&t.blocked_types) || genre(&t.blocked_genres)) && !f.exact_name {
        return Verdict::hidden("news, talk or video");
    }
    if (typed(&t.reality_types) || genre(&t.reality_genres)) && votes < t.reality_min_votes {
        return Verdict::hidden("small reality show");
    }
    if !f.anime
        && f.episode_runtime
            .is_some_and(|r| r > 0 && r < t.min_episode_runtime)
    {
        return Verdict::hidden("web shorts");
    }
    if let Some(v) = basics(f) {
        return v;
    }
    if f.fresh && f.votes.unwrap_or(0) < t.min_votes {
        return upcoming(f, t.upcoming_min_popularity);
    }
    if !f.dated {
        return Verdict::hidden("no first air date");
    }
    if f.episodes == Some(0) {
        return Verdict::hidden("no episodes");
    }
    enough_votes(f, t.min_votes, t.exact_name_min_votes)
}

/// A poster, words about it and a genre: what every listed title shows.
fn basics(f: &Facts) -> Option<Verdict> {
    if !f.poster {
        return Some(Verdict::hidden("no poster"));
    }
    // TMDB's overview is the English one, and a show from Flanders or Korea
    // often has none: it still answers its own name.
    if f.overview == Some(false) && !f.exact_name {
        return Some(Verdict::hidden("no overview"));
    }
    if f.genres.as_ref().is_some_and(Vec::is_empty) {
        return Some(Verdict::hidden("no genre"));
    }
    None
}

/// A title still to come has no votes yet: it is listed when people are
/// already looking at it, or when it continues something.
fn upcoming(f: &Facts, min_popularity: f64) -> Verdict {
    if f.collection || f.popularity.is_some_and(|p| p >= min_popularity) {
        Verdict::listable()
    } else {
        Verdict::hidden("obscure, not out yet")
    }
}

fn enough_votes(f: &Facts, min: i64, exact_min: i64) -> Verdict {
    let Some(votes) = f.votes else {
        return Verdict::listable();
    };
    if votes >= min || (f.exact_name && votes >= exact_min) {
        Verdict::listable()
    } else {
        Verdict::hidden("too few votes")
    }
}

/// AniList is edited by hand and says itself what is adult, so nothing is
/// asked of how known a title is: only that it has a cover, and is an anime
/// or a manga rather than a music video or a novel.
fn judge_anilist(f: &Facts, t: &AniListRules) -> Verdict {
    if !f.poster {
        return Verdict::hidden("no poster");
    }
    let format = f.format.as_deref().unwrap_or("");
    if t.hidden_formats.iter().any(|h| h == format) {
        return Verdict::hidden("music video or light novel");
    }
    Verdict::listable()
}

fn judge_book(f: &Facts, t: &BookRules) -> Verdict {
    if t.needs_cover && !f.poster {
        return Verdict::hidden("no cover");
    }
    if t.needs_author && f.authors == Some(0) {
        return Verdict::hidden("no author");
    }
    Verdict::listable()
}

/// How long a title counts as new: votes come in over its first weeks.
const FRESH_DAYS: i64 = 60;

fn lately() -> String {
    (Utc::now() - chrono::Duration::days(FRESH_DAYS))
        .format("%Y-%m-%d")
        .to_string()
}

fn text_at<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v[key].as_str().map(str::trim).filter(|s| !s.is_empty())
}

impl Facts {
    /// From a list item: a search result, a credit, a trending entry.
    pub fn from_item(item: &SearchItem, typed: &[String]) -> Facts {
        let source = item.source();
        let screen = source == Source::Tmdb;
        let this_year = Utc::now().year();
        Facts {
            kind: item.kind.clone(),
            source,
            adult: crate::sift::adult(item),
            poster: item.poster_path.is_some(),
            overview: screen.then(|| {
                item.overview
                    .as_deref()
                    .is_some_and(|o| !o.trim().is_empty())
            }),
            genres: screen.then(|| item.genre_ids.clone()),
            dated: item.year.is_some(),
            // A list item has a year, not a day.
            fresh: item.year.is_some_and(|y| y >= this_year),
            votes: screen.then_some(item.vote_count).flatten(),
            popularity: item.popularity,
            format: item.format.clone(),
            authors: (item.kind == "book").then_some(item.authors.len()),
            exact_name: text::closeness(&item.name, typed) == Closeness::Exact,
            ..Facts::default()
        }
    }

    /// From TMDB's whole detail of a film or show (with `keywords`
    /// appended when it was asked for).
    pub fn from_tmdb(kind: &str, d: &Value) -> Facts {
        let date = if kind == "movie" {
            text_at(d, "release_date")
        } else {
            text_at(d, "first_air_date")
        };
        let status = text_at(d, "status").unwrap_or("");
        let genres: Vec<i64> = d["genres"]
            .as_array()
            .map(|g| g.iter().filter_map(|x| x["id"].as_i64()).collect())
            .unwrap_or_default();
        let words = d["keywords"]
            .get(if kind == "movie" {
                "keywords"
            } else {
                "results"
            })
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|k| Some((k["id"].as_i64()?, k["name"].as_str()?.to_string())))
                    .collect()
            });
        let japanese = d["original_language"].as_str() == Some("ja")
            || d["origin_country"]
                .as_array()
                .is_some_and(|c| c.iter().any(|x| x.as_str() == Some("JP")));
        let episode_runtime = d["episode_run_time"]
            .as_array()
            .and_then(|r| r.iter().filter_map(Value::as_i64).min())
            .or_else(|| d["last_episode_to_air"]["runtime"].as_i64());
        let explicit = [
            "title",
            "name",
            "original_title",
            "original_name",
            "overview",
        ]
        .iter()
        .filter_map(|k| d[*k].as_str())
        .any(crate::sift::explicit);
        Facts {
            kind: kind.to_string(),
            adult: d["adult"].as_bool() == Some(true) || explicit,
            video: kind == "movie" && d["video"].as_bool() == Some(true),
            poster: text_at(d, "poster_path").is_some(),
            overview: Some(text_at(d, "overview").is_some()),
            genres: Some(genres.clone()),
            dated: date.is_some(),
            fresh: UPCOMING_STATUSES.contains(&status)
                || date.is_some_and(|day| day > lately().as_str()),
            votes: d["vote_count"].as_i64(),
            popularity: d["popularity"].as_f64(),
            collection: d["belongs_to_collection"].is_object(),
            keywords: words,
            runtime: (kind == "movie").then(|| d["runtime"].as_i64()).flatten(),
            show_type: text_at(d, "type").map(str::to_string),
            episodes: d["number_of_episodes"].as_i64(),
            episode_runtime: (kind == "tv").then_some(episode_runtime).flatten(),
            anime: japanese && genres.contains(&ANIMATION),
            ..Facts::default()
        }
    }

    /// From AniList's media.
    pub fn from_anilist(kind: &str, m: &Value) -> Facts {
        Facts {
            kind: kind.to_string(),
            source: Source::AniList,
            adult: m["isAdult"].as_bool() == Some(true),
            poster: m["coverImage"]["extraLarge"].as_str().is_some()
                || m["coverImage"]["large"].as_str().is_some(),
            dated: m["startDate"]["year"].as_i64().is_some(),
            fresh: m["status"].as_str() == Some("NOT_YET_RELEASED"),
            popularity: m["popularity"].as_f64(),
            format: m["format"].as_str().map(str::to_string),
            ..Facts::default()
        }
    }

    /// From a book's detail as Frog keeps it, Open Library's or Hardcover's.
    pub fn from_book(source: Source, d: &Value) -> Facts {
        Facts {
            kind: "book".into(),
            source,
            poster: text_at(d, "poster_path").is_some(),
            authors: d["created_by"].as_array().map(Vec::len),
            ..Facts::default()
        }
    }
}

/// Write a kept title's verdict.
pub async fn record(pool: &SqlitePool, title_id: i64, facts: &Facts) -> AppResult<Verdict> {
    let verdict = judge(facts, thresholds());
    sqlx::query("UPDATE title SET quality_tier = ?, quality_reason = ? WHERE id = ?")
        .bind(verdict.tier.as_str())
        .bind((!verdict.reason.is_empty()).then_some(verdict.reason))
        .bind(title_id)
        .execute(pool)
        .await?;
    Ok(verdict)
}

/// What Frog already knows about listed items it keeps: the stored verdict,
/// or none while the worker has yet to judge it.
type Known = Option<Tier>;

/// `provider`/`external_id` pairs of the items, as `title_external` keys them.
fn keys(items: &[SearchItem]) -> Vec<(String, String)> {
    items
        .iter()
        .filter_map(|i| {
            let source = i.external()?;
            Some((source.provider().to_string(), source.key()))
        })
        .collect()
}

type KnownRow = (String, String, Option<String>);

async fn known(pool: &SqlitePool, items: &[SearchItem]) -> AppResult<HashMap<String, Known>> {
    let pairs = keys(items);
    if pairs.is_empty() {
        return Ok(HashMap::new());
    }
    let list = serde_json::to_string(&pairs).unwrap_or_else(|_| "[]".into());
    // provider, external id, the stored verdict
    let rows: Vec<KnownRow> = sqlx::query_as(
        "SELECT e.provider, e.external_id, t.quality_tier
           FROM json_each(?) j
           JOIN title_external e ON e.provider = json_extract(j.value, '$[0]')
                                AND e.external_id = json_extract(j.value, '$[1]')
           JOIN title t ON t.id = COALESCE((SELECT m.merged_into FROM title m WHERE m.id = e.title_id),
                                           e.title_id)",
    )
    .bind(list)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(provider, key, stored)| {
            (
                format!("{provider}:{key}"),
                stored.as_deref().and_then(Tier::parse),
            )
        })
        .collect())
}

/// Whether each item is worth listing, by `sift`'s rules (a picture, no
/// explicit words, no uploads) and the gate's. Run after `annotate_library`,
/// so a title in the viewer's library is never taken away from them, and
/// before anything strips an item's overview, which both read. A verdict
/// Frog stored from the whole detail beats both.
pub async fn listable(pool: &SqlitePool, items: &[SearchItem], term: &str) -> AppResult<Vec<bool>> {
    let known = known(pool, items).await?;
    let typed = text::words(term);
    let rules = thresholds();
    let exact = |item: &SearchItem| text::closeness(&item.name, &typed) == Closeness::Exact;
    Ok(items
        .iter()
        .map(|item| {
            if item.in_library.is_some() {
                return true;
            }
            let kept = item
                .external()
                .and_then(|s| known.get(&format!("{}:{}", s.provider(), s.key())));
            let from_list = || {
                crate::sift::keep(item, &typed)
                    && judge(&Facts::from_item(item, &typed), rules).tier == Tier::Listable
            };
            // What Frog stored was judged from TMDB's detail. An item with
            // AniList's facts is AniList's to judge; only adult stands.
            if item.source() == Source::AniList {
                return kept != Some(&Some(Tier::Blocked)) && from_list();
            }
            match kept {
                // Judged from the whole detail: that beats what a list says,
                // except that a hidden title still answers its exact name.
                Some(Some(Tier::Listable)) => true,
                Some(Some(Tier::Hidden)) if exact(item) => from_list(),
                Some(Some(_)) => false,
                // Kept, and waiting for the worker to judge it: as before.
                Some(None) => true,
                None => from_list(),
            }
        })
        .collect())
}

/// Leave out what is not worth listing (see `listable`).
pub async fn screen(pool: &SqlitePool, items: &mut Vec<SearchItem>, term: &str) -> AppResult<()> {
    let keep = listable(pool, items, term).await?;
    let mut flags = keep.into_iter();
    items.retain(|_| flags.next().unwrap_or(true));
    Ok(())
}

/// The same title twice in one list: two TMDB entries of one name and year,
/// a fan upload beside the real one. The one more people voted on stays.
pub fn one_each(items: &mut Vec<SearchItem>) {
    let mut best: HashMap<(String, String, Option<i32>), (usize, i64)> = HashMap::new();
    for (i, item) in items.iter().enumerate() {
        if !matches!(item.kind.as_str(), "movie" | "tv") || item.year.is_none() {
            continue;
        }
        let key = (item.kind.clone(), text::fold(&item.name), item.year);
        let votes = item.vote_count.unwrap_or(0);
        best.entry(key)
            .and_modify(|(at, most)| {
                if votes > *most {
                    *at = i;
                    *most = votes;
                }
            })
            .or_insert((i, votes));
    }
    let mut i = 0;
    items.retain(|item| {
        let here = i;
        i += 1;
        if !matches!(item.kind.as_str(), "movie" | "tv") || item.year.is_none() {
            return true;
        }
        // The library's copy stays whatever the votes say.
        if item.in_library.is_some() {
            return true;
        }
        let key = (item.kind.clone(), text::fold(&item.name), item.year);
        best.get(&key).is_none_or(|(at, _)| *at == here)
    });
}

/// "Berserk, Vol. 3", "Berserk #3", "Berserk (Deluxe Edition) Volume 3": the
/// series a volume belongs to, folded, or None when the name is not a
/// volume's.
pub fn series_of_volume(name: &str) -> Option<String> {
    let folded = text::fold(name);
    let words: Vec<&str> = folded.split_whitespace().collect();
    let n = words.len();
    if n < 2 {
        return None;
    }
    let last = words[n - 1].trim_start_matches('#');
    if last.is_empty() || !last.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut cut = n - 1;
    let marked = words[n - 1].starts_with('#')
        || matches!(
            words[n - 2],
            "vol" | "vol." | "volume" | "v." | "tome" | "book"
        );
    if matches!(
        words[n - 2],
        "vol" | "vol." | "volume" | "v." | "tome" | "book"
    ) {
        cut = n - 2;
    }
    if !marked {
        return None;
    }
    let series = words[..cut]
        .join(" ")
        .trim_end_matches([',', ':', '-', ' '])
        .to_string();
    (!series.is_empty()).then_some(series)
}

/// A name as words of letters and digits only, so "Frieren: Beyond Journey's
/// End" and "Frieren - Beyond Journey’s End" are one name.
fn plain(name: &str) -> String {
    text::fold(name)
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// "Frieren 12": a name ending in a bare number, split there. Only a volume
/// when something else says so (see `books_without_manga`), since "Fahrenheit
/// 451" ends in a number too.
fn bare_volume(name: &str) -> Option<String> {
    let words = plain(name);
    let (base, last) = words.rsplit_once(' ')?;
    (last.chars().all(|c| c.is_ascii_digit()) && !base.is_empty()).then(|| base.to_string())
}

/// Words that mark a volume's number in a printing's name, in the languages
/// Hardcover's records come in: "One Piece, Vol. 25", "One Piece, Band 33",
/// "One Piece n° 100", "Berserk Tome 3".
const VOLUME_WORDS: [&str; 11] = [
    "vol", "vols", "volume", "volumen", "band", "tome", "tomo", "n", "no", "nr", "numero",
];

/// Words that name a printing rather than the work: "Vagabond (Omnibus)",
/// "Vagabond (VIZBIG Edition)", "One Piece Edição 3 em 1".
const PRINTING_WORDS: [&str; 15] = [
    "omnibus",
    "vizbig",
    "edition",
    "edicao",
    "edicion",
    "deluxe",
    "perfect",
    "master",
    "collector",
    "collectors",
    "3",
    "2",
    "in",
    "em",
    "1",
];

/// The work a volume of a printing belongs to: "Vagabond (Omnibus), Vol. 1"
/// is Vagabond, "One Piece, Vol. 25: The 100 Million Berry War" is One
/// Piece, "One Piece Edição 3 em 1, Vol. 3" is One Piece. `None` for a name
/// with no volume's number in it. Pure.
pub fn volume_of(name: &str) -> Option<String> {
    let words: Vec<String> = plain(name).split(' ').map(str::to_string).collect();
    let at = words.windows(2).position(|w| {
        VOLUME_WORDS.contains(&w[0].as_str())
            && w[1].chars().next().is_some_and(|c| c.is_ascii_digit())
    })?;
    let mut base: Vec<&str> = words[..at].iter().map(String::as_str).collect();
    while base.last().is_some_and(|w| PRINTING_WORDS.contains(w)) {
        base.pop();
    }
    (!base.is_empty()).then(|| base.join(" "))
}

/// The comic a collected edition belongs to, without its article (Metron
/// files The Sandman as Sandman): `volume_of`, and a compendium, whose
/// number is often a word ("The Walking Dead Compendium One"). Pure.
pub fn collected_of(name: &str) -> Option<String> {
    let named = volume_of(name).unwrap_or_else(|| plain(name));
    let work = match named.split_once(" compendium") {
        Some((work, _)) => work.to_string(),
        None => volume_of(name)?,
    };
    Some(without_article(&work))
}

fn without_article(name: &str) -> String {
    name.strip_prefix("the ").unwrap_or(name).to_string()
}

/// Followers from which a manga is one a book gives way to, and for a
/// one-shot, which many more people mark in passing.
const MANGA_FOLLOWED: f64 = 500.0;
const ONE_SHOT_FOLLOWED: f64 = 2000.0;

/// AniList's format for a light novel.
pub const NOVEL: &str = "NOVEL";

/// Whether a book search reads a manga as the one its words mean. Any manga
/// may be listed under Manga; a book leaves Books only for one people read:
/// Min Jin Lee's *Pachinko* was gone for a manga of that name hardly anyone
/// follows. One on the viewer's shelf always counts.
pub fn books_give_way_to(manga: &SearchItem) -> bool {
    let least = if manga.format.as_deref() == Some("ONE_SHOT") {
        ONE_SHOT_FOLLOWED
    } else {
        MANGA_FOLLOWED
    };
    manga.in_library.is_some() || manga.popularity.unwrap_or(0.0) >= least
}

/// Books that are numbered volumes of a listed comic belong to Comics:
/// Hardcover keeps the trade paperbacks of Y: The Last Man as plain books
/// ("Y: The Last Man, Vol. 2 Cycles"). Only volumes: a novel that shares a
/// comic's name stays, and so does a series of novels a comic is named for
/// (there is a Dune comic, and Herbert's Dune is in the series "Dune").
pub fn books_without_comics(books: &mut Vec<SearchItem>, comics: &[SearchItem]) {
    let names: Vec<String> = comics
        .iter()
        .map(|c| without_article(&plain(&c.name)))
        .collect();
    if names.is_empty() {
        return;
    }
    books.retain(|b| {
        b.in_library.is_some() || !collected_of(&b.name).is_some_and(|work| names.contains(&work))
    });
}

/// How many times better read a graphic novel is than a printing of it that
/// Hardcover files as a plain book.
const PRINTING_OF: f64 = 5.0;

/// Other printings of the graphic novels Hardcover has, filed as plain books:
/// "Asterix i trøjen", "Calvin y Hobbes". By one of the same makers, its name
/// holding the words, and read far less. A novel drawn as a comic since
/// (Coraline) is the better read of the two and stays.
pub fn books_without_printings(books: &mut Vec<SearchItem>, comics: &[SearchItem], term: &str) {
    let folded =
        |names: &[String]| -> Vec<String> { names.iter().map(|n| text::fold(n)).collect() };
    books.retain(|b| {
        if b.in_library.is_some()
            || crate::ranking::names(&b.name, term) > text::Closeness::AllWords
        {
            return true;
        }
        let by = folded(&b.authors);
        !comics.iter().any(|c| {
            folded(&c.authors).iter().any(|a| by.contains(a))
                && c.popularity.unwrap_or(0.0) >= PRINTING_OF * b.popularity.unwrap_or(0.0).max(1.0)
        })
    });
}

/// Years a book must be older than a manga of its name to be the book the
/// manga was drawn from, not a record of the manga.
const SOURCE_YEARS: i32 = 5;

/// Logs from which a book that shares a manga's name is read as a book of
/// its own. R. F. Kuang's *Babel* (540 logs) was left out of its own search
/// for a manga called Babel; a manga's own record filed as a book is caught
/// by its subjects and publisher long before it is read this much.
const READ_AS_A_BOOK: f64 = 100.0;

/// Books that are a manga's volumes, or the manga itself, belong to AniList's
/// manga, not to Books; the rest keep one card per series, the first volume
/// standing for it. A name ending in a bare number counts as a volume when
/// another result shares its name or a manga has it.
///
/// A book well older than the manga of its name is where the manga came
/// from and stays: AniList lists a 2008 manga of The Great Gatsby, and the
/// 1925 novel was left out of its own search for it.
/// What follows a manga's name on a book that is the manga's own material:
/// a printing (Berserk Max, the Kanzenban), its art book, its guide.
const MANGA_MATERIAL: [&str; 17] = [
    "max",
    "light novel",
    "kanzenban",
    "edition",
    "deluxe",
    "illustration book",
    "illustrations",
    "artbook",
    "art book",
    "art works",
    "artworks",
    "official guide",
    "guide book",
    "guidebook",
    "fanbook",
    "databook",
    "character book",
];

/// Whether `name` is the manga named `manga` (folded by `plain`) with one of
/// `MANGA_MATERIAL` anywhere after it: "Berserk max", "Berserk Illustration
/// Book", "Death Note: L change the World: Novel", "Death Note Obata Takeshi
/// Illustrations 'Blanc Et Noir' Art Book". "Berserk: Written in Darkness",
/// a study of it, is a book.
fn about_the_manga(name: &str, manga: &str) -> bool {
    let name = plain(name);
    let Some(rest) = name.strip_prefix(manga).filter(|r| r.starts_with(' ')) else {
        return false;
    };
    let rest = format!(" {} ", rest.trim());
    rest.len() > 2
        && MANGA_MATERIAL
            .iter()
            .any(|m| rest.contains(&format!(" {m} ")))
}

/// Whether a printing's work names a listed manga: the manga's own name,
/// or the start of it. AniList lists JoJo's Bizarre Adventure by its parts
/// ("… Part 2: Battle Tendency"), while a French volume is "Jojo's Bizarre
/// Adventure, Tome 11". A start of one or two words ("Dune") is too loose.
fn names_a_manga(work: &str, manga_names: &[String]) -> bool {
    manga_names.iter().any(|m| {
        m == work
            || (work.split(' ').count() >= 3 && m.starts_with(&format!("{work} ")))
            || part_of(m).is_some_and(|part| part == work)
            || without_part(m) == work
    })
}

/// A manga's folded name without the number of its part: "jojo s bizarre
/// adventure part 6 stone ocean" is "jojo s bizarre adventure stone ocean",
/// which is how a French volume names it.
fn without_part(manga: &str) -> String {
    let words: Vec<&str> = manga.split(' ').collect();
    let mut out = Vec::with_capacity(words.len());
    let mut at = 0;
    while at < words.len() {
        let numbered = words.get(at + 1).is_some_and(|n| {
            n.chars().all(|c| c.is_ascii_digit()) || n.chars().all(|c| "ivx".contains(c))
        });
        if words[at] == "part" && numbered {
            at += 2;
        } else {
            out.push(words[at]);
            at += 1;
        }
    }
    out.join(" ")
}

/// Kana, or the ideographs Japanese and Chinese share.
fn in_cjk_script(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{ff66}'..='\u{ff9f}')
}

/// The name a part of a saga goes by on its own, from a manga's folded
/// name: "jojo s bizarre adventure part 8 jojolion" is "jojolion".
fn part_of(manga: &str) -> Option<&str> {
    let words: Vec<&str> = manga.split(' ').collect();
    let at = words.windows(2).position(|w| {
        w[0] == "part"
            && (w[1].chars().all(|c| c.is_ascii_digit()) || w[1].chars().all(|c| "ivx".contains(c)))
    })?;
    let rest = words.get(at + 2..).filter(|r| !r.is_empty())?;
    let start = manga.len() - rest.join(" ").len();
    Some(&manga[start..])
}

/// Whether a book's name is a listed saga part's own, alone or with its
/// maker after it: Hardcover keeps "JOJOLION (HIROHIKO ARAKI)".
fn is_a_part(name: &str, manga_names: &[String]) -> bool {
    manga_names
        .iter()
        .filter_map(|m| part_of(m))
        .any(|part| name == part || name.starts_with(&format!("{part} ")))
}

/// Whether a series a book is filed in is a listed manga's own: its name,
/// or its name after the saga's ("Battle Tendency" for "JoJo's Bizarre
/// Adventure Part 2: Battle Tendency"), of two words or more.
fn files_a_manga(filed: &str, manga_names: &[String]) -> bool {
    manga_names.iter().any(|m| {
        filed == m
            || filed.starts_with(&format!("{m} "))
            || (filed.split(' ').count() >= 2 && m.ends_with(&format!(" {filed}")))
    })
}

pub fn books_without_manga(books: &mut Vec<SearchItem>, manga: &[SearchItem]) {
    let manga_names: Vec<String> = manga.iter().map(|m| plain(&m.name)).collect();
    let is_source = |book: &SearchItem, name: &str| {
        let Some(written) = book.year else {
            return false;
        };
        let mut drawn = manga
            .iter()
            .zip(&manga_names)
            .filter(|(_, n)| n.as_str() == name)
            .map(|(m, _)| m.year);
        drawn.all(|year| year.is_some_and(|y| written + SOURCE_YEARS < y))
    };
    let bases: Vec<Option<String>> = books.iter().map(|b| bare_volume(&b.name)).collect();
    let shared = |base: &str| {
        manga_names.iter().any(|m| m == base)
            || bases.iter().flatten().filter(|b| *b == base).count() > 1
    };
    let series: Vec<Option<String>> = books
        .iter()
        .zip(&bases)
        .map(|(b, bare)| {
            series_of_volume(&b.name)
                .map(|s| plain(&s))
                .or_else(|| bare.clone().filter(|base| shared(base)))
        })
        .collect();
    let mut seen: Vec<String> = Vec::new();
    let mut at = 0;
    books.retain(|b| {
        let series = series[at].clone();
        at += 1;
        if b.in_library.is_some() {
            return true;
        }
        // Books are English: a name in Japanese or Chinese script is a
        // printing of a manga ("ジョジョの奇妙な冒険 Part8 ジョジョリオン 1")
        // or a book in another language, whatever it is filed as: two
        // volumes of Boruto are filed as novels.
        if b.name.chars().any(in_cjk_script) || !crate::openlibrary::latin(&b.name) {
            return false;
        }
        // A novel made from a manga is a book, filed in the manga's series
        // or not; the manga's page lists it too.
        if b.novel {
            return true;
        }
        // A numbered volume of a listed manga is that manga, however read,
        // and so is its art book, guide or a printing's name.
        if is_a_part(&plain(&b.name), &manga_names)
            || volume_of(&b.name).is_some_and(|work| names_a_manga(&work, &manga_names))
            || manga_names.iter().any(|m| about_the_manga(&b.name, m))
        {
            return false;
        }
        let whole = series.clone().unwrap_or_else(|| plain(&b.name));
        let own_book = series.is_none() && b.popularity.unwrap_or(0.0) >= READ_AS_A_BOOK;
        // A book filed in a listed manga's series, or one named for it
        // ("Solo Leveling (14-Books Novel)"), is that manga's novel: AniList
        // lists it under Manga. A book well older than the manga stays.
        let in_its_series = b.series.iter().any(|s| {
            let filed = plain(&s.name);
            files_a_manga(&filed, &manga_names)
                && !manga_names
                    .iter()
                    .any(|m| is_source(b, m) && files_a_manga(&filed, std::slice::from_ref(m)))
        });
        if in_its_series {
            return false;
        }
        if manga_names.contains(&whole) && !is_source(b, &whole) && !own_book {
            return false;
        }
        match series {
            Some(s) if seen.contains(&s) => false,
            Some(s) => {
                seen.push(s);
                true
            }
            None => true,
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_volume_of_a_saga_listed_by_its_parts_is_the_manga() {
        let manga = |name: &str, year: i32| SearchItem {
            kind: "manga".into(),
            name: name.into(),
            year: Some(year),
            ..SearchItem::default()
        };
        let book = |name: &str, filed: Option<&str>| SearchItem {
            kind: "book".into(),
            name: name.into(),
            year: Some(1989),
            series: filed
                .map(|f| {
                    vec![crate::tmdb::models::SeriesPlace {
                        name: f.into(),
                        place: Some(6.0),
                    }]
                })
                .unwrap_or_default(),
            ..SearchItem::default()
        };
        let listed = [
            manga("JoJo's Bizarre Adventure Part 2: Battle Tendency", 1987),
            manga("JoJo's Bizarre Adventure Part 3: Stardust Crusaders", 1989),
        ];
        let mut books = vec![
            book(
                "Jojo's Bizarre Adventure, Tome 11: Le guerrier qui retourne au vent",
                None,
            ),
            book("Le guerrier qui retourne au vent", Some("Battle Tendency")),
            book("Dune, Vol. 1", None),
        ];
        books_without_manga(&mut books, &listed);
        let names: Vec<_> = books.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Dune, Vol. 1"]);
        assert!(!names_a_manga("dune", &["dune the graphic novel".into()]));
        let jojolion = [manga("JoJo’s Bizarre Adventure: Part 8—JoJolion", 2011)];
        let mut books = vec![
            book("JOJOLION (HIROHIKO ARAKI)", None),
            book("JOJOLION Vol.19", None),
            book("ジョジョの奇妙な冒険 ジョジョリオン 8", None),
            book("Part of Your World", None),
        ];
        books_without_manga(&mut books, &jojolion);
        let names: Vec<_> = books.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Part of Your World"]);
        let y = [manga("Y: The Last Man", 2002)];
        let mut books = vec![
            book("Y: The Last Man, Vol. 2 Cycles", None),
            book("The Last Man", None),
        ];
        books_without_comics(&mut books, &y);
        let names: Vec<_> = books.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["The Last Man"]);
        let dead = [manga("Walking Dead", 2003), manga("Invincible", 2003)];
        let mut books = vec![
            book("The Walking Dead Compendium One", None),
            book("The Walking Dead, Vol. 3: Safety Behind Bars", None),
            book("Invincible, Compendium Vol. 1", None),
            book("The Walking Dead: Rise of the Governor", None),
        ];
        books_without_comics(&mut books, &dead);
        let names: Vec<_> = books.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["The Walking Dead: Rise of the Governor"]);
        let dune = [manga("Dune", 1985)];
        let mut books = vec![
            book("Dune", Some("Dune")),
            book("Dune Messiah", Some("Dune")),
        ];
        books_without_comics(&mut books, &dune);
        assert_eq!(books.len(), 2);
        let stone_ocean = [manga("JoJo's Bizarre Adventure Part 6: Stone Ocean", 1999)];
        let mut books = vec![
            book("Jojo's Bizarre Adventure: Stone Ocean, Tome 3", None),
            book("ジョジョの奇妙な冒険 Part8 ジョジョリオン 1", None),
            book("Ocean at the End of the Lane", None),
        ];
        books_without_manga(&mut books, &stone_ocean);
        let names: Vec<_> = books.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Ocean at the End of the Lane"]);
        // Filed as a novel, and a volume of the manga all the same.
        let naruto = [manga("Naruto", 1999)];
        let mut books = vec![
            book("BORUTO―ボルト― 18 ―NARUTO NEXT GENERATIONS―", None),
            book("Naruto: Itachi's Story", Some("Naruto")),
        ];
        books.iter_mut().for_each(|b| b.novel = true);
        books_without_manga(&mut books, &naruto);
        assert_eq!(books.len(), 1);
        assert_eq!(books[0].name, "Naruto: Itachi's Story");
        let hellsing = [manga("HELLSING", 1997)];
        let mut books = vec![book("Hellsing - Neue Edition 09", None)];
        books_without_manga(&mut books, &hellsing);
        assert!(books.is_empty());
    }

    #[test]
    fn a_mangas_own_material_is_the_manga() {
        assert!(about_the_manga("Berserk max", "berserk"));
        assert!(about_the_manga("Berserk Illustration Book", "berserk"));
        assert!(!about_the_manga("Berserk: Written in Darkness", "berserk"));
        // A novel made from it is a book.
        assert!(!about_the_manga(
            "Death Note: L change the World: Novel",
            "death note"
        ));
        assert!(about_the_manga(
            "Death Note Obata Takeshi Illustrations 'Blanc Et Noir' Art Book",
            "death note"
        ));
        assert!(!about_the_manga("Berserk", "berserk"));
        assert!(!about_the_manga("Maximum Ride", "maximum"));
    }

    #[test]
    fn a_printings_volume_names_its_work() {
        assert_eq!(
            volume_of("Vagabond (Omnibus), Vol. 1").as_deref(),
            Some("vagabond")
        );
        assert_eq!(
            volume_of("One Piece, Vol. 25: The 100 Million Berry War").as_deref(),
            Some("one piece")
        );
        assert_eq!(
            volume_of("One Piece, Band 33: Davy Back Fight!!").as_deref(),
            Some("one piece")
        );
        assert_eq!(volume_of("One Piece n° 100").as_deref(), Some("one piece"));
        assert_eq!(
            volume_of("One Piece Edição 3 em 1, Vol. 3").as_deref(),
            Some("one piece")
        );
        assert_eq!(
            volume_of("[Vagabond, Vol. 7 (VIZBIG Edition)] [By…").as_deref(),
            Some("vagabond")
        );
        assert_eq!(volume_of("Fahrenheit 451"), None);
        assert_eq!(volume_of("Dune"), None);
    }

    fn rules() -> &'static Thresholds {
        thresholds()
    }

    fn film() -> Facts {
        Facts {
            kind: "movie".into(),
            poster: true,
            overview: Some(true),
            genres: Some(vec![18]),
            dated: true,
            votes: Some(400),
            popularity: Some(20.0),
            runtime: Some(110),
            keywords: Some(vec![]),
            ..Facts::default()
        }
    }

    fn show() -> Facts {
        Facts {
            kind: "tv".into(),
            poster: true,
            overview: Some(true),
            genres: Some(vec![18]),
            dated: true,
            votes: Some(400),
            popularity: Some(20.0),
            show_type: Some("Scripted".into()),
            episodes: Some(10),
            episode_runtime: Some(45),
            ..Facts::default()
        }
    }

    fn tier(f: &Facts) -> Tier {
        judge(f, rules()).tier
    }

    #[test]
    fn thresholds_parse() {
        assert!(rules().film.min_runtime > 0);
        assert!(!rules().film.blocked_keywords.is_empty());
    }

    /// "In Shapes": an eleven-minute musical short for an EP, no year, a
    /// company for a director, nobody voting on it.
    #[test]
    fn in_shapes_is_hidden() {
        let detail = Facts {
            runtime: Some(11),
            dated: false,
            votes: Some(1),
            popularity: Some(0.6),
            keywords: Some(vec![(5699, "music video".into())]),
            ..film()
        };
        assert_eq!(tier(&detail), Tier::Hidden);
        // As a bare search result, with no runtime or keywords to go on.
        let listed = Facts {
            runtime: None,
            keywords: None,
            ..detail
        };
        assert_eq!(tier(&listed), Tier::Hidden);
    }

    #[test]
    fn upcoming_blockbusters_stay() {
        // Dune: Part Three and Avengers: Doomsday, before release.
        let dune = Facts {
            fresh: true,
            votes: Some(0),
            popularity: Some(60.0),
            collection: true,
            runtime: Some(0),
            ..film()
        };
        assert_eq!(tier(&dune), Tier::Listable);
        let doomsday = Facts {
            collection: false,
            genres: Some(vec![28, 878]),
            ..dune.clone()
        };
        assert_eq!(tier(&doomsday), Tier::Listable);
        // Something nobody looks at, still to come, is not.
        let nobody = Facts {
            popularity: Some(0.4),
            collection: false,
            ..dune
        };
        assert_eq!(tier(&nobody), Tier::Hidden);
    }

    #[test]
    fn one_piece_stays() {
        let one_piece = Facts {
            genres: Some(vec![ANIMATION, 10759]),
            anime: true,
            episodes: Some(1150),
            episode_runtime: Some(24),
            votes: Some(5000),
            ..show()
        };
        assert_eq!(tier(&one_piece), Tier::Listable);
    }

    #[test]
    fn popular_reality_stays_and_small_reality_goes() {
        let big = Facts {
            show_type: Some("Reality".into()),
            genres: Some(vec![10764]),
            votes: Some(900),
            ..show()
        };
        assert_eq!(tier(&big), Tier::Listable);
        let small = Facts {
            votes: Some(12),
            ..big
        };
        assert_eq!(tier(&small), Tier::Hidden);
    }

    #[test]
    fn talk_news_and_web_shorts_go() {
        let talk = Facts {
            show_type: Some("Talk Show".into()),
            ..show()
        };
        assert_eq!(tier(&talk), Tier::Hidden);
        let asked_for = Facts {
            exact_name: true,
            ..talk.clone()
        };
        assert_eq!(tier(&asked_for), Tier::Listable);
        let news = Facts {
            show_type: None,
            genres: Some(vec![10763]),
            ..show()
        };
        assert_eq!(tier(&news), Tier::Hidden);
        let shorts = Facts {
            episode_runtime: Some(3),
            ..show()
        };
        assert_eq!(tier(&shorts), Tier::Hidden);
        // Anime run short episodes on purpose.
        let anime_shorts = Facts {
            anime: true,
            ..shorts
        };
        assert_eq!(tier(&anime_shorts), Tier::Listable);
    }

    #[test]
    fn notable_shorts_stay() {
        let short = Facts {
            runtime: Some(8),
            votes: Some(1200),
            ..film()
        };
        assert_eq!(tier(&short), Tier::Listable);
        let obscure = Facts {
            votes: Some(30),
            ..short
        };
        assert_eq!(tier(&obscure), Tier::Hidden);
    }

    #[test]
    fn adult_and_video_are_blocked() {
        let adult = Facts {
            adult: true,
            ..film()
        };
        assert_eq!(tier(&adult), Tier::Blocked);
        let video = Facts {
            video: true,
            ..film()
        };
        assert_eq!(tier(&video), Tier::Blocked);
    }

    #[test]
    fn few_votes_pass_only_when_named_exactly() {
        let quiet = Facts {
            votes: Some(5),
            ..film()
        };
        assert_eq!(tier(&quiet), Tier::Hidden);
        let named = Facts {
            exact_name: true,
            ..quiet
        };
        assert_eq!(tier(&named), Tier::Listable);
    }

    #[test]
    fn a_title_with_no_overview_still_answers_its_name() {
        let bare = Facts {
            overview: Some(false),
            ..film()
        };
        assert_eq!(tier(&bare), Tier::Hidden);
        let named = Facts {
            exact_name: true,
            ..bare
        };
        assert_eq!(tier(&named), Tier::Listable);
    }

    #[test]
    fn anilist_is_not_asked_how_known_a_title_is() {
        let anime = Facts {
            kind: "tv".into(),
            source: Source::AniList,
            poster: true,
            format: Some("OVA".into()),
            popularity: Some(40.0),
            ..Facts::default()
        };
        assert_eq!(tier(&anime), Tier::Listable);
        let music = Facts {
            format: Some("MUSIC".into()),
            popularity: Some(90_000.0),
            ..anime.clone()
        };
        assert_eq!(tier(&music), Tier::Hidden);
        let adult = Facts {
            adult: true,
            ..anime
        };
        assert_eq!(tier(&adult), Tier::Blocked);
    }

    #[test]
    fn a_book_gives_way_only_to_a_manga_people_follow() {
        let manga = |followers: f64, format: &str| SearchItem {
            popularity: Some(followers),
            format: Some(format.into()),
            ..item("manga", "Pachinko", 2020, 0)
        };
        assert!(!books_give_way_to(&manga(40.0, "MANGA")));
        assert!(books_give_way_to(&manga(800.0, "MANGA")));
        assert!(!books_give_way_to(&manga(800.0, "ONE_SHOT")));
    }

    #[test]
    fn an_anime_linked_to_tmdb_keeps_to_anilists_rules() {
        // TMDB's id, and neither votes nor an overview: AniList has none.
        let linked = SearchItem {
            poster_path: Some("/p.jpg".into()),
            overview: None,
            vote_count: None,
            genre_ids: Vec::new(),
            format: Some("TV".into()),
            ..item("tv", "Black Clover Season 2", 2026, 0)
        };
        let facts = Facts::from_item(&linked, &[]);
        assert_eq!(facts.source, Source::AniList);
        assert_eq!(tier(&facts), Tier::Listable);
        // The same facts from TMDB are an upload nobody described.
        let tmdbs = SearchItem {
            format: None,
            year: Some(2015),
            ..linked
        };
        assert_eq!(tier(&Facts::from_item(&tmdbs, &[])), Tier::Hidden);
    }

    #[test]
    fn tmdb_detail_reads_keywords_and_type() {
        let d = serde_json::json!({
            "poster_path": "/p.jpg", "overview": "A song.", "genres": [{"id": 10402}],
            "release_date": "2019-04-01", "vote_count": 2, "popularity": 0.6,
            "runtime": 11, "video": false, "adult": false,
            "keywords": { "keywords": [{ "id": 5699, "name": "music video" }] }
        });
        let f = Facts::from_tmdb("movie", &d);
        assert_eq!(f.runtime, Some(11));
        assert_eq!(f.keywords.as_ref().map(Vec::len), Some(1));
        assert_eq!(judge(&f, rules()).tier, Tier::Hidden);

        let s = serde_json::json!({
            "poster_path": "/p.jpg", "overview": "Talk.", "genres": [{"id": 10767}],
            "first_air_date": "2010-01-01", "vote_count": 300, "type": "Talk Show",
            "number_of_episodes": 900, "episode_run_time": [42]
        });
        assert_eq!(
            judge(&Facts::from_tmdb("tv", &s), rules()).tier,
            Tier::Hidden
        );
    }

    fn item(kind: &str, name: &str, year: i32, votes: i64) -> SearchItem {
        SearchItem {
            kind: kind.into(),
            tmdb_id: Some(1),
            name: name.into(),
            year: Some(year),
            vote_count: Some(votes),
            ..SearchItem::default()
        }
    }

    #[test]
    fn the_better_known_twin_stays() {
        let mut items = vec![
            item("movie", "Signal", 2016, 3),
            item("tv", "Signal", 2016, 300),
            item("movie", "Signal", 2016, 90),
            item("movie", "Signal", 2014, 1),
        ];
        one_each(&mut items);
        let votes: Vec<i64> = items.iter().filter_map(|i| i.vote_count).collect();
        assert_eq!(votes, vec![300, 90, 1]);
    }

    #[test]
    fn volumes_fold_into_their_series() {
        assert_eq!(
            series_of_volume("Berserk, Vol. 3").as_deref(),
            Some("berserk")
        );
        assert_eq!(series_of_volume("Berserk #3").as_deref(), Some("berserk"));
        assert_eq!(series_of_volume("Volume 3").as_deref(), None);
        assert_eq!(series_of_volume("Catch-22"), None);
        assert_eq!(series_of_volume("1984"), None);

        let book = |name: &str| SearchItem {
            kind: "book".into(),
            name: name.into(),
            ..SearchItem::default()
        };
        let mut books = vec![
            book("Berserk, Vol. 1"),
            book("Berserk, Vol. 2"),
            book("Vagabond, Vol. 1"),
            book("Vagabond, Vol. 2"),
            book("Dune"),
        ];
        let manga = vec![SearchItem {
            kind: "manga".into(),
            name: "Berserk".into(),
            ..SearchItem::default()
        }];
        books_without_manga(&mut books, &manga);
        let names: Vec<&str> = books.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, vec!["Vagabond, Vol. 1", "Dune"]);

        // Volumes with a bare number, and the manga's own name however it is
        // punctuated, go to Manga; a book that only ends in a number stays.
        let mut books = vec![
            book("Frieren: Beyond Journey's End 12"),
            book("Frieren: Beyond Journey's End 1"),
            book("Frieren - Beyond Journey’s End"),
            book("Monster 3"),
            book("Monster 4"),
            book("Fahrenheit 451"),
        ];
        let manga = vec![SearchItem {
            kind: "manga".into(),
            name: "Frieren: Beyond Journey’s End".into(),
            ..SearchItem::default()
        }];
        books_without_manga(&mut books, &manga);
        let names: Vec<&str> = books.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, vec!["Monster 3", "Fahrenheit 451"]);
    }

    #[test]
    fn the_novel_a_manga_was_drawn_from_is_still_a_book() {
        let book = |name: &str, year: Option<i32>| SearchItem {
            kind: "book".into(),
            name: name.into(),
            year,
            ..SearchItem::default()
        };
        let manga = vec![SearchItem {
            kind: "manga".into(),
            name: "The Great Gatsby".into(),
            year: Some(2008),
            ..SearchItem::default()
        }];
        let mut books = vec![
            book("The Great Gatsby", Some(1925)),
            // The manga's own English volume, and a record with no year,
            // are still the manga's.
            book("The Great Gatsby", Some(2012)),
            book("The Great Gatsby", None),
        ];
        books_without_manga(&mut books, &manga);
        assert_eq!(books.len(), 1);
        assert_eq!(books[0].year, Some(1925));

        // A novel many read is no record of a manga that shares its name,
        // whichever came first: R. F. Kuang's Babel, 2022.
        let mut books = vec![SearchItem {
            popularity: Some(540.0),
            ..book("The Great Gatsby", Some(2022))
        }];
        books_without_manga(&mut books, &manga);
        assert_eq!(books.len(), 1);

        // A manga with no year says nothing about which came first.
        let undated = vec![SearchItem {
            kind: "manga".into(),
            name: "The Great Gatsby".into(),
            ..SearchItem::default()
        }];
        let mut books = vec![book("The Great Gatsby", Some(1925))];
        books_without_manga(&mut books, &undated);
        assert!(books.is_empty());
    }
}
