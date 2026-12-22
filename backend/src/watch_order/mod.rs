//! The order to watch a franchise in: its films, seasons and spin-offs, and
//! the books or manga it came from.
//!
//! One franchise is worked out once, in the background, and kept for every
//! title in it (`records`), never per title and never on a page view. A
//! title page asks; when nothing is kept yet the title is queued
//! (`build`) and the page asks again shortly.
//!
//! Where an order comes from depends on what the title is (`decide`):
//!
//! - An anime, a TMDB one mapped to AniList first: AniList's relations only
//!   (`relations`). Prequels and sequels are the main line; side stories,
//!   spin-offs, alternatives and character pieces hang off it; summaries and
//!   compilations are safe to skip; the manga or novel is its source.
//! - A film: its TMDB collection, and Wikidata's "follows" and "followed by"
//!   (P155, P156), "part of the series" (P179) and spin-offs, which are works
//!   based on it that share its media franchise (P8345).
//! - A series: Wikidata alone, the same way; TMDB has no collections of shows.
//! - A manga or book is never in an order, only a franchise's source.
//!
//! A work "based on" another screen work outside its franchise (a remake, a
//! reboot, Fargo the series) is never in an order: it is a Related link. An
//! anthology has no order at all. A title in a big universe (a TMDB keyword
//! many titles share, or a Wikidata fictional universe with many members)
//! gets the whole universe in release order, and its own thread through it:
//! the titles whose top-billed characters it shares (`decide::thread`).
//!
//! Sources rank: a manual override (`watch_order_override`, only to fix a bad
//! result) over AniList, over Wikidata, over TMDB. Everything here is a pure
//! function on plain values (`facts::Gathered` in, `decide::Outcome` out), so
//! each case is tested on answers recorded from the providers; `gather` does
//! the asking and `records` the keeping. A season's arcs (One Piece's) are
//! not modelled: an entry is a film, a show or an AniList season, and an arcs
//! table could hang off those ids later.

pub mod build;
pub mod decide;
pub mod facts;
pub mod gather;
pub mod parts;
pub mod records;
pub mod relations;

use serde::{Deserialize, Serialize};

/// What an entry is to its franchise. Only the main line is numbered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    Main,
    SpinOff,
    Special,
    Recap,
}

impl Role {
    pub fn is_main(self) -> bool {
        self == Role::Main
    }
}

/// What kind of thing an entry is, for its badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Form {
    Film,
    Series,
    Ova,
    Ona,
    Special,
}

impl Form {
    /// From AniList's format: a film, a short or long series, or an extra.
    pub fn of_anilist(format: Option<&str>) -> Form {
        match format {
            Some("MOVIE") => Form::Film,
            Some("OVA") => Form::Ova,
            Some("ONA") => Form::Ona,
            Some("SPECIAL") => Form::Special,
            _ => Form::Series,
        }
    }

    pub fn of_kind(kind: &str) -> Form {
        if kind == "movie" {
            Form::Film
        } else {
            Form::Series
        }
    }
}

/// Which provider an order was worked out from, for the record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    AniList,
    Wikidata,
    Tmdb,
}

/// A chain of sequels and spin-offs, or a whole universe in release order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    Chain,
    Universe,
}

/// One film, show or season in a franchise, by its providers' ids. The
/// ids are the providers' because a franchise is shared and kept apart from
/// Frog's catalogue: most of its entries are titles nobody here has opened.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// `movie` or `tv`, as Frog files it.
    pub kind: String,
    pub tmdb_id: Option<i64>,
    pub anilist_id: Option<i64>,
    /// The TMDB season an AniList season is, and its episodes there, so a
    /// season of a show TMDB keeps as one is watched or not on its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub season: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub episodes: Option<(i64, i64)>,
    pub name: String,
    pub poster_path: Option<String>,
    /// `YYYY-MM-DD`, or the year alone when that is all that is known.
    pub date: Option<String>,
    pub form: Form,
    pub role: Role,
    /// Its place in release order, from 1, extras included.
    #[serde(default)]
    pub release: usize,
    /// Its place in story order, from 1, when the franchise has one.
    #[serde(default)]
    pub story: Option<usize>,
    /// A few words beside the year: "Alternative telling".
    #[serde(default)]
    pub note: Option<String>,
    /// Its top-billed characters, folded (`facts::characters`): how a title's
    /// thread through a universe is found. Kept, never sent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub characters: Vec<String>,
    /// What Wikidata says follows it (`movie/299534`), for a thread's
    /// "continues in".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub followed_by: Vec<String>,
}

