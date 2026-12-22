//! Metron's series, read ahead, so a comic search answers from here.
//!
//! A search used to ask Metron up to six times, one call after the other:
//! two pages of series, their first issues, and covers one by one. Metron
//! lists some 18,500 series, a hundred to a page, so the whole list and
//! every first issue's cover are read once (about 370 calls, in turns that
//! leave room for people) and after that only what changed, once a day.
//!
//! It also says what no search could: which series carry one another on.
//! *Black Hole* moved from Kitchen Sink to Fantagraphics after #4, and
//! Metron files #5 to #12 as a second series. One whose first issue comes
//! right after the last of an older series of the same name is that comic
//! going on (`carried_on`), and Frog shows the two as one.

use std::collections::HashMap;
use std::time::Duration;

use chrono::Utc;
use serde_json::{json, Value};
use sqlx::SqlitePool;

use super::{call, enabled, shape};
use crate::clock::Stamp;
use crate::error::AppResult;
use crate::state::AppState;
use crate::text;

/// Between two calls while the lists are read, and once they are.
const TICK: Duration = Duration::from_secs(7);
const REST: Duration = Duration::from_secs(60 * 60);
const AFTER_FAILURE: Duration = Duration::from_secs(60 * 5);

/// How old a reading may be before what changed since is asked for.
const FRESH_HOURS: i64 = 24;

/// Series a search reads from the index.
const FOUND_MOST: i64 = 300;

/// The two lists read: every series, and every issue numbered 1.
const SERIES: &str = "series";
const FIRSTS: &str = "firsts";

/// Letters under which a name typed as one word is not looked for inside
/// others: "tree" is in every "Street".
const SQUASHED_FROM: usize = 6;

/// Words a name is not looked up by.
const SMALL_WORDS: [&str; 6] = ["a", "an", "and", "of", "the", "to"];

/// Whether the lists have been read through once, so what is not here is
/// not on Metron.
pub async fn ready(pool: &SqlitePool) -> AppResult<bool> {
    let (read,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM comic_series_list WHERE since IS NOT NULL")
            .fetch_one(pool)
            .await?;
    Ok(read >= 2)
}

/// (Metron's row, first issue's cover address)
type FoundRow = (String, Option<String>);

/// The series a name answers, in the shape `metron::search` keeps, or
/// `None` while the lists are still being read. A name that finds nothing
/// is looked for once more with each word near enough to be a slip.
pub async fn search(pool: &SqlitePool, term: &str) -> AppResult<Option<Value>> {
    if !ready(pool).await? {
        return Ok(None);
    }
    let typed = text::words(term);
    let mut wanted: Vec<&String> = typed
        .iter()
        .filter(|w| !SMALL_WORDS.contains(&w.as_str()))
        .collect();
    if wanted.is_empty() {
        wanted = typed.iter().collect();
    }
    if wanted.is_empty() {
        return Ok(Some(json!({ "series": [], "firsts": [] })));
    }
    let mut rows = named(pool, &wanted, &typed.concat()).await?;
    if rows.is_empty() {
        rows = nearly_named(pool, &wanted).await?;
    }
    let mut series = Vec::new();
    let mut firsts = Vec::new();
    for (body, cover) in rows {
        let Ok(row) = serde_json::from_str::<Value>(&body) else {
            continue;
        };
        if let Some(cover) = cover {
            firsts.push(json!({ "series": { "id": row["id"] }, "image": cover }));
        }
        series.push(row);
    }
    Ok(Some(json!({ "series": series, "firsts": firsts })))
}

async fn named(pool: &SqlitePool, wanted: &[&String], squashed: &str) -> AppResult<Vec<FoundRow>> {
    let each = vec!["words LIKE ?"; wanted.len()].join(" AND ");
    let run_together = if squashed.chars().count() >= SQUASHED_FROM {
        " OR squashed LIKE ?"
    } else {
        ""
    };
    // Words are folded letters and digits, so none carries a LIKE mark.
    let sql = format!(
        "SELECT body, cover FROM comic_series
          WHERE part_of IS NULL AND (({each}){run_together})
          ORDER BY issues DESC LIMIT {FOUND_MOST}"
    );
    let mut query = sqlx::query_as(sqlx::AssertSqlSafe(sql));
    for word in wanted {
        query = query.bind(format!("% {word}%"));
    }
    if !run_together.is_empty() {
        query = query.bind(format!("%{squashed}%"));
    }
    Ok(query.fetch_all(pool).await?)
}

/// The series whose name holds a word near each one typed ("wacthmen").
async fn nearly_named(pool: &SqlitePool, wanted: &[&String]) -> AppResult<Vec<FoundRow>> {
    let all: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, words FROM comic_series WHERE part_of IS NULL ORDER BY issues DESC",
    )
    .fetch_all(pool)
    .await?;
    let near: Vec<i64> = all
        .iter()
        .filter(|(_, words)| {
            wanted.iter().all(|w| {
                words
                    .split_whitespace()
                    .any(|known| crate::openlibrary::index::near(w, known))
            })
        })
        .map(|(id, _)| *id)
        .take(40)
        .collect();
    let mut out = Vec::new();
    for id in near {
        let row: Option<FoundRow> =
            sqlx::query_as("SELECT body, cover FROM comic_series WHERE id = ?")
                .bind(id)
                .fetch_optional(pool)
                .await?;
        out.extend(row);
    }
    Ok(out)
}

