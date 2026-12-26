//! A manga's volumes, each with its own cover.
//!
//! AniList, where Frog's manga come from, counts a manga's volumes and
//! shows one cover for all of them. Hardcover keeps every volume as a book
//! in a series, and every other printing (a Deluxe Edition, an omnibus) as
//! a series of its own. So a manga's page asks Hardcover for the series
//! named like the manga (`choose`) and lists each as a set: the plain
//! volumes first, then each edition, one book for each place
//! (`hardcover::one_per_place`).
//!
//! Only with Hardcover's key, and only for a title of kind `manga`; anything
//! else has no sets. The page never waits for Hardcover: the lookup runs on
//! a task of its own, the request waits `WAIT` for it and otherwise answers
//! `pending`, and the page asks again. Hardcover's two answers (the series
//! for a name, those series' books) are kept a week in the shared cache, so
//! after the first time the sets are worked out from what is kept.
//!
//! Each book also carries the chapters it holds where that is sure: which
//! chapters a volume holds comes from Wikipedia's lists (`wikipedia`), and
//! which volumes a deluxe or an omnibus holds from what it says of itself
//! (`holds`). A reader's place stays one count of chapters, AniList's, and a
//! book is read once the last of its chapters is. Only the printing someone
//! follows is ticked: the plain volumes, unless they chose another
//! (`follow`).
//!
//! Where nobody has listed the chapters (*Berserk*, *Shimeji Simulation*) a
//! printing is followed by its volumes alone: a tick is kept as it is
//! (`volume_read`) and the count of chapters stays what it was, since how
//! far a volume goes is not known and never guessed. Either way a tick puts
//! the manga in the library as Reading, and the last volume of a finished
//! one makes it Completed (`tick`), so nobody needs AniList for it.
//!
//! Known limits: Hardcover's series do not say their language, so a
//! translated edition whose name is the manga's plus edition words lists
//! too (the German *Berserk Master Edition*), and a manga Frog knows only
//! by a name Hardcover does not use (its romaji, when Hardcover files the
//! English one) finds nothing.

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use sqlx::SqlitePool;
use tokio::time::timeout;

use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::text;
use crate::wikipedia::lists::Span;
use crate::wikipedia::records;

/// How long a request waits for the lookup before answering `pending`.
const WAIT: Duration = Duration::from_millis(1500);

/// How long a press on a volume waits for them.
const PRESSED_WAIT: Duration = Duration::from_secs(5);

/// The most sets a manga lists: its volumes and five other printings.
const SETS_MOST: usize = 6;

/// The names a manga is asked by, at most: its own and its original one.
const NAMES_MOST: usize = 2;

/// A manga as the series are matched against it.
#[derive(Debug, Default, Clone)]
pub struct Manga {
    /// The names it goes by.
    pub names: Vec<String>,
    /// Who made it, when known.
    pub authors: Vec<String>,
    /// A light novel, whose series is the one Hardcover names so.
    pub novel: bool,
}

impl Manga {
    /// From a title's name and its detail as Frog keeps it. A name in
    /// another script (the Japanese original) is left out: Hardcover's
    /// series are under their English names.
    pub fn of(name: &str, detail: &Value) -> Manga {
        let mut names: Vec<String> = Vec::new();
        let given = [
            Some(name),
            detail["name"].as_str(),
            detail["original_name"].as_str(),
        ];
        for name in given.into_iter().flatten() {
            let latin = name.chars().any(|c| c.is_ascii_alphanumeric());
            let folded = text::fold(name);
            if latin && !names.iter().any(|n| text::fold(n) == folded) {
                names.push(name.trim().to_string());
            }
        }
        names.truncate(NAMES_MOST);
        // Hardcover files a saga's later part under the part's own name:
        // "JoJo's Bizarre Adventure: Part 8—JoJolion" is its "JoJolion".
        if let Some(part) = names.first().and_then(|n| part_named(n)) {
            if !names.iter().any(|n| text::fold(n) == text::fold(&part)) {
                names.push(part);
            }
        }
        let authors = detail["created_by"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a["name"].as_str())
            .map(str::to_string)
            .collect();
        Manga {
            names,
            authors,
            novel: detail["anime_format"].as_str() == Some(crate::quality::NOVEL),
        }
    }
}

/// A series as Hardcover's series search lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    pub id: i64,
    pub name: String,
    pub author: Option<String>,
    pub readers: i64,
    /// How many books it holds.
    pub books: i64,
}

/// A document of Hardcover's series search as a `Series`.
pub fn series(doc: &Value) -> Option<Series> {
    let number = |v: &Value| v.as_i64().or_else(|| v.as_str()?.trim().parse().ok());
    Some(Series {
        id: number(&doc["id"])?,
        name: doc["name"].as_str()?.trim().to_string(),
        author: doc["author_name"]
            .as_str()
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .map(str::to_string),
        readers: number(&doc["readers_count"]).unwrap_or(0),
        books: number(&doc["books_count"])
            .unwrap_or(0)
            .max(number(&doc["primary_books_count"]).unwrap_or(0)),
    })
}

/// Words that say which printing of a manga a series is, after its name:
/// "Berserk Deluxe Edition", "Vagabond VIZBIG Omnibus Edition", "Vagabond
/// (2-in-1 Omnibus)". Only words English printings use: "Berserk Max" and
/// "Berserk Meio-Tanko" are the German and the Brazilian one.
const EDITION_WORDS: [&str; 35] = [
    "edition",
    // "Parasyte (8-Volume Edition)", "Trigun (3 volumes)".
    "volume",
    "volumes",
    // Japanese printings, named in romaji.
    "wideban",
    "bunko",
    "aizoban",
    "editions",
    "deluxe",
    "omnibus",
    "vizbig",
    "collector",
    "collectors",
    "s",
    "perfect",
    "complete",
    "master",
    "prestige",
    "definitive",
    "kanzenban",
    "anniversary",
    "hardcover",
    "paperback",
    "box",
    "set",
    "full",
    "color",
    "colour",
    "colored",
    "coloured",
    "big",
    "library",
    "signature",
    "ultimate",
    "special",
    "the",
];

/// The name a part of a saga carries on its own, when a manga's name says
/// which part it is and then names it: "JoJo's Bizarre Adventure: Part
/// 8—JoJolion" is JoJolion. `None` without a numbered part. Pure.
pub fn part_named(name: &str) -> Option<String> {
    let lower = name.to_lowercase();
    let at = lower.find("part ")?;
    // Lowering can change a letter's length ("İ"), so `at` may not be a
    // place in `name` itself.
    let rest = name.get(at + 5..)?;
    let number = rest
        .find(|c: char| !(c.is_ascii_alphanumeric()) || c == ' ')
        .unwrap_or(rest.len());
    let (count, after) = rest.split_at(number);
    let numbered = !count.is_empty()
        && (count.chars().all(|c| c.is_ascii_digit())
            || count.chars().all(|c| "IVXivx".contains(c)));
    let part = after.trim_start_matches(|c: char| c.is_whitespace() || "-–—:.".contains(c));
    (numbered && part.chars().any(char::is_alphanumeric) && part.len() < after.len())
        .then(|| part.trim().to_string())
}

/// What a series is to a manga.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    /// The manga's own volumes: the same name, or with "(Manga)" after it.
    Plain,
    /// Another printing of it: its name and edition words.
    Edition,
}

/// How a series' name fits a manga's, if it does. "Berserk of Gluttony"
/// starts with Berserk and goes on with words that name another work;
/// "Berserk of Gluttony (Light Novel)" is not a manga at all.
fn fit(series: &str, manga: &str) -> Option<Fit> {
    let (have, want) = (text::words(series), text::words(manga));
    if want.is_empty() {
        return None;
    }
    if have.concat() == want.concat() {
        return Some(Fit::Plain);
    }
    let rest = have.strip_prefix(want.as_slice())?;
    if rest == ["manga"] {
        return Some(Fit::Plain);
    }
    // "2 in 1", "3 in 1": a count of volumes in each book.
    let counted = |w: &String| w == "in" || w.chars().all(|c| c.is_ascii_digit());
    rest.iter()
        .all(|w| EDITION_WORDS.contains(&w.as_str()) || counted(w))
        .then_some(Fit::Edition)
}

