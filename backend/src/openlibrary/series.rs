//! The books of a series Open Library does not know as one, from Wikidata.
//!
//! Open Library names the series of many works on its search documents
//! (*Catching Fire* is The Hunger Games, 2), and a search reads that
//! (`series_of`, `index::names_of`). Mistborn, The Stormlight Archive and
//! The Wheel of Time it does not: "mistborn" listed Mistborn and not *The
//! Well of Ascension*, whose name does not hold the word. Wikidata says
//! which series a work is part of (P179) and which works make it up, with
//! their Open Library ids (P648) and places (P1545).
//!
//! Nothing here is asked while someone waits. The worker asks about the
//! books the index holds, best read first, a batch at a time (`fill`), and
//! a search asks about the books it lists that were never asked about
//! (`look_up_soon`), behind its answer. What is kept is read by a search in
//! milliseconds (`attach`): the series of the books it lists, and the
//! other books of a series whose name was typed, from the index.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::Duration;

use chrono::Utc;
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::clock::Stamp;
use crate::error::AppResult;
use crate::state::AppState;
use crate::text;

/// Works asked about in one query.
const BATCH: usize = 40;

/// A series holding more works than this is a publisher's line or a
/// universe of everything (Penguin Classics, the Cosmere is 30), not one a
/// name lists.
const MOST_IN_A_SERIES: i64 = 60;

/// How long before a work is asked about again.
const LOOK_AGAIN_DAYS: i64 = 60;

/// How often the worker asks, and how long it waits after a failure.
const EVERY: Duration = Duration::from_secs(60);
const AFTER_FAILURE: Duration = Duration::from_secs(15 * 60);
/// How long it waits once every book in the index has been asked about.
const ALL_ASKED: Duration = Duration::from_secs(6 * 60 * 60);

/// Books a search lists that it asks about behind its answer.
const LOOKED_UP_PER_SEARCH: usize = 8;

/// Series a search lists the books of, and books in all.
const SERIES_NAMED: i64 = 4;
const MEMBERS_NAMED: i64 = 60;

/// Words a name is not looked up by, as in the index.
const SMALL_WORDS: [&str; 6] = ["a", "an", "and", "of", "the", "to"];

/// A series name's words as the index keeps a book's.
fn names_of(name: &str) -> String {
    format!(" {} ", text::words(name).join(" "))
}

