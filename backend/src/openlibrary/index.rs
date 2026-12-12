//! Books Frog has seen, kept so a search answers from here first.
//!
//! Open Library takes one to six seconds to answer a name, and allows one
//! call a second. Films and shows draw in a fifth of a second, so books
//! arrived long after everything else. Every book an answer holds is kept in
//! `book_index`, and the best read books are read into it ahead of anyone
//! asking (`fill`), a page a minute. A search by name reads the index, which
//! takes milliseconds, and Open Library is still asked behind it: what it
//! adds is placed when it arrives, and is in the index from then on.
//!
//! The index holds only what a search would list: works in English, with a
//! cover, that the literature rules keep. It is shared, like the provider
//! caches, and holds Open Library's own documents, which are CC0.

use std::time::Duration;

use chrono::{Datelike, Utc};
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::clock::Stamp;
use crate::error::AppResult;
use crate::state::AppState;
use crate::text;

/// Books a search by name reads from the index, best read first.
const NAMED_LIMIT: i64 = 60;

/// Subjects kept of each book. A classic carries hundreds, and the rules
/// and the genres read the first of them.
const SUBJECTS_KEPT: usize = 30;

/// Rows the index may hold. Past it the least read go.
const ROOM: i64 = 60_000;

/// Words a name is not looked up by.
const SMALL_WORDS: [&str; 6] = ["a", "an", "and", "of", "the", "to"];

/// The words a book is found by: its name, its English edition's name and
/// its authors', folded, each once, with a space at each end and between.
fn names_of(doc: &Value) -> String {
    let mut said: Vec<String> = Vec::new();
    let mut add = |s: &str| {
        for w in text::words(s) {
            if !said.contains(&w) {
                said.push(w);
            }
        }
    };
    if let Some(own) = doc["title"].as_str() {
        add(own);
    }
    if let Some(name) = super::english_name(doc) {
        add(&name);
    }
    for edition in doc["editions"]["docs"].as_array().into_iter().flatten() {
        if let Some(t) = edition["title"].as_str() {
            add(t);
        }
    }
    for author in doc["author_name"].as_array().into_iter().flatten() {
        if let Some(a) = author.as_str() {
            add(a);
        }
    }
    format!(" {} ", said.join(" "))
}

/// A document as it is kept: its subjects cut to the first few, and only the
/// English edition, with two of its ISBNs.
fn slim(doc: &Value) -> Value {
    let mut kept = doc.clone();
    if let Some(subjects) = kept["subject"].as_array_mut() {
        subjects.truncate(SUBJECTS_KEPT);
    }
    if let Some(edition) = super::english_edition(doc) {
        let mut edition = edition.clone();
        if let Some(isbns) = edition["isbn"].as_array_mut() {
            isbns.truncate(2);
        }
        kept["editions"] = json!({ "docs": [edition] });
    }
    kept
}

/// Whether a document is one a search would list: English, with a cover,
/// and kept by the literature rules.
fn worth_keeping(doc: &Value) -> bool {
    super::is_english(doc)
        && super::cover_of(doc).is_some()
        && crate::literature::judge(&super::as_book(doc)).is_none()
}

/// Keep the books of an answer. How many were kept.
pub async fn keep(pool: &SqlitePool, docs: &[Value]) -> AppResult<usize> {
    let now = Utc::now().stamp();
    let mut tx = pool.begin().await?;
    let mut kept = 0;
    for doc in docs {
        let Some(work) = doc["key"].as_str().and_then(|k| super::key_number(k, 'W')) else {
            continue;
        };
        if !worth_keeping(doc) {
            continue;
        }
        sqlx::query(
            "INSERT INTO book_index (work, names, readers, doc, seen_at) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (work) DO UPDATE SET
                names = excluded.names, readers = excluded.readers,
                doc = excluded.doc, seen_at = excluded.seen_at",
        )
        .bind(work)
        .bind(names_of(doc))
        .bind(doc["readinglog_count"].as_i64().unwrap_or(0))
        .bind(crate::tmdb::pack(&slim(doc)))
        .bind(&now)
        .execute(&mut *tx)
        .await?;
        kept += 1;
    }
    tx.commit().await?;
    Ok(kept)
}

