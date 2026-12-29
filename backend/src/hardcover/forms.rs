//! What form a Hardcover book is in: a book to read, a comic, or manga.
//!
//! Books search lists only the first. Comics are Metron's (`crate::metron`)
//! and manga AniList's; Hardcover's manga editions show only on the manga's
//! own page (`crate::volumes`), never in a search.
//!
//! Hardcover has no one mark for either. Asked on 2026-12-20 and again on
//! 2026-12-21 about Invincible, Batman, Saga, Ultimate Spider-Man, One Piece,
//! Berserk and Vagabond:
//!
//! - Its category "Graphic Novel" (`book_category_id` 4) is right when set
//!   and often is not: *Batman, Vol. 1: I Am Gotham*, every *Ultimate
//!   Spider-Man* collection and *Vagabond (Omnibus), Vol. 11* are plain
//!   "Book" (1).
//! - Its genres "Comics", "Graphic Novels", "Comics & Graphic Novels" and
//!   "Manga" cover most of those, and miss records nobody tagged: German
//!   and Portuguese printings of One Piece carry no genre at all, and
//!   Marvel's collections only their series, "… (Collected Editions)".
//!
//! So the search is narrowed by both (`BOOKS_ONLY`), and each hit is read
//! again (`is_book`): by its genres, its series names and who made it.
//! What is left that is still a manga's volume is caught by its name
//! against AniList's manga (`quality::books_without_manga`).

use serde_json::Value;

use crate::text;

/// What Hardcover's book search is narrowed to (a Typesense filter): not
/// filed as a graphic novel or a light novel. Genres are read here instead
/// (`kind`), never in the filter: readers file famous novels under
/// "Comics" too (The Giver, Sapiens, Goodnight Moon, all lost to a genre
/// filter in 2026-12), and `kind` keeps a book with an audiobook and
/// nobody who drew it as prose.
pub const BOOKS_ONLY: &str = "book_category_id:!=[4,10]";

/// The other side of `BOOKS_ONLY`: what Hardcover files as graphic or
/// light novels. Asked beside a book search, its series say which books
/// belong to a comic: Hardcover files Saga's third volume and Maus II as
/// plain books and their series' other volumes as graphic novels.
pub const DRAWN_ONLY: &str = "book_category_id:=[4,10]";

/// Hardcover's category for a plain book, for a graphic novel, and for a
/// light novel.
const BOOK: i64 = 1;
pub const GRAPHIC_NOVEL: i64 = 4;
const LIGHT_NOVEL: i64 = 10;

/// A search hit as the rules read it, whatever shape Hardcover sends.
#[derive(Debug, Default, Clone)]
pub struct Hit<'a> {
    /// Its name, and the names of the series it is in.
    pub names: Vec<&'a str>,
    /// Its genres and tags.
    pub genres: Vec<&'a str>,
    /// Hardcover's `book_category_id`.
    pub category: Option<i64>,
    /// What its contributors did: "Author", "Illustrator", "Inker".
    pub roles: Vec<&'a str>,
    pub audiobook: bool,
}

/// What a hit is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Comic,
    /// Manga, manhwa, manhua or a light novel: AniList's to list.
    Manga,
    /// A book of words.
    Prose,
}

fn strings(v: &Value) -> impl Iterator<Item = &str> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str)
}

/// A search document as a `Hit`.
pub fn hit(doc: &Value) -> Hit<'_> {
    Hit {
        names: doc["title"]
            .as_str()
            .into_iter()
            .chain(strings(&doc["series_names"]))
            .chain(doc["featured_series"]["series"]["name"].as_str())
            .collect(),
        genres: strings(&doc["genres"])
            .chain(strings(&doc["tags"]))
            .collect(),
        category: doc["book_category_id"].as_i64(),
        roles: strings(&doc["contribution_types"]).collect(),
        audiobook: doc["has_audiobook"].as_bool() == Some(true),
    }
}

