//! A comic's volumes: its collected editions, over the issues it is read by.
//!
//! Metron is asked first (`metron::collected`): where it lists a comic's
//! trade paperbacks it gives each one's cover and the very issues in it. It
//! has them for some comics only (all twelve of *Saga*, none of *The Walking
//! Dead*, an empty series for *Invincible*), so the rest comes from
//! Hardcover, volume by volume (`overlay`).
//!
//! Hardcover says which issues a volume holds in two places: the entry of
//! the same book in the comic's "(Single Issues)" series ("25-30"), and the
//! book's description ("Collects Invincible #25-30"). What neither says is
//! filled in only where the volumes around it leave little room for another
//! answer (`fill`). A set where fewer than half are known is ticked by hand,
//! as a manga's is.
//!
//! A printing still coming out has holes at Hardcover: of Invincible's new
//! edition it holds 1 and 14 to 20. Open Library has 2 to 12, each with its
//! cover and its issues, so it is asked for what is missing (`complete`).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::holds::Range;
use super::{sets, whole_enough, without_maker, Book, Fit, Manga, Series, Set, EDITION_WORDS};
use super::{PRINTING_LEAST, SETS_MOST};
use crate::error::AppResult;
use crate::metron::collected::Collected;
use crate::state::AppState;
use crate::text;
use crate::wikipedia::records;

/// What follows a comic's name on the series of its own volumes.
const PLAIN: [&str; 8] = [
    "collected editions",
    "collected edition",
    "tpb",
    "tpbs",
    "trade paperbacks",
    "comic",
    "comics",
    "graphic novels",
];

/// Words of a comic's other printings that a manga's never have.
const PRINTINGS: [&str; 10] = [
    "collected",
    "collection",
    "compendium",
    "compendiums",
    "absolute",
    "oversized",
    "epic",
    "digest",
    "size",
    "new",
];

/// The most issues one book is believed to hold: a compendium has 54.
const ISSUES_MOST: i64 = 80;

/// Issues in a volume nothing tells of, at least and at most.
const FILLED: std::ops::RangeInclusive<i64> = 3..=12;

/// How a series fits a comic, and whether its name alone says so.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Is {
    /// Its issues one by one, where Hardcover files collected books too.
    Singles,
    /// A set of its books; `marked` when the name says collected or which
    /// year's series it is, not only the comic's name.
    Books { fit: Fit, marked: bool },
}

/// A name's words without its article: Metron files The Sandman as Sandman.
pub(super) fn bare(name: &str) -> Vec<String> {
    let mut words = text::words(name);
    if words.len() > 1 && words[0] == "the" {
        words.remove(0);
    }
    words
}

/// What a series is to a comic that `began` in a year, by its name:
/// "Hawkeye (2012-2016) (Collected Editions)", "The Boys TPBs", "Ms. Marvel
/// (G. Willow Wilson)". Translations ("(Italian Editions)", "(IT)") carry a
/// word that is in no list here. Pure.
fn fit(series: &str, comic: &Manga, began: Option<i64>) -> Option<Is> {
    let makers: Vec<String> = comic.authors.iter().flat_map(|a| text::words(a)).collect();
    let words = bare(&without_maker(series, comic));
    comic.names.iter().find_map(|name| {
        let rest = words.strip_prefix(bare(name).as_slice())?;
        let year = |w: &&String| w.len() == 4 && (w.starts_with("19") || w.starts_with("20"));
        let first_year: Option<i64> = rest.iter().find(year).and_then(|w| w.parse().ok());
        if let (Some(theirs), Some(ours)) = (first_year, began) {
            if (theirs - ours).abs() > 1 {
                return None;
            }
        }
        let rest: Vec<&str> = rest
            .iter()
            .filter(|w| !year(w) && !makers.contains(w) && *w != "by")
            .map(String::as_str)
            .collect();
        let said = rest.join(" ");
        if said == "single issues" {
            return Some(Is::Singles);
        }
        if said.is_empty() || PLAIN.contains(&said.as_str()) {
            return Some(Is::Books {
                fit: Fit::Plain,
                marked: !said.is_empty() || first_year.is_some(),
            });
        }
        let known = |w: &&str| {
            EDITION_WORDS.contains(w)
                || PRINTINGS.contains(w)
                || *w == "in"
                || w.chars().all(|c| c.is_ascii_digit())
        };
        rest.iter().all(known).then_some(Is::Books {
            fit: Fit::Edition,
            marked: true,
        })
    })
}

/// Whether a series is by one of a comic's makers; `None` when either is
/// unknown. By the last names: half of Marvel's writers are called Mark.
fn by_its_makers(series: &Series, comic: &Manga) -> Option<bool> {
    let last = |name: &str| {
        let words = text::words(name);
        let from = usize::from(words.len() > 1);
        words[from..]
            .iter()
            .filter(|w| w.chars().count() >= 3)
            .cloned()
            .collect::<Vec<_>>()
    };
    let theirs = last(series.author.as_deref()?);
    if comic.authors.is_empty() {
        return None;
    }
    Some(
        comic
            .authors
            .iter()
            .flat_map(|a| last(a))
            .any(|w| theirs.contains(&w)),
    )
}