/// The words a name is looked up by: every word typed, small words aside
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

/// The kept books whose name or author holds every word typed, the last one
/// perhaps still being typed, best read first, as Open Library's documents.
pub async fn named(pool: &SqlitePool, term: &str) -> AppResult<Vec<Value>> {
    let words = wanted(term);
    let Some((last, whole)) = words.split_last() else {
        return Ok(Vec::new());
    };
    // Only `?` marks are put together here; every word is bound. Words are
    // letters and digits (`text::words`), so none can be a LIKE wildcard.
    let every = vec!["names LIKE ?"; words.len()].join(" AND ");
    let sql = format!(
        "SELECT doc FROM book_index WHERE work IN (
             SELECT work FROM book_index WHERE {every} ORDER BY readers DESC LIMIT ?
         ) ORDER BY readers DESC"
    );
    let mut query = sqlx::query_as::<_, (Vec<u8>,)>(sqlx::AssertSqlSafe(sql));
    for word in whole {
        query = query.bind(format!("% {word} %"));
    }
    query = query.bind(format!("% {last}%")).bind(NAMED_LIMIT);
    let rows = query.fetch_all(pool).await?;
    Ok(rows
        .into_iter()
        .filter_map(|(doc,)| crate::tmdb::unpack(&doc))
        .collect())
}

/// How many books the index holds.
pub async fn size(pool: &SqlitePool) -> AppResult<i64> {
    let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM book_index")
        .fetch_one(pool)
        .await?;
    Ok(count)
}

/// Past `ROOM`, the least read books go, longest unseen first.
async fn prune(pool: &SqlitePool) -> AppResult<()> {
    let over = size(pool).await? - ROOM;
    if over > 0 {
        sqlx::query(
            "DELETE FROM book_index WHERE work IN (
                 SELECT work FROM book_index ORDER BY readers ASC, seen_at ASC LIMIT ?
             )",
        )
        .bind(over)
        .execute(pool)
        .await?;
    }
    Ok(())
}

// --- reading ahead -----------------------------------------------------------------

/// A list of well-read books read into the index: its name, how many pages
/// of a hundred, and after how many days it is read again.
struct List {
    name: &'static str,
    pages: i64,
    again_days: i64,
}

/// The twenty thousand best read books in English (the last of them has
/// fifty logs), and the best read of the last two years, which
/// are what people look for and have had no time to gather logs.
const LISTS: [List; 2] = [
    List {
        name: "new",
        pages: 12,
        again_days: 7,
    },
    // Named apart from "read", the list of a hundred logs and up that
    // came before it: under a new name an instance that had finished that
    // one starts on this at once instead of in 45 days.
    List {
        name: "known",
        pages: 210,
        again_days: 45,
    },
];

/// Between two pages: a page takes Open Library six to ten seconds, and
/// nobody is waiting for it.
const PAGE_EVERY: Duration = Duration::from_secs(60);
/// After a page that failed.
const AFTER_FAILURE: Duration = Duration::from_secs(15 * 60);
/// When every list is read: how often to look whether one is due again.
const LOOK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

fn list_query(list: &List) -> String {
    match list.name {
        "new" => {
            let year = Utc::now().year();
            format!(
                "language:eng first_publish_year:[{} TO {}]",
                year - 1,
                year + 1
            )
        }
        // With a floor: asked for the best read of all 23 million English
        // works, with their editions, Open Library gives up after ten
        // seconds (503). Fifty logs leaves 20,484 (counted 2026-12-12) and
        // answers; twenty would be 61,969, more than the index holds.
        _ => "language:eng readinglog_count:[50 TO *]".to_string(),
    }
}

