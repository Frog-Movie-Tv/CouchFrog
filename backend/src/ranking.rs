//! One measure for every search result, whoever lists it.
//!
//! Search asks TMDB, AniList and Open Library, each of which orders its own
//! answer in its own way and counts its own kind of fame: TMDB in votes,
//! AniList in members, Open Library in reading logs. `score` puts a film, a
//! show, an anime, a manga and a book on one scale, so the page can show one
//! list, best answer first, instead of a row per provider.
//!
//! What counts, in this order:
//!
//! 1. **The name** (`points`): the words typed are the name (1000), start it
//!    (300) or are all in it (120). Nothing else can lift a loose match over
//!    an exact one.
//! 2. **A year typed after a name** ("dune 1984"): the title of that year
//!    is measured by the name alone and gets `YEAR_NAMED` on top.
//! 3. **How known it is** (`reach`, up to `REACH_MOST`): the source's own
//!    count on a log scale against what counts as widely known there, so
//!    900,000 AniList members and 30,000 TMDB votes weigh the same.
//! 4. **Its kind**: a film or show a little before a manga, a manga before a
//!    book, which only decides between equals: most people here track what
//!    they watch.
//! 5. **Its picture**: a result with none is rarely the one meant.
//!
//! A book's name is measured with and without "the", "a" or "an" in front,
//! and with and without what follows a colon, and the best counts. Open
//! Library files Paul Murray's *The Bee Sting* as "Bee Sting", and R. F.
//! Kuang's *Babel* as "Babel : Or the Necessity of Violence": somebody's
//! unread book of exactly the name typed stood above each.
//!
//! A book also answers by its series (`SearchItem.series`, Open Library's
//! or Wikidata's), one tier under the same words as its own name, and the
//! books a series name answered take their places in the series' order
//! (`series_in_order`): "mistborn" lists *The Final Empire*, *The Well of
//! Ascension* and *The Hero of Ages*, in that order.
//!
//! Pure, on plain values. Each search route marks its items (`mark`) and the
//! page merges the lists by that number as they arrive.

use crate::text::{self, Closeness};
use crate::tmdb::models::{SearchItem, Source};

/// What the name is worth. Used by TMDB's own ordering too
/// (`routes::search`), so a name counts the same in every list.
pub fn points(close: Closeness) -> f64 {
    match close {
        Closeness::Exact => 1000.0,
        Closeness::Starts => 300.0,
        Closeness::AllWords => 120.0,
        Closeness::Loose => 0.0,
    }
}

/// The most being known adds: under the step from all words to a name that
/// starts with them, so fame reorders within a tier and its neighbours but
/// never lifts a loose match over the title that was named.
const REACH_MOST: f64 = 250.0;
/// TMDB votes at which a title is as known as any (Dune has 14,000).
const VOTES_KNOWN: f64 = 20_000.0;
/// AniList members at which a title is (Frieren has 400,000).
const MEMBERS_KNOWN: f64 = 300_000.0;
/// Open Library reading logs at which a book is (Dune has 9,000).
const READERS_KNOWN: f64 = 5_000.0;
/// Issues that make a comic series as known as any: a long run.
const ISSUES_KNOWN: f64 = 300.0;

/// What a typed year adds to the title of that year.
const YEAR_NAMED: f64 = 150.0;

/// A title already in the viewer's library: they are likely looking for it.
const KEPT: f64 = 60.0;

/// How known a result is where it comes from, 0 to `REACH_MOST`.
pub fn reach(item: &SearchItem) -> f64 {
    let (count, known) = if item.kind == "book" {
        (item.popularity.unwrap_or(0.0), READERS_KNOWN)
    } else if item.kind == "comic" && item.metron_id.is_none() {
        // A graphic novel Hardcover lists has readers, as its books do.
        (item.popularity.unwrap_or(0.0), READERS_KNOWN)
    } else if item.kind == "comic" {
        // Metron counts no readers; a long run is the better known one.
        (item.popularity.unwrap_or(0.0), ISSUES_KNOWN)
    } else if item.source() == Source::AniList {
        (item.popularity.unwrap_or(0.0), MEMBERS_KNOWN)
    } else {
        (item.vote_count.unwrap_or(0) as f64, VOTES_KNOWN)
    };
    let share = (1.0 + count.max(0.0)).ln() / (1.0 + known).ln();
    REACH_MOST * share.min(1.0)
}