/// Words that say manga: the three that name the form, then the ones
/// Hardcover's readers tag a manga's audience with.
const MANGA_WORDS: [&str; 9] = [
    "manga", "manhwa", "manhua", "seinen", "shonen", "shounen", "shojo", "shoujo", "josei",
];

/// Whether words hold "light novel".
fn light_novel(words: &[String]) -> bool {
    words
        .windows(2)
        .any(|w| w[0] == "light" && matches!(w[1].as_str(), "novel" | "novels"))
}

/// Whether a genre or tag files a book as manga: it starts with one of
/// the words ("Manga", "Manga/fumetti", "Seinen"), or says light novel.
/// A word further in does not count: readers shelve whatever they like
/// under "Anime & Manga".
fn filed_as_manga(genre: &str) -> bool {
    let words = text::words(genre);
    words
        .first()
        .is_some_and(|w| MANGA_WORDS.contains(&w.as_str()))
        || light_novel(&words)
}

/// Whether a name says manga: "So I'm a Spider, So What? Manga, Vol. 1",
/// the series "Lycoris Recoil (Manga)", "… (Light Novel)". Only the words
/// that name the form: "Shonen Knife" is a band.
fn named_as_manga(name: &str) -> bool {
    let words = text::words(name);
    words.iter().any(|w| MANGA_WORDS[..3].contains(&w.as_str())) || light_novel(&words)
}

/// What a contributor to a comic does that nobody does for a novel.
const DRAWN: [&str; 9] = [
    "art",
    "draw",
    "illustrat",
    "pencil",
    "ink",
    "color",
    "colour",
    "letter",
    "cartoon",
];

/// Roles only a comic credits: a picture book has an illustrator, never a
/// penciller, an inker, a colourist or a letterer.
const COMICS_ONLY: [&str; 5] = ["pencil", "ink", "color", "colour", "letter"];

/// A name with an issue's number after it: "Watchmen #4: Watchmaker",
/// "Saga #01", "Batman #1 (2016)". Hardcover keeps a novel's place in its
/// series apart from its name, so a number after "#" that ends the name or
/// comes before a colon or a bracket is a comic's single issue. "The #1
/// Ladies' Detective Agency" goes on with words and is a name.
pub fn issue_named(name: &str) -> bool {
    let mut rest = name;
    while let Some(at) = rest.find('#') {
        let before = &rest[..at];
        rest = &rest[at + 1..];
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 || before.trim().is_empty() {
            continue;
        }
        let after = rest[digits..].trim_start();
        if after.is_empty() || after.starts_with([':', '(', '-', '\u{2013}']) {
            return true;
        }
    }
    false
}

/// Whether credits as Hardcover words them ("Writer", "Artist",
/// "Colorist") are a comic's: a penciller, inker, colourist or letterer, or
/// an artist beside a writer on a book with no audiobook. A novel's
/// pictures are its illustrator's.
pub fn drawn_credits(roles: &[&str], audiobook: bool) -> bool {
    let roles: Vec<String> = roles.iter().map(|r| r.to_lowercase()).collect();
    roles
        .iter()
        .any(|r| COMICS_ONLY.iter().any(|c| r.contains(c)))
        || (!audiobook && roles.iter().any(|r| r == "artist"))
}

/// Words in a series' name that say it is a comic's printing: Hardcover
/// files Marvel's and DC's under "… (Collected Editions)" and "… (Single
/// Issues)", and Viz's under "… (VIZBIG Edition)".
const PRINTINGS: [&str; 9] = [
    "comics",
    "absolute edition",
    "collected editions",
    "single issues",
    "trade paperbacks",
    "omnibus",
    "vizbig",
    "3 in 1",
    "2 in 1",
];

/// How a volume of a series is told, by pictures or by words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Told {
    Drawn,
    Written,
}