/// Whether a series may be by the manga's maker: one of them is unknown, or
/// their names share a word. AniList writes Kentarou Miura and Hardcover
/// Kentaro Miura, so the whole name is not asked; initials and short words
/// do not count.
fn same_maker(series: &Series, manga: &Manga) -> bool {
    let Some(author) = &series.author else {
        return true;
    };
    if manga.authors.is_empty() {
        return true;
    }
    let words = text::words(author);
    manga
        .authors
        .iter()
        .flat_map(|a| text::words(a))
        .any(|w| w.chars().count() >= 3 && words.contains(&w))
}

/// A series' name without its maker's in front: Hardcover keeps Monster's
/// volumes as "Naoki Urasawa's Monster". Only the manga's own maker is
/// taken off, so "Grimm's Fairy Tales" stays as it is. Pure.
///
/// Also taken off: a name in Japanese script beside the English one
/// ("犬夜叉 [Inuyasha]", "クレイモア / Claymore"), and the makers' names
/// after the manga's ("Pluto: Urasawa x Tezuka").
fn without_maker(series: &str, manga: &Manga) -> String {
    let named = if manga.novel {
        without_novel(series).unwrap_or_else(|| series.to_string())
    } else {
        series.to_string()
    };
    let series = named.as_str();
    let all = text::words(series);
    let mut words: Vec<String> = all
        .iter()
        .filter(|w| !w.chars().any(in_japanese_script))
        .cloned()
        .collect();
    let maker: Vec<String> = manga.authors.iter().flat_map(|a| text::words(a)).collect();
    if let Some(at) = words.iter().position(|w| w == "s") {
        let theirs = at > 0 && words[..at].iter().all(|w| maker.contains(w));
        if theirs && at + 1 < words.len() {
            words.drain(..=at);
        }
    }
    let by = |w: &String| maker.contains(w) || w == "x" || w == "and";
    while words.len() > 1 && words.last().is_some_and(by) && words.iter().any(|w| !by(w)) {
        words.pop();
    }
    if words == all || words.is_empty() {
        series.to_string()
    } else {
        words.join(" ")
    }
}

/// A series' name without the words that say it is a light novel's:
/// "Classroom of the Elite (Light Novel)". `None` when it does not say so.
fn without_novel(series: &str) -> Option<String> {
    let mut words = text::words(series);
    let at = words
        .iter()
        .position(|w| matches!(w.as_str(), "novel" | "novels"))?;
    words.remove(at);
    if at > 0 && words[at - 1] == "light" {
        words.remove(at - 1);
    }
    (!words.is_empty()).then(|| words.join(" "))
}

/// The series that may be a light novel's: those that say they are, else
/// those that do not say they are a manga's. The manga drawn from it has the
/// same name and the same author.
fn novel_series(found: &[Series]) -> Vec<Series> {
    let said: Vec<Series> = found
        .iter()
        .filter(|s| s.books > 0 && without_novel(&s.name).is_some())
        .cloned()
        .collect();
    if !said.is_empty() {
        return said;
    }
    found
        .iter()
        .filter(|s| !text::words(&s.name).iter().any(|w| w == "manga"))
        .cloned()
        .collect()
}

/// A name's part before its subtitle, when there is one: "Uzumaki: Spiral
/// into Horror" is "Uzumaki". Pure.
fn before_subtitle(name: &str) -> Option<String> {
    let (head, tail) = name.split_once(':')?;
    let head = head.trim();
    (!head.is_empty() && !tail.trim().is_empty()).then(|| head.to_string())
}

/// Kana, or the ideographs Japanese writes with.
fn in_japanese_script(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{ff66}'..='\u{ff9f}')
}

/// The series that are a manga's sets, by id, in the order they are
/// listed: its own volumes, then its other printings, the most read first.
/// Pure.
///
/// A series counts when its name is the manga's or the manga's and edition
/// words (`fit`), it holds a book, and it may be by the same maker. Two
/// series of one name are one set, the better read: Hardcover has "Vagabond
/// Definitive Edition" twice, and four series called "Invincible".
pub fn choose(found: &[Series], manga: &Manga) -> Vec<i64> {
    let novels;
    let found = if manga.novel {
        novels = novel_series(found);
        &novels
    } else {
        found
    };
    let mut fits: Vec<(Fit, &Series)> = found
        .iter()
        .filter(|s| s.books > 0 && same_maker(s, manga))
        .filter_map(|s| {
            let named = without_maker(&s.name, manga);
            let best = manga.names.iter().filter_map(|n| fit(&named, n)).min()?;
            Some((best, s))
        })
        .collect();
    // Plain first, then the most read, then the fullest: the order of the
    // sets, and which of two series of one name stands.
    fits.sort_by(|a, b| (a.0, b.1.readers, b.1.books).cmp(&(b.0, a.1.readers, a.1.books)));
    let mut names: Vec<String> = Vec::new();
    let mut plain = false;
    let mut out = Vec::new();
    for (fit, series) in fits {
        let name = text::words(&series.name).join(" ");
        // One set of plain volumes: "Berserk" and "Berserk (Manga)" would
        // be the same books twice.
        if names.contains(&name) || (fit == Fit::Plain && plain) {
            continue;
        }
        plain |= fit == Fit::Plain;
        names.push(name);
        if !out.contains(&series.id) {
            out.push(series.id);
        }
        if out.len() == SETS_MOST {
            break;
        }
    }
    out
}

mod comics;
mod holds;

/// One volume, as the page draws it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Book {
    /// Its place in the set: 1, 2, 3; a half for a book between two.
    pub position: f64,
    pub name: String,
    /// Its cover as an image path Frog serves (`/hardcover/…`), the form a
    /// Hardcover book's `poster_path` has. None for a volume Hardcover has
    /// no picture of: it is still one to read, and the page draws its name.
    pub cover: Option<String>,
    /// None for a comic's volume only Metron lists.
    pub hardcover_id: Option<i64>,
    pub year: Option<i64>,
    /// The chapters it holds, first and last, when that is sure
    /// (`mark_chapters`): it is read once the last of them is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapters: Option<(i64, i64)>,
}

impl Book {
    /// Its place when it is a volume of the count: 1, 2, 3, never a volume 0
    /// or one between two.
    fn whole_place(&self) -> Option<i64> {
        (self.position.fract() == 0.0 && self.position >= 1.0).then_some(self.position as i64)
    }
}

/// One printing of a manga: its plain volumes, or an edition.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Set {
    /// Which printing: 0 for the manga's own volumes, else Hardcover's
    /// series (`library_entry.edition`).
    pub edition: i64,
    pub name: String,
    /// Whether its books can be ticked: every printing, once the lists of
    /// chapters were read.
    pub ticks: bool,
    /// Its books' chapters are not known: ticked by hand, a volume at a time
    /// (`volume_read`).
    pub by_hand: bool,
    pub books: Vec<Book>,
    /// What its books say of themselves, for `mark_chapters`.
    #[serde(skip)]
    said: Vec<holds::Said>,
}

/// What a manga's page is answered.
#[derive(Debug, Default, Serialize)]
pub struct Volumes {
    /// Hardcover is still being asked: ask again.
    pub pending: bool,
    pub sets: Vec<Set>,
    /// Novels made from the manga (`novels`), the most read first.
    pub novels: Vec<Book>,
    /// The printing the reader follows; 0 for the manga's own volumes.
    pub edition: i64,
}

/// What a manga's page asks Hardcover for.
#[derive(Debug, Default)]
pub struct Found {
    pub sets: Vec<Set>,
    pub novels: Vec<Book>,
}