/// A comic's sets among the series found, its own volumes first, and its
/// "(Single Issues)" series. Pure.
///
/// Dozens of series are called "Batman", and novels are called "Invincible":
/// a series counts when it is by the comic's makers, or when its name says
/// collected and nobody says who made it.
fn choose(found: &[Series], comic: &Manga, began: Option<i64>) -> (Vec<i64>, Option<i64>) {
    let mut singles: Option<&Series> = None;
    let mut fits: Vec<(Fit, bool, &Series)> = Vec::new();
    for series in found.iter().filter(|s| s.books > 0) {
        let Some(is) = fit(&series.name, comic, began) else {
            continue;
        };
        let theirs = by_its_makers(series, comic);
        match is {
            Is::Singles if theirs != Some(false) => {
                if singles.is_none_or(|s| s.readers < series.readers) {
                    singles = Some(series);
                }
            }
            Is::Books { fit, marked } if theirs.unwrap_or(marked) => {
                fits.push((fit, !marked, series));
            }
            _ => {}
        }
    }
    // Of its own volumes the series that says so: "The Sandman TPBs" holds
    // ten books and "The Sandman" 142 of every kind.
    fits.sort_by_key(|(fit, unmarked, s)| (*fit, *unmarked, std::cmp::Reverse(s.readers)));
    let mut names: Vec<Vec<String>> = Vec::new();
    let mut plain = false;
    let mut out = Vec::new();
    for (fit, _, series) in fits {
        let name = text::words(&series.name);
        if names.contains(&name) || (fit == Fit::Plain && plain) || out.len() == SETS_MOST {
            continue;
        }
        plain |= fit == Fit::Plain;
        names.push(name);
        out.push(series.id);
    }
    (out, singles.map(|s| s.id))
}

/// The issues a text says a book holds: "Collects Invincible #25-30",
/// "issues 15-18 ... issues 19-22". One that names another comic before its
/// numbers ("Candlestickmaker #1-6") says nothing of this one. With `bare`
/// the numbers stand alone, as Hardcover's `details` have them. Pure.
fn issues_in(said: &str, comic: &Manga, bare: bool) -> Option<Range> {
    const DASHES: [char; 6] = ['-', '–', '—', '‐', '−', '‑'];
    const BEFORE: [&str; 20] = [
        "issue",
        "issues",
        "numbers",
        "collects",
        "collecting",
        "collected",
        "contains",
        "containing",
        "reprints",
        "reprinting",
        "features",
        "featuring",
        "includes",
        "including",
        "comic",
        "comics",
        "series",
        "and",
        "the",
        "of",
    ];
    // Open Library writes the comic's name in bold: "**INVINCIBLE** #8-13".
    let chars: Vec<char> = said.chars().filter(|c| *c != '*').collect();
    let digits = |from: usize| {
        let to = (from..chars.len())
            .find(|i| !chars[*i].is_ascii_digit())
            .unwrap_or(chars.len());
        let n: Option<i64> = chars[from..to].iter().collect::<String>().parse().ok();
        n.map(|n| (n, to))
    };
    let past_spaces = |mut at: usize| {
        while chars.get(at).is_some_and(|c| c.is_whitespace()) {
            at += 1;
        }
        at
    };
    // The word that ends right before `at`, spaces aside.
    let word_before = |at: usize| -> String {
        let mut end = at;
        while end > 0 && chars[end - 1].is_whitespace() {
            end -= 1;
        }
        let mut start = end;
        while start > 0 && chars[start - 1].is_alphanumeric() {
            start -= 1;
        }
        text::fold(&chars[start..end].iter().collect::<String>())
    };
    let own = |word: &str| {
        comic
            .names
            .iter()
            .any(|n| text::words(n).last().is_some_and(|w| w == word))
    };
    let mut held: Option<Range> = None;
    let mut at = 0;
    while at < chars.len() {
        if !chars[at].is_ascii_digit() || (at > 0 && chars[at - 1] == '.') {
            at += 1;
            continue;
        }
        let Some((first, end)) = digits(at) else {
            break;
        };
        let start = at;
        at = end;
        let dash = past_spaces(end);
        if !chars.get(dash).is_some_and(|c| DASHES.contains(c)) {
            continue;
        }
        let mut next = past_spaces(dash + 1);
        if chars.get(next) == Some(&'#') {
            next += 1;
        }
        let Some((last, end)) = digits(next) else {
            continue;
        };
        at = end;
        let mut before = start;
        while before > 0 && chars[before - 1].is_whitespace() {
            before -= 1;
        }
        let marked = before > 0 && chars[before - 1] == '#';
        let word = word_before(if marked { before - 1 } else { before });
        let ours = if marked {
            word.is_empty() || BEFORE.contains(&word.as_str()) || own(&word)
        } else {
            word == "issues" || word == "issue" || word == "numbers"
        };
        // #0 is a special, read apart from the run.
        let first = first.max(1);
        if !(bare || ours) || last <= first || last - first >= ISSUES_MOST {
            continue;
        }
        match &mut held {
            None => held = Some((first, last)),
            Some(have) if have.1 + 1 == first => have.1 = last,
            Some(_) => {}
        }
        if bare {
            break;
        }
    }
    held
}

/// The issues Hardcover says a book of `series` holds: its own entry in the
/// single issues' series, its description, or that of another record of the
/// same volume.
fn said_of(book: &Book, series: &Value, singles: Option<&Value>, comic: &Manga) -> Option<Range> {
    let id = book.hardcover_id?;
    let entries = |s: &Value| s["books"].as_array().cloned().unwrap_or_default();
    let listed = singles.map(entries).unwrap_or_default();
    let by_entry = listed
        .iter()
        .filter(|e| e["book"]["id"].as_i64() == Some(id))
        .find_map(|e| issues_in(e["details"].as_str()?, comic, true));
    let same_place: Vec<Value> = entries(series)
        .into_iter()
        .filter(|e| e["position"].as_f64() == Some(book.position))
        .filter(|e| !crate::hardcover::spans(e) || e["book"]["id"].as_i64() == Some(id))
        .collect();
    let described = |e: &Value| issues_in(e["book"]["description"].as_str()?, comic, false);
    by_entry
        .or_else(|| {
            same_place
                .iter()
                .find(|e| e["book"]["id"].as_i64() == Some(id))
                .and_then(described)
        })
        .or_else(|| same_place.iter().find_map(described))
}

/// The volumes missing before a set's furthest one.
fn missing(set: &Set) -> Vec<i64> {
    let places: Vec<i64> = set.books.iter().filter_map(Book::whole_place).collect();
    let furthest = places.iter().max().copied().unwrap_or(0);
    (1..furthest).filter(|p| !places.contains(p)).collect()
}