/// The words typed without a year at their end, and that year: "dune 1984".
/// A year alone is a name ("1984"), not a year.
fn named_year(typed: &[String]) -> Option<(&[String], i32)> {
    let (last, rest) = typed.split_last()?;
    if rest.is_empty() || last.len() != 4 {
        return None;
    }
    let year: i32 = last.parse().ok()?;
    (1880..=2100).contains(&year).then_some((rest, year))
}

/// Words without "the", "a" or "an" in front, when something follows it.
fn without_article(words: &[String]) -> &[String] {
    match words.split_first() {
        Some((first, rest)) if !rest.is_empty() && matches!(first.as_str(), "the" | "a" | "an") => {
            rest
        }
        _ => words,
    }
}

/// How closely a name answers what was typed. A book's is also measured
/// without the article either may start with, and by the name before its
/// subtitle.
fn closeness_of(item: &SearchItem, typed: &[String]) -> Closeness {
    let mut close = text::closeness(&item.name, typed);
    // A comic is named with or without its article: Metron files Neil
    // Gaiman's series as "Sandman", which "the sandman" names exactly.
    if item.kind == "comic" {
        return close.min(name_closeness(&item.name, typed));
    }
    if item.kind != "book" {
        return close;
    }
    close = close.min(own_closeness(item, typed));
    close.min(series_closeness(item, typed).map_or(Closeness::Loose, |(_, c)| c))
}

/// How closely a book's own name answers, whole or before its subtitle.
fn own_closeness(item: &SearchItem, typed: &[String]) -> Closeness {
    let before_colon = item.name.split(':').next().unwrap_or(&item.name);
    name_closeness(&item.name, typed).min(name_closeness(before_colon, typed))
}

/// How closely one name answers, with and without its article.
fn name_closeness(name: &str, typed: &[String]) -> Closeness {
    let words = text::words(name);
    let bare = without_article(&words).join(" ");
    text::closeness(name, typed).min(text::closeness(&bare, without_article(typed)))
}

/// The series of a book that best answers the words, and what that is
/// worth: a tier under the same words as the book's own name, so *The
/// Hunger Games* comes before *Catching Fire* for "the hunger games", and
/// both before a book that only holds the words.
fn series_closeness<'a>(item: &'a SearchItem, typed: &[String]) -> Option<(&'a str, Closeness)> {
    item.series
        .iter()
        .map(|s| (s.name.as_str(), name_closeness(&s.name, typed)))
        .filter(|(_, c)| *c < Closeness::Loose)
        .min_by_key(|(_, c)| *c)
        .map(|(name, c)| {
            let lower = match c {
                Closeness::Exact => Closeness::Starts,
                _ => Closeness::AllWords,
            };
            (name, lower)
        })
}

/// How well one result answers the words typed (`text::words` of them).
pub fn score(item: &SearchItem, typed: &[String]) -> f64 {
    let mut close = closeness_of(item, typed);
    let mut year = 0.0;
    if let Some((name, named)) = named_year(typed) {
        if item.year == Some(named) {
            // `Closeness` orders best first.
            close = close.min(closeness_of(item, name));
            year = YEAR_NAMED;
        }
    }
    let kind = match item.kind.as_str() {
        "movie" | "tv" => 20.0,
        "manga" => 10.0,
        _ => 0.0,
    };
    let art = if item.poster_path.is_some() {
        0.0
    } else if item.backdrop_path.is_some() {
        -150.0
    } else {
        -400.0
    };
    let kept = if item.in_library.is_some() { KEPT } else { 0.0 };
    points(close) + year + reach(item) + kind + art + kept
}

/// How many times better read the best answer has to be before a namesake
/// stops counting as the book that was named.
const NAMESAKE: f64 = 20.0;