/// The series of exactly this name, article aside, that a search lists:
/// the one with the most issues, as a search answer of one.
pub async fn exactly(pool: &SqlitePool, name: &str) -> AppResult<Option<Value>> {
    let bare = |words: &[String]| match words.split_first() {
        Some((first, rest)) if first == "the" && !rest.is_empty() => rest.join(" "),
        _ => words.join(" "),
    };
    let wanted = bare(&text::words(name));
    if wanted.is_empty() {
        return Ok(None);
    }
    let rows: Vec<FoundRow> = sqlx::query_as(
        "SELECT body, cover FROM comic_series
          WHERE part_of IS NULL AND words IN (?1, ?2) ORDER BY issues DESC",
    )
    .bind(format!(" {wanted} "))
    .bind(format!(" the {wanted} "))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().find_map(|(body, cover)| {
        let row = serde_json::from_str::<Value>(&body).ok()?;
        shape::listable(&row).then(|| {
            json!({ "series": [row], "firsts": [{ "series": { "id": row["id"] }, "image": cover }] })
        })
    }))
}

/// The series one comic is made of, first to last: itself, or the older
/// series it carries on and everything that carries that on.
pub async fn run(pool: &SqlitePool, id: i64) -> AppResult<Vec<i64>> {
    let root: Option<(Option<i64>,)> =
        sqlx::query_as("SELECT part_of FROM comic_series WHERE id = ?")
            .bind(id)
            .fetch_optional(pool)
            .await?;
    let root = root.and_then(|(r,)| r).unwrap_or(id);
    let parts: Vec<(i64,)> = sqlx::query_as(
        "SELECT id FROM comic_series WHERE part_of = ?
          ORDER BY CAST(first_number AS INTEGER), year",
    )
    .bind(root)
    .fetch_all(pool)
    .await?;
    Ok(std::iter::once(root)
        .chain(parts.into_iter().map(|(p,)| p))
        .collect())
}

/// A series as `carried_on` reads it.
#[derive(Debug, Clone)]
struct Numbered {
    id: i64,
    words: String,
    year: i64,
    first: i64,
    issues: i64,
}

/// Which series carry on another, as (series, the first of its run): of the
/// same name, begun no earlier, and numbered from the very next issue. Two
/// it could follow say nothing.
fn carried_on(all: &[Numbered]) -> Vec<(i64, i64)> {
    let mut by_name: HashMap<&str, Vec<&Numbered>> = HashMap::new();
    for series in all {
        by_name.entry(&series.words).or_default().push(series);
    }
    let mut follows: HashMap<i64, i64> = HashMap::new();
    for series in all.iter().filter(|s| s.first > 1) {
        let before: Vec<&&Numbered> = by_name[series.words.as_str()]
            .iter()
            .filter(|b| {
                b.id != series.id
                    && b.year <= series.year
                    && b.first < series.first
                    && b.first + b.issues == series.first
            })
            .collect();
        if let [one] = before[..] {
            follows.insert(series.id, one.id);
        }
    }
    let mut out: Vec<(i64, i64)> = follows
        .keys()
        .map(|id| {
            let mut root = *id;
            // Each step goes to a lower number, so this ends.
            while let Some(before) = follows.get(&root) {
                root = *before;
            }
            (*id, root)
        })
        .collect();
    out.sort_unstable();
    out
}

