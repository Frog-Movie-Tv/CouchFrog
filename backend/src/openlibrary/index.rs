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

/// The words a book is found by: its name, its English edition's name, its
/// authors' and its series', folded, each once, with a space at each end
/// and between.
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
    // "the hunger games" finds *Catching Fire*.
    for series in doc["series_name"].as_array().into_iter().flatten() {
        if let Some(s) = series.as_str() {
            add(s);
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

/// The kept documents of these works, those the index holds.
pub async fn docs(pool: &SqlitePool, works: &[i64]) -> AppResult<Vec<Value>> {
    if works.is_empty() {
        return Ok(Vec::new());
    }
    // Only `?` marks are put together here; every work is bound.
    let marks = vec!["?"; works.len()].join(", ");
    let sql = format!("SELECT doc FROM book_index WHERE work IN ({marks}) ORDER BY readers DESC");
    let mut query = sqlx::query_as::<_, (Vec<u8>,)>(sqlx::AssertSqlSafe(sql));
    for work in works {
        query = query.bind(work);
    }
    Ok(query
        .fetch_all(pool)
        .await?
        .into_iter()
        .filter_map(|(doc,)| crate::tmdb::unpack(&doc))
        .collect())
}

/// Of these works, the ones the index does not hold.
pub async fn missing(pool: &SqlitePool, works: &[i64]) -> AppResult<Vec<i64>> {
    let mut out = Vec::new();
    for work in works {
        let held: Option<(i64,)> = sqlx::query_as("SELECT work FROM book_index WHERE work = ?")
            .bind(work)
            .fetch_optional(pool)
            .await?;
        if held.is_none() && !out.contains(work) {
            out.push(*work);
        }
    }
    Ok(out)
}

/// How long the words the index knows are kept in memory before they are
/// read again.
const WORDS_FOR: Duration = Duration::from_secs(6 * 60 * 60);

/// Every word a kept book is found by, with the most logs of a book that
/// holds it, by length: what a misspelt word is put right with.
pub struct Lexicon {
    by_length: Vec<Vec<(String, i64)>>,
    known: std::collections::HashSet<String>,
}

impl Lexicon {
    /// From names as the index keeps them (`names_of`) and their readers.
    pub fn from_names<'a>(rows: impl IntoIterator<Item = (&'a str, i64)>) -> Self {
        let mut most: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
        for (names, readers) in rows {
            for word in names.split_whitespace() {
                let best = most.entry(word.to_string()).or_insert(readers);
                *best = (*best).max(readers);
            }
        }
        let mut by_length: Vec<Vec<(String, i64)>> = Vec::new();
        for (word, readers) in &most {
            let length = word.chars().count();
            if by_length.len() <= length {
                by_length.resize(length + 1, Vec::new());
            }
            by_length[length].push((word.clone(), *readers));
        }
        Lexicon {
            by_length,
            known: most.into_keys().collect(),
        }
    }

    /// Whether a word is known, or starts one when it may still be typed.
    fn knows(&self, word: &str, may_go_on: bool) -> bool {
        self.known.contains(word) || (may_go_on && self.known.iter().any(|k| k.starts_with(word)))
    }

    /// The known word nearest to a misspelt one, most read first among
    /// equals, or `None` when none is near enough.
    fn nearest(&self, word: &str) -> Option<&str> {
        let typed: Vec<char> = word.chars().collect();
        let most = match typed.len() {
            0..=3 => return None,
            4..=6 => 1.0,
            _ => 2.0,
        };
        let mut best: Option<(f32, i64, &str)> = None;
        let lengths = typed.len().saturating_sub(2)..=typed.len() + 2;
        for length in lengths {
            for (known, readers) in self.by_length.get(length).into_iter().flatten() {
                let Some(apart) = apart(&typed, known, most) else {
                    continue;
                };
                let better = match best {
                    None => true,
                    Some((d, r, _)) => apart < d || (apart == d && *readers > r),
                };
                if better {
                    best = Some((apart, *readers, known.as_str()));
                }
            }
        }
        best.map(|(_, _, known)| known)
    }
}

/// How far apart a typed word and a known one are: letters added, dropped,
/// changed or swapped with their neighbour, each 1, but a letter typed once
/// where it is doubled, or twice where it is single, only half ("hobit" is
/// nearer *Hobbit* than *Habit*). `None` past `most`.
fn apart(typed: &[char], known: &str, most: f32) -> Option<f32> {
    let known: Vec<char> = known.chars().collect();
    let (n, m) = (typed.len(), known.len());
    let mut d = vec![vec![0.0f32; m + 1]; n + 1];
    let doubled = |w: &[char], at: usize| at >= 2 && w[at - 1] == w[at - 2];
    for i in 1..=n {
        d[i][0] = d[i - 1][0] + if doubled(typed, i) { 0.5 } else { 1.0 };
    }
    for j in 1..=m {
        d[0][j] = d[0][j - 1] + if doubled(&known, j) { 0.5 } else { 1.0 };
    }
    for i in 1..=n {
        let mut row_best = f32::MAX;
        for j in 1..=m {
            let change = if typed[i - 1] == known[j - 1] {
                0.0
            } else {
                1.0
            };
            let mut here = (d[i - 1][j - 1] + change)
                .min(d[i - 1][j] + if doubled(typed, i) { 0.5 } else { 1.0 })
                .min(d[i][j - 1] + if doubled(&known, j) { 0.5 } else { 1.0 });
            if i > 1 && j > 1 && typed[i - 1] == known[j - 2] && typed[i - 2] == known[j - 1] {
                here = here.min(d[i - 2][j - 2] + 1.0);
            }
            d[i][j] = here;
            row_best = row_best.min(here);
        }
        if row_best > most {
            return None;
        }
    }
    (d[n][m] <= most).then_some(d[n][m])
}

