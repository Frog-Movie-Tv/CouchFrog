//! What a search leaves out. TMDB, AniList and Open Library each list what
//! anyone has ever added to them: uploads that were only ever on YouTube,
//! a film made at home with no picture and no word about it, pornography that
//! slipped past the providers' own adult switch, a book that one person
//! entered once. Search shows what someone could plausibly be looking for;
//! these go before ranking.
//!
//! The decision is `keep`, on one result and what was typed, so it is tested
//! without a provider. A title already in the account's library never comes
//! through here: search adds those from Frog's own catalogue.

use chrono::{Datelike, Utc};

use crate::text::{self, Closeness};
use crate::tmdb::models::SearchItem;

/// Words that only pornography is described with. Matched as whole words in
/// the name and the description.
const PORN: &[&str] = &[
    "porn",
    "porno",
    "pornographic",
    "pornography",
    "xxx",
    "hentai",
    "softcore",
    "hardcore",
    "onlyfans",
    "jav",
    "milf",
    "camgirl",
];

/// Words that mean pornography only on a title nobody has rated: an erotic
/// thriller people have seen keeps its place.
const RISQUE: &[&str] = &[
    "erotic",
    "erotica",
    "erotique",
    "sensual",
    "nude",
    "nudity",
    "naked",
    "lust",
    "seduction",
    "sexy",
    "stripper",
    "gravure",
];

/// Words that describe a video someone uploaded rather than a film or show.
const UPLOAD: &[&str] = &[
    "youtube",
    "vlog",
    "vlogger",
    "youtuber",
    "tiktok",
    "twitch",
    "livestream",
    "unboxing",
    "gameplay",
    "walkthrough",
    "playthrough",
    "podcast",
    "reaction",
];

/// Phrases of more than one word, checked in the folded text.
const UPLOAD_PHRASES: &[&str] = &[
    "short film",
    "student film",
    "fan film",
    "music video",
    "lets play",
    "let s play",
    "home video",
    "made by me",
    "my first film",
];

/// Under this many ratings a title is one hardly anyone has seen.
const UNSEEN_VOTES: i64 = 20;

/// Whether a result is worth showing for `typed`, the words searched.
pub fn keep(item: &SearchItem, typed: &[String]) -> bool {
    // A card with no picture at all is never the one meant, and a wall of
    // empty cards looks broken.
    if item.poster_path.is_none() && item.backdrop_path.is_none() {
        return false;
    }
    let mut said = text::words(&item.name);
    if let Some(about) = &item.overview {
        said.extend(text::words(about));
    }
    let has = |list: &[&str]| said.iter().any(|w| list.contains(&w.as_str()));
    if has(PORN) {
        return false;
    }
    let votes = item.vote_count.unwrap_or(0);
    let unseen = votes < UNSEEN_VOTES;
    if unseen && has(RISQUE) {
        return false;
    }
    match item.kind.as_str() {
        "movie" | "tv" => keep_screen(item, typed, &said, votes, unseen, has(UPLOAD)),
        "book" => keep_book(item, typed),
        // A manga's banner is not its cover; without one it is a blank card.
        _ => item.poster_path.is_some(),
    }
}

fn keep_screen(
    item: &SearchItem,
    typed: &[String],
    said: &[String],
    votes: i64,
    unseen: bool,
    upload: bool,
) -> bool {
    let joined = said.join(" ");
    if unseen && (upload || UPLOAD_PHRASES.iter().any(|p| joined.contains(p))) {
        return false;
    }
    let described = item
        .overview
        .as_deref()
        .is_some_and(|o| !o.trim().is_empty());
    let popularity = item.popularity.unwrap_or(0.0);
    let ahead = item.year.is_some_and(|y| y >= Utc::now().year());
    // Nobody has rated it, TMDB hardly sees it looked at, and it is not
    // still to come: an upload, or a film made for friends.
    if votes == 0 && !described && !ahead {
        return false;
    }
    if votes < 3 && popularity < 1.0 && !ahead {
        // Unless it is exactly the name typed and says what it is.
        return described
            && item.poster_path.is_some()
            && text::closeness(&item.name, typed) == Closeness::Exact;
    }
    true
}

/// A book with no picture is already gone; one that nobody has logged,
/// rated or printed twice is someone's own upload unless it was named.
fn keep_book(item: &SearchItem, typed: &[String]) -> bool {
    if item.poster_path.is_none() {
        return false;
    }
    let read = item.popularity.unwrap_or(0.0);
    let rated = item.vote_count.unwrap_or(0);
    read >= 2.0 || rated > 0 || text::closeness(&item.name, typed) == Closeness::Exact
}