impl Entry {
    /// What makes two entries the same one: AniList's id for an AniList
    /// season (two seasons can be one TMDB show), else TMDB's.
    fn identity(&self) -> (Option<i64>, Option<i64>, String) {
        match self.anilist_id {
            Some(id) => (Some(id), None, String::new()),
            None => (None, self.tmdb_id, self.kind.clone()),
        }
    }

    /// The TMDB title it is, as `title_external` keys it: `movie/438631`.
    pub fn tmdb_key(&self) -> Option<String> {
        self.tmdb_id.map(|id| format!("{}/{id}", self.kind))
    }

    pub fn year(&self) -> Option<i32> {
        self.date.as_deref()?.get(..4)?.parse().ok()
    }
}

/// A book, manga or novel a franchise was made from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceWork {
    pub name: String,
    /// `manga`, `novel`, `light novel` or `book`.
    pub form: String,
    pub year: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anilist_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openlibrary_id: Option<i64>,
}

/// A franchise's order, as kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Franchise {
    pub name: String,
    pub origin: Origin,
    pub shape: Shape,
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub source_material: Vec<SourceWork>,
}

impl Franchise {
    /// Whether there is anything to put in order: a title with no sequel,
    /// prequel, spin-off or sibling has no watch order.
    pub fn is_franchise(&self) -> bool {
        self.entries.len() > 1
    }

    pub fn has_story_order(&self) -> bool {
        self.entries.iter().filter(|e| e.story.is_some()).count() > 1
    }
}

/// Entries in release order, each once, numbered: by day (a year alone sorts
/// first in its year, an unknown day last), then by name. A story order
/// given by hand is closed up so it runs 1, 2, 3 whatever was left out.
pub fn arrange(entries: Vec<Entry>) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::with_capacity(entries.len());
    for entry in entries {
        if !out.iter().any(|e| e.identity() == entry.identity()) {
            out.push(entry);
        }
    }
    out.sort_by(|a, b| {
        let day = |e: &Entry| (e.date.is_none(), e.date.clone().unwrap_or_default());
        day(a).cmp(&day(b)).then_with(|| a.name.cmp(&b.name))
    });
    for (i, entry) in out.iter_mut().enumerate() {
        entry.release = i + 1;
    }
    let mut storied: Vec<(usize, usize)> = out
        .iter()
        .enumerate()
        .filter_map(|(i, e)| e.story.map(|s| (s, i)))
        .collect();
    storied.sort();
    for (place, (_, i)) in storied.into_iter().enumerate() {
        out[i].story = Some(place + 1);
    }
    out
}

/// Which order to read entries in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Release,
    Story,
}

/// The entries' places in an order. Story order leaves out what has no
/// place in the story.
pub fn in_order(entries: &[Entry], order: Order) -> Vec<usize> {
    let mut places: Vec<(usize, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| match order {
            Order::Release => Some((e.release, i)),
            Order::Story => e.story.map(|s| (s, i)),
        })
        .collect();
    places.sort();
    places.into_iter().map(|(_, i)| i).collect()
}

/// Leave out what is not the main line, when spin-offs are not wanted.
pub fn main_only(order: &[usize], entries: &[Entry]) -> Vec<usize> {
    order
        .iter()
        .copied()
        .filter(|&i| entries[i].role.is_main())
        .collect()
}

/// The first main entry not watched yet, in that order: up next. Nothing
/// when everything is watched, or when nothing is: a franchise nobody has
/// started has no "next", only a start.
pub fn up_next(entries: &[Entry], order: &[usize], watched: &[bool]) -> Option<usize> {
    if !order.iter().any(|&i| watched[i]) {
        return None;
    }
    order
        .iter()
        .copied()
        .find(|&i| entries[i].role.is_main() && !watched[i])
}