/// Whether a typed word could be a misspelling of a known one, by the
/// index's own measure: one slip for four to six letters, two from seven.
/// Three letters or fewer must be as typed.
pub fn near(typed: &str, known: &str) -> bool {
    slips(typed, known).is_some()
}

/// The same, saying how far: 0 for the word itself.
pub fn slips(typed: &str, known: &str) -> Option<f32> {
    if typed == known {
        return Some(0.0);
    }
    let chars: Vec<char> = typed.chars().collect();
    let most = match chars.len() {
        0..=3 => return None,
        4..=6 => 1.0,
        _ => 2.0,
    };
    apart(&chars, known, most)
}

/// The words typed with each one the index does not know put right, or
/// `None` when every word is known or none could be put right. The last
/// word counts as known when a known word starts with it. A word of three
/// letters or fewer, or with a digit, is left as typed.
pub fn respell(typed: &[String], lexicon: &Lexicon) -> Option<Vec<String>> {
    let mut changed = false;
    let mut out = Vec::with_capacity(typed.len());
    for (at, word) in typed.iter().enumerate() {
        let last = at + 1 == typed.len();
        if word.chars().any(|c| c.is_ascii_digit()) || lexicon.knows(word, last) {
            out.push(word.clone());
            continue;
        }
        match lexicon.nearest(word) {
            Some(known) => {
                out.push(known.to_string());
                changed = true;
            }
            None => out.push(word.clone()),
        }
    }
    changed.then_some(out)
}

/// The words the index knows, as last read (`AppState.book_words`). Kept
/// on the state rather than in a static, because the tests run many
/// databases in one process.
#[derive(Default)]
pub struct Words(std::sync::RwLock<Option<(std::time::Instant, std::sync::Arc<Lexicon>)>>);

/// The words the index knows, read again every `WORDS_FOR`.
async fn lexicon(pool: &SqlitePool, words: &Words) -> AppResult<std::sync::Arc<Lexicon>> {
    if let Ok(kept) = words.0.read() {
        if let Some((at, lexicon)) = kept.as_ref() {
            if at.elapsed() < WORDS_FOR {
                return Ok(lexicon.clone());
            }
        }
    }
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT names, readers FROM book_index
         UNION ALL
         SELECT s.names, COALESCE(i.readers, 0) FROM book_series s
         LEFT JOIN book_index i ON i.work = s.work",
    )
    .fetch_all(pool)
    .await?;
    let lexicon = std::sync::Arc::new(Lexicon::from_names(
        rows.iter()
            .map(|(names, readers)| (names.as_str(), *readers)),
    ));
    // An empty index is a new instance whose first books are on their way:
    // kept for six hours, it would put no name right until then.
    if rows.is_empty() {
        return Ok(lexicon);
    }
    if let Ok(mut kept) = words.0.write() {
        *kept = Some((std::time::Instant::now(), lexicon.clone()));
    }
    Ok(lexicon)
}

/// A name with its misspelt words put right by the words the index knows
/// ("mistbron" is "mistborn", "the hunger gmaes" "the hunger games"), or
/// `None` when there is nothing to put right.
pub async fn spelled(pool: &SqlitePool, words: &Words, term: &str) -> AppResult<Option<String>> {
    let typed = text::words(term);
    if typed.is_empty() {
        return Ok(None);
    }
    let lexicon = lexicon(pool, words).await?;
    Ok(respell(&typed, &lexicon).map(|words| words.join(" ")))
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
    fn a_misspelt_word_is_put_right_by_the_books_people_read() {
        let lexicon = Lexicon::from_names([
            (" mistborn the final empire brandon sanderson ", 1630),
            (" the hobbit j r r tolkien ", 5549),
            (" atomic habits james clear ", 68058),
            (" harry potter and the philosopher s stone rowling ", 25454),
            (" the hunger games suzanne collins ", 8719),
            (" interstellar kip thorne ", 400),
            (" potters field ", 3),
        ]);
        let put_right = |term: &str| respell(&text::words(term), &lexicon).map(|w| w.join(" "));
        assert_eq!(put_right("mistbron").as_deref(), Some("mistborn"));
        assert_eq!(
            put_right("the hunger gmaes").as_deref(),
            Some("the hunger games")
        );
        assert_eq!(put_right("intersteller").as_deref(), Some("interstellar"));
        assert_eq!(put_right("harry poter").as_deref(), Some("harry potter"));
        // A letter typed once where it is doubled is nearer than another
        // letter, however much more Atomic Habits is read.
        assert_eq!(put_right("the hobit").as_deref(), Some("the hobbit"));
        // Known words, a word still being typed, short words: nothing.
        assert_eq!(put_right("the hobbit"), None);
        assert_eq!(put_right("harry pot"), None);
        assert_eq!(put_right("teh"), None);
        // Too far from anything known.
        assert_eq!(put_right("septology"), None);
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