/// Whether a printing is far enough along to show, and not a row with a
/// hole in it.
fn mostly_there(set: &Set) -> bool {
    let places: Vec<i64> = set.books.iter().filter_map(Book::whole_place).collect();
    let furthest = places.iter().max().copied().unwrap_or(0);
    places.len() as i64 * 4 >= furthest * 3
}

/// A comic's sets from Hardcover, or from what it answered in the last week.
/// A book's `chapters` are the *numbers* of the issues it says it holds;
/// `mark` makes them places in the comic.
pub(super) async fn for_comic(
    state: &AppState,
    comic: &Manga,
    began: Option<i64>,
) -> AppResult<Vec<Set>> {
    let mut found: Vec<Series> = Vec::new();
    for name in &comic.names {
        for doc in crate::hardcover::series_named(state, name).await? {
            if let Some(series) = super::series(&doc).filter(|s| !found.contains(s)) {
                found.push(series);
            }
        }
    }
    let (chosen, singles) = choose(&found, comic, began);
    if chosen.is_empty() {
        return Ok(Vec::new());
    }
    let asked: Vec<i64> = chosen.iter().copied().chain(singles).collect();
    let Some(data) = crate::hardcover::series_sets(state, &asked, false).await? else {
        return Ok(Vec::new());
    };
    // A volume announced for next year is one to look forward to.
    let next_year = i64::from(chrono::Datelike::year(&chrono::Utc::now())) + 1;
    let mut sets = from_answer(&data, &chosen, singles, comic, began, next_year);
    if !lately_failed(&comic.names[0]) {
        if let Err(e) = complete(state, comic, &mut sets).await {
            tracing::info!(error = %e, "a printing's missing volumes not read");
            let mut failed = FAILED.lock().unwrap_or_else(|e| e.into_inner());
            failed.push((comic.names[0].clone(), Instant::now()));
        }
    }
    Ok(shown(sets, &comic.names[0]))
}

/// Comics Open Library just failed for. It is tried three times before it
/// counts as down, so asking on every look would keep Hardcover's volumes
/// `pending` for as long as it is.
static FAILED: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

/// How long a comic does without Open Library after it failed.
const REST: Duration = Duration::from_secs(600);

fn lately_failed(name: &str) -> bool {
    let mut failed = FAILED.lock().unwrap_or_else(|e| e.into_inner());
    failed.retain(|(_, at)| at.elapsed() < REST);
    failed.iter().any(|(n, _)| n == name)
}

/// Puts the volumes Hardcover lacks of a printing in their place, from Open
/// Library: one search, and a call for each volume found, since only a
/// work's own record says which issues it holds.
async fn complete(state: &AppState, comic: &Manga, sets: &mut [Set]) -> AppResult<()> {
    let Some((own, printings)) = sets.split_first_mut() else {
        return Ok(());
    };
    // Every printing's volumes are called "Invincible, Volume 2": only the
    // year tells a new one from the comic's own, which are all older.
    let Some(since) = own.books.iter().filter_map(|b| b.year).max() else {
        return Ok(());
    };
    if own.edition != records::OWN {
        return Ok(());
    }
    let mut holed: Vec<&mut Set> = printings
        .iter_mut()
        .filter(|s| s.books.len() >= PRINTING_LEAST && !missing(s).is_empty())
        .filter(|s| s.books.iter().all(|b| b.year.is_none_or(|y| y > since)))
        .collect();
    // Two new printings at once: no telling whose a volume is.
    let [set] = holed.as_mut_slice() else {
        return Ok(());
    };
    let maker = comic.authors.first().map_or("", String::as_str);
    let term = format!("{} volume {maker}", comic.names[0]);
    let docs = crate::openlibrary::search_docs(state, &term, None).await?;
    let found = with_new_covers(set, works_of(&docs.unwrap_or_default(), comic, since));
    let gone = missing(set);
    for (work, mut book) in found {
        if !book.whole_place().is_some_and(|p| gone.contains(&p)) {
            continue;
        }
        let said = crate::openlibrary::described(state, work).await?;
        book.chapters = said.and_then(|s| issues_in(&s, comic, false));
        set.books.push(book);
    }
    set.books.sort_by(|a, b| a.position.total_cmp(&b.position));
    Ok(())
}

/// Open Library's cover on the volumes both have, and the works that are
/// left. Hardcover files a new printing's first volume as an edition of the
/// old book, and draws it with the old cover: Invincible's of 2023 wore
/// that of 2005. Pure.
fn with_new_covers(set: &mut Set, works: Vec<(i64, Book)>) -> Vec<(i64, Book)> {
    let mut left = Vec::new();
    for (work, book) in works {
        match set.books.iter_mut().find(|b| b.position == book.position) {
            Some(have) => have.cover = book.cover,
            None => left.push((work, book)),
        }
    }
    left
}

/// The volumes of a comic among Open Library's works, by the work: named for
/// it and a number alone, by one of its makers, out after `since` and with a
/// cover. One for each number. Pure.
fn works_of(docs: &[Value], comic: &Manga, since: i64) -> Vec<(i64, Book)> {
    let mut out: Vec<(i64, Book)> = Vec::new();
    for doc in docs {
        let found = || {
            let name = doc["title"].as_str()?;
            let words = bare(name);
            let number = comic.names.iter().find_map(|n| {
                match words.strip_prefix(bare(n).as_slice())? {
                    [volume, number] if volume == "volume" || volume == "vol" => {
                        number.parse::<i64>().ok()
                    }
                    _ => None,
                }
            })?;
            let theirs = doc["author_name"].as_array()?.iter().any(|a| {
                let by = a.as_str().map(text::words);
                comic.authors.iter().any(|c| Some(text::words(c)) == by)
            });
            let year = doc["first_publish_year"].as_i64().filter(|y| *y > since)?;
            let cover = crate::openlibrary::cover_path(doc["cover_i"].as_i64())?;
            let work = crate::openlibrary::key_number(doc["key"].as_str()?, 'W')?;
            theirs.then(|| {
                let book = Book {
                    position: number as f64,
                    name: name.to_string(),
                    cover: Some(cover),
                    hardcover_id: None,
                    year: Some(year),
                    chapters: None,
                };
                (work, book)
            })
        };
        if let Some(it) = found().filter(|(_, b)| out.iter().all(|(_, o)| o.position != b.position))
        {
            out.push(it);
        }
    }
    out
}