/// A book named exactly what was typed that hardly anyone has read does not
/// stand over the books people mean. "harry potter" is also the name of a
/// film tie-in with 311 logs, and it stood over *Harry Potter and the
/// Philosopher's Stone* with 25,000: such a namesake is ranked as a name
/// that starts with the words, where reach decides. The best answer is
/// any book holding the words: for "sherlock holmes" it is *The Adventures
/// of Sherlock Holmes*. Call after `mark`. A book on the bookshelf keeps
/// its place.
pub fn humble_namesakes(items: &mut [SearchItem], term: &str) {
    let typed = text::words(term);
    if typed.is_empty() {
        return;
    }
    let readers = |i: &SearchItem| i.popularity.unwrap_or(0.0);
    let best = items
        .iter()
        .filter(|i| closeness_of(i, &typed) <= Closeness::AllWords)
        .map(readers)
        .fold(0.0, f64::max);
    for item in items.iter_mut() {
        let namesake = item.kind == "book"
            && item.in_library.is_none()
            && closeness_of(item, &typed) == Closeness::Exact
            && readers(item) * NAMESAKE < best;
        if let (true, Some(rank)) = (namesake, item.rank.as_mut()) {
            *rank -= points(Closeness::Exact) - points(Closeness::Starts);
        }
    }
}

/// AniList's light novels, split into those that stand above every book and
/// those ranked among them. One leads when people follow it
/// (`quality::books_give_way_to`) and no book answers the words better: a
/// light novel with "monster" in its name stays under *Monster*. One hardly
/// anyone follows is ranked as a name that starts with the words, as a
/// little-read book is (`humble_namesakes`). Call after `mark`. Pure.
pub fn novels_that_lead(
    novels: Vec<SearchItem>,
    books: &[SearchItem],
    term: &str,
) -> (Vec<SearchItem>, Vec<SearchItem>) {
    let typed = text::words(term);
    let best = books.iter().map(|b| closeness_of(b, &typed)).min();
    let (lead, mut among): (Vec<_>, Vec<_>) = novels.into_iter().partition(|n| {
        crate::quality::books_give_way_to(n)
            && best.is_none_or(|book| name_closeness(&n.name, &typed) <= book)
    });
    for novel in among.iter_mut() {
        let named = name_closeness(&novel.name, &typed) == Closeness::Exact;
        if let (true, Some(rank)) = (named && !books.is_empty(), novel.rank.as_mut()) {
            *rank -= points(Closeness::Exact) - points(Closeness::Starts);
        }
    }
    among.sort_by(|a, b| b.rank.unwrap_or(0.0).total_cmp(&a.rank.unwrap_or(0.0)));
    (lead, among)
}

/// How many times better read a book that answers as well has to be before
/// a book hardly anyone reads leaves the list, and the most readers such a
/// book may have and still leave.
const LITTLE_READ: f64 = 500.0;
const LITTLE_READ_AT_MOST: f64 = 50.0;

/// Beside a book thousands read, what five people logged is noise:
/// "hunger games" listed a Danish guide, a piano songbook and a seminar
/// paper under the novel. A book leaves when another that answers the
/// words at least as well is read five hundred times as much, and it is
/// itself read by fewer than fifty. So "hunger games cookbook" keeps the
/// cookbook (the novel does not answer those words as well), a book whose
/// whole name is what was typed always stays (its name before a subtitle
/// does not count: the songbook is "The Hunger Games: Catching Fire: Music
/// from…"), and so does one on the bookshelf.
pub fn without_little_read(items: &mut Vec<SearchItem>, term: &str) {
    let typed = text::words(term);
    if typed.is_empty() {
        return;
    }
    let readers = |i: &SearchItem| i.popularity.unwrap_or(0.0);
    let measured: Vec<(Closeness, f64)> = items
        .iter()
        .map(|i| (closeness_of(i, &typed), readers(i)))
        .collect();
    let mut at = 0;
    items.retain(|item| {
        let (close, read) = measured[at];
        at += 1;
        if item.kind != "book"
            || item.in_library.is_some()
            || name_closeness(&item.name, &typed) == Closeness::Exact
        {
            return true;
        }
        let rival = measured
            .iter()
            .filter(|(c, _)| *c <= close)
            .map(|(_, r)| *r)
            .fold(0.0, f64::max);
        read >= (rival / LITTLE_READ).min(LITTLE_READ_AT_MOST)
    });
}

/// How closely a name answers the words, article or not: what a series is
/// asked by.
pub fn names(name: &str, term: &str) -> Closeness {
    name_closeness(name, &text::words(term))
}