/// The most novels a manga lists.
const NOVELS_MOST: usize = 20;

/// Words that say a book beside a manga is no story: its art, a guide, a
/// box of its volumes, a book to colour.
const NO_STORY: [&str; 26] = [
    "art",
    "artbook",
    "illustration",
    "illustrations",
    "guide",
    "guidebook",
    "databook",
    "fanbook",
    "character",
    "characters",
    "encyclopedia",
    "coloring",
    "colouring",
    "cookbook",
    "recipes",
    "calendar",
    "poster",
    "box",
    "boxset",
    "omnibus",
    "edition",
    "collection",
    "anthology",
    "journal",
    "notebook",
    "walkthrough",
];

/// Whether a name is the manga's (`want`, its words) and then something set
/// off from it: "One Piece: Ace's Story", "Demon Slayer—Signs From the
/// Wind", "One Piece Novel A". *Berserk of Gluttony* runs on and is a work
/// of its own.
fn set_off(name: &str, want: &[String]) -> bool {
    let words = text::words(name);
    let Some(rest) = words.strip_prefix(want).filter(|r| !r.is_empty()) else {
        return false;
    };
    if rest.iter().any(|w| w == "novel" || w == "novels") && rest[0].starts_with("novel") {
        return true;
    }
    // Where the name proper ends in the text itself: past as many letters
    // and digits as the manga's words hold.
    let mut left: usize = want.iter().map(|w| w.chars().count()).sum();
    let mut chars = name.chars().filter(|c| *c != '\'' && *c != '\u{2019}');
    for c in chars.by_ref() {
        if c.is_alphanumeric() {
            left = left.saturating_sub(1);
        }
        if left == 0 {
            break;
        }
    }
    chars
        .find(|c| !c.is_whitespace())
        .is_some_and(|c| !c.is_alphanumeric())
}