/// Hardcover's answer with its books nobody has marked yet counted as read
/// once, so a printing's next volumes stand in it (`one_per_place` keeps no
/// book without a reader).
pub(super) fn with_the_unread(data: &Value) -> Value {
    let mut data = data.clone();
    for series in data["series"].as_array_mut().into_iter().flatten() {
        for entry in series["books"].as_array_mut().into_iter().flatten() {
            if entry["book"]["users_count"] == 0 {
                entry["book"]["users_count"] = 1.into();
            }
        }
    }
    data
}

/// Whether a series is numbered by issue: Hardcover's "Watchmen" holds the
/// twelve issues at their numbers, and the book of them all at 1 ("1-12").
fn by_issue(series: &Value) -> bool {
    let (mut places, mut issues) = (Vec::new(), Vec::new());
    for entry in series["books"].as_array().into_iter().flatten() {
        let (Some(place), Some(name)) =
            (entry["position"].as_f64(), entry["book"]["title"].as_str())
        else {
            continue;
        };
        if !places.contains(&place) {
            places.push(place);
        }
        if crate::hardcover::forms::issue_named(name) && !issues.contains(&place) {
            issues.push(place);
        }
    }
    issues.len() > 1 && issues.len() * 2 >= places.len()
}

/// The answer without single issues, which are no volumes. A series numbered
/// by issue keeps its collected books, each after the issues of the one
/// before it, counted from 1. Pure.
fn without_issues(data: &Value, comic: &Manga) -> Value {
    let mut data = data.clone();
    for series in data["series"].as_array_mut().into_iter().flatten() {
        let numbered = by_issue(series);
        let Some(entries) = series["books"].as_array_mut() else {
            continue;
        };
        if !numbered {
            entries.retain(|e| {
                let name = e["book"]["title"].as_str().unwrap_or("");
                !crate::hardcover::forms::issue_named(name)
            });
            continue;
        }
        let holds = |e: &Value| issues_in(e["details"].as_str()?, comic, true);
        entries.retain(|e| holds(e).is_some());
        let kept: Vec<Value> = crate::hardcover::places::one_per_place(series)
            .into_iter()
            .map(|(_, entry)| entry.clone())
            .collect();
        let mut reached = 0;
        let mut volumes = Vec::new();
        for mut entry in kept {
            let Some((_, last)) = holds(&entry).filter(|r| r.0 > reached) else {
                continue;
            };
            reached = last;
            entry["position"] = (volumes.len() + 1).into();
            entry["details"] = Value::Null;
            entry["compilation"] = false.into();
            volumes.push(entry);
        }
        series["books"] = volumes.into();
    }
    data
}

/// Whether a set only lists the comic's issues again: as many books as there
/// are issues, and none said to hold several. Pure.
fn repeats_the_issues(set: &Set, issues: &Issues) -> bool {
    let places = set.books.iter().filter_map(Book::whole_place).count() as i64;
    issues.last > 1 && places >= issues.last && set.books.iter().all(|b| b.chapters.is_none())
}

/// The sets in Hardcover's answer, holes and all. Pure.
fn from_answer(
    data: &Value,
    chosen: &[i64],
    singles: Option<i64>,
    comic: &Manga,
    began: Option<i64>,
    until: i64,
) -> Vec<Set> {
    let series = |id: i64| {
        data["series"]
            .as_array()?
            .iter()
            .find(|s| s["id"].as_i64() == Some(id))
    };
    let singles = singles.and_then(series);
    let mut out = sets(&without_issues(&with_the_unread(data), comic), chosen);
    for set in &mut out {
        // Hardcover dates a volume nobody has announced yet 2100.
        set.books
            .retain(|b| b.position >= 1.0 && b.year.is_none_or(|y| y <= until));
        if let Some(from) = series(set.edition) {
            for book in &mut set.books {
                // A series numbered by issue says itself what each book holds.
                let listed = if by_issue(from) { Some(from) } else { singles };
                book.chapters = said_of(book, from, listed, comic);
            }
        }
        let own = matches!(
            fit(&set.name, comic, began),
            Some(Is::Books {
                fit: Fit::Plain,
                ..
            })
        );
        if own {
            set.edition = records::OWN;
        }
    }
    out.retain(|s| !s.books.is_empty());
    out
}

/// Hardcover's series of Invincible's new printing. No source has its 13th
/// volume, so the owner gave its cover.
const INVINCIBLE_DEFINITIVE: i64 = 135160;

/// The sets worth a row: the comic's own volumes, and the printings that are
/// mostly there. A volume missing between two others of a printing does
/// exist, so it stands there by its name. Pure.
fn shown(mut out: Vec<Set>, name: &str) -> Vec<Set> {
    out.retain(|s| s.edition == records::OWN || mostly_there(s));
    for set in out.iter_mut().filter(|s| s.edition != records::OWN) {
        for place in missing(set) {
            // shortcut: one cover by hand, a table when a second is needed.
            // Only a gap is filled, so a source that lists it later wins.
            let by_hand = (set.edition, place) == (INVINCIBLE_DEFINITIVE, 13);
            set.books.push(Book {
                position: place as f64,
                name: format!("{name}, Volume {place}"),
                cover: by_hand.then(|| format!("/{}", crate::images::INVINCIBLE_13)),
                hardcover_id: None,
                year: None,
                chapters: None,
            });
        }
        set.books.sort_by(|a, b| a.position.total_cmp(&b.position));
    }
    let own = out.first().is_some_and(|s| s.edition == records::OWN);
    // `whole_enough` always keeps the first, which here is only the comic's
    // own volumes.
    if own {
        whole_enough(out)
    } else {
        out.retain(|s| s.books.len() >= PRINTING_LEAST);
        out
    }
}