/// The books a series name answered, in the series' order: they keep the
/// places their scores gave them in the list, and take them first book
/// first. "the hunger games" listed *Mockingjay* before *Catching Fire*,
/// which fewer have logged. A book whose own name answers better than its
/// series (*The Hunger Games* itself) keeps its place. Call after `mark`.
pub fn series_in_order(items: &mut [SearchItem], term: &str) {
    let typed = text::words(term);
    let mut done: Vec<String> = Vec::new();
    loop {
        // The next series that answers, and the books it answered for.
        let found = items.iter().find_map(|i| {
            let (name, close) = series_closeness(i, &typed)?;
            (close <= own_closeness(i, &typed) && !done.iter().any(|d| d == name))
                .then(|| name.to_string())
        });
        let Some(series) = found else {
            return;
        };
        let members: Vec<usize> = (0..items.len())
            .filter(|&at| {
                let i = &items[at];
                series_closeness(i, &typed).is_some_and(|(name, close)| {
                    name == series && close <= own_closeness(i, &typed)
                })
            })
            .collect();
        let place = |at: usize| {
            items[at]
                .series
                .iter()
                .find(|s| s.name == series)
                .and_then(|s| s.place)
                .unwrap_or(f64::MAX)
        };
        let mut by_place = members.clone();
        by_place.sort_by(|a, b| place(*a).total_cmp(&place(*b)));
        let mut ranks: Vec<Option<f64>> = members.iter().map(|at| items[*at].rank).collect();
        ranks.sort_by(|a, b| b.unwrap_or(0.0).total_cmp(&a.unwrap_or(0.0)));
        for (at, rank) in by_place.into_iter().zip(ranks) {
            items[at].rank = rank;
        }
        done.push(series);
    }
}

