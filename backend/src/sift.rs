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
use crate::tmdb::models::{SearchItem, Source};

/// Words that only pornography is described with. Matched as whole words in
/// the name, the original name and the description. Each is chosen because no
/// film or show people watch uses it.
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
    "fetish",
    "fetishes",
    "lewd",
    "perverted",
    "gangbang",
    "creampie",
    "bukkake",
    "blowjob",
    "cumshot",
];

/// Phrases of more than one word that only pornography uses, in the folded text.
const PORN_PHRASES: &[&str] = &[
    "hard sex",
    "big ass",
    "big tits",
    "adult video",
    "av idol",
    "av actress",
];

/// Japanese, Chinese and Korean terms that only adult video uses. Those
/// languages write no spaces, so these are found inside the text, as written:
/// folding would take the marks off kana. エロ is not here, because
/// Eromanga Sensei is an anime people watch.
const PORN_CJK: &[&str] = &[
    "中出し",
    "痴漢",
    "痴女",
    "人妻",
    "熟女",
    "巨乳",
    "爆乳",
    "美乳",
    "素人",
    "無修正",
    "寝取",
    "凌辱",
    "陵辱",
    "調教",
    "淫",
    "デカマラ",
    "肉弾",
    "av女優",
    "セックス",
    "섹스",
    "야동",
    "成人影片",
    "色情",
];

/// Words that mean pornography only on a title nobody has rated: an erotic
/// thriller people have seen keeps its place, and so do Sex Education and
/// Kick-Ass.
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
    "sex",
    "sexual",
    "horny",
    "ass",
    "busty",
    "boobs",
    "tits",
    "slut",
    "sluts",
    "slutty",
    "whore",
    "whores",
    "fuck",
    "fucked",
    "fucking",
    "orgy",
    "incest",
    "uncensored",
    "bdsm",
];

/// Whether `text` says outright that it is pornography, whoever rated it.
pub fn explicit(text: &str) -> bool {
    let words = text::words(text);
    if words.iter().any(|w| PORN.contains(&w.as_str())) {
        return true;
    }
    let joined = words.join(" ");
    if PORN_PHRASES.iter().any(|p| contains_phrase(&joined, p)) {
        return true;
    }
    let lower = text.to_lowercase();
    PORN_CJK.iter().any(|t| lower.contains(t))
}

/// `phrase` as whole words inside `joined`, words separated by one space.
fn contains_phrase(joined: &str, phrase: &str) -> bool {
    format!(" {joined} ").contains(&format!(" {phrase} "))
}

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

/// Whether a title is pornography by its words: [`explicit`] in its name or
/// description, or a risqué word on one hardly anyone has rated. Every list a
/// provider feeds goes through this, not only search: a person's credits,
/// recommendations, and Frog's own catalogue.
pub fn adult(item: &SearchItem) -> bool {
    match item.source() {
        // AniList marks its adult titles, and those never become an item
        // (`SearchItem::from_value`). Its words are not evidence: The
        // Hentai Prince and the Stony Cat is a school comedy.
        Source::AniList => return false,
        // Metron counts no readers, so a risqué word says nothing about a
        // comic there: Sex Criminals is one of Image's best known.
        Source::Metron => return explicit(&item.name),
        Source::Tmdb | Source::OpenLibrary | Source::Hardcover => {}
    }
    if explicit(&item.name) || item.overview.as_deref().is_some_and(explicit) {
        return true;
    }
    if item.vote_count.unwrap_or(0) >= UNSEEN_VOTES {
        return false;
    }
    let mut said = text::words(&item.name);
    if let Some(about) = &item.overview {
        said.extend(text::words(about));
    }
    said.iter().any(|w| RISQUE.contains(&w.as_str()))
}