/// Works out again which series carry on another, and joins the titles
/// Frog kept apart before it knew.
async fn join(state: &AppState) -> AppResult<()> {
    let pool = &state.pool;
    // (id, words, year, first number, issues, Metron's row)
    let rows: Vec<(i64, String, i64, String, i64, String)> = sqlx::query_as(
        "SELECT id, words, year, first_number, issues, body FROM comic_series
          WHERE first_number IS NOT NULL AND year IS NOT NULL
            AND words IN (SELECT words FROM comic_series GROUP BY words HAVING COUNT(*) > 1)",
    )
    .fetch_all(pool)
    .await?;
    let all: Vec<Numbered> = rows
        .into_iter()
        .filter(|r| {
            serde_json::from_str::<Value>(&r.5).is_ok_and(|series| shape::listable(&series))
        })
        .filter_map(|(id, words, year, first, issues, _)| {
            Some(Numbered {
                id,
                words,
                year,
                first: first.trim().parse().ok()?,
                issues,
            })
        })
        .collect();
    let joined = carried_on(&all);
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE comic_series SET part_of = NULL WHERE part_of IS NOT NULL")
        .execute(&mut *tx)
        .await?;
    for (id, root) in &joined {
        sqlx::query("UPDATE comic_series SET part_of = ? WHERE id = ?")
            .bind(root)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    for (id, root) in joined {
        let find = |id: i64| crate::catalog::ExternalId::Metron(id);
        let (Some(from), Some(to)) = (
            crate::catalog::find(pool, &find(id)).await?,
            crate::catalog::find(pool, &find(root)).await?,
        ) else {
            continue;
        };
        if from != to {
            crate::store::merge_copy(pool, from, to, "One comic under two publishers").await?;
            tracing::info!(from, to, "a comic's two series joined");
        }
    }
    Ok(())
}

async fn keep_series(pool: &SqlitePool, rows: &[Value]) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    for row in rows {
        let (Some(id), Some(name)) = (row["id"].as_i64(), row["series"].as_str()) else {
            continue;
        };
        let words = text::words(shape::bare_name(name));
        sqlx::query(
            "INSERT INTO comic_series (id, words, squashed, year, issues, body)
             VALUES (?, ?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET
                words = excluded.words, squashed = excluded.squashed, year = excluded.year,
                issues = excluded.issues, body = excluded.body",
        )
        .bind(id)
        .bind(format!(" {} ", words.join(" ")))
        .bind(words.concat())
        .bind(row["year_began"].as_i64())
        .bind(row["issue_count"].as_i64().unwrap_or(0))
        .bind(row.to_string())
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn keep_firsts(pool: &SqlitePool, rows: &[Value]) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    for row in rows {
        let Some(series) = row["series"]["id"].as_i64() else {
            continue;
        };
        sqlx::query("UPDATE comic_series SET cover = ?, first_number = ? WHERE id = ?")
            .bind(row["image"].as_str())
            .bind(row["number"].as_str())
            .bind(series)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Reads the next page of a list. Whether anything was left to read.
async fn read_page(state: &AppState, list: &'static str) -> AppResult<bool> {
    let pool = &state.pool;
    let now = Utc::now();
    // (next page, when this reading began, what it asks for since, done)
    type ListRow = (i64, Option<String>, Option<String>, Option<String>);
    let row: Option<ListRow> = sqlx::query_as(
        "SELECT next_page, started_at, since, done_at FROM comic_series_list WHERE list = ?",
    )
    .bind(list)
    .fetch_optional(pool)
    .await?;
    let (mut page, mut started, since, done) = row.unwrap_or((1, None, None, None));
    if let Some(done) = done {
        if done > (now - chrono::Duration::hours(FRESH_HOURS)).stamp() {
            return Ok(false);
        }
        (page, started) = (1, None);
    }
    let started = started.unwrap_or_else(|| now.stamp());
    let mut query = vec![("page", page.to_string())];
    if let Some(since) = &since {
        query.push(("modified_gt", since.clone()));
    }
    let path = if list == SERIES {
        "series/"
    } else {
        query.push(("number", "1".into()));
        "issue/"
    };
    let data = match call(state, path, &query, false).await {
        // A page kept from before that the list no longer has: its end.
        Err(crate::error::AppError::NotFound(_)) if page > 1 => {
            serde_json::json!({ "results": [], "next": null })
        }
        other => other?,
    };
    // An answer that is no page (an error's body with a 200) must not read
    // as the list's last: the index would count as whole for good.
    let Some(rows) = data["results"].as_array().cloned() else {
        return Err(super::fail("Metron's list came without results"));
    };
    if list == SERIES {
        keep_series(pool, &rows).await?;
    } else {
        keep_firsts(pool, &rows).await?;
    }
    let last = data["next"].is_null();
    sqlx::query(
        "INSERT INTO comic_series_list (list, next_page, started_at, since, done_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (list) DO UPDATE SET next_page = ?2, started_at = ?3, since = ?4, done_at = ?5",
    )
    .bind(list)
    .bind(page + 1)
    .bind(&started)
    .bind(if last { Some(&started) } else { since.as_ref() })
    .bind(last.then(|| now.stamp()))
    .execute(pool)
    .await?;
    if last {
        tracing::info!(list, pages = page, "Metron's list read");
        join(state).await?;
    }
    Ok(true)
}

/// Asks for the first issue of a series that has no #1 (*Black Hole* from
/// #5): its cover, and the number it begins at. Those that share a name come
/// first, since only they can carry another on, then the longest. Whether one
/// was left to ask.
async fn read_first(state: &AppState) -> AppResult<bool> {
    let pool = &state.pool;
    let due: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, body FROM comic_series
          WHERE cover IS NULL AND looked_at IS NULL AND issues > 0
          ORDER BY words IN (SELECT words FROM comic_series
                              GROUP BY words HAVING COUNT(*) > 1) DESC,
                   issues DESC LIMIT 200",
    )
    .fetch_all(pool)
    .await?;
    for (id, body) in due {
        let listed = serde_json::from_str::<Value>(&body).is_ok_and(|s| shape::listable(&s));
        if listed {
            // A series Metron no longer has is looked at all the same, or it
            // stayed first in line and nothing behind it was ever asked.
            let asked = call(state, "issue/", &[("series_id", id.to_string())], false).await;
            let data = match asked {
                Err(crate::error::AppError::NotFound(_)) => Value::Null,
                other => other?,
            };
            let rows = data["results"].as_array().cloned().unwrap_or_default();
            if let Some(first) = shape::opening(&rows) {
                keep_firsts(pool, std::slice::from_ref(first)).await?;
                let number = first["number"].as_str().and_then(|n| n.trim().parse().ok());
                if number.is_some_and(|n: i64| n > 1) {
                    join(state).await?;
                }
            }
        }
        sqlx::query("UPDATE comic_series SET looked_at = ? WHERE id = ?")
            .bind(Utc::now().stamp())
            .bind(id)
            .execute(pool)
            .await?;
        if listed {
            return Ok(true);
        }
    }
    Ok(false)
}

/// One step of reading ahead, and how long until the next.
pub async fn fill_or_wait(state: &AppState) -> Duration {
    if !enabled(state) {
        return REST;
    }
    let step = async {
        if read_page(state, SERIES).await? || read_page(state, FIRSTS).await? {
            return Ok(true);
        }
        if read_first(state).await? {
            return Ok(true);
        }
        join(state).await?;
        Ok::<bool, crate::error::AppError>(false)
    };
    match step.await {
        Ok(true) => TICK,
        Ok(false) => REST,
        Err(e) => {
            tracing::info!(error = %e, "comics not read ahead");
            AFTER_FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series(id: i64, name: &str, year: i64, first: i64, issues: i64) -> Numbered {
        Numbered {
            id,
            words: name.into(),
            year,
            first,
            issues,
        }
    }

    #[test]
    fn a_series_numbered_from_the_next_issue_carries_the_older_one_on() {
        let all = [
            series(17575, " black hole ", 1995, 1, 4),
            series(17576, " black hole ", 1998, 5, 8),
            // The 2012 Prophet starts at #21, and neither before it ends
            // at #20: a new series that kept counting, with a gap.
            series(15653, " prophet ", 1993, 1, 11),
            series(15654, " prophet ", 1995, 1, 8),
            series(7736, " prophet ", 2012, 21, 25),
            // Three publishers, one comic.
            series(1, " bone ", 1991, 1, 20),
            series(2, " bone ", 1995, 21, 7),
            series(3, " bone ", 1997, 28, 28),
            // Two it could follow.
            series(4, " twins ", 1990, 1, 4),
            series(5, " twins ", 1991, 1, 4),
            series(6, " twins ", 1995, 5, 4),
        ];
        assert_eq!(carried_on(&all), [(2, 1), (3, 1), (17576, 17575)]);
    }
}