/// Write each item's score on it, for the page to merge lists by.
pub fn mark(items: &mut [SearchItem], term: &str) {
    let typed = text::words(term);
    if typed.is_empty() {
        return;
    }
    for item in items.iter_mut() {
        item.rank = Some((score(item, &typed) * 10.0).round() / 10.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn film(name: &str, year: i32, votes: i64) -> SearchItem {
        SearchItem {
            kind: "movie".into(),
            tmdb_id: Some(1),
            name: name.into(),
            year: Some(year),
            vote_count: Some(votes),
            poster_path: Some("/p.jpg".into()),
            ..SearchItem::default()
        }
    }

    #[test]
    fn a_followed_light_novel_stands_above_the_books_and_an_unknown_one_among_them() {
        let novel = |name: &str, followers: f64| SearchItem {
            kind: "manga".into(),
            anilist_id: Some(1),
            format: Some(crate::quality::NOVEL.into()),
            name: name.into(),
            popularity: Some(followers),
            poster_path: Some("/anilist/1".into()),
            rank: Some(1100.0),
            ..SearchItem::default()
        };
        let books = [book("Overlord", 3.0)];
        let (lead, among) = novels_that_lead(
            vec![
                novel("Overlord", 18_118.0),
                novel("Lowest Overlord Matchless Rule", 900.0),
            ],
            &books,
            "overlord",
        );
        assert_eq!(lead.len(), 1);
        assert_eq!(among[0].name, "Lowest Overlord Matchless Rule");

        let books = [book("Babel", 7402.0)];
        let (lead, among) = novels_that_lead(vec![novel("Babel", 267.0)], &books, "babel");
        assert!(lead.is_empty());
        assert!(among[0].rank.unwrap() < 500.0);
    }

    fn book(name: &str, readers: f64) -> SearchItem {
        SearchItem {
            kind: "book".into(),
            openlibrary_id: Some(1),
            name: name.into(),
            popularity: Some(readers),
            poster_path: Some("/openlibrary/1".into()),
            ..SearchItem::default()
        }
    }

    fn manga(name: &str, members: f64) -> SearchItem {
        SearchItem {
            kind: "manga".into(),
            anilist_id: Some(1),
            name: name.into(),
            popularity: Some(members),
            poster_path: Some("/anilist/1".into()),
            ..SearchItem::default()
        }
    }

    #[test]
    fn a_comic_is_named_with_or_without_its_article() {
        let comic = |name: &str| SearchItem {
            kind: "comic".into(),
            metron_id: Some(1),
            name: name.into(),
            poster_path: Some("/metron/1".into()),
            ..SearchItem::default()
        };
        let typed = text::words("the sandman");
        assert_eq!(closeness_of(&comic("Sandman"), &typed), Closeness::Exact);
        assert_eq!(
            closeness_of(&comic("The Sandman"), &typed),
            Closeness::Exact
        );
    }

    fn order<'a>(items: &'a [SearchItem], term: &str) -> Vec<&'a str> {
        let typed = text::words(term);
        let mut scored: Vec<(&SearchItem, f64)> =
            items.iter().map(|i| (i, score(i, &typed))).collect();
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        scored
            .into_iter()
            .map(|(i, _)| i.name.as_str())
            .collect::<Vec<_>>()
    }

    #[test]
    fn a_book_hardly_anyone_reads_leaves_beside_one_thousands_read() {
        let mut items = vec![
            book("The Hunger Games", 15_186.0),
            book("Alt om Hunger Games", 5.0),
            book("The Hunger Games: Catching Fire: Music from the Motion Picture Score", 3.0),
            book("The Dark Fantastic: Race and the Imagination from Harry Potter to the Hunger Games", 70.0),
            book("The Hunger Games Tribute Guide", 20.0),
        ];
        without_little_read(&mut items, "hunger games");
        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "The Hunger Games",
                "The Dark Fantastic: Race and the Imagination from Harry Potter to the Hunger Games"
            ]
        );

        // Its own name typed: it stays, however few read it.
        let mut items = vec![
            book("The Hunger Games", 15_186.0),
            book("Alt om Hunger Games", 5.0),
        ];
        without_little_read(&mut items, "alt om hunger games");
        assert_eq!(items.len(), 2);

        // The novel does not answer "cookbook", so it is no measure for it.
        let mut items = vec![
            book("The Hunger Games", 15_186.0),
            book(
                "The Unofficial Hunger Games Cookbook: From Lamb Stew to Groosling",
                8.0,
            ),
        ];
        without_little_read(&mut items, "hunger games cookbook");
        assert_eq!(items.len(), 2);

        // On the bookshelf, and among books nobody reads much: all stay.
        let mut kept = book("Alt om Hunger Games", 5.0);
        kept.in_library = Some("completed".into());
        let mut items = vec![book("The Hunger Games", 15_186.0), kept];
        without_little_read(&mut items, "hunger games");
        assert_eq!(items.len(), 2);
        let mut items = vec![
            book("This Immortal Heart", 40.0),
            book("Immortal Heart", 2.0),
        ];
        without_little_read(&mut items, "immortal heart");
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn the_named_title_comes_before_a_better_known_one_that_only_holds_the_words() {
        let items = [
            film("Dune: Part Two", 2024, 8_000),
            film("Dune", 1984, 3_000),
            book("Dune Messiah", 4_000.0),
        ];
        assert_eq!(order(&items, "dune")[0], "Dune");
    }

    #[test]
    fn sources_are_measured_alike() {
        // Each as known as anything its source lists: none wins on its
        // count alone, so the kind decides, film first.
        let typed = text::words("frieren");
        let on_film = score(&film("Frieren", 2023, 20_000), &typed);
        let on_manga = score(&manga("Frieren", 300_000.0), &typed);
        let on_book = score(&book("Frieren", 5_000.0), &typed);
        assert!(on_film > on_manga && on_manga > on_book);
        assert!(on_film - on_book < 25.0, "only the kind apart");

        // A book everyone has read stands before a film few have seen.
        let items = [
            film("Project Hail Mary", 2026, 40),
            book("Project Hail Mary", 5_200.0),
        ];
        let typed = text::words("project hail mary");
        assert!(score(&items[1], &typed) > score(&items[0], &typed));
    }

    #[test]
    fn a_books_article_does_not_decide_its_place() {
        let typed = text::words("the bee sting");
        // Open Library's record of the novel lacks the article; a second,
        // unread book carries it.
        let novel = score(&book("Bee Sting", 600.0), &typed);
        let other = score(&book("The Bee Sting", 2.0), &typed);
        assert!(novel > other, "{novel} {other}");
        // A namesake hardly anyone read gives way to the books people mean.
        let mut found = vec![
            book("Harry Potter", 311.0),
            book("Harry Potter and the Philosopher's Stone", 25_454.0),
            book("Harry Potter and the Chamber of Secrets", 6_982.0),
        ];
        mark(&mut found, "harry potter");
        humble_namesakes(&mut found, "harry potter");
        found.sort_by(|a, b| b.rank.partial_cmp(&a.rank).expect("ranked"));
        assert_eq!(found[0].name, "Harry Potter and the Philosopher's Stone");
        assert_eq!(found[2].name, "Harry Potter");
        // A well read book of exactly that name keeps its place.
        let mut found = vec![book("Twilight", 6_877.0), book("Twilight Eyes", 58.0)];
        mark(&mut found, "twilight");
        humble_namesakes(&mut found, "twilight");
        assert!(found[0].rank > found[1].rank);
        // A subtitle is not what a book is asked for by.
        let typed = text::words("babel");
        let known = score(
            &book("Babel : Or the Necessity of Violence", 4000.0),
            &typed,
        );
        let same_name = score(&book("Babel", 20.0), &typed);
        assert!(known > same_name, "{known} {same_name}");
        // And the other way round: typed without, filed with.
        let typed = text::words("secret history");
        assert!(score(&book("The Secret History", 900.0), &typed) >= 1000.0);
        // An article alone is a name, and a film's name is as it is typed.
        assert_eq!(without_article(&text::words("the")), ["the"]);
        let film = score(&film("Bee Sting", 2020, 100), &text::words("the bee sting"));
        assert!(film < 300.0, "{film}");
    }

    #[test]
    fn a_year_after_the_name_picks_that_year() {
        let items = [film("Dune", 2021, 14_000), film("Dune", 1984, 3_000)];
        let plain = text::words("dune");
        assert!(score(&items[0], &plain) > score(&items[1], &plain));
        let typed = text::words("dune 1984");
        assert!(score(&items[1], &typed) > score(&items[0], &typed));
        // A year alone is a name.
        let orwell = book("1984", 9_000.0);
        assert!(score(&orwell, &text::words("1984")) >= 1000.0);
    }

    #[test]
    fn a_result_with_no_picture_sinks_within_its_tier() {
        let mut bare = film("Heat", 1995, 7_000);
        bare.poster_path = None;
        let typed = text::words("heat");
        assert!(score(&film("Heat", 1986, 300), &typed) > score(&bare, &typed));
    }

    #[test]
    fn marking_writes_one_decimal_and_nothing_without_words() {
        let mut items = vec![film("Heat", 1995, 7_000)];
        mark(&mut items, "  ");
        assert_eq!(items[0].rank, None);
        mark(&mut items, "heat");
        let rank = items[0].rank.unwrap();
        assert!(rank > 1000.0);
        assert_eq!((rank * 10.0).fract(), 0.0);
    }

    fn in_series(name: &str, readers: f64, series: &str, place: Option<f64>) -> SearchItem {
        SearchItem {
            series: vec![crate::tmdb::models::SeriesPlace {
                name: series.into(),
                place,
            }],
            ..book(name, readers)
        }
    }

    #[test]
    fn a_series_name_lists_its_books_in_their_order() {
        let mut items = vec![
            in_series("Mockingjay", 4000.0, "The Hunger Games", Some(3.0)),
            book("The Hunger Games Cookbook", 30.0),
            in_series("Catching Fire", 3000.0, "The Hunger Games", Some(2.0)),
            in_series("The Hunger Games", 8700.0, "The Hunger Games", Some(1.0)),
            in_series(
                "The Ballad of Songbirds and Snakes",
                900.0,
                "The Hunger Games",
                None,
            ),
            in_series(
                "Sunrise on the Reaping",
                500.0,
                "The Hunger Games",
                Some(5.0),
            ),
        ];
        mark(&mut items, "the hunger games");
        series_in_order(&mut items, "the hunger games");
        items.sort_by(|a, b| b.rank.unwrap_or(0.0).total_cmp(&a.rank.unwrap_or(0.0)));
        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "The Hunger Games",
                "Catching Fire",
                "Mockingjay",
                "Sunrise on the Reaping",
                "The Ballad of Songbirds and Snakes",
                "The Hunger Games Cookbook",
            ]
        );
    }

    #[test]
    fn a_series_answers_under_a_book_of_that_name() {
        let typed = text::words("dune");
        let named = book("Dune", 10.0);
        let member = in_series("Children of Dune", 10.0, "Dune Chronicles", Some(3.0));
        let loose = book("The Road to Dune", 10.0);
        assert!(score(&named, &typed) > score(&member, &typed));
        assert!(score(&member, &typed) >= score(&loose, &typed));
        // A series name that only shares a word lifts nothing.
        let other = in_series("Chapterhouse", 10.0, "The Spice Wars", None);
        assert_eq!(series_closeness(&other, &typed), None);
    }
}