/// Ask Wikidata about these works and keep the series they are part of and
/// every book of them. Each work asked about is marked, found or not. How
/// many books were kept.
pub async fn look_up(state: &AppState, works: &[i64]) -> AppResult<usize> {
    if works.is_empty() {
        return Ok(0);
    }
    let (series, members) = crate::wikidata::series_of(state, works, MOST_IN_A_SERIES).await?;
    let names: HashMap<&str, &str> = series
        .iter()
        .map(|s| (s.id.as_str(), s.name.as_str()))
        .collect();
    let now = Utc::now().stamp();
    let mut tx = state.pool.begin().await?;
    for s in &series {
        // A series is kept as Wikidata has it now.
        sqlx::query("DELETE FROM book_series WHERE series = ?")
            .bind(&s.id)
            .execute(&mut *tx)
            .await?;
    }
    let mut kept = 0;
    for m in &members {
        let Some(name) = names.get(m.series.as_str()) else {
            continue;
        };
        sqlx::query(
            "INSERT INTO book_series (series, work, name, names, place) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (series, work) DO UPDATE SET
                name = excluded.name, names = excluded.names, place = excluded.place",
        )
        .bind(&m.series)
        .bind(m.work)
        .bind(name)
        .bind(names_of(name))
        .bind(m.place)
        .execute(&mut *tx)
        .await?;
        kept += 1;
    }
    for work in works {
        sqlx::query(
            "INSERT INTO book_series_seen (work, looked_at) VALUES (?, ?)
             ON CONFLICT (work) DO UPDATE SET looked_at = excluded.looked_at",
        )
        .bind(work)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    // A book of a series the index does not hold yet is read into it, so a
    // search for the series finds it.
    let wanted: Vec<i64> = members.iter().map(|m| m.work).collect();
    let missing = super::index::missing(&state.pool, &wanted).await?;
    if !missing.is_empty() {
        let docs = super::docs_of_works(state, &missing).await?;
        super::index::keep(&state.pool, &docs).await?;
    }
    Ok(kept)
}

/// Of these works, the ones never asked about, or not for a while.
async fn not_seen(pool: &SqlitePool, works: &[i64]) -> AppResult<Vec<i64>> {
    let since = (Utc::now() - chrono::Duration::days(LOOK_AGAIN_DAYS)).stamp();
    let mut out = Vec::new();
    for work in works {
        let seen: Option<(String,)> =
            sqlx::query_as("SELECT looked_at FROM book_series_seen WHERE work = ?")
                .bind(work)
                .fetch_optional(pool)
                .await?;
        if !seen.is_some_and(|(at,)| at >= since) {
            out.push(*work);
        }
    }
    Ok(out)
}

/// Ask about the first books a search listed that were never asked about,
/// on a task of its own, unless such a task is running.
pub fn look_up_soon(state: &AppState, docs: &[Value]) {
    let works: Vec<i64> = docs
        .iter()
        .filter(|d| d["series_name"].as_array().is_none_or(Vec::is_empty))
        .filter_map(|d| d["key"].as_str().and_then(|k| super::key_number(k, 'W')))
        .take(LOOKED_UP_PER_SEARCH)
        .collect();
    if works.is_empty() || state.series_looking.swap(true, Ordering::SeqCst) {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        let asked = async {
            let works = not_seen(&state.pool, &works).await?;
            look_up(&state, &works).await
        };
        if let Err(e) = asked.await {
            tracing::debug!(error = %e, "book series not looked up");
        }
        state.series_looking.store(false, Ordering::SeqCst);
    });
}

/// The series Wikidata gives these works, as (work, name, place).
async fn of_works(pool: &SqlitePool, works: &[i64]) -> AppResult<Vec<(i64, String, Option<f64>)>> {
    if works.is_empty() {
        return Ok(Vec::new());
    }
    // Only `?` marks are put together here; every work is bound.
    let marks = vec!["?"; works.len()].join(", ");
    let sql = format!("SELECT work, name, place FROM book_series WHERE work IN ({marks})");
    let mut query = sqlx::query_as::<_, (i64, String, Option<f64>)>(sqlx::AssertSqlSafe(sql));
    for work in works {
        query = query.bind(work);
    }
    Ok(query.fetch_all(pool).await?)
}

/// The words a series is looked up by: every word typed, small words aside
/// unless there is nothing else.
fn wanted(term: &str) -> Vec<String> {
    let typed = text::words(term);
    let telling: Vec<String> = typed
        .iter()
        .filter(|w| !SMALL_WORDS.contains(&w.as_str()))
        .cloned()
        .collect();
    if telling.is_empty() {
        typed
    } else {
        telling
    }
}

/// The works of the series whose name holds every word typed, the last one
/// perhaps still being typed, the best known series first.
async fn named(pool: &SqlitePool, term: &str) -> AppResult<Vec<i64>> {
    let words = wanted(term);
    let Some((last, whole)) = words.split_last() else {
        return Ok(Vec::new());
    };
    // Only `?` marks are put together here; every word is bound. Words are
    // letters and digits (`text::words`), so none can be a LIKE wildcard.
    let every = vec!["names LIKE ?"; words.len()].join(" AND ");
    let sql = format!(
        "SELECT work FROM book_series WHERE series IN (
             SELECT series FROM book_series WHERE {every}
             GROUP BY series ORDER BY COUNT(*) DESC LIMIT ?
         ) ORDER BY series, place IS NULL, place LIMIT ?"
    );
    let mut query = sqlx::query_as::<_, (i64,)>(sqlx::AssertSqlSafe(sql));
    for word in whole {
        query = query.bind(format!("% {word} %"));
    }
    query = query
        .bind(format!("% {last}%"))
        .bind(SERIES_NAMED)
        .bind(MEMBERS_NAMED);
    Ok(query
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(|(w,)| w)
        .collect())
}