/// A franchise's name from its main line's names: what they all start with,
/// on a word's edge ("Attack on Titan" from its seasons), else the first.
pub fn common_name(names: &[&str]) -> Option<String> {
    let first = *names.first()?;
    if names.len() == 1 {
        return Some(first.to_string());
    }
    let mut end = first.len();
    for name in &names[1..] {
        end = end.min(
            first
                .char_indices()
                .zip(name.chars())
                .find(|((_, a), b)| a != b)
                .map(|((i, _), _)| i)
                .unwrap_or(first.len().min(name.len())),
        );
    }
    let shared = &first[..end];
    // Only whole words, in every name: "Naruto" and "Naruto Shippuden" share
    // "Naruto", "Iron Man" and "Iron Mandate" only "Iron", "Bakemonogatari"
    // and "Nisemonogatari" nothing.
    let edge = |n: &str| {
        n.len() == end
            || n.get(end..)
                .is_some_and(|rest| rest.starts_with([' ', ':', '-', '(']))
    };
    let whole = if names.iter().all(|n| edge(n)) {
        shared
    } else {
        shared.rfind(' ').map(|i| &shared[..i]).unwrap_or("")
    };
    let trimmed = whole.trim_end_matches([' ', ':', '-', '–', '(']).trim();
    if trimmed.chars().count() >= 3 {
        Some(trimmed.to_string())
    } else {
        Some(first.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, date: &str, role: Role) -> Entry {
        Entry {
            kind: "movie".into(),
            tmdb_id: Some(
                name.bytes()
                    .fold(7i64, |a, b| (a * 31 + i64::from(b)) % 1_000_000_007),
            ),
            anilist_id: None,
            season: None,
            episodes: None,
            name: name.into(),
            poster_path: None,
            date: (!date.is_empty()).then(|| date.into()),
            form: Form::Film,
            role,
            release: 0,
            story: None,
            note: None,
            characters: Vec::new(),
            followed_by: Vec::new(),
        }
    }

    #[test]
    fn release_order_is_by_day_with_the_unknown_last() {
        let out = arrange(vec![
            entry("Dune: Part Three", "", Role::Main),
            entry("Dune: Part Two", "2024-02-27", Role::Main),
            entry("Dune", "2021-09-15", Role::Main),
            entry("Dune: Prophecy", "2024", Role::SpinOff),
        ]);
        let names: Vec<_> = out.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Dune",
                "Dune: Prophecy",
                "Dune: Part Two",
                "Dune: Part Three"
            ]
        );
        assert_eq!(out[3].release, 4);
    }

    #[test]
    fn an_entry_is_listed_once() {
        let a = entry("Dune", "2021-09-15", Role::Main);
        let out = arrange(vec![a.clone(), a]);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn story_order_closes_its_gaps_and_leaves_out_the_unplaced() {
        let mut a = entry("A New Hope", "1977-05-25", Role::Main);
        a.story = Some(9);
        let mut b = entry("The Phantom Menace", "1999-05-19", Role::Main);
        b.story = Some(1);
        let c = entry("Holiday Special", "1978-11-17", Role::Special);
        let out = arrange(vec![a, b, c]);
        let story = in_order(&out, Order::Story);
        let names: Vec<_> = story.iter().map(|&i| out[i].name.as_str()).collect();
        assert_eq!(names, ["The Phantom Menace", "A New Hope"]);
        assert_eq!(out[0].story, Some(2));
    }

    #[test]
    fn spin_offs_go_when_not_wanted() {
        let out = arrange(vec![
            entry("Dune", "2021-09-15", Role::Main),
            entry("Dune: Prophecy", "2024-11-17", Role::SpinOff),
            entry("Dune: Part Two", "2024-02-27", Role::Main),
        ]);
        let all = in_order(&out, Order::Release);
        assert_eq!(all.len(), 3);
        let main = main_only(&all, &out);
        assert!(main.iter().all(|&i| out[i].role == Role::Main));
        assert_eq!(main.len(), 2);
    }

    #[test]
    fn up_next_is_the_first_main_entry_not_watched() {
        let out = arrange(vec![
            entry("Dune", "2021-09-15", Role::Main),
            entry("Dune: Part Two", "2024-02-27", Role::Main),
            entry("Dune: Prophecy", "2024-11-17", Role::SpinOff),
            entry("Dune: Part Three", "2026-12-18", Role::Main),
        ]);
        let order = in_order(&out, Order::Release);
        // A spin-off unwatched is never what is next.
        let watched = [true, false, false, false];
        assert_eq!(up_next(&out, &order, &watched), Some(1));
        let watched = [true, true, false, false];
        assert_eq!(up_next(&out, &order, &watched), Some(3));
        assert_eq!(up_next(&out, &order, &[true; 4]), None);
        // Nothing watched: a start, not a next.
        assert_eq!(up_next(&out, &order, &[false; 4]), None);
    }

    #[test]
    fn a_name_is_what_the_main_line_shares_on_a_word() {
        let n = |names: &[&str]| common_name(names).unwrap();
        assert_eq!(
            n(&[
                "Attack on Titan",
                "Attack on Titan Season 2",
                "Attack on Titan: The Final Season"
            ]),
            "Attack on Titan"
        );
        assert_eq!(n(&["Bakemonogatari", "Nisemonogatari"]), "Bakemonogatari");
        assert_eq!(n(&["Naruto", "Naruto Shippuden"]), "Naruto");
        assert_eq!(n(&["Iron Man", "Iron Mandate"]), "Iron");
        assert_eq!(n(&["One Piece"]), "One Piece");
    }
}