/// The comic's own volumes with Metron's in place of Hardcover's, number by
/// number: Metron's cover, year and issues, and the volumes only it has.
fn overlay(sets: &mut Vec<Set>, name: &str, collected: &[Collected], issues: &Issues) {
    if collected.is_empty() {
        return;
    }
    if sets.first().is_none_or(|s| s.edition != records::OWN) {
        sets.insert(
            0,
            Set {
                edition: records::OWN,
                name: name.to_string(),
                ticks: false,
                by_hand: false,
                books: Vec::new(),
                said: Vec::new(),
            },
        );
    }
    let books = &mut sets[0].books;
    for volume in collected {
        let held: Vec<i64> = volume
            .issues
            .iter()
            .filter_map(|id| issues.number_of.get(id).copied())
            .collect();
        // Issues of another comic: a namesake's paperbacks.
        let Some(range) = held.iter().min().copied().zip(held.iter().max().copied()) else {
            continue;
        };
        match books
            .iter_mut()
            .find(|b| b.whole_place() == Some(volume.number))
        {
            Some(book) => {
                book.cover = volume.cover.clone().or(book.cover.take());
                book.year = volume.year.or(book.year);
                book.chapters = Some(range);
            }
            None => books.push(Book {
                position: volume.number as f64,
                name: format!("{name}, Vol. {}", volume.number),
                cover: volume.cover.clone(),
                hardcover_id: None,
                year: volume.year,
                chapters: Some(range),
            }),
        }
    }
    books.sort_by(|a, b| a.position.total_cmp(&b.position));
    if books.is_empty() {
        sets.remove(0);
    }
}

/// A comic's numbered issues, as its page lists them.
struct Issues {
    /// Where each number stands in the run, which is what is counted.
    place_of: HashMap<i64, i64>,
    /// Metron's id of an issue, and its number.
    number_of: HashMap<i64, i64>,
    last: i64,
}

impl Issues {
    fn of(listed: &[Value]) -> Issues {
        let mut out = Issues {
            place_of: HashMap::new(),
            number_of: HashMap::new(),
            last: 0,
        };
        for issue in listed {
            let number = issue["number"].as_str().and_then(|n| n.trim().parse().ok());
            let (Some(number), Some(place)) = (number, issue["place"].as_i64()) else {
                continue;
            };
            if number < 1 {
                continue;
            }
            out.place_of.entry(number).or_insert(place);
            if let Some(id) = issue["id"].as_i64() {
                out.number_of.insert(id, number);
            }
            out.last = out.last.max(number);
        }
        out
    }
}

/// The issues of the volumes nothing tells of, from those around them: one
/// between two that are told holds what lies between, and several share it
/// evenly when each share is the size of a neighbour's, or there are only
/// two. After the last one told, volumes go on at the size all of them have
/// when that is what the comic's issues come to. `over` when the comic has
/// ended. Pure.
///
/// An even share can be an issue off (Invincible's first two hold four
/// each, and could have held three and five).
fn fill(places: &[Option<i64>], held: &mut [Option<Range>], last_issue: i64, over: bool) {
    let told: Vec<(i64, Range)> = places
        .iter()
        .zip(held.iter())
        .filter_map(|(p, h)| Some(((*p)?, (*h)?)))
        .collect();
    let furthest = places.iter().flatten().max();
    let (Some(end), Some(most)) = (told.last(), furthest) else {
        return;
    };
    let size = |r: &Range| r.1 - r.0 + 1;
    for (place, range) in places.iter().zip(held.iter_mut()) {
        let (Some(place), None) = (*place, *range) else {
            continue;
        };
        let start = (0, (0, 0));
        let before = told
            .iter()
            .rev()
            .find(|(p, _)| *p < place)
            .unwrap_or(&start);
        let after = told.iter().find(|(p, _)| *p > place);
        let from = before.1 .1;
        let each = match after {
            Some((q, next)) => {
                let (between, left) = (q - before.0 - 1, next.0 - 1 - from);
                let each = left / between;
                let like_a_neighbour =
                    each == size(next) || (before.0 > 0 && each == size(&before.1));
                (left % between == 0 && (between <= 2 || like_a_neighbour)).then_some(each)
            }
            None => {
                let (left, between) = (last_issue - from, most - end.0);
                let each = size(&end.1);
                let alike = told.len() > 1 && told.iter().all(|(_, r)| size(r) == each);
                if between == 1 && over {
                    Some(left)
                } else {
                    (alike && each * between <= left && left < each * (between + 1)).then_some(each)
                }
            }
        };
        if let Some(each) = each.filter(|n| FILLED.contains(n)) {
            let nth = place - before.0;
            // A finished comic's last volume has the odd issue left as well:
            // The Walking Dead's 32nd holds #187 to #193.
            let last = if over && after.is_none() && Some(&place) == furthest {
                last_issue
            } else {
                from + nth * each
            };
            *range = Some((from + (nth - 1) * each + 1, last));
        }
    }
}