/// The novels made from a manga among a search's books. Pure.
///
/// One is made from it when its name is the manga's and then a title of its
/// own (*One Piece: Ace's Story*), somebody besides the manga's maker wrote
/// it, and it is no older than the manga: a light novel a manga was drawn
/// from is its source. A novel that only shares the name (Tim Lebbon's
/// *Berserk*) is not of the manga and stays in Books alone.
pub fn novels(docs: &[Value], manga: &Manga, began: Option<i64>) -> Vec<Book> {
    let makers: Vec<String> = manga.authors.iter().flat_map(|a| text::words(a)).collect();
    let theirs = |name: &str| {
        text::words(name)
            .iter()
            .any(|w| w.chars().count() >= 3 && makers.contains(w))
    };
    let mut out: Vec<(i64, Vec<String>, Book)> = Vec::new();
    for doc in docs {
        let Some(name) = doc["title"].as_str().map(crate::openlibrary::tidy) else {
            continue;
        };
        let words = text::words(&name);
        let own_title = manga.names.iter().any(|n| {
            let want = text::words(n);
            !want.is_empty()
                && set_off(&name, &want)
                && words.strip_prefix(want.as_slice()).is_some_and(|rest| {
                    rest.iter().any(|w| w.chars().any(char::is_alphabetic))
                        && !rest.iter().any(|w| NO_STORY.contains(&w.as_str()))
                        // Its volumes, filed as plain books.
                        && !matches!(rest[0].as_str(), "vol" | "volume" | "tome" | "band" | "manga")
                        && !rest[0].chars().all(|c| c.is_ascii_digit())
                        // "tom 12", "n 7": a volume, in any language.
                        && !(rest.len() == 2 && rest[1].chars().all(|c| c.is_ascii_digit()))
                        // The light novels under the manga's own name are
                        // what it was drawn from (Overlord, The Apothecary
                        // Diaries), whose later volumes are younger than it.
                        && !(rest[0] == "light" && rest.get(1).is_some_and(|w| w.starts_with("novel")))
                })
        });
        let year = doc["release_year"].as_i64().filter(|y| *y > 0);
        let writers: Vec<&str> = doc["author_names"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let filed = doc["genres"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .any(|g| {
                let g = g.to_lowercase();
                g.contains("manga") || g.contains("comic") || g.contains("light novel")
            });
        let in_its_series = doc["featured_series"]["series"]["name"]
            .as_str()
            .is_some_and(|s| {
                let series = text::words(s);
                manga
                    .names
                    .iter()
                    .any(|n| series.starts_with(&text::words(n)))
            });
        let readers = doc["users_count"].as_i64().unwrap_or(0);
        if !own_title
            || crate::hardcover::forms::drawn(doc)
            || crate::hardcover::forms::issue_named(&name)
            || doc["compilation"].as_bool() == Some(true)
            || writers.is_empty()
            || writers.iter().all(|w| theirs(w))
            // Another's book whose name begins alike has neither mark.
            || !(filed || in_its_series || writers.iter().any(|w| theirs(w)))
            || year.zip(began).is_some_and(|(y, b)| y < b)
            || readers < 2
        {
            continue;
        }
        let (Some(id), Some(cover)) = (
            doc["id"]
                .as_i64()
                .or_else(|| doc["id"].as_str()?.parse().ok()),
            crate::hardcover::cover_path(doc["image"]["url"].as_str()),
        ) else {
            continue;
        };
        if out
            .iter()
            .any(|(_, w, b)| b.hardcover_id == Some(id) || *w == words)
        {
            continue;
        }
        let book = Book {
            position: (out.len() + 1) as f64,
            name,
            cover: Some(cover),
            hardcover_id: Some(id),
            year,
            chapters: None,
        };
        out.push((readers, words, book));
    }
    out.sort_by_key(|(readers, ..)| std::cmp::Reverse(*readers));
    out.truncate(NOVELS_MOST);
    out.into_iter().map(|(_, _, b)| b).collect()
}

/// The sets from Hardcover's series (`hardcover::series_sets`' answer), in
/// the order `chosen` gives, one book for each place. A series with no book
/// left (nobody has shelved one) is no set, and a volume without a cover
/// stands only among volumes that have theirs. Pure.
pub fn sets(data: &Value, chosen: &[i64]) -> Vec<Set> {
    let all = data["series"].as_array();
    chosen
        .iter()
        .filter_map(|id| {
            let series = all?.iter().find(|s| s["id"].as_i64() == Some(*id))?;
            // A book Hardcover files at two places of one series is listed
            // once, at its first: the page keys its covers by the book.
            let mut listed: Vec<i64> = Vec::new();
            let mut said: Vec<holds::Said> = Vec::new();
            let places = crate::hardcover::one_per_place(&series["books"]);
            let pictured = |e: &Value| {
                crate::hardcover::cover_path(e["book"]["cached_image"]["url"].as_str()).is_some()
            };
            let covers = places.iter().filter(|(_, e)| pictured(e)).count() * 2 > places.len();
            let books: Vec<Book> = places
                .into_iter()
                .filter_map(|(position, entry)| {
                    let book = &entry["book"];
                    let id = book["id"].as_i64()?;
                    if listed.contains(&id) {
                        return None;
                    }
                    listed.push(id);
                    let name = book["title"].as_str()?;
                    let cover = crate::hardcover::cover_path(book["cached_image"]["url"].as_str());
                    if cover.is_none() && !covers {
                        return None;
                    }
                    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
                    said.push(holds::Said {
                        place: (position.fract() == 0.0).then_some(position as i64),
                        name: name.to_string(),
                        description: text(&book["description"]),
                        details: text(&entry["details"]),
                    });
                    Some(Book {
                        position,
                        name: in_english(name, series["name"].as_str(), position),
                        cover,
                        hardcover_id: Some(id),
                        year: book["release_year"].as_i64().filter(|y| *y > 0),
                        chapters: None,
                    })
                })
                .collect();
            let name = series["name"].as_str()?.trim().to_string();
            (!books.is_empty()).then_some(Set {
                edition: *id,
                name,
                ticks: false,
                by_hand: false,
                books,
                said,
            })
        })
        .collect()
}

/// What other languages call a volume.
const FOREIGN_VOLUME: [&str; 8] = [
    "tome", "band", "tomo", "volumen", "deel", "tom", "bind", "sv",
];

/// A volume's name, or its series' and its number where Hardcover has only
/// a printing in another language there ("Berserk, Tome 12", 「ベルセルク 12」):
/// readers file any printing under the English series.
fn in_english(name: &str, series: Option<&str>, position: f64) -> String {
    let own = crate::openlibrary::tidy(name);
    let words = text::words(&own);
    let foreign = own.chars().any(in_japanese_script)
        || words.windows(2).any(|w| {
            FOREIGN_VOLUME.contains(&w[0].as_str()) && w[1].chars().all(|c| c.is_ascii_digit())
        });
    match series {
        Some(series) if foreign => {
            let series = crate::openlibrary::tidy(series);
            format!("{series}, Vol. {position}")
        }
        _ => own,
    }
}

/// Leaves out a year before those of both volumes in front of it, which is
/// the series' own first year or a slip, not when the volume came out:
/// Saga's tenth, of 2022, read 2012. Pure.
fn without_wrong_years(mut sets: Vec<Set>) -> Vec<Set> {
    for set in &mut sets {
        let mut before: Vec<i64> = Vec::new();
        for book in &mut set.books {
            let Some(year) = book.year else { continue };
            if before.len() >= 2 && before.iter().rev().take(2).all(|b| year < *b) {
                book.year = None;
            } else {
                before.push(year);
            }
        }
    }
    sets
}

/// Fewest books another printing shows with.
const PRINTING_LEAST: usize = 3;

/// The sets worth showing: the first always, and another printing only
/// when Hardcover holds its first volume and a few more. It holds one book
/// of Gantz Perfect (the second) and four scattered ones of Blade of the
/// Immortal's omnibus, which read as a printing missing most of itself.
/// Pure.
pub fn whole_enough(sets: Vec<Set>) -> Vec<Set> {
    sets.into_iter()
        .enumerate()
        .filter(|(n, set)| {
            *n == 0
                || (set.books.len() >= PRINTING_LEAST
                    && set.books.iter().any(|b| b.position <= 1.0))
        })
        .map(|(_, set)| set)
        .collect()
}

/// The manga's own volumes among its sets: its first, when that is under
/// the manga's name alone.
fn own_volumes(mut sets: Vec<Set>, manga: &Manga) -> Vec<Set> {
    if let Some(first) = sets.first_mut() {
        let named = without_maker(&first.name, manga);
        if manga
            .names
            .iter()
            .any(|n| fit(&named, n) == Some(Fit::Plain))
        {
            first.edition = records::OWN;
        }
    }
    sets
}

/// Fewest books of another printing known by their chapters for it to be
/// one to follow, and that is at least half of them.
const FOLLOWED_LEAST: usize = 2;

/// Give each book the chapters it holds, from the volumes it holds
/// (`holds`) and the chapters those hold (`spans`); `whole` when the manga
/// is over, so `spans` are all there will be. Pure.
fn mark_chapters(sets: &mut [Set], manga: &Manga, spans: &[Span], whole: bool) {
    let total = spans.len() as i64;
    if total == 0 {
        return;
    }
    for set in sets.iter_mut() {
        let own = set.edition == records::OWN;
        let held = if own {
            holds::plain(&set.said, &manga.names, total)
        } else {
            holds::printing(&set.name, &set.said, &manga.names, total, whole)
        };
        for (book, held) in set.books.iter_mut().zip(held) {
            book.chapters = held.and_then(|(first, last)| {
                let of = |volume: i64| spans.iter().find(|s| s.volume == volume);
                Some((of(first)?.first, of(last)?.last))
            });
        }
        let known = set.books.iter().filter(|b| b.chapters.is_some()).count();
        set.ticks = if own {
            known > 0
        } else {
            known >= FOLLOWED_LEAST && known * 2 >= set.books.len()
        };
        if !set.ticks {
            set.books.iter_mut().for_each(|b| b.chapters = None);
        }
    }
}

/// A manga's sets, from Hardcover or from what it answered in the last
/// week: one series search for each name, then the chosen series' books in
/// one call.
pub async fn for_manga(state: &AppState, manga: &Manga) -> AppResult<Vec<Set>> {
    let mut found: Vec<Series> = Vec::new();
    for name in &manga.names {
        for doc in crate::hardcover::series_named(state, name).await? {
            if let Some(series) = series(&doc).filter(|s| !found.contains(s)) {
                found.push(series);
            }
        }
    }
    let mut chosen = choose(&found, manga);
    // The names the sets were chosen by.
    let mut by = manga.clone();
    // Asked by its name alone, a short one ("Monster") finds other series
    // first; its maker's name in front finds the manga's own.
    if chosen.is_empty() {
        if let (Some(author), Some(name)) = (manga.authors.first(), manga.names.first()) {
            for doc in crate::hardcover::series_named(state, &format!("{author}'s {name}")).await? {
                if let Some(series) = series(&doc).filter(|s| !found.contains(s)) {
                    found.push(series);
                }
            }
            chosen = choose(&found, manga);
        }
    }
    // Last, the name before its subtitle: AniList names Junji Ito's
    // Uzumaki "Uzumaki: Spiral into Horror", Hardcover "Uzumaki". Only when
    // nothing else answered, since a spin-off is named the same way.
    if chosen.is_empty() {
        if let Some(short) = manga.names.first().and_then(|n| before_subtitle(n)) {
            for doc in crate::hardcover::series_named(state, &short).await? {
                if let Some(series) = series(&doc).filter(|s| !found.contains(s)) {
                    found.push(series);
                }
            }
            let shorter = Manga {
                names: vec![short],
                authors: manga.authors.clone(),
                novel: manga.novel,
            };
            chosen = choose(&found, &shorter);
            by = shorter;
        }
    }
    let Some(data) = crate::hardcover::series_sets(state, &chosen, false).await? else {
        return Ok(Vec::new());
    };
    Ok(own_volumes(whole_enough(sets(&data, &chosen)), &by))
}

/// Titles whose volumes are being looked up now, so a second request for
/// one answers `pending` instead of asking Hardcover again beside the first.
static LOOKING: Mutex<Vec<i64>> = Mutex::new(Vec::new());

/// A title's place in `LOOKING`, given back when the lookup ends, however
/// it ends.
struct Looking(i64);

impl Looking {
    /// `None` when the title is being looked up already.
    fn start(title_id: i64) -> Option<Looking> {
        let mut looking = LOOKING.lock().ok()?;
        if looking.contains(&title_id) {
            return None;
        }
        looking.push(title_id);
        Some(Looking(title_id))
    }
}

impl Drop for Looking {
    fn drop(&mut self) {
        if let Ok(mut looking) = LOOKING.lock() {
            looking.retain(|id| *id != self.0);
        }
    }
}

/// A title's volumes for its page: the books from Hardcover, each with the
/// chapters it holds where Wikipedia's lists say so (`wikipedia`), and the
/// printing the viewer follows. Empty for anything but a manga; `pending`
/// while either is being asked. When Hardcover fails the cause is logged and
/// the page gets no sets, as a book search falls back without it.
pub async fn of(state: &AppState, title_id: i64, viewer: i64) -> AppResult<Volumes> {
    let row = crate::catalog::get_title(&state.pool, title_id).await?;
    let mut out;
    // Whether what a volume holds is still being asked.
    let asking;
    match row.kind.as_str() {
        // Wikipedia's chapter lists are the manga's of that name, never the
        // light novel's.
        "manga" if row.light_novel => {
            out = books_of(state, title_id).await?;
            asking = false;
        }
        "manga" => {
            let (lists, books) = tokio::join!(
                crate::wikipedia::volumes_of(state, title_id, WAIT),
                books_of(state, title_id)
            );
            let lists = lists?;
            out = books?;
            asking = lists.pending;
            if !out.sets.is_empty() && !lists.spans.is_empty() {
                let (_, detail) = crate::catalog::load(state, title_id).await?;
                let manga = Manga::of(&row.name, &detail);
                let over = row.tmdb_status.as_deref() == Some("Ended");
                mark_chapters(&mut out.sets, &manga, &lists.spans, over);
            }
        }
        "comic" => {
            let (sets, pending) = comics::of(state, &row).await?;
            asking = pending;
            out = Volumes {
                sets,
                ..Volumes::default()
            };
        }
        _ => return Ok(Volumes::default()),
    }
    out.pending |= asking;
    out.edition = followed(&state.pool, viewer, title_id).await?;
    // Kept, so a reader of that printing is told of its books anywhere. A
    // manga's own volumes are kept where they are read (`wikipedia`).
    for set in out
        .sets
        .iter()
        .filter(|s| s.ticks && (s.edition != records::OWN || row.kind == "comic"))
    {
        let books: Vec<Span> = set
            .books
            .iter()
            .filter_map(|b| {
                let (first, last) = b.chapters?;
                let volume = (b.position.fract() == 0.0).then_some(b.position as i64)?;
                Some(Span {
                    volume,
                    first,
                    last,
                })
            })
            .collect();
        records::keep_edition(
            &state.pool,
            title_id,
            set.edition,
            &set.name,
            &holds::with_the_missing(books),
        )
        .await?;
    }
    if !asking {
        for set in out.sets.iter_mut().filter(|s| !s.ticks) {
            set.ticks = set.books.iter().any(|b| b.whole_place().is_some());
            set.by_hand = set.ticks;
        }
        if viewer > 0 {
            catch_up(&state.pool, viewer, title_id, &out).await?;
        }
    }
    Ok(out)
}

/// Volumes ticked by hand before anyone had listed their chapters count as
/// those chapters once somebody has.
async fn catch_up(
    pool: &SqlitePool,
    user_id: i64,
    title_id: i64,
    found: &Volumes,
) -> AppResult<()> {
    let Some(set) = found
        .sets
        .iter()
        .find(|s| s.edition == found.edition && !s.by_hand)
    else {
        return Ok(());
    };
    let furthest = crate::store::held_volumes(pool, user_id, title_id)
        .await?
        .into_iter()
        .filter(|v| v.edition == set.edition)
        .map(|v| v.volume)
        .max();
    let chapter = set
        .books
        .iter()
        .find(|b| b.whole_place().is_some() && b.whole_place() == furthest)
        .and_then(|b| b.chapters);
    if let Some((_, last)) = chapter {
        let have = crate::store::counted_progress(pool, user_id, title_id)
            .await?
            .unwrap_or(0);
        if last > have {
            crate::store::set_local_progress(pool, user_id, title_id, last).await?;
        }
    }
    Ok(())
}

/// A press on a volume: read up to its end, or from it on not read.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
pub struct Press {
    /// The printing it is of; the one followed when it is not said.
    #[serde(default)]
    pub edition: Option<i64>,
    pub volume: i64,
    pub read: bool,
}

/// Whether a book is the manga's last: AniList's count of volumes says so
/// for its own, the chapters it ends with for one whose chapters are known,
/// and its place in a printing nothing else is known of. Pure.
fn is_last(set: &Set, book: &Book, volumes: Option<i64>, chapters: Option<i64>) -> bool {
    let Some(place) = book.whole_place() else {
        return false;
    };
    let furthest = set.books.iter().filter_map(Book::whole_place).max();
    if let (Some((_, last)), Some(chapters)) = (book.chapters, chapters) {
        if last >= chapters {
            return true;
        }
    }
    match volumes {
        Some(volumes) if set.edition == records::OWN => place >= volumes,
        // Three to a book: the seventh of a 21-volume manga is its last.
        Some(volumes) if holds::in_one(&set.name).is_some() => {
            place * holds::in_one(&set.name).unwrap_or(1) >= volumes
        }
        // The furthest Hardcover has of a printing may not be its last: more
        // issues left than it holds itself are in a volume still missing.
        _ => {
            furthest == Some(place)
                && book
                    .chapters
                    .zip(chapters)
                    .is_none_or(|((first, last), all)| all - last <= last - first)
        }
    }
}

/// `of` for something pressed, which is not asked twice: when the volumes are
/// being looked up, for this reader or another with the page open, it waits
/// for them a while.
async fn settled(state: &AppState, title_id: i64, viewer: i64) -> AppResult<Volumes> {
    let until = tokio::time::Instant::now() + PRESSED_WAIT;
    loop {
        let found = of(state, title_id, viewer).await?;
        if !found.pending || tokio::time::Instant::now() >= until {
            return Ok(found);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Tick a volume of a manga, or take the tick back, in the printing it is
/// of. A manga not in the library yet goes in as Reading; the last volume of
/// one that has ended completes it; taking one back from a completed manga
/// makes it Reading again.
pub async fn tick(state: &AppState, user_id: i64, title_id: i64, press: Press) -> AppResult<()> {
    use crate::store;
    let pool = &state.pool;
    let found = settled(state, title_id, user_id).await?;
    let edition = press.edition.unwrap_or(found.edition);
    let known = found
        .sets
        .iter()
        .find(|s| s.edition == edition && s.ticks)
        .and_then(|s| {
            let book = s
                .books
                .iter()
                .find(|b| b.whole_place() == Some(press.volume))?;
            (s.by_hand || book.chapters.is_some()).then_some((s, book))
        });
    let Some((set, book)) = known else {
        return Err(AppError::BadRequest(
            "This volume can't be marked read yet. Try again in a moment.".into(),
        ));
    };
    let entry = store::get_entry(pool, user_id, title_id).await?;
    let status = |to: &str| store::LibraryPatch {
        status: Some(to.to_string()),
        ..Default::default()
    };
    if entry.is_none() {
        if !press.read {
            return Err(AppError::NotFound("not in your library".into()));
        }
        store::apply_patch(pool, user_id, title_id, &status("watching")).await?;
    }
    if edition != found.edition {
        follow_set(pool, user_id, title_id, set).await?;
    }
    let was = entry.map_or_else(|| "watching".to_string(), |e| e.status);
    let row = crate::catalog::get_title(pool, title_id).await?;
    let ended = matches!(row.tmdb_status.as_deref(), Some("Ended" | "Canceled"));
    let chapters = row.episode_count.filter(|n| *n > 0);
    let volumes = row.season_count.filter(|n| *n > 0);
    let last = press.read && ended && is_last(set, book, volumes, chapters);

    if set.by_hand {
        let places: Vec<i64> = set
            .books
            .iter()
            .filter_map(Book::whole_place)
            .filter(|p| *p <= press.volume)
            .collect();
        let now = crate::clock::Stamp::stamp(&chrono::Utc::now());
        if press.read {
            store::tick_volumes(pool, user_id, title_id, edition, &places, Some(&now)).await?;
        } else {
            store::untick_volumes(pool, user_id, title_id, edition, press.volume).await?;
            if was == "completed" {
                // All of it was read, on days nobody said.
                let before = &places[..places.len().saturating_sub(1)];
                store::tick_volumes(pool, user_id, title_id, edition, before, None).await?;
                // How many chapters those hold is what nobody knows.
                store::set_local_progress(pool, user_id, title_id, 0).await?;
            }
        }
        if (press.read && was == "planned") || (!press.read && was == "completed") {
            store::apply_patch(pool, user_id, title_id, &status("watching")).await?;
        }
        if last {
            store::apply_patch(pool, user_id, title_id, &status("completed")).await?;
            let have = store::counted_progress(pool, user_id, title_id)
                .await?
                .unwrap_or(0);
            let all = chapters.unwrap_or(0).max(have);
            store::set_local_progress(pool, user_id, title_id, all).await?;
        }
        return Ok(());
    }

    let (first, end) = book.chapters.unwrap_or_default();
    // Marking a volume read never takes chapters back: a press from a stale
    // card, on a volume before where the reader is, would delete their reads.
    let have = store::counted_progress(pool, user_id, title_id)
        .await?
        .unwrap_or(0);
    let count = match (press.read, last) {
        // Its last volume may leave out a chapter never collected.
        (true, true) => chapters.unwrap_or(0).max(end).max(have),
        (true, false) => end.max(have),
        (false, _) => (first - 1).max(0),
    };
    if !press.read {
        store::untick_volumes(pool, user_id, title_id, edition, press.volume).await?;
    }
    crate::release::set_count(pool, user_id, title_id, count).await?;
    if last {
        store::apply_patch(pool, user_id, title_id, &status("completed")).await?;
    } else if count == 0 && was == "completed" {
        store::apply_patch(pool, user_id, title_id, &status("watching")).await?;
    }
    Ok(())
}

/// Whether a book's name is a printing's: "Berserk, Vol. 1", "Vagabond
/// (2-in-1 Omnibus)". Pure.
fn names_a_volume(name: &str) -> bool {
    holds::in_one(name).is_some()
        || text::words(name).iter().any(|w| {
            matches!(
                w.as_str(),
                "vol" | "volume" | "omnibus" | "deluxe" | "vizbig"
            )
        })
}

/// The manga a book is a volume of, among those Frog keeps: named like it
/// but for the words that say which volume. `drawn` when the book's own
/// record says it is a graphic novel, which then needs no such words; a
/// novel of a manga's name (*Monster*) is no volume of it. Such a book is
/// that manga, never a title of its own.
pub async fn manga_of_book(pool: &SqlitePool, name: &str, drawn: bool) -> AppResult<Option<i64>> {
    if !(drawn || names_a_volume(name)) {
        return Ok(None);
    }
    let mut work = match crate::quality::volume_of(name) {
        Some(before) => text::words(&before),
        None => text::words(&text::work_named(name)),
    };
    // "Berserk Deluxe Edition 3" says which book it is without a word for it.
    let number = |w: &String| w.chars().all(|c| c.is_ascii_digit());
    if names_a_volume(name) && work.len() > 1 && work.last().is_some_and(number) {
        work.pop();
    }
    if work.is_empty() {
        return Ok(None);
    }
    let rows: Vec<(i64, String, Option<String>)> = sqlx::query_as(
        "SELECT id, name, original_name FROM title
          WHERE kind = 'manga' AND light_novel = 0 AND merged_into IS NULL
            AND search_name LIKE ? ORDER BY id",
    )
    .bind(format!("%{}%", work[0]))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().find_map(|(id, named, original)| {
        [Some(named), original]
            .into_iter()
            .flatten()
            .any(|n| text::words(&n) == work)
            .then_some(id)
    }))
}

/// The comics a book may be a volume of, by its name alone: those of
/// Metron's that Frog keeps. Several series are called Batman, so a name is
/// no proof; that the book is among the comic's volumes is (`place_in`).
async fn comics_named(pool: &SqlitePool, name: &str) -> AppResult<Vec<i64>> {
    let named = crate::quality::collected_of(name).unwrap_or_else(|| name.to_string());
    let work = comics::bare(&named);
    let Some(first) = work.first() else {
        return Ok(Vec::new());
    };
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT t.id, t.name FROM title t
           JOIN title_external e ON e.title_id = t.id AND e.provider = 'metron' AND e.is_primary = 1
          WHERE t.kind = 'comic' AND t.merged_into IS NULL AND t.search_name LIKE ? ORDER BY t.id",
    )
    .bind(format!("%{first}%"))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter(|(_, named)| comics::bare(named) == work)
        .map(|(id, _)| id)
        .collect())
}

/// The printing and the volume a book is among a title's, when it can be
/// ticked there.
fn place_in(found: &Volumes, hardcover: &[i64]) -> Option<(i64, i64)> {
    found.sets.iter().filter(|s| s.ticks).find_map(|set| {
        let it = set
            .books
            .iter()
            .find(|b| b.hardcover_id.is_some_and(|id| hardcover.contains(&id)))?;
        (set.by_hand || it.chapters.is_some()).then_some((set.edition, it.whole_place()?))
    })
}

/// The comic a book of Hardcover's opens as, when it is one of its volumes.
/// Only for a page someone opens: an import or an add keeps the volume as it
/// is, and `gather_strays` ticks it in the comic, since "read volume 1" is
/// not "read the comic".
pub async fn comic_opened(state: &AppState, book: i64) -> AppResult<Option<i64>> {
    let detail = crate::hardcover::detail(state, book).await?;
    let name = detail["name"].as_str().unwrap_or("");
    for comic in comics_named(&state.pool, name).await? {
        if place_in(&of(state, comic, 0).await?, &[book]).is_some() {
            return Ok(Some(comic));
        }
    }
    Ok(None)
}

/// Volumes kept as titles of their own before a volume was its manga or its
/// comic: each becomes that title in every library that holds it, ticked when it was
/// read, and its address leads there. One still being looked up waits for
/// the next time.
pub async fn gather_strays(state: &AppState) -> AppResult<()> {
    use crate::store;
    let pool = &state.pool;
    let books: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, name FROM title t WHERE merged_into IS NULL
            AND (kind = 'book' OR kind = 'comic' AND EXISTS (
                 SELECT 1 FROM title_external e WHERE e.title_id = t.id
                    AND e.provider = 'hardcover' AND e.is_primary = 1))
            AND (search_name LIKE '%vol%' OR search_name LIKE '%omnibus%'
                 OR search_name LIKE '%compendium%'
                 OR search_name LIKE '%deluxe%' OR search_name LIKE '%-in-1%')",
    )
    .fetch_all(pool)
    .await?;
    for (book, name) in books {
        let works = match manga_of_book(pool, &name, false).await? {
            Some(manga) => vec![manga],
            None => comics_named(pool, &name).await?,
        };
        let hardcover = crate::catalog::externals(pool, book).await?.hardcover;
        // The printing and the volume it is there. A name alone is no proof
        // (a novel's "Vol. 1" beside a manga of its name), and joining
        // cannot be taken back: a book that is not among the manga's own, or
        // cannot be ticked there yet, stays a book.
        let mut place = None;
        for work in works {
            let found = of(state, work, 0).await?;
            if !found.pending {
                place = place.or(place_in(&found, &hardcover).map(|at| (work, at)));
            }
        }
        let Some((manga, (edition, volume))) = place else {
            continue;
        };
        // Whether every reader's copy went over; the title is the manga's
        // only then, so nobody's entry is left on a merged title.
        let mut whole = true;
        for user in store::keepers_of(pool, book).await? {
            let Some(entry) = store::get_entry(pool, user, book).await? else {
                store::move_on_shelves(pool, user, book, manga).await?;
                continue;
            };
            let kept = store::get_entry(pool, user, manga).await?;
            let none = kept.is_none();
            let read = entry.status == "completed";
            if read {
                // Every volume read is ticked, not only a reader's first.
                // Someone who follows another printing keeps the book: a
                // tick here would change the printing they chose.
                let fits = none || followed(pool, user, manga).await? == edition;
                let press = Press {
                    edition: Some(edition),
                    volume,
                    read: true,
                };
                let ticked = if fits {
                    tick(state, user, manga, press).await
                } else {
                    Err(AppError::BadRequest("another printing".into()))
                };
                // Asked again every run, so said quietly.
                if let Err(e) = ticked {
                    tracing::debug!(book, manga, user, error = %e, "a volume kept as a book stays one");
                    whole = false;
                    continue;
                }
            }
            store::move_on_shelves(pool, user, book, manga).await?;
            // What was said of the volume is kept where the manga has none.
            let patch = store::LibraryPatch {
                status: (none && !read).then(|| entry.status.clone()),
                rating: kept
                    .as_ref()
                    .is_none_or(|k| k.rating.is_none())
                    .then_some(entry.rating),
                notes: kept
                    .as_ref()
                    .is_none_or(|k| k.notes.is_none())
                    .then(|| entry.notes.clone()),
                favourite: (none && entry.favourite).then_some(true),
                private: (none && entry.private).then_some(true),
                ..Default::default()
            };
            store::apply_patch(pool, user, manga, &patch).await?;
            store::remove_entry(pool, user, book).await?;
        }
        if whole {
            crate::catalog::merge_title(pool, book, manga).await?;
            tracing::info!(
                book,
                manga,
                "a volume kept on its own is its manga or comic now"
            );
        }
    }
    Ok(())
}

/// The printing an account follows a manga in; 0, its own volumes, unless
/// they chose another.
async fn followed(pool: &SqlitePool, user_id: i64, title_id: i64) -> AppResult<i64> {
    let row: Option<(i64,)> =
        sqlx::query_as("SELECT edition FROM library_entry WHERE user_id = ? AND title_id = ?")
            .bind(user_id)
            .bind(title_id)
            .fetch_optional(pool)
            .await?;
    Ok(row.map_or(records::OWN, |r| r.0))
}

/// Follow a manga in another printing, or in its own volumes again
/// (`records::OWN`); one not in the library goes in as Reading. How far the
/// reader is stays as it is, counted in chapters, and the volumes ticked by
/// hand stay with the printing they are of.
pub async fn follow(state: &AppState, user_id: i64, title_id: i64, edition: i64) -> AppResult<()> {
    let pool = &state.pool;
    let found = settled(state, title_id, user_id).await?;
    let set = found
        .sets
        .iter()
        .find(|s| s.edition == edition && s.ticks)
        .ok_or_else(|| {
            AppError::BadRequest("This edition can't be followed by its volumes.".into())
        })?;
    if crate::store::get_entry(pool, user_id, title_id)
        .await?
        .is_none()
    {
        let reading = crate::store::LibraryPatch {
            status: Some("watching".into()),
            ..Default::default()
        };
        crate::store::apply_patch(pool, user_id, title_id, &reading).await?;
    }
    follow_set(pool, user_id, title_id, set).await
}

async fn follow_set(pool: &SqlitePool, user_id: i64, title_id: i64, set: &Set) -> AppResult<()> {
    if set.edition != records::OWN {
        records::name_edition(pool, title_id, set.edition, &set.name).await?;
    }
    sqlx::query("UPDATE library_entry SET edition = ? WHERE user_id = ? AND title_id = ?")
        .bind(set.edition)
        .bind(user_id)
        .bind(title_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// The books alone. Empty without Hardcover's key.
async fn books_of(state: &AppState, title_id: i64) -> AppResult<Volumes> {
    if !crate::hardcover::enabled(state) {
        return Ok(Volumes::default());
    }
    let pending = Volumes {
        pending: true,
        ..Volumes::default()
    };
    let Some(looking) = Looking::start(title_id) else {
        return Ok(pending);
    };
    let owned = state.clone();
    let task = tokio::spawn(async move {
        let _looking = looking;
        let (row, detail) = crate::catalog::load(&owned, title_id).await?;
        let manga = Manga::of(&row.name, &detail);
        let began = row
            .release_date
            .as_deref()
            .and_then(|d| d.get(..4))
            .and_then(|y| y.parse().ok());
        if row.kind == "comic" {
            let sets = comics::for_comic(&owned, &manga, began).await?;
            let novels = Vec::new();
            return Ok(Found {
                sets: without_wrong_years(sets),
                novels,
            });
        }
        let sets = for_manga(&owned, &manga).await?;
        if manga.novel {
            return Ok(Found {
                sets: without_wrong_years(sets),
                novels: Vec::new(),
            });
        }
        let mut docs = Vec::new();
        for name in manga.names.iter().take(1) {
            // The novels are an extra: the volumes stand without them.
            match crate::hardcover::novels_named(&owned, name).await {
                Ok(found) => docs.extend(found),
                Err(e) => tracing::info!(title_id, error = %e, "a manga's novels not read"),
            }
        }
        let novels = novels(&docs, &manga, began);
        Ok::<_, crate::error::AppError>(Found {
            sets: without_wrong_years(sets),
            novels,
        })
    });
    match timeout(WAIT, task).await {
        Ok(Ok(Ok(found))) => Ok(Volumes {
            pending: false,
            sets: found.sets,
            novels: found.novels,
            ..Volumes::default()
        }),
        Ok(Ok(Err(e))) => {
            tracing::info!(title_id, error = %e, "Hardcover volumes not read");
            Ok(Volumes::default())
        }
        Ok(Err(e)) => {
            tracing::warn!(title_id, error = %e, "Hardcover volumes lookup stopped");
            Ok(Volumes::default())
        }
        // Still running: it goes on behind this answer and keeps what it
        // finds, so asking again is answered from that.
        Err(_) => Ok(pending),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_series_name_fits_as_the_volumes_an_edition_or_not_at_all() {
        assert_eq!(fit("Berserk", "Berserk"), Some(Fit::Plain));
        assert_eq!(
            fit("Berserk of Gluttony (Manga)", "Berserk of Gluttony"),
            Some(Fit::Plain)
        );
        assert_eq!(fit("Berserk Deluxe Edition", "Berserk"), Some(Fit::Edition));
        assert_eq!(
            fit("Vagabond (2-in-1 Omnibus)", "Vagabond"),
            Some(Fit::Edition)
        );
        assert_eq!(
            fit("One Piece (Omnibus Edition)", "ONE PIECE"),
            Some(Fit::Edition)
        );
        assert_eq!(fit("Berserk of Gluttony", "Berserk"), None);
        assert_eq!(
            fit("Berserk of Gluttony (Light Novel)", "Berserk of Gluttony"),
            None
        );
        assert_eq!(fit("Berserk (Paweł Majka)", "Berserk"), None);
        assert_eq!(fit("Berserk Max", "Berserk"), None);
        assert_eq!(fit("Berserker", "Berserk"), None);
        assert_eq!(fit("Anything", ""), None);
    }

    #[test]
    fn a_novel_made_from_a_manga_is_told_from_one_that_shares_its_name() {
        let doc = |id: i64, title: &str, by: &[&str], year: i64, genre: &str, category: i64| {
            json!({
                "id": id, "title": title, "author_names": by, "release_year": year,
                "users_count": 10, "genres": [genre], "book_category_id": category,
                "image": { "url": format!("https://assets.hardcover.app/edition/{id}/a.jpg") },
            })
        };
        let manga = |name: &str, author: &str| Manga {
            names: vec![name.into()],
            authors: vec![author.into()],
            novel: false,
        };
        let names = |docs: &[Value], m: &Manga, began: i64| -> Vec<String> {
            novels(docs, m, Some(began))
                .into_iter()
                .map(|b| b.name)
                .collect()
        };
        let one_piece = [
            doc(
                1,
                "One Piece: Ace's Story",
                &["Shō Hinata", "Eiichiro Oda"],
                2020,
                "Fantasy",
                1,
            ),
            // Drawn by someone else, a volume, a guide.
            doc(
                2,
                "One Piece: Ace's Story―The Manga, Vol. 1",
                &["Boichi"],
                2024,
                "Manga",
                4,
            ),
            doc(
                3,
                "One Piece, Vol. 3",
                &["Eiichiro Oda", "A Translator"],
                2003,
                "Manga",
                1,
            ),
            doc(
                4,
                "One Piece: Color Walk",
                &["Eiichiro Oda"],
                2005,
                "Manga",
                1,
            ),
        ];
        let volumes = [
            doc(
                8,
                "One Piece, tom 12",
                &["Eiichiro Oda", "Someone Else"],
                2022,
                "Manga",
                1,
            ),
            doc(
                9,
                "One Piece (Light Novel), Vol. 7",
                &["Someone Else"],
                2018,
                "Light Novel",
                10,
            ),
            doc(
                10,
                "One Piece: Alltag - Light Novel #1",
                &["Eiichiro Oda", "Someone Else"],
                2013,
                "Manga",
                1,
            ),
        ];
        assert!(names(&volumes, &manga("One Piece", "Eiichiro Oda"), 1997).is_empty());
        assert_eq!(
            names(&one_piece, &manga("One Piece", "Eiichiro Oda"), 1997),
            ["One Piece: Ace's Story"]
        );
        let berserk = [
            doc(
                5,
                "Berserk of Gluttony (Light Novel), Vol. 1",
                &["Ichika Isshiki"],
                2020,
                "Light Novel",
                1,
            ),
            doc(6, "Berserk", &["Tim Lebbon"], 1997, "Horror", 1),
        ];
        assert!(names(&berserk, &manga("Berserk", "Kentarou Miura"), 1989).is_empty());
        // Another writer's light novel, older than nothing it came from.
        let death_note = [doc(
            7,
            "Death Note: Another Note",
            &["NISIOISIN"],
            2006,
            "Light Novel",
            10,
        )];
        assert_eq!(
            names(&death_note, &manga("Death Note", "Tsugumi Ohba"), 2003),
            ["Death Note: Another Note"]
        );
        // The light novel a manga was drawn from came first.
        assert!(names(&death_note, &manga("Death Note", "Tsugumi Ohba"), 2010).is_empty());
    }

    #[test]
    fn a_series_under_its_makers_name_is_the_manga() {
        let monster = Manga {
            names: vec!["Monster".into()],
            authors: vec!["Naoki Urasawa".into()],
            novel: false,
        };
        assert_eq!(
            without_maker("Naoki Urasawa's Monster", &monster),
            "monster"
        );
        assert_eq!(
            without_maker("Grimm's Fairy Tales", &monster),
            "Grimm's Fairy Tales"
        );
        let found = |id: i64, name: &str, books: i64| Series {
            id,
            name: name.into(),
            author: Some("Naoki Urasawa".into()),
            readers: 10,
            books,
        };
        let chosen = choose(
            &[
                found(1, "Monster", 0),
                found(2, "Naoki Urasawa's Monster", 40),
                found(3, "Monster: The Perfect Edition", 21),
            ],
            &monster,
        );
        assert_eq!(chosen, [2, 3]);
    }

    #[test]
    fn a_series_named_beside_its_japanese_name_or_its_makers_is_the_manga() {
        let manga = |name: &str, authors: &[&str]| Manga {
            names: vec![name.into()],
            authors: authors.iter().map(|a| a.to_string()).collect(),
            novel: false,
        };
        let found = |id: i64, name: &str| Series {
            id,
            name: name.into(),
            author: None,
            readers: 10,
            books: 5,
        };
        let elite = [
            found(1, "Classroom of the Elite (Manga)"),
            found(2, "Classroom of the Elite (Light Novel)"),
        ];
        let mut novel = manga("Classroom of the Elite", &["Shougo Kinugasa"]);
        novel.novel = true;
        assert_eq!(choose(&elite, &novel), vec![2]);
        let pluto = manga("Pluto", &["Naoki Urasawa", "Osamu Tezuka"]);
        assert_eq!(choose(&[found(1, "Pluto: Urasawa x Tezuka")], &pluto), [1]);
        let claymore = manga("Claymore", &["Norihiro Yagi"]);
        assert_eq!(choose(&[found(2, "クレイモア / Claymore")], &claymore), [2]);
        let inuyasha = manga("InuYasha", &["Rumiko Takahashi"]);
        assert_eq!(
            choose(
                &[
                    found(3, "犬夜叉 [Inuyasha]"),
                    found(4, "犬夜叉 ワイド版 [Inuyasha Wideban]")
                ],
                &inuyasha
            ),
            [3, 4]
        );
        let parasyte = manga("Parasyte", &["Hitoshi Iwaaki"]);
        assert_eq!(
            choose(&[found(5, "Parasyte (8-Volume Edition)")], &parasyte),
            [5]
        );
        assert_eq!(
            before_subtitle("Uzumaki: Spiral into Horror").as_deref(),
            Some("Uzumaki")
        );
        assert_eq!(before_subtitle("Monster"), None);
        assert_eq!(before_subtitle("Re:"), None);
        // A name that is only its maker's stays as it is.
        assert_eq!(without_maker("Urasawa", &pluto), "Urasawa");
    }

    #[test]
    fn a_printing_missing_most_of_itself_is_not_shown() {
        let book = |position: f64| Book {
            chapters: None,
            position,
            name: String::new(),
            cover: None,
            hardcover_id: Some(position as i64),
            year: None,
        };
        let set = |name: &str, places: &[f64]| Set {
            edition: 1,
            ticks: false,
            by_hand: false,
            said: Vec::new(),
            name: name.into(),
            books: places.iter().map(|p| book(*p)).collect(),
        };
        let kept = whole_enough(vec![
            set("Blade of the Immortal", &[3.0, 4.0, 5.0]),
            set("Blade of the Immortal Omnibus", &[4.0, 5.0, 7.0, 10.0]),
            set("Gantz Perfect", &[2.0]),
            set("Gantz Omnibus", &[1.0, 2.0, 3.0]),
        ]);
        let names: Vec<_> = kept.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Blade of the Immortal", "Gantz Omnibus"]);
    }

    #[test]
    fn a_part_of_a_saga_is_also_asked_by_its_own_name() {
        assert_eq!(
            part_named("JoJo's Bizarre Adventure: Part 8—JoJolion").as_deref(),
            Some("JoJolion")
        );
        assert_eq!(
            part_named("JoJo's Bizarre Adventure Part 3: Stardust Crusaders").as_deref(),
            Some("Stardust Crusaders")
        );
        assert_eq!(part_named("Berserk"), None);
        assert_eq!(part_named("Part-Time Lover"), None);
        let manga = Manga::of("JoJo's Bizarre Adventure: Part 8—JoJolion", &json!({}));
        assert_eq!(
            manga.names,
            ["JoJo's Bizarre Adventure: Part 8—JoJolion", "JoJolion"]
        );
    }

    #[test]
    fn a_manga_is_asked_by_its_latin_names_once_each() {
        let detail = json!({
            "name": "Berserk", "original_name": "ベルセルク",
            "created_by": [{ "id": -1, "name": "Kentarou Miura" }]
        });
        let manga = Manga::of("Berserk", &detail);
        assert_eq!(manga.names, ["Berserk"]);
        assert_eq!(manga.authors, ["Kentarou Miura"]);
        let romaji = Manga::of(
            "Attack on Titan",
            &json!({ "original_name": "Shingeki no Kyojin" }),
        );
        assert_eq!(romaji.names, ["Attack on Titan", "Shingeki no Kyojin"]);
    }

    #[test]
    fn a_namesake_by_someone_else_is_not_the_manga() {
        let named = |id: i64, author: Option<&str>, readers: i64| Series {
            id,
            name: "Invincible".into(),
            author: author.map(str::to_string),
            readers,
            books: 3,
        };
        let found = [
            named(1, Some("Amy Reed"), 900),
            named(2, Some("Robert Kirkman"), 5),
        ];
        let manga = Manga {
            names: vec!["Invincible".into()],
            authors: vec!["Robert Kirkman".into()],
            novel: false,
        };
        assert_eq!(choose(&found, &manga), [2]);
        // Nobody known to have made it: the best read stands, once.
        let unknown = Manga {
            names: vec!["Invincible".into()],
            authors: Vec::new(),
            novel: false,
        };
        assert_eq!(choose(&found, &unknown), [1]);
    }
}
