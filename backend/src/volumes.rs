//! A manga's volumes, each with its own cover.
//!
//! AniList, where Frog's manga come from, counts a manga's volumes and
//! shows one cover for all of them. Hardcover keeps every volume as a book
//! in a series, and every other printing (a Deluxe Edition, an omnibus) as
//! a series of its own. So a manga's page asks Hardcover for the series
//! named like the manga (`choose`) and lists each as a set: the plain
//! volumes first, then each edition, one book for each place
//! (`hardcover::places::one_per_place`).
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

use crate::anilist::theirs::{self, Theirs, Work};
use crate::error::{AppError, AppResult};
use crate::hardcover::{forms, places};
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

/// The most series asked for, since some turn out to be none: abroad only,
/// or a few books of a printing.
const ASKED_MOST: usize = 10;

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
    /// Its other names, romaji and in its own script among them, which
    /// Hardcover files some series under: Maid-sama's English volumes are
    /// "会長はメイド様! [Kaichou wa Maid Sama!]", and its "Maid-sama!" four
    /// Russian ones.
    pub also: Vec<String>,
    /// The first of those, its title in romaji.
    pub romaji: Option<String>,
    /// AniList's id for it.
    pub id: Option<i64>,
    /// One story on its own, never a series.
    pub one_shot: bool,
    /// How many volumes AniList counts, once it has ended.
    pub volumes: Option<i64>,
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
        let also = detail["also_named"]
            .as_array()
            .into_iter()
            .flatten()
            .chain([&detail["original_name"]])
            .filter_map(Value::as_str)
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty() && !names.contains(n))
            .collect();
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
            also,
            romaji: detail["also_named"][0]
                .as_str()
                .map(|n| n.trim().to_string()),
            id: (detail["source"].as_str() == Some("anilist"))
                .then(|| detail["id"].as_i64())
                .flatten(),
            one_shot: detail["anime_format"].as_str() == Some("ONE_SHOT"),
            volumes: None,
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
    if matches!(rest, [one] if DRAWN_WORDS.contains(&one.as_str())) {
        return Some(Fit::Plain);
    }
    a_printing(rest).then_some(Fit::Edition)
}

/// What a series says after a manga's name to be told from its novel:
/// "Solo Leveling (Comic)".
const DRAWN_WORDS: [&str; 6] = ["manga", "comic", "comics", "webtoon", "manhwa", "manhua"];

/// A word that says which printing a series is, or counts the volumes in
/// each book ("2 in 1", "3 in 1").
fn names_a_printing(word: &str) -> bool {
    EDITION_WORDS.contains(&word) || word == "in" || word.chars().all(|c| c.is_ascii_digit())
}

/// Whether what follows a manga's name says which printing a series is: only
/// words that do, or a name of the publisher's own that ends in "Edition"
/// ("Death Note: Black Edition", "Fullmetal Alchemist: Fullmetal Edition").
fn a_printing(rest: &[String]) -> bool {
    rest.iter().all(|w| names_a_printing(w))
        || (rest.len() <= 4
            && rest
                .last()
                .is_some_and(|w| w == "edition" || w == "editions"))
}

/// How a series fits a manga by any name of the manga's: one of them, two in
/// a row ("Your Lie In April / 四月は君の嘘 [Shigatsu wa Kimi no Uso]"), or
/// its own script's when that is all the series writes in it. A printing
/// told by how many books it has is the manga's own when it has as many:
/// "Dragon Ball (42 Books)", beside a "Dragon Ball Z" that is its second
/// half. Pure.
fn fits(series: &str, manga: &Manga) -> Option<Fit> {
    let named = without_maker(series, manga);
    let named = manga
        .volumes
        .and_then(|all| without_count(&named, all))
        .unwrap_or(named);
    let names: Vec<&String> = manga.names.iter().chain(&manga.also).collect();
    if let Some(best) = names.iter().filter_map(|n| fit(&named, n)).min() {
        return Some(best);
    }
    // What is left once its names are taken off the front.
    let mut left = text::words(&named);
    let before = left.len();
    while let Some(taken) = names
        .iter()
        .map(|n| text::words(n))
        .filter(|n| !n.is_empty() && left.starts_with(n))
        .map(|n| n.len())
        .max()
    {
        left.drain(..taken);
    }
    let (own, rest): (Vec<String>, Vec<String>) = text::words(series)
        .into_iter()
        .partition(|w| w.chars().any(in_its_own_script));
    let own = own.concat();
    if left.len() == before {
        if own.is_empty() || !names.iter().any(|n| text::words(n).concat() == own) {
            return None;
        }
        // The rest spells the same name in letters, in a way of its own.
        left = rest
            .into_iter()
            .filter(|w| names_a_printing(w) || w.starts_with("novel"))
            .collect();
    }
    left.retain(|w| !DRAWN_WORDS.contains(&w.as_str()) && w != "s" && w != "the");
    if left.is_empty() {
        Some(Fit::Plain)
    } else {
        a_printing(&left).then_some(Fit::Edition)
    }
}

