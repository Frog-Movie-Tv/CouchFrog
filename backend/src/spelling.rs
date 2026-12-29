//! A misspelt search, put right by the names people most often mean.
//!
//! TMDB and AniList answer a name only as it is spelt: "breking bad" and
//! "strangr things" found nothing. So the names of the best known films,
//! shows, anime and manga are read ahead (`fill_or_wait`: a few hundred
//! calls once, and again after `FRESH_DAYS`), and a search nothing answers
//! as typed is asked once more by the known name nearest to it (`corrected`).
//!
//! Whole names are compared, never one word at a time: "game of trones" is
//! near *Game of Thrones* and nothing else, where "trones" alone is near a
//! dozen words. The rules for one word are a book search's own
//! (`openlibrary::index::near`).

use std::collections::HashSet;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde_json::json;
use sqlx::SqlitePool;

use crate::anilist::Api;
use crate::clock::Stamp;
use crate::error::AppResult;
use crate::openlibrary::index::slips;
use crate::state::AppState;
use crate::text;
use crate::tmdb::models::SearchItem;

/// Each list, how many of its pages are read, and how many votes (members
/// at AniList) count as known there, as `ranking` counts them.
const LISTS: [(&str, i64, i64); 4] = [
    ("movie", 250, 20_000),
    ("tv", 250, 20_000),
    ("anime", 30, 300_000),
    ("manga", 30, 300_000),
];

const FRESH_DAYS: i64 = 30;
/// TMDB's pages for one tick; AniList's go one at a time, behind its pace.
const PAGES: i64 = 5;
const TICK: Duration = Duration::from_secs(10);
const REST: Duration = Duration::from_secs(60 * 60 * 6);
const AFTER_FAILURE: Duration = Duration::from_secs(60 * 10);
/// How long the names read from the database are used.
const NAMES_FOR: Duration = Duration::from_secs(60 * 30);

/// Fewest letters in a search that is put right at all.
const LEAST: usize = 5;

/// Words that say nothing about which name was meant.
const SMALL: [&str; 7] = ["a", "an", "and", "in", "of", "on", "the"];

struct Known {
    source: &'static str,
    name: String,
    /// Its folded words, without the small ones.
    words: Vec<String>,
    /// All of them run together, for "strangerthings".
    joined: String,
    /// 0 for nobody, 1 for what counts as known.
    fame: f32,
}

/// The names as last read. Kept on the state rather than in a static,
/// because the tests run many databases in one process.
#[derive(Default)]
pub struct Names(RwLock<Option<(Instant, Arc<Vec<Known>>)>>);

fn telling(words: &[String]) -> Vec<String> {
    let kept: Vec<String> = words
        .iter()
        .filter(|w| !SMALL.contains(&w.as_str()))
        .cloned()
        .collect();
    if kept.is_empty() {
        words.to_vec()
    } else {
        kept
    }
}

impl Known {
    fn new(source: &'static str, name: &str, fame: i64) -> Known {
        let words = text::words(name);
        Known {
            source,
            name: name.to_string(),
            joined: words.concat(),
            words: telling(&words),
            fame: ((1.0 + fame as f32).ln() / 1001f32.ln()).min(1.2),
        }
    }

    /// How far the words typed are from this name, and how many of its words
    /// they cover. `None` when it is another name.
    fn apart(&self, typed: &[String], joined: &str) -> Option<(f32, usize)> {
        let run_together = || {
            (joined.len() >= 8 && (typed.len() == 1 || self.words.len() == 1))
                .then(|| slips(joined, &self.joined))
                .flatten()
                .map(|d| (d, self.words.len()))
        };
        if typed.len() > self.words.len() {
            return run_together();
        }
        let mut total = 0.0;
        for (at, (word, known)) in typed.iter().zip(&self.words).enumerate() {
            let last = at + 1 == typed.len();
            let being_typed = last && word.len() >= 3 && known.starts_with(word.as_str());
            if being_typed {
                total += if known == word { 0.0 } else { 0.25 };
                continue;
            }
            match slips(word, known) {
                Some(d) => total += d,
                None => return run_together(),
            }
        }
        // A name begun and not finished is a weaker answer than a whole one.
        if typed.len() < self.words.len() {
            // One word is too little to say which longer name begins with it.
            if typed.len() == 1 && self.words[0].chars().count() < 6 {
                return run_together();
            }
            total += 0.8;
        }
        Some((total, typed.len()))
    }
}