/// `keep` over a list, for a search by name.
pub fn sift(items: &mut Vec<SearchItem>, term: &str) {
    let typed = text::words(term);
    items.retain(|i| keep(i, &typed));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: &str, name: &str) -> SearchItem {
        SearchItem {
            kind: kind.into(),
            tmdb_id: Some(1),
            anilist_id: None,
            openlibrary_id: None,
            authors: Vec::new(),
            id: None,
            name: name.into(),
            poster_path: Some("/p.jpg".into()),
            backdrop_path: None,
            year: Some(2010),
            overview: Some("A heist goes wrong.".into()),
            vote: Some(7.0),
            popularity: Some(30.0),
            vote_count: Some(800),
            genre_ids: vec![80],
            in_library: None,
        }
    }

    fn typed(s: &str) -> Vec<String> {
        text::words(s)
    }

    #[test]
    fn a_known_film_stays() {
        assert!(keep(&item("movie", "Heat"), &typed("heat")));
    }

    #[test]
    fn nothing_to_look_at_goes() {
        let bare = SearchItem {
            poster_path: None,
            ..item("movie", "Heat")
        };
        assert!(!keep(&bare, &typed("heat")));
        let backdrop_only = SearchItem {
            poster_path: None,
            backdrop_path: Some("/b.jpg".into()),
            ..item("movie", "Heat")
        };
        assert!(keep(&backdrop_only, &typed("heat")));
    }

    #[test]
    fn pornography_goes_however_rated() {
        let blunt = SearchItem {
            overview: Some("An XXX parody.".into()),
            ..item("movie", "Heat")
        };
        assert!(!keep(&blunt, &typed("heat")));
    }

    #[test]
    fn a_risque_word_counts_only_on_what_nobody_rated() {
        let seen = SearchItem {
            overview: Some("An erotic thriller in San Francisco.".into()),
            ..item("movie", "Basic Instinct")
        };
        assert!(keep(&seen, &typed("basic instinct")));
        let unseen = SearchItem {
            vote_count: Some(2),
            ..seen
        };
        assert!(!keep(&unseen, &typed("basic instinct")));
    }

    #[test]
    fn an_upload_goes() {
        let vlog = SearchItem {
            overview: Some("My trip to Rome, from my YouTube channel.".into()),
            vote_count: Some(1),
            popularity: Some(0.6),
            ..item("movie", "Rome")
        };
        assert!(!keep(&vlog, &typed("rome")));
        let short = SearchItem {
            overview: Some("A short film about two friends.".into()),
            vote_count: Some(4),
            popularity: Some(2.0),
            ..item("movie", "Two")
        };
        assert!(!keep(&short, &typed("two")));
    }

    #[test]
    fn a_film_nobody_rated_or_described_goes() {
        let blank = SearchItem {
            overview: Some(String::new()),
            vote_count: Some(0),
            popularity: Some(5.0),
            ..item("movie", "Rome")
        };
        assert!(!keep(&blank, &typed("rome")));
    }

    #[test]
    fn a_quiet_film_named_exactly_stays() {
        let quiet = SearchItem {
            vote_count: Some(1),
            popularity: Some(0.4),
            ..item("movie", "The Quiet Field")
        };
        assert!(keep(&quiet, &typed("the quiet field")));
        assert!(!keep(&quiet, &typed("quiet")));
    }

    #[test]
    fn a_film_still_to_come_needs_no_ratings() {
        let ahead = SearchItem {
            vote_count: Some(0),
            popularity: Some(0.5),
            year: Some(Utc::now().year() + 1),
            ..item("movie", "Avengers: Secret Wars")
        };
        assert!(keep(&ahead, &typed("avengers")));
    }

    #[test]
    fn a_book_needs_a_cover_and_a_reader() {
        let book = SearchItem {
            vote_count: Some(0),
            popularity: Some(0.0),
            overview: None,
            ..item("book", "Notes From My Garden")
        };
        assert!(!keep(&book, &typed("garden")));
        assert!(keep(&book, &typed("notes from my garden")));
        let read = SearchItem {
            popularity: Some(140.0),
            ..book.clone()
        };
        assert!(keep(&read, &typed("garden")));
        let coverless = SearchItem {
            poster_path: None,
            ..read
        };
        assert!(!keep(&coverless, &typed("garden")));
    }

    #[test]
    fn a_manga_needs_its_cover() {
        let manga = SearchItem {
            vote_count: None,
            overview: None,
            ..item("manga", "Berserk")
        };
        assert!(keep(&manga, &typed("berserk")));
        let bare = SearchItem {
            poster_path: None,
            ..manga
        };
        assert!(!keep(&bare, &typed("berserk")));
    }
}