/// Whether a series may be by the manga's maker: one of them is unknown, or
/// their names share a word. AniList writes Kentarou Miura and Hardcover
/// Kentaro Miura, so the whole name is not asked; initials and short words
/// do not count.
fn same_maker(series: &Series, manga: &Manga) -> bool {
    // A name in another script says nothing beside one in letters.
    let latin = |a: &&String| a.chars().any(|c| c.is_ascii_alphabetic());
    let Some(author) = series.author.as_ref().filter(latin) else {
        return true;
    };
    if manga.authors.is_empty() {
        return true;
    }
    let words = text::words(author);
    // "Si-Ru" and "Siru".
    if manga
        .authors
        .iter()
        .any(|a| text::words(a).concat() == words.concat())
    {
        return true;
    }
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
        .filter(|w| !w.chars().any(in_its_own_script))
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

/// A series' name without its count of books at the end, when that is
/// `volumes`: "(42 Books)", "(27-Volume Edition)", "(5 volumes)". Pure.
fn without_count(series: &str, volumes: i64) -> Option<String> {
    let words = text::words(series);
    let at = words.iter().rposition(|w| *w == volumes.to_string())?;
    let counts = match &words[at + 1..] {
        [one] => ["books", "volumes", "vols"].contains(&one.as_str()),
        [one, two] => one == "volume" && two == "edition",
        _ => false,
    };
    (counts && at > 0).then(|| words[..at].join(" "))
}

/// The series that may be a light novel's: those of its name that say they
/// are, else those that do not say they are a manga's. The manga drawn from
/// it has the same name and the same author. Another novel by its author
/// says nothing of this one: My Youth Romantic Comedy's fourteen volumes
/// went for a series of short stories that called itself a light novel. One
/// nobody reads gives way to a fuller one people do: Killing Slimes'
/// eighteen went for two.
fn novel_series(found: &[Series], manga: &Manga) -> Vec<Series> {
    let said: Vec<Series> = found
        .iter()
        .filter(|s| s.books > 0 && without_novel(&s.name).is_some())
        .filter(|s| same_maker(s, manga) && fits(&s.name, manga).is_some())
        .cloned()
        .collect();
    let most = said.iter().map(|s| s.books).max().unwrap_or(0);
    let read = |s: &&Series| {
        s.books > most
            && s.readers > 0
            && same_maker(s, manga)
            && fits(&s.name, manga) == Some(Fit::Plain)
            && !text::words(&s.name).iter().any(|w| w == "manga")
    };
    if !said.is_empty() && (said.iter().any(|s| s.readers > 0) || !found.iter().any(|s| read(&s))) {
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

/// Japanese script, or Korean, whole or in the parts `text::fold` leaves.
fn in_its_own_script(c: char) -> bool {
    in_japanese_script(c) || matches!(c, '\u{ac00}'..='\u{d7a3}' | '\u{1100}'..='\u{11ff}')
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
        novels = novel_series(found, manga);
        &novels
    } else {
        found
    };
    let mut fits: Vec<(Fit, &Series)> = found
        .iter()
        .filter(|s| s.books > 0 && same_maker(s, manga))
        .filter_map(|s| Some((fits(&s.name, manga)?, s)))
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
        if out.len() == ASKED_MOST {
            break;
        }
    }
    out
}

/// Fewest words of a name nobody else gives a series by chance.
const TELLING_WORDS: usize = 3;

/// Who made the series of a manga's whole name when no maker's name agrees:
/// AniList credits Yoshiyuki Okamura for Fist of the North Star and
/// Hardcover Buronson, his pen name. Only for a name long enough to be
/// nobody else's; the series still has to be told as this one is. Pure.
fn pen_name(found: &[Series], manga: &Manga) -> Option<String> {
    found
        .iter()
        .filter(|s| s.books > 0 && fits(&s.name, manga) == Some(Fit::Plain))
        .filter(|s| {
            manga.names.iter().any(|n| {
                let words = text::words(n);
                words.len() >= TELLING_WORDS && text::words(&s.name).starts_with(&words)
            })
        })
        .max_by_key(|s| (s.readers, s.books))?
        .author
        .clone()
}

/// Whether a series can be a manga of this many volumes. One that runs far
/// past them is what the manga is a side story of, or a longer work of the
/// same name: Tokyo Ghoul's fourteen for *Tokyo Ghoul: Jack*, which is one,
/// and Dumas' seven for the three of *Gankutsuou*. Half as many again is
/// still the same work in thinner books (Solo Leveling's). Pure.
fn as_long(series: &Value, volumes: Option<i64>) -> bool {
    let last = series["books"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e["position"].as_f64())
        .fold(0.0, f64::max);
    volumes.is_none_or(|all| last <= (all + (all / 2).max(2)) as f64)
}

/// Leave a manga of one volume that one: what stands after it in its series
/// are works of their own, as The Ghost in the Shell's two sequels are at
/// AniList. Pure.
fn only_its_own(series: &mut Value, volumes: Option<i64>) {
    if volumes != Some(1) {
        return;
    }
    if let Some(books) = series["books"].as_array_mut() {
        books.retain(|e| e["position"].as_f64().is_some_and(|p| p <= 1.0));
    }
}

/// The words of a volume's name without "Vol." and, when it is the first,
/// its number: a manga of one volume is "Jujutsu Kaisen 0" at AniList and
/// "Jujutsu Kaisen, Vol. 0" at Hardcover. Pure.
fn without_volume(words: &[String]) -> Vec<String> {
    let Some(at) = words
        .iter()
        .rposition(|w| matches!(w.as_str(), "vol" | "volume"))
        .filter(|at| *at > 0)
    else {
        return words.to_vec();
    };
    let after = match &words[at + 1..] {
        [one] if one == "1" => &[],
        rest => rest,
    };
    words[..at].iter().chain(after).cloned().collect()
}

/// The book a manga or a light novel of one volume is, among a search's
/// hits: its name, its maker and told the same way, the most read. A record
/// nobody has filed yet is taken by its name and maker when none is. Pure.
fn single(docs: &[Value], manga: &Manga) -> Option<Book> {
    let names: Vec<Vec<String>> = manga
        .names
        .iter()
        .chain(&manga.also)
        .map(|n| text::words(n))
        .collect();
    // A name alone is not enough: "Cleopatra" is many books.
    if manga.authors.is_empty() {
        return None;
    }
    let mut best: Option<((bool, i64), Book)> = None;
    for doc in docs {
        let Some(name) = doc["title"].as_str().map(crate::openlibrary::tidy) else {
            continue;
        };
        let mut words = text::words(&match without_novel(&name) {
            Some(named) if manga.novel => named,
            _ => name.clone(),
        });
        if !manga.novel
            && words
                .last()
                .is_some_and(|w| DRAWN_WORDS.contains(&w.as_str()))
        {
            words.pop();
        }
        let unfiled = doc["genres"].as_array().is_none_or(Vec::is_empty);
        let told = if manga.novel {
            !forms::drawn(doc)
        } else {
            forms::drawn(doc) || !forms::is_book(doc)
        };
        let by = Series {
            id: 0,
            name: name.clone(),
            author: doc["author_names"][0].as_str().map(str::to_string),
            readers: 0,
            books: 1,
        };
        let readers = (told, doc["users_count"].as_i64().unwrap_or(0));
        if !(names.contains(&words) || names.contains(&without_volume(&words)))
            || by.author.is_none()
            || !same_maker(&by, manga)
            || !(told || unfiled)
            || best.as_ref().is_some_and(|(most, _)| *most >= readers)
        {
            continue;
        }
        let (Some(id), Some(cover)) = (
            crate::hardcover::number(&doc["id"]),
            crate::hardcover::cover_path(doc["image"]["url"].as_str()),
        ) else {
            continue;
        };
        let book = Book {
            position: 1.0,
            name,
            cover: Some(cover),
            hardcover_id: Some(id),
            year: doc["release_year"].as_i64().filter(|y| *y > 0),
            chapters: None,
        };
        best = Some((readers, book));
    }
    best.map(|(_, book)| book)
}

/// Most other series asked for beside a manga's own volumes.
const TWINS_MOST: usize = 3;

/// The other series that are a manga's own volumes by name, the most read
/// first: Hardcover often has them twice, in two languages or half in each.
/// `best_of` says which one stands. Pure.
fn twins(found: &[Series], manga: &Manga, chosen: &[i64]) -> Vec<i64> {
    let novels;
    let found = if manga.novel {
        novels = novel_series(found, manga);
        &novels
    } else {
        found
    };
    let mut plain: Vec<&Series> = found
        .iter()
        .filter(|s| s.books > 0 && !chosen.contains(&s.id) && same_maker(s, manga))
        .filter(|s| fits(&s.name, manga) == Some(Fit::Plain))
        .collect();
    plain.sort_by_key(|s| (-s.readers, -s.books));
    plain.iter().map(|s| s.id).take(TWINS_MOST).collect()
}

/// Of the series that are a manga's own volumes, the one with the most of
/// them in English, one with a cover before one without any (which is no
/// set), holding also what only the others have, unless it is all
/// of the manga in thicker books already (`in_thicker_books`): Ping Pong's
/// two took the last three of the five. Its id, and the answer with those
/// books in it. Pure.
fn best_of(mut data: Value, plain: &[i64], volumes: Option<i64>) -> (Option<i64>, Value) {
    let Some(all) = data["series"].as_array() else {
        return (None, data);
    };
    let places = |s: &Value, english: bool| -> Vec<f64> {
        places::one_per_place(s)
            .into_iter()
            .filter(|(_, e)| !english || places::tongue(&e["book"]) == places::Tongue::English)
            .map(|(place, _)| place)
            .collect()
    };
    let of = |id: &i64| all.iter().position(|s| s["id"].as_i64() == Some(*id));
    let pictured = |s: &Value| {
        places::one_per_place(s)
            .iter()
            .any(|(_, e)| places::cover(&e["book"]).is_some())
    };
    let mut ranked: Vec<(usize, usize, usize)> = plain
        .iter()
        .filter_map(of)
        .map(|at| {
            (
                places(&all[at], true).len(),
                places(&all[at], false).len(),
                at,
            )
        })
        .filter(|(_, any, _)| *any > 0)
        .collect();
    // `plain` stands in order of readers, which decides between equals.
    ranked
        .sort_by_key(|(english, any, at)| std::cmp::Reverse((pictured(&all[*at]), *english, *any)));
    let Some((_, _, best)) = ranked.first().copied() else {
        return (None, data);
    };
    let said: Vec<holds::Said> = places::one_per_place(&all[best])
        .into_iter()
        .map(|(place, entry)| holds::Said {
            place: (place.fract() == 0.0).then_some(place as i64),
            pages: entry["book"]["pages"].as_i64().filter(|n| *n > 0),
            ..holds::Said::default()
        })
        .collect();
    let others = if in_thicker_books(&said, volumes) {
        &[]
    } else {
        &ranked[1..]
    };
    let mut have = places(&all[best], false);
    let mut more: Vec<Value> = Vec::new();
    for (_, _, at) in others {
        for (place, entry) in places::one_per_place(&all[*at]) {
            if !have.contains(&place) && places::tongue(&entry["book"]) != places::Tongue::Foreign {
                have.push(place);
                more.push(entry.clone());
            }
        }
    }
    let id = all[best]["id"].as_i64();
    if let Some(books) = data["series"][best]["books"].as_array_mut() {
        books.extend(more);
    }
    (id, data)
}

mod comics;
pub mod covers;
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

/// The novels of a manga AniList does not have. Those it has are its own
/// light novels, which the page lists from there (`adaptations`).
async fn not_anilists(state: &AppState, novels: Vec<Book>, manga: &Manga) -> Vec<Book> {
    let works: Vec<Work> = novels
        .iter()
        .map(|b| Work {
            name: b.name.clone(),
            // One made from a manga carries the manga's maker beside its
            // writer (`novels` read both).
            makers: manga.authors.clone(),
            drawn: false,
        })
        .collect();
    match theirs::find(state, &works, false, false).await {
        Ok(found) => novels
            .into_iter()
            .zip(found)
            .filter(|(_, theirs)| !matches!(theirs, Some(Some(_))))
            .map(|(b, _)| b)
            .collect(),
        Err(e) => {
            tracing::info!(error = %e, "a manga's novels not checked with AniList");
            novels
        }
    }
}

/// The sets from Hardcover's series (`hardcover::series_sets`' answer), in
/// the order `chosen` gives, one book for each place. A series with no book
/// left (nobody has shelved one) is no set, nor is one with no cover at all;
/// a volume without one among others stands by its name. Pure.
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
            let places = places::one_per_place(series);
            let covers = places
                .iter()
                .any(|(_, e)| places::cover(&e["book"]).is_some());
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
                    if !covers {
                        return None;
                    }
                    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
                    said.push(holds::Said {
                        place: (position.fract() == 0.0).then_some(position as i64),
                        name: name.to_string(),
                        description: text(&book["description"]),
                        details: text(&entry["details"]),
                        pages: book["pages"].as_i64().filter(|n| *n > 0),
                    });
                    Some(Book {
                        position,
                        name: in_english(
                            name,
                            places::english_name(book),
                            series["name"].as_str(),
                            position,
                        ),
                        cover: places::cover(book),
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
/// readers file any printing under the English series. The English
/// printing's own name comes first when it has one.
fn in_english(name: &str, english: Option<&str>, series: Option<&str>, position: f64) -> String {
    let own = crate::openlibrary::tidy(name);
    let foreign = |name: &str| {
        name.chars().any(in_japanese_script)
            || text::words(name).windows(2).any(|w| {
                FOREIGN_VOLUME.contains(&w[0].as_str()) && w[1].chars().all(|c| c.is_ascii_digit())
            })
    };
    if !foreign(&own) {
        return own;
    }
    if let Some(name) = english.map(crate::openlibrary::tidy) {
        if !foreign(&name) {
            return name;
        }
    }
    match series {
        Some(series) => {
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

/// Hardcover's answer as a manga's page reads it: books that came out are
/// there whether or not somebody has marked them yet, one still to come is
/// not, and a printing other than the first keeps no book that only came out
/// abroad. Hardcover's "Berserk 2-in-1 Omnibus" is the German Max and the
/// Spanish Maximum in turns, a printing nobody can buy. Pure.
fn out_by(data: &Value, own: &[i64], today: &str) -> Value {
    let mut data = comics::with_the_unread(data);
    for series in data["series"].as_array_mut().into_iter().flatten() {
        let plain = series["id"].as_i64().is_some_and(|id| own.contains(&id));
        let Some(books) = series["books"].as_array_mut() else {
            continue;
        };
        books.retain(|e| {
            let book = &e["book"];
            let came_out = match book["release_date"].as_str() {
                Some(day) => day <= today,
                None => book["release_year"].as_i64().is_none_or(|y| {
                    today
                        .get(..4)
                        .is_some_and(|now| y.to_string().as_str() <= now)
                }),
            };
            came_out && (plain || places::tongue(book) != places::Tongue::Foreign)
        });
    }
    data
}

/// Part of a set that has to be there for the rest to be filled in.
const FILLED_FROM: i64 = 2;

/// A set with the volumes nobody has a record of standing by their names: a
/// volume between two others exists, and so do those up to the count AniList
/// gives a manga that has ended. Not for one Hardcover has hardly any of,
/// which would read as a row of blanks. Pure.
fn filled(set: &mut Set, name: &str, volumes: Option<i64>) {
    let have: Vec<i64> = set.books.iter().filter_map(Book::whole_place).collect();
    let furthest = have.iter().max().copied().unwrap_or(0);
    // AniList counts the books between two volumes as well: My Youth Romantic
    // Comedy's eighteen are fourteen and four such as 6.5.
    let between = set
        .books
        .iter()
        .filter(|b| b.position > 1.0 && b.position.fract() != 0.0)
        .count() as i64;
    let last = match volumes {
        Some(all) if set.edition == records::OWN => (all - between).max(furthest),
        _ => furthest,
    };
    if (have.len() as i64) * FILLED_FROM < last {
        return;
    }
    for place in (1..=last).filter(|p| !have.contains(p)) {
        set.books.push(Book {
            position: place as f64,
            name: format!("{name}, Vol. {place}"),
            cover: None,
            hardcover_id: None,
            year: None,
            chapters: None,
        });
        set.said.push(holds::Said {
            place: Some(place),
            name: format!("{name}, Vol. {place}"),
            ..holds::Said::default()
        });
    }
    // A book and what it says of itself go together.
    let mut both: Vec<(Book, holds::Said)> = std::mem::take(&mut set.books)
        .into_iter()
        .zip(std::mem::take(&mut set.said))
        .collect();
    both.sort_by(|a, b| a.0.position.total_cmp(&b.0.position));
    (set.books, set.said) = both.into_iter().unzip();
}

/// Whether a series is named for having as many books as the manga
/// (`without_count`). Pure.
fn counted(series: &str, manga: &Manga) -> bool {
    let named = without_maker(series, manga);
    manga
        .volumes
        .is_some_and(|all| without_count(&named, all).is_some())
}

/// The manga's own series and its other printings, with the series that
/// count its books put in their place. One that holds most of them is the
/// manga's own, alone, since the rest are numbered another way: "Dragon Ball
/// (42 Books)" beside the 26 of "Dragon Ball Z", which then stands as a
/// printing. One that holds few of them is left out: "Parasyte (10-Volume
/// Edition)" has two. Pure.
fn by_count(
    data: &Value,
    mut plain: Vec<i64>,
    mut printings: Vec<i64>,
    manga: &Manga,
) -> (Vec<i64>, Vec<i64>) {
    let of = |id: i64| {
        data["series"]
            .as_array()?
            .iter()
            .find(|s| s["id"].as_i64() == Some(id))
    };
    let counts = |id: &i64| {
        of(*id)
            .and_then(|s| s["name"].as_str())
            .is_some_and(|name| counted(name, manga))
    };
    let whole = plain.iter().copied().find(|id| {
        let held = of(*id).map_or(0, |s| places::one_per_place(s).len()) as i64;
        counts(id) && manga.volumes.is_some_and(|all| held * FILLED_FROM >= all)
    });
    match whole {
        Some(own) => {
            let others = plain.iter().copied().filter(|id| *id != own && !counts(id));
            let mut rest: Vec<i64> = others.collect();
            rest.append(&mut printings);
            (vec![own], rest)
        }
        None => {
            plain.retain(|id| !counts(id));
            (plain, printings)
        }
    }
}

/// Pages of an ordinary volume of a manga.
const PAGES: i64 = 200;

/// Whether what a series under the manga's own name holds is another
/// printing: all of its books are there, fewer than AniList counts, and each
/// as much thicker. Fist of the North Star's eighteen of 300 pages are the
/// twenty-seven, and nothing is missing after them. Pure.
fn in_thicker_books(books: &[holds::Said], volumes: Option<i64>) -> bool {
    let whole: Vec<i64> = books
        .iter()
        .filter_map(|b| b.place)
        .filter(|p| *p > 0)
        .collect();
    let count = whole.len() as i64;
    let in_order = whole.iter().copied().eq(1..=count);
    let (Some(all), Some(pages)) = (volumes, holds::pages(books)) else {
        return false;
    };
    if count == 0 || !in_order || count * 5 > all * 4 {
        return false;
    }
    let (fewer, thicker) = (all as f64 / count as f64, pages as f64 / PAGES as f64);
    (fewer * 0.8..=fewer * 1.4).contains(&thicker) && thicker >= 1.25
}

/// Whether a manga's own series is worth a row: at least half of what
/// AniList counts, or its first volume with one that came out in English. One
/// nobody gives a language needs a quarter of them. Tomodachi Game's is five
/// French volumes out of its middle, and Tanaka-kun's its fourth alone. Pure.
fn own_enough(series: &Value, volumes: Option<i64>) -> bool {
    let places = places::one_per_place(series);
    let held = places.len() as i64;
    let in_tongue = |t: places::Tongue| places.iter().any(|(_, e)| places::tongue(&e["book"]) == t);
    let Some(all) = volumes else {
        return true;
    };
    let first = places.iter().any(|(place, _)| *place <= 1.0);
    held * FILLED_FROM >= all
        || (first
            && (in_tongue(places::Tongue::English)
                || (in_tongue(places::Tongue::Unsaid) && held * 4 >= all)))
}

/// Fewest books another printing shows with.
const PRINTING_LEAST: usize = 3;

/// The sets worth showing: the first always, and another printing only
/// when Hardcover holds its first volume, a few more and at least half of
/// it. It holds one book of Gantz Perfect (the second) and four scattered
/// ones of Blade of the Immortal's omnibus, which read as a printing missing
/// most of itself. Pure.
pub fn whole_enough(sets: Vec<Set>) -> Vec<Set> {
    sets.into_iter()
        .enumerate()
        .filter(|(n, set)| *n == 0 || whole_printing(set))
        .map(|(_, set)| set)
        .take(SETS_MOST)
        .collect()
}

/// Whether Hardcover holds enough of a printing to show it (`whole_enough`).
fn whole_printing(set: &Set) -> bool {
    set.books.len() >= PRINTING_LEAST
        && set.books.iter().any(|b| b.position <= 1.0)
        && set
            .books
            .iter()
            .filter_map(Book::whole_place)
            .max()
            .is_none_or(|last| set.books.len() as i64 * FILLED_FROM >= last)
}

/// The manga's own volumes among its sets: its first, when that is under
/// the manga's name alone.
fn own_volumes(mut sets: Vec<Set>, manga: &Manga) -> Vec<Set> {
    if let Some(first) = sets.first_mut() {
        if fits(&first.name, manga) == Some(Fit::Plain)
            && !in_thicker_books(&first.said, manga.volumes)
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
    let thick = sets
        .iter()
        .find(|s| s.edition == records::OWN)
        .and_then(|s| holds::pages(&s.said));
    for set in sets.iter_mut() {
        let own = set.edition == records::OWN;
        let held = if own {
            holds::plain(&set.said, &manga.names, total)
        } else {
            holds::printing(&set.name, &set.said, &manga.names, total, whole, thick)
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

/// Whether AniList has another work by a manga's makers under a name: then a
/// series of that name is that one's, and the manga a side story of it. Not
/// knowing counts as having.
async fn another_has(state: &AppState, manga: &Manga, name: &str) -> AppResult<bool> {
    let work = Work {
        name: name.to_string(),
        makers: manga.authors.clone(),
        drawn: !manga.novel,
    };
    let found = theirs::find(state, &[work], false, false).await?;
    Ok(match found.into_iter().next().flatten() {
        Some(Some(theirs)) => Some(theirs.id) != manga.id,
        Some(None) => false,
        None => true,
    })
}

/// A manga's sets, from Hardcover or from what it answered in the last
/// week: one series search for each name, then the chosen series' books in
/// one call. `volumes` is how many AniList counts, once it has ended.
pub async fn for_manga(
    state: &AppState,
    manga: &Manga,
    volumes: Option<i64>,
) -> AppResult<Vec<Set>> {
    let sets = under_its_names(state, manga, volumes).await?;
    // Last, the name before its subtitle: AniList names Junji Ito's
    // Uzumaki "Uzumaki: Spiral into Horror", Hardcover "Uzumaki". Only when
    // nothing else answered, since a spin-off is named the same way, or for a
    // light novel, whose fuller series is often under the short name:
    // "Arifureta (Light Novel)" holds nineteen, its whole name eleven.
    if !sets.is_empty() && !manga.novel {
        return Ok(sets);
    }
    match manga.names.first().and_then(|n| before_subtitle(n)) {
        Some(short) if !another_has(state, manga, &short).await? => {
            let shorter = Manga {
                names: vec![short],
                also: Vec::new(),
                ..manga.clone()
            };
            let others = under_its_names(state, &shorter, volumes).await?;
            Ok(fuller(sets, others))
        }
        _ => Ok(sets),
    }
}

/// Of two answers for one manga, the one whose own volumes are more; the
/// first when they are as many. Pure.
fn fuller(first: Vec<Set>, second: Vec<Set>) -> Vec<Set> {
    let held = |sets: &[Set]| sets.first().map_or(0, |s| s.books.len());
    if held(&second) > held(&first) {
        second
    } else {
        first
    }
}

/// `for_manga` by the names given.
async fn under_its_names(
    state: &AppState,
    manga: &Manga,
    volumes: Option<i64>,
) -> AppResult<Vec<Set>> {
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
    // Its whole name by a maker neither writes alike. Before its romaji,
    // which finds the French "Hokuto no Ken" for Fist of the North Star.
    if chosen.is_empty() {
        if let Some(maker) = pen_name(&found, manga) {
            by.authors.push(maker);
            chosen = choose(&found, &by);
        }
    }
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
    // Its romaji, under which nothing was asked so far.
    if chosen.is_empty() {
        let latin = |n: &&String| n.chars().any(|c| c.is_ascii_alphanumeric());
        if let Some(name) = manga.also.iter().find(latin) {
            for doc in crate::hardcover::series_named(state, name).await? {
                if let Some(series) = series(&doc).filter(|s| !found.contains(s)) {
                    found.push(series);
                }
            }
            chosen = choose(&found, manga);
        }
    }
    // Its other printings, which a search for its name may not reach. They
    // are an extra: the volumes stand without them.
    if let Some(first) = chosen.first().copied() {
        match crate::hardcover::series_beside(state, first).await {
            Ok(docs) => {
                for series in docs.iter().filter_map(series) {
                    if !found.iter().any(|s| s.id == series.id) {
                        found.push(series);
                    }
                }
                chosen = choose(&found, &by);
            }
            Err(e) => tracing::info!(error = %e, "a manga's other printings not read"),
        }
    }
    // Its own volumes, under each name they are filed by, before the rest.
    let is_plain = |id: &i64| {
        found
            .iter()
            .any(|s| s.id == *id && fits(&s.name, &by) == Some(Fit::Plain))
    };
    let mut plain: Vec<i64> = chosen.iter().copied().filter(is_plain).collect();
    plain.extend(twins(&found, &by, &chosen));
    let printings: Vec<i64> = chosen.iter().copied().filter(|id| !is_plain(id)).collect();
    let asked: Vec<i64> = plain.iter().chain(&printings).copied().collect();
    let Some(data) = crate::hardcover::series_sets(state, &asked, false).await? else {
        return Ok(Vec::new());
    };
    let told = if manga.novel {
        forms::Told::Written
    } else {
        forms::Told::Drawn
    };
    // A series taken by a pen name has to be told as this one is.
    // So has a novel's under another of its names than its titles: "The Count
    // of Monte Cristo", another name of Gankutsuou, is Dumas' own book.
    let title = |n: &&String| n.chars().any(in_its_own_script) || manga.romaji.as_ref() == Some(n);
    let main = Manga {
        also: manga.also.iter().filter(title).cloned().collect(),
        ..manga.clone()
    };
    let proven = |id: i64| {
        found.iter().any(|s| {
            s.id == id && same_maker(s, manga) && (!manga.novel || fits(&s.name, &main).is_some())
        })
    };
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let mut data = out_by(&forms::told_as(&data, told), &plain, &today);
    if let Some(series) = data["series"].as_array_mut() {
        series.retain(|s| {
            let Some(id) = s["id"].as_i64().filter(|id| plain.contains(id)) else {
                return true;
            };
            as_long(s, volumes) && (proven(id) || forms::series_told(s) == Some(told))
        });
        for own in series.iter_mut() {
            if own["id"].as_i64().is_some_and(|id| plain.contains(&id)) {
                only_its_own(own, volumes);
            }
        }
    }
    let (plain, printings) = by_count(&data, plain, printings, &by);
    let (own, data) = best_of(data, &plain, volumes);
    let own = own.filter(|id| {
        let of = |s: &&Value| s["id"].as_i64() == Some(*id);
        let series = data["series"].as_array().and_then(|a| a.iter().find(of));
        series.is_some_and(|s| own_enough(s, volumes))
    });
    let listed: Vec<i64> = own.into_iter().chain(printings).collect();
    let mut sets = own_volumes(sets(&data, &listed), &by);
    // Without its own volumes no printing stands by being the first.
    if own.is_none() {
        sets.retain(whole_printing);
    }
    Ok(whole_enough(sets))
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
    if !out.pending {
        covers::keep(&state.pool, title_id, &out.sets).await?;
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

/// Look up the volumes of one title somebody keeps, so its covers are known
/// before anyone opens it. False when none is due.
pub async fn read_ahead(state: &AppState) -> AppResult<bool> {
    let Some(title_id) = covers::due(&state.pool).await? else {
        return Ok(false);
    };
    settled(state, title_id, 0).await?;
    covers::checked(&state.pool, title_id).await?;
    Ok(true)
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

fn names_in(list: &Value) -> Vec<String> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a.as_str().map(str::to_string))
        .collect()
}

/// What a book or a comic Hardcover lists is of AniList's (`theirs`), read
/// from its detail; `None` for one that is not, or while AniList cannot say.
pub async fn anilists(state: &AppState, detail: &Value, hurried: bool) -> Option<Theirs> {
    let work = Work {
        name: detail["name"].as_str()?.to_string(),
        makers: names_in(&detail["authors"]),
        drawn: detail["comic"].as_bool() == Some(true),
    };
    match theirs::find(state, &[work], false, hurried).await {
        Ok(found) => found.into_iter().next()??,
        Err(e) => {
            tracing::info!(error = %e, "AniList not asked whether a book is its own");
            None
        }
    }
}

/// Books and comics of Hardcover's kept as titles of their own that are a
/// manga or a light novel of AniList's: each becomes that one in every
/// library that holds it, and its address leads there. A manga's single
/// volume is `gather_strays`' to place.
pub async fn gather_doubles(state: &AppState) -> AppResult<()> {
    use crate::store;
    let pool = &state.pool;
    // (title id, kind, name, its makers as a JSON list)
    let rows: Vec<(i64, String, String, String)> = sqlx::query_as(
        "SELECT t.id, t.kind, t.name,
                (SELECT json_group_array(p.name) FROM title_person p
                  WHERE p.title_id = t.id AND p.role = 'creator') FROM title t
           JOIN title_external e ON e.title_id = t.id AND e.is_primary = 1
            AND e.provider = 'hardcover'
          WHERE t.merged_into IS NULL AND t.kind IN ('book', 'comic') ORDER BY t.id",
    )
    .fetch_all(pool)
    .await?;
    let mut works: Vec<Work> = Vec::with_capacity(rows.len());
    for (title, kind, name, makers) in &rows {
        let mut makers: Vec<String> = serde_json::from_str(makers).unwrap_or_default();
        // Kept without a word of who made it: its source is asked again.
        if makers.is_empty() {
            let external = crate::catalog::externals(pool, *title).await?;
            let detail = match (
                external.hardcover_series.first(),
                external.hardcover.first(),
            ) {
                (Some(series), _) => crate::hardcover::comic_detail(state, *series).await,
                (None, Some(book)) => crate::hardcover::detail(state, *book).await,
                (None, None) => Ok(Value::Null),
            };
            makers = detail.map(|d| names_in(&d["authors"])).unwrap_or_default();
        }
        works.push(Work {
            name: name.clone(),
            makers,
            drawn: kind == "comic",
        });
    }
    let found = theirs::find(state, &works, false, false).await?;
    for ((title, _, name, _), theirs) in rows.into_iter().zip(found) {
        let Some(Some(theirs)) = theirs else { continue };
        let external = crate::catalog::externals(pool, title).await?;
        let printing = external.hardcover_series.first().copied();
        // One volume of a manga: read there by its volumes.
        if printing.is_none() && names_a_volume(&name) {
            continue;
        }
        let asked = crate::catalog::ExternalId::AniList(theirs.id);
        let (work, _) = crate::catalog::ensure(state, &asked).await?;
        if let Some(edition) = printing {
            // How many of its volumes someone read is no count of chapters.
            for user in store::keepers_of(pool, title).await? {
                let read = store::counted_progress(pool, user, title).await?;
                if let Some(volume) = read.filter(|n| *n > 0) {
                    let press = Press {
                        edition: Some(edition),
                        volume,
                        read: true,
                    };
                    if let Err(e) = tick(state, user, work, press).await {
                        tracing::info!(title, work, user, error = %e, "a comic's volumes not ticked in its manga");
                    }
                    store::set_local_progress(pool, user, title, 0).await?;
                }
            }
        }
        store::merge_copy(pool, title, work, "AniList has this one").await?;
        tracing::info!(title, work, "a double of AniList's is AniList's now");
    }
    Ok(())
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
        let mut manga = Manga::of(&row.name, &detail);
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
        // AniList counts a manga's volumes once it has ended.
        let ended = row.tmdb_status.as_deref() == Some("Ended");
        let volumes = if manga.one_shot {
            Some(1)
        } else {
            row.season_count.filter(|n| ended && *n > 0)
        };
        manga.volumes = volumes;
        let mut sets = for_manga(&owned, &manga, volumes).await?;
        // One volume is a book on its own, in no series.
        if sets.is_empty() && volumes == Some(1) {
            if let Some(name) = manga.names.first() {
                let docs = crate::hardcover::single_named(&owned, name).await?;
                sets.extend(single(&docs, &manga).map(|book| Set {
                    edition: records::OWN,
                    name: row.name.clone(),
                    ticks: false,
                    by_hand: false,
                    said: vec![holds::Said {
                        place: Some(1),
                        name: book.name.clone(),
                        ..holds::Said::default()
                    }],
                    books: vec![book],
                }));
            }
        }
        for set in &mut sets {
            let name = if set.edition == records::OWN {
                row.name.clone()
            } else {
                set.name.clone()
            };
            filled(set, &name, volumes);
        }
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
        let novels = not_anilists(&owned, novels(&docs, &manga, began), &manga).await;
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
            ..Manga::default()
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
            ..Manga::default()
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
            ..Manga::default()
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

    fn found_as(id: i64, name: &str, author: &str, readers: i64) -> Series {
        Series {
            id,
            name: name.into(),
            author: Some(author.into()),
            readers,
            books: 4,
        }
    }

    #[test]
    fn a_series_under_the_romaji_or_its_own_script_is_the_manga() {
        let maid = Manga {
            names: vec!["Maid-sama!".into()],
            authors: vec!["Hiro Fujiwara".into()],
            also: vec!["Kaichou wa Maid-sama!".into(), "会長はメイド様！".into()],
            ..Manga::default()
        };
        assert_eq!(
            fits("会長はメイド様! [Kaichou wa Maid Sama!]", &maid),
            Some(Fit::Plain)
        );
        assert_eq!(fits("会長はメイド様!", &maid), Some(Fit::Plain));
        assert_eq!(fits("会長はメイド様! 番外編", &maid), None);
        assert_eq!(fits("会長はメイド様! (Light Novel)", &maid), None);
        let solo = Manga {
            names: vec!["Solo Leveling".into()],
            ..Manga::default()
        };
        assert_eq!(fits("Solo Leveling (Comic)", &solo), Some(Fit::Plain));
        assert_eq!(fits("Solo Leveling: Ragnarok", &solo), None);

        let found = [
            found_as(1, "Maid-sama!", "Hiro Fujiwara", 4),
            found_as(
                2,
                "会長はメイド様! [Kaichou wa Maid Sama!]",
                "Hiro Fujiwara",
                405,
            ),
        ];
        let chosen = choose(&found, &maid);
        assert_eq!(chosen, [2]);
        assert_eq!(twins(&found, &maid, &chosen), [1]);
    }

    /// Volumes at `places`, printed in English or only abroad.
    fn volumes_of(id: i64, places: &[f64], tongue: &str) -> Value {
        let books: Vec<Value> = places
            .iter()
            .map(|p| {
                let mut book = json!({ "id": id * 100 + *p as i64, "title": "Maid-sama!",
                    "users_count": 3 });
                book[tongue] = json!([{ "id": 1 }]);
                json!({ "position": p, "book": book })
            })
            .collect();
        json!({ "id": id, "name": "Maid-sama!", "books": books })
    }

    #[test]
    fn of_two_series_of_one_manga_the_english_one_stands_and_takes_what_it_lacks() {
        let data = json!({ "series": [
            volumes_of(1, &[1.0, 2.0, 3.0, 4.0], "foreign"),
            volumes_of(2, &[1.0, 2.0], "english"),
            volumes_of(3, &[2.0, 5.0], "original"),
        ]});
        let (own, data) = best_of(data, &[1, 2, 3], None);
        assert_eq!(own, Some(2));
        let held: Vec<f64> = places::one_per_place(&data["series"][1])
            .into_iter()
            .map(|(place, _)| place)
            .collect();
        assert_eq!(held, [1.0, 2.0, 5.0]);
    }

    #[test]
    fn a_few_volumes_from_abroad_are_no_row() {
        let abroad = volumes_of(1, &[10.0, 11.0, 12.0], "foreign");
        assert!(!own_enough(&abroad, Some(26)));
        assert!(own_enough(&abroad, Some(5)));
        assert!(own_enough(&volumes_of(1, &[1.0], "english"), Some(26)));
    }

    #[test]
    fn a_series_wearing_two_of_a_mangas_names_is_the_manga() {
        let manga = |name: &str, also: &[&str]| Manga {
            names: vec![name.into()],
            also: also.iter().map(|n| n.to_string()).collect(),
            ..Manga::default()
        };
        let april = manga(
            "Your Lie in April",
            &["Shigatsu wa Kimi no Uso", "四月は君の嘘"],
        );
        assert_eq!(
            fits(
                "Your Lie In April / 四月は君の嘘 [Shigatsu wa Kimi no Uso]",
                &april
            ),
            Some(Fit::Plain)
        );
        let reader = manga(
            "Omniscient Reader",
            &["Omniscient Reader's Viewpoint", "전지적 독자 시점"],
        );
        assert_eq!(
            fits("Omniscient Reader's Viewpoint (Manhwa)", &reader),
            Some(Fit::Plain)
        );
        assert_eq!(fits("Omniscient Reader's Viewpoint (Novel)", &reader), None);
        assert_eq!(
            fits(
                "전지적 독자 시점 [Jeonjijeog Dogja Sijeom] (Comic)",
                &reader
            ),
            Some(Fit::Plain)
        );
        // Another work, however its name begins.
        assert_eq!(fits("Your Lie in April: Coda", &april), None);
        assert_eq!(
            fits(
                "ワンパンマン [One Punch Man] 2-in-1",
                &manga("One-Punch Man", &["ワンパンマン"])
            ),
            Some(Fit::Edition)
        );
    }

    #[test]
    fn a_long_name_is_trusted_over_a_maker_written_otherwise() {
        let manga = |name: &str, maker: &str| Manga {
            names: vec![name.into()],
            authors: vec![maker.into()],
            ..Manga::default()
        };
        let fist = manga("Fist of the North Star", "Yoshiyuki Okamura");
        let found = [
            found_as(1, "Fist of the North Star", "Buronson", 116),
            found_as(2, "Fist of the North Star: Master Edition", "Buronson", 3),
        ];
        assert_eq!(choose(&found, &fist), Vec::<i64>::new());
        assert_eq!(pen_name(&found, &fist).as_deref(), Some("Buronson"));
        // Four series are called Invincible.
        let short = [found_as(1, "Invincible", "Robert Kirkman", 900)];
        assert_eq!(pen_name(&short, &manga("Invincible", "Someone Else")), None);
        assert!(same_maker(
            &found_as(1, "X", "Siru", 1),
            &manga("X", "Si-Ru")
        ));
    }

    #[test]
    fn a_series_far_longer_than_the_manga_is_another_work() {
        let ghoul = volumes_of(1, &[1.0, 14.0], "english");
        assert!(!as_long(&ghoul, Some(1)));
        assert!(as_long(&ghoul, Some(14)));
        assert!(as_long(&ghoul, None));
        assert!(as_long(&ghoul, Some(10)));
        assert!(!as_long(&ghoul, Some(7)));
    }

    #[test]
    fn a_manga_of_one_volume_is_the_book_of_its_name() {
        let doc = |id: i64, title: &str, author: &str, category: i64| {
            json!({ "id": id, "title": title, "author_names": [author], "users_count": id,
                "book_category_id": category, "genres": [],
                "image": { "url": "https://assets.hardcover.app/edition/1/a.jpeg" } })
        };
        let eri = Manga {
            names: vec!["Goodbye, Eri".into()],
            authors: vec!["Tatsuki Fujimoto".into()],
            ..Manga::default()
        };
        let docs = [
            doc(1, "Goodbye, Eri", "Tatsuki Fujimoto", 4),
            doc(2, "Goodbye, Eri", "Someone Else", 4),
            doc(3, "Goodbye, Eri", "Tatsuki Fujimoto", 1),
            doc(4, "Goodbye", "Tatsuki Fujimoto", 4),
        ];
        assert_eq!(single(&docs, &eri).and_then(|b| b.hardcover_id), Some(1));
        // Nobody filed Giganto Maxia, and Jujutsu Kaisen 0 is a "Vol. 0".
        let of = |name: &str, author: &str, novel: bool| Manga {
            names: vec![name.into()],
            authors: vec![author.into()],
            novel,
            ..Manga::default()
        };
        let found = |docs: &[Value], manga: &Manga| single(docs, manga)?.hardcover_id;
        let docs = [doc(5, "Giganto Maxia", "Kentaro Miura", 1)];
        assert_eq!(
            found(&docs, &of("Giganto Maxia", "Kentarou Miura", false)),
            Some(5)
        );
        let docs = [
            doc(6, "Jujutsu Kaisen, Vol. 0", "Gege Akutami", 4),
            doc(7, "Jujutsu Kaisen, Vol. 1", "Gege Akutami", 4),
        ];
        let zero = of("Jujutsu Kaisen 0", "Gege Akutami", false);
        assert_eq!(found(&docs, &zero), Some(6));
        // A light novel of one volume is the written one.
        let docs = [
            doc(8, "Boogiepop and Others", "Kouhei Kadono", 4),
            doc(9, "Boogiepop and Others (Light Novel)", "Kouhei Kadono", 1),
        ];
        let boogiepop = of("Boogiepop and Others", "Kouhei Kadono", true);
        assert_eq!(found(&docs, &boogiepop), Some(9));
    }

    #[test]
    fn a_series_with_as_many_books_as_the_manga_is_its_own() {
        let ball = Manga {
            names: vec!["Dragon Ball".into()],
            also: vec!["Dragon Ball Z".into()],
            volumes: Some(42),
            ..Manga::default()
        };
        assert_eq!(fits("Dragon Ball (42 Books)", &ball), Some(Fit::Plain));
        assert_eq!(
            fits("Dragon Ball (3-in-1 Edition)", &ball),
            Some(Fit::Edition)
        );
        assert_eq!(fits("Dragon Ball Super", &ball), None);
        let fire = "Dragon Ball: Full Fire Edition";
        assert_eq!(fits(fire, &ball), Some(Fit::Edition));
        let fist = Manga {
            names: vec!["Fist of the North Star".into()],
            volumes: Some(27),
            ..Manga::default()
        };
        let named = "Fist of the North Star (27-Volume Edition)";
        assert_eq!(fits(named, &fist), Some(Fit::Plain));
    }

    #[test]
    fn a_series_that_counts_the_books_stands_alone_or_not_at_all() {
        let series = |id: i64, name: &str, places: i64| {
            json!({ "id": id, "name": name, "books": (1..=places).map(|p| json!({
                "position": p, "book": { "id": id * 100 + p, "users_count": 1, "title": format!("{name} {p}") }
            })).collect::<Vec<_>>() })
        };
        let of = |name: &str, volumes: i64| Manga {
            names: vec![name.into()],
            volumes: Some(volumes),
            ..Manga::default()
        };
        let data = json!({ "series": [
            series(1, "Dragon Ball Z", 26),
            series(2, "Dragon Ball (42 Books)", 42),
            series(3, "Dragon Ball VIZBIG Edition", 14),
        ] });
        let ball = of("Dragon Ball", 42);
        let (own, rest) = by_count(&data, vec![1, 2], vec![3], &ball);
        assert_eq!((own, rest), (vec![2], vec![1, 3]));
        let data = json!({ "series": [
            series(4, "Parasyte (10-Volume Edition)", 2),
            series(5, "Parasyte (8-Volume Edition)", 8),
        ] });
        let (own, rest) = by_count(&data, vec![4], vec![5], &of("Parasyte", 10));
        assert_eq!((own, rest), (vec![], vec![5]));
    }

    #[test]
    fn two_thick_books_take_none_of_the_thin_ones() {
        let entry = |id: i64, place: i64, pages: Value| {
            json!({ "position": place, "book": {
                "id": id, "title": format!("Ping Pong {place}"), "pages": pages, "users_count": 1,
                "english": if id < 20 { json!([{ "title": null }]) } else { json!([]) }
            } })
        };
        let data = json!({ "series": [
            { "id": 1, "name": "Ping Pong", "books": [entry(11, 1, json!(520)), entry(12, 2, json!(527))] },
            { "id": 2, "name": "Ping Pong", "books":
                (1..=5).map(|p| entry(20 + p, p, Value::Null)).collect::<Vec<_>>() },
        ] });
        let held = |volumes: Option<i64>| {
            let (own, data) = best_of(data.clone(), &[1, 2], volumes);
            (own, data["series"][0]["books"].as_array().unwrap().len())
        };
        assert_eq!(held(Some(5)), (Some(1), 2));
        // Two of two are the volumes themselves, however thick.
        assert_eq!(held(None), (Some(1), 5));
    }

    #[test]
    fn a_series_with_covers_goes_before_one_without() {
        let entry = |id: i64, place: i64, cover: bool| {
            let url = format!("https://assets.hardcover.app/edition/{id}/1.jpg");
            let picture = if cover {
                json!({ "url": url, "width": 400 })
            } else {
                Value::Null
            };
            json!({ "position": place, "book": {
                "id": id, "title": format!("The Faraway Paladin {place}"), "users_count": 1,
                "cached_image": picture, "english": [{ "title": null, "cached_image": picture }]
            } })
        };
        let data = json!({ "series": [
            { "id": 1, "name": "The Faraway Paladin", "books": [entry(11, 1, false), entry(12, 2, false), entry(13, 3, false)] },
            { "id": 2, "name": "The Faraway Paladin", "books": [entry(21, 1, true), entry(22, 2, true)] },
        ] });
        let (own, data) = best_of(data, &[1, 2], None);
        assert_eq!(own, Some(2));
        assert_eq!(data["series"][1]["books"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn the_fuller_of_two_answers_stands() {
        let of = |id: i64, places: i64| {
            let books: Vec<Value> = (1..=places)
                .map(|p| {
                    let url = format!("https://assets.hardcover.app/edition/{p}/1.jpg");
                    json!({ "position": p, "book": { "id": id * 100 + p, "users_count": 1,
                        "title": format!("Arifureta {p}"), "cached_image": { "url": url } } })
                })
                .collect();
            let data = json!({ "series": [{ "id": id, "name": format!("Arifureta {id}"), "books": books }] });
            sets(&data, &[id])
        };
        let name = |sets: Vec<Set>| sets[0].name.clone();
        assert_eq!(name(fuller(of(1, 3), of(2, 5))), "Arifureta 2");
        assert_eq!(name(fuller(of(1, 3), of(2, 3))), "Arifureta 1");
        assert_eq!(name(fuller(of(1, 3), Vec::new())), "Arifureta 1");
    }

    #[test]
    fn a_manga_of_one_volume_leaves_its_sequels_to_themselves() {
        let series =
            || json!({ "books": [{ "position": 1 }, { "position": 1.5 }, { "position": 2 }] });
        let left = |volumes: Option<i64>| {
            let mut series = series();
            only_its_own(&mut series, volumes);
            series["books"].as_array().unwrap().len()
        };
        assert_eq!((left(Some(1)), left(Some(2)), left(None)), (1, 3, 3));
    }

    #[test]
    fn a_light_novel_nobody_reads_gives_way_to_the_one_people_do() {
        let of = |id: i64, name: &str, books: i64, readers: i64| Series {
            id,
            name: name.into(),
            author: Some("Kisetsu Morita".into()),
            books,
            readers,
        };
        let manga = Manga {
            names: vec!["Killing Slimes".into()],
            authors: vec!["Kisetsu Morita".into()],
            novel: true,
            ..Manga::default()
        };
        let ids = |found: &[Series]| -> Vec<i64> {
            novel_series(found, &manga).iter().map(|s| s.id).collect()
        };
        let (named, plain) = ("Killing Slimes Light Novel", "Killing Slimes");
        assert!(ids(&[of(1, named, 2, 0), of(2, plain, 18, 77)]).contains(&2));
        assert_eq!(ids(&[of(1, named, 2, 3), of(2, plain, 18, 77)]), [1]);
        assert_eq!(ids(&[of(1, named, 2, 0), of(2, plain, 18, 0)]), [1]);
    }

    #[test]
    fn thicker_books_under_the_manga_s_name_are_a_printing() {
        let books = |count: i64, pages: i64| -> Vec<holds::Said> {
            (1..=count)
                .map(|p| holds::Said {
                    place: Some(p),
                    pages: Some(pages),
                    ..holds::Said::default()
                })
                .collect()
        };
        assert!(in_thicker_books(&books(18, 306), Some(27)));
        assert!(in_thicker_books(&books(2, 520), Some(5)));
        // As thick as any volume: the rest are still to come out here.
        assert!(!in_thicker_books(&books(18, 200), Some(27)));
        assert!(!in_thicker_books(&books(27, 306), Some(27)));
        assert!(!in_thicker_books(&books(18, 306), None));
    }

    #[test]
    fn another_light_novel_by_its_author_says_nothing_of_this_one() {
        let series = |id: i64, name: &str| Series {
            id,
            name: name.into(),
            author: Some("Wataru Watari".into()),
            readers: 10,
            books: 5,
        };
        let comedy = Manga {
            names: vec!["My Youth Romantic Comedy Is Wrong, As I Expected".into()],
            authors: vec!["Wataru Watari".into()],
            novel: true,
            ..Manga::default()
        };
        let found = [
            series(1, "My Youth Romantic Comedy Is Wrong, as I Expected"),
            series(2, "Girlish Number (Light Novel)"),
        ];
        assert_eq!(choose(&found, &comedy), [1]);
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
            ..Manga::default()
        };
        assert_eq!(choose(&found, &manga), [2]);
        // Nobody known to have made it: the best read stands, once.
        let unknown = Manga {
            names: vec!["Invincible".into()],
            authors: Vec::new(),
            novel: false,
            ..Manga::default()
        };
        assert_eq!(choose(&found, &unknown), [1]);
    }
}