/// The name nearest to what was typed, among the lists `sources`, or `None`
/// when a known name is spelt just so or none is near. Pure.
fn nearest(names: &[Known], term: &str, sources: &[&str]) -> Option<String> {
    let all = text::words(term);
    let joined = all.concat();
    if joined.chars().count() < LEAST {
        return None;
    }
    let typed = telling(&all);
    let mut best: Option<(f32, &Known, usize)> = None;
    for known in names.iter().filter(|k| sources.contains(&k.source)) {
        let Some((apart, covered)) = known.apart(&typed, &joined) else {
            continue;
        };
        if apart == 0.0 {
            return None;
        }
        // Between two names a slip away, the one more people know.
        let cost = apart - known.fame;
        if best.as_ref().is_none_or(|(least, _, _)| cost < *least) {
            best = Some((cost, known, covered));
        }
    }
    let (_, known, covered) = best?;
    Some(if covered >= known.words.len() {
        known.name.clone()
    } else {
        known.words[..covered].join(" ")
    })
    .filter(|name| text::words(name) != all)
}

/// What a search nothing answers was most likely meant to say.
pub async fn corrected(state: &AppState, term: &str, sources: &[&str]) -> Option<String> {
    match names(&state.pool, &state.known_names).await {
        Ok(names) => nearest(&names, term, sources),
        Err(e) => {
            tracing::warn!(error = %e, "known names not read");
            None
        }
    }
}

/// Which of `names`, in lower case, are a well known manga's.
pub async fn manga_among(pool: &SqlitePool, names: &[String]) -> AppResult<HashSet<String>> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT lower(name) FROM known_name
          WHERE source = 'manga' AND lower(name) IN (SELECT value FROM json_each(?))",
    )
    .bind(serde_json::json!(names).to_string())
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(n,)| n).collect())
}

async fn names(pool: &SqlitePool, kept: &Names) -> AppResult<Arc<Vec<Known>>> {
    if let Ok(kept) = kept.0.read() {
        if let Some((at, names)) = kept.as_ref() {
            if at.elapsed() < NAMES_FOR {
                return Ok(names.clone());
            }
        }
    }
    let rows: Vec<(String, String, i64)> =
        sqlx::query_as("SELECT source, name, fame FROM known_name")
            .fetch_all(pool)
            .await?;
    let names: Vec<Known> = rows
        .iter()
        .filter_map(|(source, name, fame)| {
            let (source, _, _) = LISTS.iter().find(|(s, _, _)| s == source)?;
            Some(Known::new(source, name, *fame))
        })
        .collect();
    let names = Arc::new(names);
    // None yet is a new instance whose first names are on their way.
    if !names.is_empty() {
        if let Ok(mut kept) = kept.0.write() {
            *kept = Some((Instant::now(), names.clone()));
        }
    }
    Ok(names)
}

/// Read the next pages of whichever list is not read yet or is a month old;
/// says when to look again.
pub async fn fill_or_wait(state: &AppState) -> Duration {
    match fill(state).await {
        Ok(true) => TICK,
        Ok(false) => REST,
        Err(e) => {
            tracing::info!(error = %e, "known names not read, trying again later");
            AFTER_FAILURE
        }
    }
}

async fn fill(state: &AppState) -> AppResult<bool> {
    let stale = (Utc::now() - chrono::Duration::days(FRESH_DAYS)).stamp();
    for (source, pages, known) in LISTS {
        let row: Option<(i64, Option<String>)> =
            sqlx::query_as("SELECT next_page, done_at FROM known_name_list WHERE source = ?")
                .bind(source)
                .fetch_optional(&state.pool)
                .await?;
        let page = match row {
            Some((_, Some(done))) if done > stale => continue,
            Some((_, Some(_))) | None => 1,
            Some((page, None)) => page,
        };
        let screen = matches!(source, "movie" | "tv");
        let last = (page + if screen { PAGES } else { 1 } - 1).min(pages);
        let mut more = true;
        for n in page..=last {
            let found = if screen {
                from_tmdb(state, source, n).await?
            } else {
                from_anilist(state, source, n).await?
            };
            more = !found.is_empty();
            keep(&state.pool, source, known, &found).await?;
            if !more {
                break;
            }
        }
        let done = (!more || last >= pages).then(|| Utc::now().stamp());
        sqlx::query(
            "INSERT INTO known_name_list (source, next_page, done_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(source) DO UPDATE SET next_page = ?2, done_at = ?3",
        )
        .bind(source)
        .bind(last + 1)
        .bind(&done)
        .execute(&state.pool)
        .await?;
        // A list read to its end counts at once, not when the copy in
        // memory happens to be old.
        if done.is_some() {
            if let Ok(mut kept) = state.known_names.0.write() {
                *kept = None;
            }
        }
        return Ok(true);
    }
    Ok(false)
}