/// The issues of a printing's volumes that nothing tells of, when its last
/// three told each hold exactly what one of the comic's own volumes does, as
/// many places on: the new edition's 10 to 12 are the first one's 11 to 13,
/// and so its 14 is the 15th. Pure.
fn follow_own(places: &[Option<i64>], held: &mut [Option<Range>], own: &[(i64, Range)]) {
    let told: Vec<(i64, Range)> = places
        .iter()
        .zip(held.iter())
        .filter_map(|(p, h)| Some(((*p)?, (*h)?)))
        .collect();
    let Some(last) = told.len().checked_sub(3).map(|from| &told[from..]) else {
        return;
    };
    let apart = |(place, range): &(i64, Range)| {
        let same = own.iter().find(|(_, r)| r == range)?;
        Some(same.0 - place)
    };
    let Some(shift) = apart(&last[0]).filter(|s| last.iter().all(|t| apart(t) == Some(*s))) else {
        return;
    };
    for (place, range) in places.iter().zip(held.iter_mut()) {
        if let (Some(place), None) = (place, *range) {
            if *place > last[0].0 {
                *range = own.iter().find(|(p, _)| *p == place + shift).map(|o| o.1);
            }
        }
    }
}

/// Gives each volume the issues it holds, as places in the comic, and says
/// which sets are ticked by them. Pure.
fn mark(sets: &mut [Set], issues: &Issues, over: bool) {
    let mut own: Vec<(i64, Range)> = Vec::new();
    for set in sets.iter_mut() {
        let places: Vec<Option<i64>> = set.books.iter().map(Book::whole_place).collect();
        // In order and out already, or the words were of something else.
        let mut reached = 0;
        let mut held: Vec<Option<Range>> = set
            .books
            .iter()
            .map(|b| {
                let range = b.chapters.filter(|_| b.whole_place().is_some())?;
                (range.0 > reached && range.1 <= issues.last).then(|| {
                    reached = range.1;
                    range
                })
            })
            .collect();
        follow_own(&places, &mut held, &own);
        fill(&places, &mut held, issues.last, over);
        if set.edition == records::OWN {
            let known = places.iter().zip(&held);
            own = known.filter_map(|(p, h)| Some(((*p)?, (*h)?))).collect();
        }
        for (book, range) in set.books.iter_mut().zip(held) {
            book.chapters = range.and_then(|(first, last)| {
                Some((*issues.place_of.get(&first)?, *issues.place_of.get(&last)?))
            });
        }
        let known = set.books.iter().filter(|b| b.chapters.is_some()).count();
        set.ticks = known > 0 && known * 2 >= places.iter().flatten().count();
        if !set.ticks {
            set.books.iter_mut().for_each(|b| b.chapters = None);
        }
    }
}