/// Read the next page of the first list that is due into the index. How long
/// to wait before the next.
pub async fn fill(state: &AppState) -> AppResult<Duration> {
    let now = Utc::now();
    for list in &LISTS {
        let row: Option<(i64, Option<String>)> =
            sqlx::query_as("SELECT page, finished_at FROM book_index_list WHERE list = ?")
                .bind(list.name)
                .fetch_optional(&state.pool)
                .await?;
        let (page, finished) = row.unwrap_or((0, None));
        let due = (now - chrono::Duration::days(list.again_days)).stamp();
        if page == 0 && finished.is_some_and(|at| at > due) {
            continue;
        }
        let next = page + 1;
        let (docs, in_all) = super::page_of_best_read(state, &list_query(list), next).await?;
        if docs.is_empty() && !past_the_end(next, in_all) {
            // Open Library answers a search it gave up on with no works and
            // no error. Taken as the end, that closed a list of thousands
            // at its first page for 45 days: the same page again, later.
            tracing::debug!(list = list.name, page = next, "books: an empty page");
            return Ok(AFTER_FAILURE);
        }
        let kept = keep(&state.pool, &docs).await?;
        let done = docs.is_empty() || next >= list.pages;
        sqlx::query(
            "INSERT INTO book_index_list (list, page, finished_at) VALUES (?, ?, ?)
             ON CONFLICT (list) DO UPDATE SET
                page = excluded.page,
                finished_at = COALESCE(excluded.finished_at, book_index_list.finished_at)",
        )
        .bind(list.name)
        .bind(if done { 0 } else { next })
        .bind(done.then(|| now.stamp()))
        .execute(&state.pool)
        .await?;
        if done {
            prune(&state.pool).await?;
        }
        tracing::debug!(list = list.name, page = next, kept, "books read ahead");
        return Ok(PAGE_EVERY);
    }
    Ok(LOOK_EVERY)
}

/// Whether page `page` of a hundred lies past the last of `in_all` works. An
/// answer that counts nothing says nothing about where the list ends.
fn past_the_end(page: i64, in_all: i64) -> bool {
    in_all > 0 && (page - 1) * 100 >= in_all
}

/// `fill`, for the worker: a failure waits and tries the same page again.
pub async fn fill_or_wait(state: &AppState) -> Duration {
    match fill(state).await {
        Ok(wait) => wait,
        Err(e) => {
            tracing::debug!(error = %e, "books not read ahead");
            AFTER_FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_book_is_found_by_its_names_and_its_authors() {
        let doc = json!({
            "key": "/works/OL1W",
            "title": "Księgi Jakubowe",
            "author_name": ["Olga Tokarczuk"],
            "editions": { "docs": [{ "title": "The Books of Jacob", "language": ["eng"] }] }
        });
        let names = names_of(&doc);
        for word in ["ksiegi", "jakubowe", "books", "jacob", "olga", "tokarczuk"] {
            assert!(names.contains(&format!(" {word} ")), "{word} in {names:?}");
        }
        // Each word once, however often it is said.
        assert_eq!(names.matches(" jacob ").count(), 1);
    }

    #[test]
    fn an_empty_page_ends_a_list_only_past_its_last_work() {
        // 250 works: pages one to three hold them, the fourth is past the end.
        assert!(!past_the_end(3, 250));
        assert!(past_the_end(4, 250));
        // An answer that counts nothing is Open Library giving up, not the end.
        assert!(!past_the_end(1, 0));
        assert!(!past_the_end(7, 0));
    }

    #[test]
    fn small_words_are_not_what_a_name_is_looked_up_by() {
        assert_eq!(wanted("The Books of Jacob"), ["books", "jacob"]);
        assert_eq!(wanted("the"), ["the"]);
        assert!(wanted("?!").is_empty());
    }

    #[test]
    fn a_kept_document_carries_one_edition_and_few_subjects() {
        let subjects: Vec<String> = (0..200).map(|i| format!("Subject {i}")).collect();
        let doc = json!({
            "key": "/works/OL1W",
            "title": "Dune",
            "subject": subjects,
            "editions": { "docs": [
                { "title": "Dune", "language": ["ger"] },
                { "title": "Dune", "language": ["eng"], "isbn": ["1", "2", "3", "4"] }
            ] }
        });
        let kept = slim(&doc);
        assert_eq!(kept["subject"].as_array().unwrap().len(), SUBJECTS_KEPT);
        let editions = kept["editions"]["docs"].as_array().unwrap();
        assert_eq!(editions.len(), 1);
        assert_eq!(editions[0]["language"], json!(["eng"]));
        assert_eq!(editions[0]["isbn"].as_array().unwrap().len(), 2);
    }
}