/// (the provider's id, a name, its votes)
type Found = (i64, String, i64);

async fn from_tmdb(state: &AppState, kind: &str, page: i64) -> AppResult<Vec<Found>> {
    let answer = state
        .tmdb
        .fetch(
            &format!("/discover/{kind}"),
            &[
                ("sort_by", "vote_count.desc".into()),
                ("include_adult", "false".into()),
                ("page", page.to_string()),
            ],
        )
        .await?;
    Ok(answer["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let name = r["title"].as_str().or(r["name"].as_str())?;
            Some((
                r["id"].as_i64()?,
                name.to_string(),
                r["vote_count"].as_i64()?,
            ))
        })
        .collect())
}

const POPULAR: &str = "query ($page: Int, $type: MediaType) {
  Page(page: $page, perPage: 50) {
    media(type: $type, isAdult: false, format_not_in: [NOVEL, MUSIC], sort: POPULARITY_DESC) {
      id popularity title { english romaji }
    }
  }
}";

async fn from_anilist(state: &AppState, source: &str, page: i64) -> AppResult<Vec<Found>> {
    let kind = if source == "manga" { "MANGA" } else { "ANIME" };
    let data = Api::public(state)
        .graphql("", POPULAR, json!({ "page": page, "type": kind }))
        .await?;
    let mut out = Vec::new();
    for media in data["Page"]["media"].as_array().into_iter().flatten() {
        let (Some(id), Some(votes)) = (media["id"].as_i64(), media["popularity"].as_i64()) else {
            continue;
        };
        let title = |key: &str| media["title"][key].as_str().map(str::to_string);
        for name in [title("english"), title("romaji")].into_iter().flatten() {
            out.push((id, name, votes));
        }
    }
    Ok(out)
}

async fn keep(pool: &SqlitePool, source: &str, known: i64, found: &[Found]) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    for (id, name, votes) in found {
        sqlx::query(
            "INSERT INTO known_name (source, ref, name, fame) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(source, ref, name) DO UPDATE SET fame = ?4",
        )
        .bind(source)
        .bind(id)
        .bind(name)
        .bind(votes * 1000 / known)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Whether no title found carries the words typed.
pub fn unanswered(items: &[SearchItem], term: &str) -> bool {
    let typed = text::words(term);
    !items
        .iter()
        .any(|i| text::closeness(&i.name, &typed) != text::Closeness::Loose)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<Known> {
        [
            ("tv", "Breaking Bad", 800),
            ("tv", "Stranger Things", 900),
            ("tv", "Game of Thrones", 1200),
            ("tv", "The Office", 200),
            ("tv", "Officer Down", 1),
            ("movie", "The Avengers", 1500),
            ("movie", "Avengers: Endgame", 1300),
            ("movie", "Interstellar", 1800),
            ("movie", "Harry Potter and the Philosopher's Stone", 1300),
            ("movie", "Up", 1000),
            ("movie", "Saw", 400),
            ("anime", "Attack on Titan", 3000),
            ("anime", "One Piece", 2000),
            ("manga", "Vinland Saga", 500),
        ]
        .map(|(source, name, fame)| Known::new(source, name, fame))
        .into()
    }

    #[test]
    fn a_slip_finds_the_name_that_was_meant() {
        let names = names();
        let all = ["movie", "tv", "anime", "manga"];
        for (typed, meant) in [
            ("breking bad", "Breaking Bad"),
            ("strangr things", "Stranger Things"),
            ("strangerthigns", "Stranger Things"),
            ("avengrs", "The Avengers"),
            ("game of trones", "Game of Thrones"),
            ("one peice", "One Piece"),
            ("atack on titen", "Attack on Titan"),
            ("interstelar", "Interstellar"),
            ("the ofice", "The Office"),
            ("hary poter", "harry potter"),
        ] {
            assert_eq!(
                nearest(&names, typed, &all).as_deref(),
                Some(meant),
                "{typed}"
            );
        }
    }

    #[test]
    fn a_name_spelt_right_or_near_nothing_is_left_alone() {
        let names = names();
        let all = ["movie", "tv", "anime", "manga"];
        for typed in [
            "Breaking Bad",
            "the office",
            "saq",
            "up",
            "tom hanks",
            "mistborn",
        ] {
            assert_eq!(nearest(&names, typed, &all), None, "{typed}");
        }
        assert_eq!(nearest(&names, "vinlnd saga", &["movie", "tv"]), None);
    }
}