/// What one volume says of how it is told: its category, else its name
/// ("Accel World, Vol. 1 (light novel)"), else a light novel's genre.
fn volume_told(book: &Value) -> Option<Told> {
    let words = text::words(book["title"].as_str().unwrap_or(""));
    if words.windows(2).any(|w| w[0] == "light" && w[1] == "novel") {
        return Some(Told::Written);
    }
    match book["book_category_id"].as_i64() {
        Some(GRAPHIC_NOVEL) => Some(Told::Drawn),
        Some(LIGHT_NOVEL) => Some(Told::Written),
        _ => genres_of(book)
            .iter()
            .any(|g| g.contains("light novel"))
            .then_some(Told::Written),
    }
}

/// A book's genres, in small letters.
fn genres_of(book: &Value) -> Vec<String> {
    book["cached_tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t["tag"].as_str())
        .map(str::to_lowercase)
        .collect()
}

/// Whether a volume credits an illustrator beside its author, as a light
/// novel does and a manga may.
fn illustrated(book: &Value) -> bool {
    book["cached_contributors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["contribution"].as_str())
        .any(|role| role.eq_ignore_ascii_case("illustrator"))
}

/// How a series is told (`SERIES_SETS`' answer), from its volumes: a light
/// novel and the manga drawn from it share a name and an author. A third of
/// them saying so is enough, since most of Hardcover's volumes say nothing;
/// a comics genre alone, which readers give light novels as well, decides
/// only where no volume says it is written. Pure.
pub fn series_told(series: &Value) -> Option<Told> {
    let books: Vec<&Value> = series["books"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| &e["book"])
        .collect();
    let count = |told: Told| {
        books
            .iter()
            .filter(|b| volume_told(b) == Some(told))
            .count()
    };
    let (drawn, written) = (count(Told::Drawn), count(Told::Written));
    if written > drawn && written * 3 >= books.len() {
        return Some(Told::Written);
    }
    let comics = books
        .iter()
        .filter(|b| {
            genres_of(b)
                .iter()
                .any(|g| ["manga", "comic", "graphic"].iter().any(|w| g.contains(w)))
        })
        .count();
    (drawn > written || (written == 0 && comics > 0 && comics * 2 >= books.len()))
        .then_some(Told::Drawn)
}

/// Whether a series told as drawn may be a novel's: no volume is filed as a
/// comic, only its readers' genres say so, and a third of them credit an
/// illustrator. Killing Slimes' novels are under Comics. Pure.
fn may_be_written(series: &Value) -> bool {
    let books: Vec<&Value> = series["books"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| &e["book"])
        .collect();
    let pictures = books.iter().filter(|b| illustrated(b)).count();
    pictures * 3 >= books.len() && !books.iter().any(|b| volume_told(b) == Some(Told::Drawn))
}

/// Whether an entry of a manga's series is a book of words beside it: filed
/// as a plain book, before the first volume or between two, where the volumes
/// are filed as comics. Death Note's place 0 is a novel of the film.
fn beside_it(entry: &Value) -> bool {
    entry["book"]["book_category_id"].as_i64() == Some(BOOK)
        && entry["position"]
            .as_f64()
            .is_some_and(|p| p < 1.0 || p.fract() != 0.0)
}

/// Series without those told the other way than `told`, and the ones that
/// stay without any volume that says it is. Pure.
pub fn told_as(data: &Value, told: Told) -> Value {
    let mut data = data.clone();
    if let Some(series) = data["series"].as_array_mut() {
        series.retain(|s| {
            series_told(s).is_none_or(|t| t == told) || (told == Told::Written && may_be_written(s))
        });
        for books in series.iter_mut().filter_map(|s| s["books"].as_array_mut()) {
            books.retain(|e| volume_told(&e["book"]).is_none_or(|t| t == told));
            let comics = books
                .iter()
                .filter(|e| e["book"]["book_category_id"].as_i64() == Some(GRAPHIC_NOVEL))
                .count();
            if told == Told::Drawn && comics * 2 > books.len() {
                books.retain(|e| !beside_it(e));
            }
        }
    }
    data
}

/// Whether a hit is a novel, whatever its genres say: its name says so
/// ("All You Need Is Kill (Novel)"), or it credits whoever thought of the
/// story apart from its author and nobody who drew it (*One Piece: Ace's
/// Story*, "Eiichiro Oda, Original Concept"). Readers file a novel made
/// from a manga under "Manga" and "Comics", so its genres say nothing.
pub fn novel(hit: &Hit<'_>) -> bool {
    if matches!(hit.category, Some(GRAPHIC_NOVEL | LIGHT_NOVEL))
        || hit.names.iter().any(|n| named_as_manga(n))
        || drawn_credits(&hit.roles, hit.audiobook)
    {
        return false;
    }
    let says_so = hit.names.first().is_some_and(|n| {
        let words = text::words(n);
        words.last().is_some_and(|w| w == "novel")
            && !words.iter().any(|w| w == "graphic" || w == "visual")
    });
    let roles: Vec<String> = hit.roles.iter().map(|r| r.to_lowercase()).collect();
    let has = |wanted: &[&str]| roles.iter().any(|r| wanted.contains(&r.as_str()));
    says_so
        || (has(&["author", "writer"])
            && has(&[
                "original concept",
                "original story",
                "original creator",
                "draft writer",
            ])
            && !roles
                .iter()
                .any(|r| r.contains("illustrat") || r.contains("art")))
}

/// What a hit is. Pure.
///
/// A novel made from a manga first (`novel`), whose genres are the manga's.
/// Then manga, since it carries the comics marks too. Then the category
/// decides when it says graphic novel. A comics genre alone decides unless
/// the book has an audiobook and nobody drew it: that is a novel filed
/// under "Comics" (Lem's *The Invincible*). Last, what the genres miss: a
/// series named as a comic's printing, or a penciller, inker, colourist or
/// letterer among its makers.
pub fn kind(hit: &Hit<'_>) -> Kind {
    if novel(hit) || misfiled(hit) {
        return Kind::Prose;
    }
    if hit.category == Some(LIGHT_NOVEL)
        || hit.genres.iter().any(|g| filed_as_manga(g))
        || hit.names.iter().any(|n| named_as_manga(n))
    {
        return Kind::Manga;
    }
    if hit.category == Some(GRAPHIC_NOVEL) {
        return Kind::Comic;
    }
    if hit.names.first().is_some_and(|n| issue_named(n)) || drawn_credits(&hit.roles, hit.audiobook)
    {
        return Kind::Comic;
    }
    let roles: Vec<String> = hit.roles.iter().map(|r| r.to_lowercase()).collect();
    let printed_as_comic = hit.names.iter().skip(1).any(|n| {
        let spaced = format!(" {} ", text::words(n).join(" "));
        PRINTINGS.iter().any(|p| spaced.contains(&format!(" {p} ")))
    });
    if printed_as_comic
        || roles
            .iter()
            .any(|r| COMICS_ONLY.iter().any(|c| r.contains(c)))
    {
        return Kind::Comic;
    }
    let filed = hit.genres.iter().any(|g| {
        let g = g.to_lowercase();
        g.contains("comic") || g.contains("graphic novel")
    });
    if !filed {
        return Kind::Prose;
    }
    // A picture book has an illustrator and an audiobook (Goodnight Moon,
    // which readers also file under "Comics"); a comic's artist draws it.
    let drawn = roles
        .iter()
        .any(|r| DRAWN.iter().any(|d| r.contains(d)) && !r.contains("illustrat"));
    if hit.audiobook && !drawn {
        Kind::Prose
    } else {
        Kind::Comic
    }
}

/// Whether a novel is filed as a graphic novel by mistake: it is read aloud,
/// stands alone, credits nobody who drew it, and not one reader's genre says
/// comic. Gaiman's *Stardust* is, and was in neither Books nor Comics.
fn misfiled(hit: &Hit<'_>) -> bool {
    let comic = |g: &&str| {
        let g = g.to_lowercase();
        ["comic", "graphic", "manga", "superhero"]
            .iter()
            .any(|w| g.contains(w))
    };
    let drawn = hit.roles.iter().any(|r| {
        let r = r.to_lowercase();
        r.contains("illustrat") || DRAWN.iter().any(|d| r.contains(d))
    });
    hit.category == Some(GRAPHIC_NOVEL)
        && hit.audiobook
        && hit.names.len() == 1
        && !hit.genres.is_empty()
        && !hit.genres.iter().any(comic)
        && !drawn
}

/// Whether Hardcover files a book as a graphic novel that is no manga: what
/// Comics lists where Metron has nothing, and what opens as a comic. Its
/// category alone, never a genre: readers file novels under "Comics" too.
pub fn graphic_novel(hit: &Hit<'_>) -> bool {
    hit.category == Some(GRAPHIC_NOVEL)
        && kind(hit) == Kind::Comic
        && !hit.names.first().is_some_and(|n| issue_named(n))
}

/// Whether a book may be one AniList has: a light novel by its category, or
/// one its readers file with manga or comics, as they do a manga's novels.
pub fn may_be_anilists(category: Option<i64>, subjects: &[String]) -> bool {
    category == Some(LIGHT_NOVEL)
        || subjects.iter().any(|s| {
            let words = text::words(s);
            words
                .iter()
                .any(|w| MANGA_WORDS.contains(&w.as_str()) || w == "comics" || w == "japan")
                || light_novel(&words)
        })
}

/// Whether a search document is a manga's volume.
pub fn is_manga(doc: &Value) -> bool {
    kind(&hit(doc)) == Kind::Manga
}

/// What a novel is not, for a novel made from a manga: its category says
/// graphic novel.
pub fn drawn(doc: &Value) -> bool {
    doc["book_category_id"].as_i64() == Some(GRAPHIC_NOVEL)
}

/// Whether a search document is a book Books may list.
pub fn is_book(doc: &Value) -> bool {
    kind(&hit(doc)) == Kind::Prose
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_light_novels_volumes_are_told_from_the_mangas() {
        use serde_json::json;
        let volume = |title: &str, category: i64, genre: &str| {
            json!({ "book": { "title": title, "book_category_id": category,
                "cached_tags": [{ "tag": genre }] } })
        };
        let series = |books: Vec<serde_json::Value>| json!({ "id": 1, "books": books });
        // Accel World's novels carry the manga's genre and no category.
        let novels = series(vec![
            volume("Accel World, Vol. 1 (light novel)", 1, "Manga"),
            volume("Accel World, Vol. 2", 1, "Manga"),
        ]);
        assert_eq!(series_told(&novels), Some(Told::Written));
        let manga = series(vec![volume("Berserk, Vol. 1", 4, "Fantasy")]);
        assert_eq!(series_told(&manga), Some(Told::Drawn));
        let by_genre = series(vec![volume("Maid-sama!, Vol. 1", 1, "Manga")]);
        assert_eq!(series_told(&by_genre), Some(Told::Drawn));
        assert_eq!(series_told(&series(vec![volume("X", 1, "Fantasy")])), None);
        // A novel beside a manga's volumes, and a chapter drawn beside them.
        let beside = json!({ "series": [{ "id": 1, "books": [
            { "position": 0, "book": { "title": "L, Change the WorLd", "book_category_id": 1 } },
            { "position": 0.1, "book": { "title": "Vol. 0", "book_category_id": 4 } },
            { "position": 1, "book": { "title": "Vol. 1", "book_category_id": 4 } },
            { "position": 2, "book": { "title": "Vol. 2", "book_category_id": 1 } },
            { "position": 3, "book": { "title": "Vol. 3", "book_category_id": 4 } },
        ] }] });
        let left = told_as(&beside, Told::Drawn);
        assert_eq!(left["series"][0]["books"].as_array().unwrap().len(), 4);
        // An author and an illustrator, whatever its readers call it.
        let mut slimes = volume("Killing Slimes, Vol. 1", 1, "Comics & Graphic Novels");
        slimes["book"]["cached_contributors"] =
            json!([{ "contribution": "Author" }, { "contribution": "Illustrator" }]);
        let slimes = json!({ "series": [series(vec![slimes])] });
        for told in [Told::Drawn, Told::Written] {
            assert_eq!(
                told_as(&slimes, told)["series"].as_array().unwrap().len(),
                1
            );
        }

        let both = json!({ "series": [novels, manga] });
        let told = |t| told_as(&both, t)["series"].as_array().unwrap().len();
        assert_eq!((told(Told::Drawn), told(Told::Written)), (1, 1));
    }

    #[test]
    fn a_novel_filed_as_a_graphic_novel_is_a_book() {
        let doc = |genre: &str, audiobook: bool, role: &str, series: Vec<&str>| {
            serde_json::json!({
                "title": "Stardust", "book_category_id": 4, "genres": [genre],
                "has_audiobook": audiobook, "contribution_types": [role], "series_names": series
            })
        };
        assert!(super::is_book(&doc("Fantasy", true, "Author", vec![])));
        for comic in [
            doc("Comics", true, "Author", vec![]),
            doc("Fantasy", false, "Author", vec![]),
            doc("Fantasy", true, "Illustrator", vec![]),
            doc("Fantasy", true, "Author", vec!["The Sandman"]),
        ] {
            assert!(!super::is_book(&comic), "{comic}");
        }
    }

    #[test]
    fn an_issue_or_a_drawn_book_is_a_comic() {
        assert!(issue_named("Watchmen #4: Watchmaker"));
        assert!(issue_named("Saga #01"));
        assert!(issue_named("Batman #1 (2016)"));
        assert!(!issue_named("The #1 Ladies' Detective Agency"));
        assert!(!issue_named("#1 Fan"));
        assert!(!issue_named("Dune"));
        assert!(drawn_credits(&["Writer", "Artist"], false));
        assert!(drawn_credits(&["Writer", "Colorist"], true));
        assert!(!drawn_credits(&["Author", "Illustrator"], false));
        assert!(!drawn_credits(&["Author", "Artist"], true));
    }

    use super::*;

    #[test]
    fn manga_is_told_by_its_genre_its_category_or_its_name() {
        let filed = |genres: Vec<&'static str>| Hit {
            genres,
            category: Some(GRAPHIC_NOVEL),
            ..Hit::default()
        };
        assert_eq!(kind(&filed(vec!["Comics", "Fantasy"])), Kind::Comic);
        assert_eq!(kind(&filed(vec!["Comics", "Manga"])), Kind::Manga);
        assert_eq!(kind(&filed(vec!["Manga/fumetti"])), Kind::Manga);
        assert_eq!(kind(&filed(vec!["Seinen"])), Kind::Manga);
        // A shelf readers put anything on is no mark.
        assert_eq!(kind(&filed(vec!["Comics", "Anime & Manga"])), Kind::Comic);
        let named = Hit {
            names: vec!["Lycoris Recoil, Vol. 3", "Lycoris Recoil (Manga)"],
            genres: vec!["Comics"],
            ..Hit::default()
        };
        assert_eq!(kind(&named), Kind::Manga);
        let light = Hit {
            names: vec!["So I'm a Spider, So What?, Vol. 3"],
            genres: vec!["Comics"],
            category: Some(LIGHT_NOVEL),
            ..Hit::default()
        };
        assert_eq!(kind(&light), Kind::Manga);
    }

    #[test]
    fn a_novel_made_from_a_manga_is_a_book() {
        let made = |name: &'static str, roles: Vec<&'static str>| Hit {
            names: vec![name],
            genres: vec!["Manga", "Comics & Graphic Novels"],
            category: Some(1),
            roles,
            ..Hit::default()
        };
        for book in [
            made(
                "One Piece: Ace's Story",
                vec!["Author", "Original Concept", "Creator", "Translator"],
            ),
            made("All You Need Is Kill (Novel)", vec!["Author", "Translator"]),
            made("Death Note: L change the World: Novel", vec!["Author"]),
        ] {
            assert_eq!(kind(&book), Kind::Prose, "{:?}", book.names);
        }
        // Drawn again, a manga's volume, a graphic novel.
        for drawn in [
            made(
                "One Piece: Ace's Story―The Manga, Vol. 1",
                vec!["Illustrator", "Author", "Contributor"],
            ),
            made("Boruto, Vol. 3", vec!["Author", "Creator", "Illustrator"]),
            made("One Piece, Vol. 43", vec!["Author", "Translator"]),
            made(
                "Attack on Titan: Junior High Omnibus, Vol. 1",
                vec!["Author", "Creator"],
            ),
            made("Kindred: A Graphic Novel", vec!["Author"]),
        ] {
            assert_ne!(kind(&drawn), Kind::Prose, "{:?}", drawn.names);
        }
    }

    #[test]
    fn a_graphic_novel_is_one_by_its_category() {
        let fun_home = Hit {
            names: vec!["Fun Home: A Family Tragicomic"],
            genres: vec!["Graphic Novels", "LGBTQ"],
            category: Some(GRAPHIC_NOVEL),
            ..Hit::default()
        };
        assert!(graphic_novel(&fun_home));
        // Filed there by its readers only, a manga's volume, a single issue.
        for not in [
            Hit {
                category: Some(1),
                genres: vec!["Comics"],
                ..fun_home.clone()
            },
            Hit {
                genres: vec!["Manga"],
                ..fun_home.clone()
            },
            Hit {
                names: vec!["Watchmen #4: Watchmaker"],
                ..fun_home.clone()
            },
        ] {
            assert!(!graphic_novel(&not), "{:?}", not.names);
        }
    }

    #[test]
    fn a_novel_filed_under_comics_is_prose() {
        let lem = Hit {
            names: vec!["The Invincible"],
            genres: vec!["Science Fiction", "Comics"],
            category: Some(1),
            roles: vec!["Author", "Translator"],
            audiobook: true,
        };
        assert_eq!(kind(&lem), Kind::Prose);
        // Somebody drew it, or Hardcover calls it a graphic novel.
        let drawn = Hit {
            roles: vec!["Writer", "Penciller"],
            ..lem.clone()
        };
        assert_eq!(kind(&drawn), Kind::Comic);
        // A picture book's illustrator, with an audiobook, is no comic:
        // Goodnight Moon is filed under "Comics" by its readers too.
        let picture_book = Hit {
            roles: vec!["Author", "Illustrator"],
            ..lem.clone()
        };
        assert_eq!(kind(&picture_book), Kind::Prose);
        let categorised = Hit {
            category: Some(GRAPHIC_NOVEL),
            ..lem.clone()
        };
        assert_eq!(kind(&categorised), Kind::Comic);
        let unfiled = Hit {
            names: vec!["Project Hail Mary"],
            genres: vec!["Science Fiction"],
            category: Some(1),
            ..Hit::default()
        };
        assert_eq!(kind(&unfiled), Kind::Prose);
    }

    #[test]
    fn a_comic_with_no_comics_genre_is_told_by_its_printing_or_its_makers() {
        // Marvel's collections, filed only under their series.
        let marvel = Hit {
            names: vec![
                "The Invincible Iron Man, Volume 4: Stark Disassembled",
                "Invincible Iron Man (2008) (Collected Editions)",
            ],
            category: Some(1),
            roles: vec!["Author", "Illustrator"],
            ..Hit::default()
        };
        assert_eq!(kind(&marvel), Kind::Comic);
        let inked = Hit {
            names: vec!["Some Book"],
            roles: vec!["Author", "Inker", "Letterer"],
            ..Hit::default()
        };
        assert_eq!(kind(&inked), Kind::Comic);
        // A picture book's illustrator alone says nothing.
        let picture = Hit {
            names: vec!["The Gruffalo"],
            genres: vec!["Picture Books"],
            roles: vec!["Author", "Illustrator"],
            ..Hit::default()
        };
        assert_eq!(kind(&picture), Kind::Prose);
        // A novel's own series name is no printing.
        let dune = Hit {
            names: vec!["Dune", "Dune", "Dune Universe (Chronological)"],
            genres: vec!["Science Fiction"],
            ..Hit::default()
        };
        assert_eq!(kind(&dune), Kind::Prose);
    }
}