/// A comic's sets for its page, and whether something is still being asked.
/// Nothing for a comic Hardcover keeps whole: its volumes are its issues.
pub(super) async fn of(
    state: &AppState,
    row: &crate::catalog::TitleRow,
) -> AppResult<(Vec<Set>, bool)> {
    let external = crate::catalog::externals(&state.pool, row.id).await?;
    let Some(series) = external.metron.first().copied() else {
        return Ok((Vec::new(), false));
    };
    let (listed, collected, books) = tokio::join!(
        crate::metron::page_issues(state, row.id),
        crate::metron::collected::of(state, row.id, series),
        super::books_of(state, row.id)
    );
    let (listed, (collected, reading), books) = (listed?, collected?, books?);
    let mut sets = books.sets;
    // Half a list of issues would leave volumes out that hold the rest.
    let whole = listed["pending"] != true && listed["partial"] != true;
    if !whole {
        sets.iter_mut()
            .flat_map(|s| s.books.iter_mut())
            .for_each(|b| b.chapters = None);
        return Ok((sets, true));
    }
    let none = Vec::new();
    let issues = Issues::of(listed["issues"].as_array().unwrap_or(&none));
    overlay(&mut sets, &row.name, &collected, &issues);
    let over = row.tmdb_status.as_deref() == Some("Ended");
    sets.retain(|set| !repeats_the_issues(set, &issues));
    mark(&mut sets, &issues, over);
    Ok((sets, books.pending || reading))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn comic(name: &str, authors: &[&str]) -> Manga {
        Manga {
            names: vec![name.into()],
            authors: authors.iter().map(|a| a.to_string()).collect(),
            novel: false,
            ..Manga::default()
        }
    }

    fn series(id: i64, name: &str, author: Option<&str>, readers: i64) -> Series {
        Series {
            id,
            name: name.into(),
            author: author.map(str::to_string),
            readers,
            books: 5,
        }
    }

    /// `count` issues, #1 first, Metron's id a thousand past the number.
    fn run(count: i64) -> Issues {
        let listed: Vec<Value> = (1..=count)
            .map(|n| json!({ "id": 1000 + n, "place": n, "number": n.to_string() }))
            .collect();
        Issues::of(&listed)
    }

    /// Eight series as Hardcover answered on 2026-12-23, each description
    /// cut to what it says of issues.
    fn recorded(chosen: &[i64], singles: i64, comic: &Manga) -> Vec<Set> {
        let data: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/hardcover/comic-sets.json"
        ))
        .unwrap();
        shown(
            from_answer(&data, chosen, Some(singles), comic, None, 2027),
            &comic.names[0],
        )
    }

    #[test]
    fn single_issues_are_no_volumes() {
        let entry = |id: i64, place: i64, details: &str, title: &str, readers: i64| {
            json!({ "position": place, "details": details,
                "compilation": details.contains('-'),
                "book": { "id": id, "title": title, "users_count": readers,
                    "cached_image": { "url": "https://assets.hardcover.app/edition/1/a.jpg" } } })
        };
        let mut books = vec![
            entry(1, 1, "1-12", "Watchmen", 4024),
            entry(2, 1, "1-12", "Watchmen Companion", 6),
        ];
        for n in 1..=12 {
            books.push(entry(
                100 + n,
                n,
                &n.to_string(),
                &format!("Watchmen #{n}"),
                30,
            ));
        }
        let data = json!({ "series": [{ "id": 5453, "name": "Watchmen",
            "author": { "name": "Alan Moore" }, "books": books }] });
        let watchmen = comic("Watchmen", &["Alan Moore"]);
        let mut out = from_answer(&data, &[5453], None, &watchmen, Some(1986), 2027);
        mark(&mut out, &run(12), true);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].books[0].name, "Watchmen");
        assert_eq!(held(&out[0]), vec![(1, Some((1, 12)))]);
        assert!(out[0].ticks);
    }

    fn held(set: &Set) -> Vec<(i64, Option<Range>)> {
        set.books
            .iter()
            .map(|b| (b.whole_place().unwrap(), b.chapters))
            .collect()
    }

    #[test]
    fn a_comics_series_are_told_from_translations_and_namesakes() {
        let invincible = comic("Invincible", &["Robert Kirkman", "Cory Walker"]);
        let found = [
            series(1, "Invincible", Some("Amy Reed"), 900),
            series(
                2,
                "Invincible (Collected Editions)",
                Some("Robert Kirkman"),
                2358,
            ),
            series(
                3,
                "Invincible (Single Issues)",
                Some("Robert Kirkman"),
                1500,
            ),
            series(4, "Invincible Compendium", Some("Robert Kirkman"), 600),
            series(
                5,
                "Invincible (French Collected Editions)",
                Some("Robert Kirkman"),
                20,
            ),
            series(6, "Invincible Iron Man (2008)", Some("Matt Fraction"), 58),
        ];
        assert_eq!(
            choose(&found, &invincible, Some(2003)),
            (vec![2, 4], Some(3))
        );

        // By the year where a name has several, whoever Metron says began it.
        let daredevil = comic("Daredevil", &["Mark Waid"]);
        let found = [
            series(
                1,
                "Daredevil (1998) (Collected Editions)",
                Some("Brian Michael Bendis"),
                257,
            ),
            series(2, "Daredevil (2011)", Some("Mark Waid"), 155),
            series(3, "Daredevil (1964-1998)", Some("Frank Miller"), 153),
            series(4, "Daredevil by Mark Waid", Some("Mark Waid"), 212),
        ];
        assert_eq!(choose(&found, &daredevil, Some(2011)).0, [2]);

        // The series that says it holds the volumes, over the fuller one.
        let sandman = comic("Sandman", &["Neil Gaiman"]);
        let found = [
            series(1, "The Sandman", Some("Neil Gaiman"), 7093),
            series(2, "The Sandman TPBs", Some("Neil Gaiman"), 4875),
        ];
        assert_eq!(choose(&found, &sandman, Some(1989)).0, [2]);
        // Nobody known to have made it, and a name that says nothing.
        assert!(choose(&found[..1], &comic("Sandman", &[]), None)
            .0
            .is_empty());
    }

    #[test]
    fn the_issues_a_book_names_are_read() {
        let invincible = comic("Invincible", &[]);
        let said = |text: &str| issues_in(text, &invincible, false);
        assert_eq!(said("Collects Invincible #25-30"), Some((25, 30)));
        assert_eq!(
            said("COLLECTS INVINCIBLE #9-13! Mark Grayson"),
            Some((9, 13))
        );
        assert_eq!(said("INVINCIBLE comic issues #0-47 (trade"), Some((1, 47)));
        assert_eq!(said("Collects issues #66-70.5! In the"), Some((66, 70)));
        assert_eq!(
            said("(issues 15-18): Hughie. (issues 19–22): Wee"),
            Some((15, 22))
        );
        assert_eq!(said("Baker, Candlestickmaker #1-6."), None);
        assert_eq!(said("the comics of 2003-2018"), None);
        assert_eq!(said("Invincible #0 and #14"), None);
        let details = |text: &str| issues_in(text, &invincible, true);
        assert_eq!(details("0, 14-24"), Some((14, 24)));
        assert_eq!(details("54-59 & Astounding Wolf-Man #11"), Some((54, 59)));
        assert_eq!(details("1–47"), Some((1, 47)));
        assert_eq!(details("12"), None);
    }

    #[test]
    fn invincibles_volumes_hold_every_issue_once() {
        let invincible = comic("Invincible", &["Robert Kirkman"]);
        let mut sets = recorded(&[5194, 62072, 135160], 14911, &invincible);
        mark(&mut sets, &run(144), true);
        // The new edition has 1 and 14 to 20 of its volumes, and waits for
        // the rest.
        let names: Vec<&str> = sets.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            ["Invincible (Collected Editions)", "Invincible Compendium"]
        );
        assert_eq!(sets[0].edition, records::OWN);
        assert_eq!(sets[0].books.len(), 25);
        let mut next = 1;
        for (place, range) in held(&sets[0]) {
            let (first, last) = range.unwrap_or_else(|| panic!("volume {place} holds nothing"));
            assert_eq!(first, next, "volume {place}");
            next = last + 1;
        }
        assert_eq!(next, 145);
        assert_eq!(held(&sets[0])[5], (6, Some((25, 30))));
        assert_eq!(
            held(&sets[1]),
            [
                (1, Some((1, 47))),
                (2, Some((48, 96))),
                (3, Some((97, 144)))
            ]
        );
    }

    /// Open Library's works of 2026-12-23, and what they say of themselves.
    #[test]
    fn a_printing_with_holes_is_whole_with_open_librarys_volumes() {
        let invincible = comic("Invincible", &["Robert Kirkman"]);
        let data: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/hardcover/comic-sets.json"
        ))
        .unwrap();
        let mut sets = from_answer(&data, &[5194, 135160], Some(14911), &invincible, None, 2027);
        assert_eq!(missing(&sets[1]), (2..=13).collect::<Vec<_>>());
        let doc = |n: i64, title: &str, by: &str, year: i64| {
            json!({ "key": format!("/works/OL{n}W"), "title": title, "author_name": [by],
                    "first_publish_year": year, "cover_i": 15200000 + n })
        };
        let mut docs: Vec<Value> = (2..=12)
            .map(|n| {
                doc(
                    n,
                    &format!("Invincible, Volume {n}"),
                    "Robert Kirkman",
                    2024,
                )
            })
            .collect();
        docs.push(doc(50, "Invincible, Volume 13", "Someone Else", 2025));
        docs.push(doc(
            51,
            "Invincible Universe Compendium Volume 1",
            "Robert Kirkman",
            2023,
        ));
        docs.push(doc(52, "Invincible, Vol. 13", "Robert Kirkman", 2010));
        docs.push(doc(1, "Invincible, Volume 1", "Robert Kirkman", 2023));
        let works = works_of(&docs, &invincible, 2018);
        assert_eq!(works.len(), 12);
        let works = with_new_covers(&mut sets[1], works);
        assert_eq!(works.len(), 11);
        assert_eq!(
            sets[1].books[0].cover.as_deref(),
            Some("/openlibrary/15200001")
        );
        for (work, mut book) in works {
            let said = match work {
                2 => "Collects **INVINCIBLE** #8-13.",
                6 => "Collects **INVINCIBLE** #30-34 & **THE PACT** #4",
                7 => "Collects **INVINCIBLE** #35-41",
                8 => "Collects **INVINCIBLE** #42-47",
                10 => "Collects **INVINCIBLE** #54-59 & **THE ASTOUNDING WOLF-MAN** #11",
                11 => "Collects **INVINCIBLE** #60-65.",
                12 => "Collects **INVINCIBLE** #66-70",
                _ => "",
            };
            book.chapters = issues_in(said, &invincible, false);
            sets[1].books.push(book);
        }
        let mut sets = shown(sets, "Invincible");
        mark(&mut sets, &run(144), true);
        let held = held(&sets[1]);
        assert_eq!(held.len(), 20);
        assert_eq!(held[0].1, Some((1, 7)));
        assert_eq!(held[1].1, Some((8, 13)));
        assert_eq!(held[8].1, Some((48, 53)));
        // As Image sells them: 13 holds #71 to #78, and 14 #79 to #84.
        assert_eq!(held[12], (13, Some((71, 78))));
        assert_eq!(held[13], (14, Some((79, 84))));
        assert_eq!(held[19], (20, Some((115, 120))));
        assert_eq!(
            sets[1].books[12].cover.as_deref(),
            Some("/own/invincible-13")
        );
        assert!(sets[1].ticks);
    }

    #[test]
    fn a_volume_of_a_spin_off_holds_none_of_the_comics_issues() {
        let boys = comic("The Boys", &["Garth Ennis"]);
        let mut sets = recorded(&[7256, 34392], 55056, &boys);
        mark(&mut sets, &run(72), true);
        assert!(sets[0].ticks);
        let none: Vec<i64> = held(&sets[0])
            .into_iter()
            .filter(|(_, r)| r.is_none())
            .map(|(p, _)| p)
            .collect();
        // Herogasm, Highland Laddie, Butcher Baker and Dear Becky.
        assert_eq!(none, [5, 8, 10, 13]);
        assert_eq!(held(&sets[0])[11], (12, Some((66, 72))));
    }

    #[test]
    fn volumes_that_all_hold_six_are_six_each_to_the_end() {
        let dead = comic("The Walking Dead", &["Robert Kirkman"]);
        let mut sets = recorded(&[5845], 7805, &dead);
        mark(&mut sets, &run(193), true);
        let held = held(&sets[0]);
        assert_eq!(held.len(), 32);
        assert_eq!(held[0].1, Some((1, 6)));
        assert_eq!(held[16].1, Some((97, 102)));
        assert_eq!(held[31].1, Some((187, 193)));
        // Without that the ones after the last told stay unknown.
        let mut held = [Some((1, 6)), Some((7, 11)), None, None];
        fill(&[Some(1), Some(2), Some(3), Some(4)], &mut held, 24, true);
        assert_eq!(held[2..], [None, None]);
    }

    #[test]
    fn metrons_volumes_stand_before_hardcovers() {
        let mut sets = recorded(&[5194], 14911, &comic("Invincible", &["Robert Kirkman"]));
        let volume = |number: i64, issues: Vec<i64>| Collected {
            number,
            cover: Some(format!("/metron/{number}.jpg")),
            year: Some(2004),
            issues,
        };
        let metrons = [
            volume(1, (1001..=1005).collect()),
            // Another comic's issues, and one Hardcover does not have.
            volume(2, vec![77, 78]),
            volume(26, vec![1144]),
        ];
        let issues = run(144);
        overlay(&mut sets, "Invincible", &metrons, &issues);
        let books = &sets[0].books;
        assert_eq!(books[0].cover.as_deref(), Some("/metron/1.jpg"));
        assert_eq!(books[0].chapters, Some((1, 5)));
        assert_ne!(books[1].cover.as_deref(), Some("/metron/2.jpg"));
        assert_eq!(books.len(), 26);
        assert_eq!(books[25].hardcover_id, None);
        // A comic Hardcover has nothing of.
        let mut alone = Vec::new();
        overlay(&mut alone, "Saga", &metrons[..1], &issues);
        assert_eq!(alone[0].edition, records::OWN);
        assert_eq!(alone[0].books[0].name, "Saga, Vol. 1");
        let mut none = Vec::new();
        overlay(&mut none, "Saga", &metrons[1..2], &issues);
        assert!(none.is_empty());
    }

    #[test]
    fn a_comic_whose_volumes_say_nothing_is_ticked_by_hand() {
        let data = json!({ "series": [{ "id": 1, "name": "Quiet", "books":
            (1..=4).map(|n| json!({ "position": n, "details": n.to_string(), "book": {
                "id": n, "title": format!("Quiet, Vol. {n}"), "users_count": 3,
                "cached_image": { "url": "https://assets.hardcover.app/edition/1/a.jpg" },
                "release_year": if n == 4 { 2100 } else { 2020 }
            }})).collect::<Vec<_>>() }] });
        let mut sets = from_answer(&data, &[1], None, &comic("Quiet", &[]), None, 2026);
        // The fourth is not announced yet.
        assert_eq!(sets[0].books.len(), 3);
        mark(&mut sets, &run(20), true);
        assert!(!sets[0].ticks);
    }
}