/// Whether a result is worth showing for `typed`, the words searched.
/// TMDB's adult titles and anything [`explicit`] in its original name never
/// get this far: `SearchItem::from_value` drops them.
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
    if adult(item) {
        return false;
    }
    let votes = item.vote_count.unwrap_or(0);
    let unseen = votes < UNSEEN_VOTES;
    match item.source() {
        Source::Tmdb => keep_screen(item, typed, &said, votes, unseen, has(UPLOAD)),
        Source::OpenLibrary => keep_book(item, typed),
        // A manga's banner is not its cover; without one it is a blank card.
        // How well read a book is at Hardcover is `hardcover::as_item`'s
        // and `ranking::without_little_read`'s to weigh.
        Source::AniList | Source::Hardcover | Source::Metron => item.poster_path.is_some(),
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

/// Words a name is not found by: typed or not, they decide nothing.
const SMALL_WORDS: [&str; 6] = ["a", "an", "and", "of", "the", "to"];

/// Whether a book answers what was typed: every word of it is in the book's
/// name or its authors' names ("dune herbert", "rowling"), the last one
/// perhaps still being typed, or in the name of a series it is part of.
fn book_answers(item: &SearchItem, typed: &[String]) -> bool {
    if text::closeness(&item.name, typed) <= Closeness::AllWords {
        return true;
    }
    // A book of the series named: "mistborn", *The Well of Ascension*.
    if item
        .series
        .iter()
        .any(|s| text::closeness(&s.name, typed) <= Closeness::AllWords)
    {
        return true;
    }
    let mut said = text::words(&item.name);
    for author in &item.authors {
        said.extend(text::words(author));
    }
    let wanted: Vec<&String> = typed
        .iter()
        .filter(|w| !SMALL_WORDS.contains(&w.as_str()))
        .collect();
    let Some((last, whole)) = wanted.split_last() else {
        return false;
    };
    whole.iter().all(|w| said.contains(w)) && said.iter().any(|s| s.starts_with(last.as_str()))
}

/// Open Library answers a name with anything that holds one of its words
/// anywhere, the best known first: "project hail mary" brought Othello,
/// King Lear and two study guides after the book itself. So only the books
/// that answer the words stay (`book_answers`), and whatever is on the
/// bookshelf already. When none does (a name misspelt, which Open Library
/// still understood), its own answer stands as it came.
pub fn books_named(items: &mut Vec<SearchItem>, term: &str) {
    let typed = text::words(term);
    if !items.iter().any(|i| book_answers(i, &typed)) {
        return;
    }
    items.retain(|i| i.in_library.is_some() || book_answers(i, &typed));
}

/// Hardcover forgives a misspelt name, and also answers one it does not
/// know with books that share a word or two: "golden kamuy" listed samurai
/// histories and "blue lock" unrelated anthologies. A book stays when each
/// word typed (small words aside) is in its name, its authors' or its
/// series', or near enough to one to be a slip ("the hobit"), the last one
/// perhaps still being typed; and whatever is on the bookshelf. A manga or a
/// light novel among them is AniList's card for a book that answered under
/// another name ("Another MONSTER" is "Mou Hitotsu no MONSTER"), and stays.
pub fn books_close(items: &mut Vec<SearchItem>, term: &str) {
    let typed = text::words(term);
    // A number ("harry potter 1") is a place in a series, rarely in a name.
    let wanted: Vec<&String> = typed
        .iter()
        .filter(|w| !SMALL_WORDS.contains(&w.as_str()) && !w.chars().all(|c| c.is_ascii_digit()))
        .collect();
    if wanted.is_empty() {
        return;
    }
    items.retain(|i| {
        if i.in_library.is_some() || i.kind == "manga" {
            return true;
        }
        let mut named = text::words(&i.name);
        for series in &i.series {
            named.extend(text::words(&series.name));
        }
        let by: Vec<String> = i.authors.iter().flat_map(|a| text::words(a)).collect();
        wanted.iter().enumerate().all(|(at, w)| {
            let last = at + 1 == wanted.len();
            let holds = |words: &[String]| {
                words.iter().any(|s| {
                    s == *w
                        || (last && s.starts_with(w.as_str()))
                        || crate::openlibrary::index::near(w, s)
                })
            };
            // An initial answers only in the name: "x men" found books by
            // Bandy X. Lee and Lara X. Lust.
            holds(&named) || (w.chars().count() >= 3 && holds(&by))
        })
    });
}

/// Whether any book in a list answers the words typed (`book_answers`).
/// When none does, the words are likely misspelt.
pub fn any_book_answers(items: &[SearchItem], term: &str) -> bool {
    let typed = text::words(term);
    items.iter().any(|i| book_answers(i, &typed))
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
            hardcover_id: None,
            metron_id: None,
            hardcover_series_id: None,
            authors: Vec::new(),
            left_out: None,
            novel: false,
            maybe_anilists: false,
            around: false,
            series: Vec::new(),
            rank: None,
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
            anime: false,
            countries: Vec::new(),
            format: None,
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
    fn what_slipped_into_a_search_for_big_goes() {
        // The first two came up for "big" on the live site.
        for name in [
            "Ultra Hard Sex Unleashed! Aimi Yoshikawa",
            "Lewd Fetish: Peverted Big Ass",
            // And this one for "hot".
            "Hot Sluts",
        ] {
            let found = SearchItem {
                vote_count: Some(3),
                ..item("movie", name)
            };
            assert!(!keep(&found, &typed("big")), "{name}");
        }
    }

    #[test]
    fn adult_video_in_japanese_goes() {
        assert!(explicit("黒人デカマラ肉弾FUCK 吉川あいみ"));
        assert!(explicit("人妻の秘密"));
        assert!(!explicit("エロマンガ先生"));
        assert!(!explicit("千と千尋の神隠し"));
        assert!(!explicit("僕のヒーローアカデミア"));
    }

    #[test]
    fn films_people_watch_stay_whatever_they_are_called() {
        for (name, votes) in [
            ("Sex Education", 9000),
            ("Kick-Ass", 12000),
            ("Michael Bolton's Big, Sexy Valentine's Day Special", 150),
            ("Big", 4290),
            ("Hot Fuzz", 8000),
            ("The Pervert's Guide to Cinema", 400),
            ("Eromanga Sensei", 600),
        ] {
            let film = SearchItem {
                vote_count: Some(votes),
                ..item("movie", name)
            };
            assert!(keep(&film, &typed(name)), "{name}");
        }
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
    fn hardcovers_books_stay_only_near_the_words() {
        let by = |name: &str, author: &str| SearchItem {
            authors: vec![author.into()],
            ..item("book", name)
        };
        let names = |books: &[SearchItem]| books.iter().map(|b| b.name.clone()).collect::<Vec<_>>();
        let mut found = vec![
            by("The Golden Kill", "Marc Olden"),
            by(
                "Samurai Wisdom Stories: Tales from the Golden Age of Bushido",
                "Pascal Fauliot",
            ),
        ];
        books_close(&mut found, "golden kamuy");
        assert!(found.is_empty());
        // A slip is still the book, and an author's name answers.
        let mut found = vec![by("The Hobbit", "J.R.R. Tolkien"), by("Habits", "Someone")];
        books_close(&mut found, "the hobit");
        assert_eq!(names(&found), ["The Hobbit"]);
        let mut found = vec![by(
            "Harry Potter and the Philosopher's Stone",
            "J.K. Rowling",
        )];
        books_close(&mut found, "rowlin");
        assert_eq!(found.len(), 1);
        let mut found = vec![
            by("The Dangerous Case of Donald Trump", "Bandy X. Lee"),
            by("Desperate Love: A Survival Romance For Men", "Lara X. Lust"),
        ];
        books_close(&mut found, "x-men");
        assert!(found.is_empty());
    }

    #[test]
    fn a_book_search_keeps_what_answers_the_words() {
        let by = |name: &str, author: &str| SearchItem {
            authors: vec![author.into()],
            ..item("book", name)
        };
        let names = |books: &[SearchItem]| books.iter().map(|b| b.name.clone()).collect::<Vec<_>>();

        let mut found = vec![
            by("Project Hail Mary", "Andy Weir"),
            by("Othello", "William Shakespeare"),
            by("Study Guide: The Other Wes Moore", "SuperSummary"),
        ];
        books_named(&mut found, "project hail mary");
        assert_eq!(names(&found), ["Project Hail Mary"]);

        // An author's name answers, alone or beside the book's.
        let mut found = vec![
            by("Dune", "Frank Herbert"),
            by("Dune: House Atreides", "Brian Herbert"),
            by("The Sands of Time", "Sidney Sheldon"),
        ];
        books_named(&mut found, "dune frank herbert");
        assert_eq!(names(&found), ["Dune"]);
        let mut found = vec![by("Dune", "Frank Herbert"), by("Emma", "Jane Austen")];
        books_named(&mut found, "herb");
        assert_eq!(names(&found), ["Dune"]);

        // Small words decide nothing, and a book on the shelf always stays.
        let mut found = vec![
            by("Hobbit", "J. R. R. Tolkien"),
            SearchItem {
                in_library: Some("planned".into()),
                ..by("Emma", "Jane Austen")
            },
        ];
        books_named(&mut found, "the hobbit");
        assert_eq!(names(&found), ["Hobbit", "Emma"]);

        // Nothing answers a misspelt name: Open Library's own answer stands.
        let mut found = vec![by("Project Hail Mary", "Andy Weir")];
        books_named(&mut found, "projekt hale mary");
        assert_eq!(found.len(), 1);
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