/// Write the series Wikidata gives a document into the fields Open Library
/// uses, unless Open Library names one itself.
fn write_series(doc: &mut Value, series: &[(String, Option<f64>)]) {
    if series.is_empty() || doc["series_name"].as_array().is_some_and(|s| !s.is_empty()) {
        return;
    }
    let names: Vec<&str> = series.iter().map(|(n, _)| n.as_str()).collect();
    let places: Vec<String> = series
        .iter()
        .map(|(_, p)| p.map(|p| p.to_string()).unwrap_or_default())
        .collect();
    doc["series_name"] = json!(names);
    doc["series_position"] = json!(places);
}

/// A search's documents with what Wikidata says of their series: the
/// series of each, and the other books of a series whose name was typed,
/// from the index, after them.
pub async fn attach(pool: &SqlitePool, term: &str, docs: &mut Vec<Value>) -> AppResult<()> {
    let work_of = |d: &Value| d["key"].as_str().and_then(|k| super::key_number(k, 'W'));
    let listed: Vec<i64> = docs.iter().filter_map(work_of).collect();
    let more: Vec<i64> = named(pool, term)
        .await?
        .into_iter()
        .filter(|w| !listed.contains(w))
        .collect();
    docs.extend(super::index::docs(pool, &more).await?);
    let works: Vec<i64> = docs.iter().filter_map(work_of).collect();
    let mut by_work: HashMap<i64, Vec<(String, Option<f64>)>> = HashMap::new();
    for (work, name, place) in of_works(pool, &works).await? {
        by_work.entry(work).or_default().push((name, place));
    }
    for doc in docs.iter_mut() {
        if let Some(series) = work_of(doc).and_then(|w| by_work.get(&w)) {
            write_series(doc, series);
        }
    }
    Ok(())
}

/// Ask about the next books in the index never asked about, best read
/// first. How long until the next batch.
pub async fn fill(state: &AppState) -> AppResult<Duration> {
    let since = (Utc::now() - chrono::Duration::days(LOOK_AGAIN_DAYS)).stamp();
    let rows: Vec<(i64,)> = sqlx::query_as(
        "SELECT i.work FROM book_index i
         LEFT JOIN book_series_seen s ON s.work = i.work
         WHERE s.work IS NULL OR s.looked_at < ?
         ORDER BY i.readers DESC LIMIT ?",
    )
    .bind(&since)
    .bind(BATCH as i64)
    .fetch_all(&state.pool)
    .await?;
    if rows.is_empty() {
        return Ok(ALL_ASKED);
    }
    let works: Vec<i64> = rows.into_iter().map(|(w,)| w).collect();
    let kept = look_up(state, &works).await?;
    tracing::debug!(asked = works.len(), kept, "book series looked up");
    Ok(EVERY)
}

/// `fill`, waiting longer after a failure.
pub async fn fill_or_wait(state: &AppState) -> Duration {
    match fill(state).await {
        Ok(wait) => wait,
        Err(e) => {
            tracing::warn!(error = %e, "book series not looked up");
            AFTER_FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_librarys_own_series_is_not_written_over() {
        let mut doc = json!({ "key": "/works/OL1W", "series_name": ["The Hunger Games"], "series_position": ["2"] });
        write_series(&mut doc, &[("Hunger Games".into(), Some(9.0))]);
        assert_eq!(doc["series_name"], json!(["The Hunger Games"]));
        let mut doc = json!({ "key": "/works/OL5738150W" });
        write_series(
            &mut doc,
            &[("Mistborn".into(), Some(2.0)), ("Cosmere".into(), None)],
        );
        assert_eq!(doc["series_name"], json!(["Mistborn", "Cosmere"]));
        assert_eq!(doc["series_position"], json!(["2", ""]));
    }

    #[test]
    fn a_series_is_looked_up_by_its_telling_words() {
        assert_eq!(wanted("the wheel of time"), ["wheel", "time"]);
        assert_eq!(
            names_of("The Stormlight Archive"),
            " the stormlight archive "
        );
    }
}
